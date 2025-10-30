// SPDX-License-Identifier: GPL-2.0-only
use std::marker::{Send, Sync};
use std::ops::Deref;

use async_trait::async_trait;
use deadpool::managed::{Metrics, PoolConfig, RecycleError};
use etcd_client::{
    Client as EtcdClient, ConnectOptions, DeleteOptions, DeleteResponse, Error as EtcdError,
    GetOptions, GetResponse, Txn, TxnResponse, WatchOptions, WatchStream, Watcher,
};

mod error;
pub mod synchronized_access;
mod synchronized_access_impl;

pub use error::{Error, Result};
pub use synchronized_access::SynchronizedAccess;

/// Database trait that can be used with both, a legit etcd client or a
/// derived mock implementation.
#[cfg_attr(any(test, feature = "openapi"), mockall::automock)]
#[async_trait]
pub trait EtcdBackend {
    async fn get(&self, key: String, options: Option<GetOptions>) -> Result<GetResponse>;

    async fn delete(&self, key: String, options: Option<DeleteOptions>) -> Result<DeleteResponse>;

    async fn watch(
        &self,
        key: String,
        options: Option<WatchOptions>,
    ) -> Result<(Watcher, WatchStream)>;

    async fn txn(&self, txn: Txn) -> Result<TxnResponse>;
}

/// Threadsafe wrapper for `EtcdBackend`. All database operations done by
/// the application should use this wrapper as this greatly helps with mocking.
pub struct Database {
    pub inner: Box<dyn EtcdBackend + Send + Sync + 'static>,
}

impl Deref for Database {
    type Target = dyn EtcdBackend + Send + Sync + 'static;

    fn deref(&self) -> &Self::Target {
        self.inner.deref()
    }
}

/// Provides real etcd functionality via etcd_client and connection pooling via deadpool.
pub struct EtcdConnection {
    pub endpoints: Vec<String>,
    pub options: Option<ConnectOptions>,
}

impl EtcdConnection {
    pub fn into_pool(
        self,
        max_size: usize,
    ) -> std::result::Result<EtcdPool, error::EtcdBuildError> {
        let config = PoolConfig::new(max_size);
        self.into_pool_with_config(config)
    }

    pub fn into_pool_with_config(
        self,
        config: PoolConfig,
    ) -> std::result::Result<EtcdPool, error::EtcdBuildError> {
        EtcdPool::builder(self).config(config).build()
    }
}

type EtcdPool = deadpool::managed::Pool<EtcdConnection>;

#[async_trait]
impl deadpool::managed::Manager for EtcdConnection {
    type Type = EtcdClient;
    type Error = EtcdError;

    async fn create(&self) -> std::result::Result<Self::Type, Self::Error> {
        let endpoints: Vec<&str> = self.endpoints.iter().map(AsRef::as_ref).collect();
        EtcdClient::connect(endpoints, self.options.clone()).await
    }

    async fn recycle(
        &self,
        client: &mut Self::Type,
        _metrics: &Metrics,
    ) -> deadpool::managed::RecycleResult<Self::Error> {
        client
            .member_list()
            .await
            .map(|_| ())
            .map_err(RecycleError::Backend)
    }
}

#[async_trait]
impl EtcdBackend for EtcdPool {
    async fn get(&self, key: String, options: Option<GetOptions>) -> Result<GetResponse> {
        let mut client = self.get().await?;
        Ok(client.get(key, options).await?)
    }

    async fn delete(&self, key: String, options: Option<DeleteOptions>) -> Result<DeleteResponse> {
        let mut client = self.get().await?;
        Ok(client.delete(key, options).await?)
    }

    async fn watch(
        &self,
        key: String,
        options: Option<WatchOptions>,
    ) -> Result<(Watcher, WatchStream)> {
        let mut client = self.get().await?;
        Ok(client.watch(key, options).await?)
    }

    async fn txn(&self, txn: Txn) -> Result<TxnResponse> {
        let mut client = self.get().await?;
        Ok(client.txn(txn).await?)
    }
}

/// Returns an unconfigured `mockall` mock object implementing `EtcdBackend`.
#[cfg(test)]
pub fn mock_db() -> MockEtcdBackend {
    MockEtcdBackend::new()
}

#[cfg(any(test, feature = "openapi"))]
impl From<MockEtcdBackend> for Database {
    fn from(mock: MockEtcdBackend) -> Self {
        Self {
            inner: Box::new(mock),
        }
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use tokio::test; // We don't want to rely on rocket imports here.

    pub async fn etcd_endpoint_example(db: &Database) -> String {
        // Note: a real rocket endpoint handle would use something like
        // `db: &State<Database>` instead of `db: &Database`.

        match db.get("hello".into(), None).await {
            Ok(resp) => {
                if let Some(kv) = resp.kvs().first() {
                    format!(
                        "Get kv: {{{}: {}}}",
                        kv.key_str().unwrap(),
                        kv.value_str().unwrap()
                    )
                } else {
                    ":-(".to_string()
                }
            }
            _ => "Something went wrong -_-".to_string(),
        }
    }

    #[test]
    async fn test_etcd_endpoint_example_with_mock_object() {
        let mut mock: MockEtcdBackend = mock_db();

        // The mock object should expect exactly 1 call. The mock should respond
        // with the `key` parameter of `get` call as a key and a value of `world`.
        mock.expect_get().times(1).returning(|key, _options| {
            let kvs = etcd_client::proto::PbKeyValue {
                key: key.into(),
                create_revision: 0,
                mod_revision: 0,
                version: 0,
                value: "world".into(),
                lease: 0,
            };

            let gr = etcd_client::proto::PbRangeResponse {
                header: None,
                kvs: vec![kvs],
                more: false,
                count: 1,
            };
            Ok(etcd_client::GetResponse(gr))
        });

        // Call the endpoint handler with our mock objects (wrapped into a `Database`).
        let actual_result = etcd_endpoint_example(&mock.into()).await;
        let expected_result = "Get kv: {hello: world}";
        assert_eq!(actual_result, expected_result);
    }
}
