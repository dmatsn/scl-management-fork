// SPDX-License-Identifier: GPL-2.0-only
use std::convert::TryFrom;
use std::marker::Send;

use async_trait::async_trait;
use etcd_client::{
    Compare, CompareOp, Event as EtcdEvent, GetOptions, GetResponse, KeyValue, Txn, TxnOp,
    TxnOpResponse, TxnResponse, WatchOptions, WatchResponse,
};
use futures::StreamExt;
use serde_json::json as to_json;
use tokio::select;
use tokio::sync::{mpsc, watch};
use tracing::{error, warn};

use crate::db::{error::TransitionError, Database, Error, Result};
use scl_lib::api_objects::{
    ControllerKind, DeletionMark, FinalizerId, Finalizers, MetaData, ResourceVersion, SclEvent,
    SclObject,
};

/// Provides an Etcd tailored DB interface leveraging optimistic concurrency control
/// similar to Kubernetes via a `resource_version` field of `MetaData`. See
/// <https://github.com/kubernetes/community/blob/master/contributors/devel/sig-architecture/api-conventions.md#concurrency-control-and-consistency>
/// for a general introduction about the approach.
///
/// Methods with a `synced` suffix are strictly synchronized. For the most common CRUD use cases,
/// the following methods should be used (instead of their specialized variants):
/// - Create: [Self::store_new_and_then_get_synced] or simply [Self::store_new_synced],
/// - Read: [Self::fetch_one_from_db_synced] or [Self::fetch_all_from_db_synced],
/// - Update: [Self::dispatch_delete_synced],
/// - Delete: [Self::dispatch_update_synced]
///
/// # Deletion
///
/// Deletion works similar to Kubernetes' foreground deletion documented at
/// <https://kubernetes.io/docs/concepts/architecture/garbage-collection/#foreground-deletion>:
///
/// - An SclObject is first marked for deletion, where [Finalizers] are added via
///   [Self::initial_finalizers]. After that, updates of regular fields are not possible anymore.
/// - Controllers take action and remove individual [FinalizerId]s one by one via updates.
/// - If no finalizer remains, an actual deletion attempt is triggered.
/// - Actual deletion can be retried via additional [Self::dispatch_update_synced] calls.
///
/// This approach has the advantage, that deletion happens only after all defined clean-up
/// steps have been performed successfully. Example: An SC and its vlan tag should not be
/// removed / freed until all related VMs, Volumes and Routers are. This prevents that a
/// new SC acquires the same vlan tag and gains access to sensitive data.
///
/// To ensure that no dangling objects or references remain, checks are performed at various occasions:
///
/// - If a [FinalizerId] should be removed during an update, [Self::finalizer_condition_by_key] is used
///   to verify that no referenced object remains.
/// - If an actual deletion is attempted, all [Self::initial_finalizers] will be used to run checks similar
///   to the previous point again.
/// - New references to other objects are permitted only if those objects allow it (e.g., are not
///   marked for deletion).
#[async_trait]
pub trait SynchronizedAccess<'db, 't: 'db, T: 't + SclObject + Send + Sync> {
    /// Parses a `T` from a Etcd KeyValue and updates the `MetaData` with the
    /// key `version` reported by etcd.
    fn from_kv(kv: &KeyValue) -> Result<T> {
        let rv = ResourceVersion::try_from(kv.version())?;
        let json_str = kv.value_str()?;
        let mut t: T = serde_json::from_str(json_str)?;
        t.metadata_mut().resource_version = rv; // We use the rv reported by Etcd.

        Ok(t)
    }

    fn from_get_response(response: GetResponse) -> Result<Vec<T>> {
        let kvs: &[KeyValue] = response.kvs();
        let ts: Result<Vec<T>> = kvs.iter().map(Self::from_kv).collect();
        ts
    }

    /// Fetches matching keys from the DB, parses their values to T with a synchronized `revision_version`.
    async fn fetch_from_db_synced(
        key: String,
        options: Option<GetOptions>,
        db: &'db Database,
    ) -> Result<Vec<T>> {
        if !key.starts_with(&T::db_key(None, None)) {
            return Err(Error::Application);
        }

        let response = db.get(key, options).await?; // TODO check `more` field?
        Self::from_get_response(response)
    }

    /// Fetches all `SclObject`s of the same kind from the DB.
    async fn fetch_all_from_db_synced(db: &'db Database) -> Result<Vec<T>> {
        let options = GetOptions::new().with_prefix();
        Self::fetch_from_db_synced(T::db_key(None, None), Some(options), db).await
    }

    /// Fetches one `SclObject` from the DB.
    async fn fetch_one_from_db_synced(key: String, db: &'db Database) -> Result<T> {
        let mut ts = Self::fetch_from_db_synced(key, None, db).await?;
        ts.reverse(); // We are only interested in the first match, but there should be at most 1 anyway.
        ts.pop().ok_or(Error::NotFound)
    }

    /// Provides common error mapping for interpreting Etcd transaction DbResults.
    fn map_txn_response(r: &TxnResponse) -> Result<()> {
        if !r.succeeded() {
            return Err(Error::Concurrency);
        }

        Ok(())
    }

    /// Maps transaction responses with a Etcd `Get` operation and parses the value from the
    /// `Get` response to `T`.
    fn map_txn_response_with_get_part(r: TxnResponse) -> Result<T> {
        Self::map_txn_response(&r)?;
        for response in r.op_responses().into_iter() {
            match response {
                TxnOpResponse::Get(r) => {
                    if let Some(t) = Self::from_get_response(r)?.pop() {
                        return Ok(t);
                    } else {
                        return Err(Error::Application); // Expected KeyValue.
                    }
                }
                _ => continue,
            }
        }

        Err(Error::Application) // Expected GetResponse but there was none.
    }

    /// Tries to store a new `T`.
    ///
    /// Will fail if the same Etcd key is already in use or references to other objects are not
    /// valid. Implement [Self::create_hook] to perform any side effects.
    async fn store_new_synced(t: T, db: &'db Database) -> Result<()> {
        Self::store_new_and_then_get_synced(t, db).await.map(|_| ())
    }

    /// Tries to store a new `T` and returns the stored `T` afterwards.
    ///
    /// Will fail if the same Etcd key is already in use or references to other objects are not
    /// valid. Implement [Self::create_hook] to perform any side effects at the start of the
    /// function call.
    async fn store_new_and_then_get_synced(t: T, db: &'db Database) -> Result<T> {
        let (mut t, mut txn_conditions, mut txn_ops) = Self::create_hook(t, db).await?;
        t.metadata_mut().resource_version = ResourceVersion::default();
        t.validate_fields_before_create()?;

        let db_key = t.get_db_key();
        let mut txn_ref_conditions = Self::referential_integrity_conditions(None, &t, db).await?;
        txn_conditions.append(&mut txn_ref_conditions);

        // The object to create must not exist.
        txn_conditions.push(Compare::version(
            db_key.as_str(),
            CompareOp::Equal,
            0, // Magic number for nonexistent or deleted keys, see above.
        ));

        txn_ops.push(TxnOp::put(db_key.as_str(), to_json!(&t).to_string(), None));
        txn_ops.push(TxnOp::get(db_key.as_str(), None));

        let txn = Txn::new().when(txn_conditions).and_then(txn_ops);

        let response = db.txn(txn).await?;
        Self::map_txn_response_with_get_part(response)
    }

    /// Enables side effects during object creation. The transaction conditions and transaction
    /// operations returned will be included in the create transaction. Use with care.
    async fn create_hook(t: T, _db: &'db Database) -> Result<(T, Vec<Compare>, Vec<TxnOp>)> {
        Ok((t, vec![], vec![]))
    }

    /// Checks that *newly* referenced objects exist and are not undergoing deletion. Returns TXN conditions
    /// that can be used to verify that the *newly* referenced objects have not been changed.
    ///
    /// Specify `current_t` as `None` if the function is used before a *create operation*. Pass the
    /// current DB version to `current_t` if used before an *update operation*.
    async fn referential_integrity_conditions(
        current_t: Option<&T>,
        proposed_t: &T,
        db: &'db Database,
    ) -> Result<Vec<Compare>> {
        let new_reference_keys = match current_t {
            None => proposed_t.referenced_db_keys(), // All references are new and need to be checked.
            Some(current_t) => {
                if current_t.metadata().resource_version != proposed_t.metadata().resource_version {
                    return Err(Error::Concurrency);
                }

                // We are only interested in references that did not exist before.
                let current_references = current_t.referenced_db_keys();
                let mut proposed_references = proposed_t.referenced_db_keys();
                proposed_references.retain(|e| !current_references.contains(e));
                proposed_references
            }
        };

        let mut txn_conditions: Vec<Compare> = vec![];
        for key in new_reference_keys.iter() {
            // Referenced keys have to exist and must not be marked for deletion.
            let metadata = fetch_metadata_by_key_synced(key.clone(), db).await?;
            if !metadata.may_be_referenced() {
                return Err(TransitionError(
                    "Referenced object is undergoing deletion, can't create new references to it!"
                        .to_string(),
                )
                .into());
            }

            // The Referenced object must not change (e.g. be marked for deletion).
            txn_conditions.push(Compare::version(
                key.as_str(),
                CompareOp::Equal,
                metadata.resource_version.value(),
            ));
        }

        Ok(txn_conditions)
    }

    /// Returns initial deletion finalizers. Will be called when deletion of an SclObject is requested first.
    fn initial_finalizers() -> Finalizers;

    /// Returns which controller may remove a certain finalizer and which transaction condition must
    /// hold so that the SCL API accepts the removal of the specified [FinalizerId].
    ///
    /// Note to implementers: Return [Error::Application] if a finalizer is not relevant for T.
    async fn finalizer_condition_by_key(
        t: &T,
        finalizer: &FinalizerId,
        db: &'db Database,
    ) -> Result<(ControllerKind, Vec<Compare>)>;

    /// Returns a union of all finalizer validation conditions related to `T`.
    ///
    /// Can be used during or after actual deletion to discover invalid states / application bugs.
    async fn all_finalizer_conditions(t: &T, db: &'db Database) -> Result<Vec<Compare>> {
        let finalizers = Self::initial_finalizers();
        let futures = finalizers
            .iter()
            .map(|f| Self::finalizer_condition_by_key(t, f, db))
            .collect::<Vec<_>>();

        Ok(futures::future::try_join_all(futures)
            .await?
            .into_iter()
            .flat_map(|(_, values)| values.into_iter())
            .collect())
    }

    /// Dispatches a delete operation. Will attempt actual deletion if the corresponding object is ready
    /// or will start the longer deletion process otherwise. Implement [Self::delete_hook] to perform
    /// any side effects at the start of the actual deletion attempt.
    async fn dispatch_delete_synced(key: String, db: &'db Database) -> Result<()> {
        let t = Self::fetch_one_from_db_synced(key, db).await?;
        let metadata = t.metadata();
        match metadata.deletion_mark.as_ref() {
            None => Self::mark_for_deletion_synced(t, db).await,
            Some(dm) if dm.finalizers.may_be_deleted() => {
                Self::attempt_actual_delete_synced(t, db).await
            }
            _ => Ok(()), // Deletion is already in progress.
        }
    }

    /// Sets the deletion mark using [Self::initial_finalizers] and stores the resulting version if no
    /// deletion mark is already present. Tries actual deletion if the initial finalizers are empty.
    async fn mark_for_deletion_synced(mut t: T, db: &'db Database) -> Result<()> {
        let metadata = t.metadata_mut();
        if metadata.deletion_mark.is_none() {
            let mark = DeletionMark {
                // Future fields can be initialized here.
                finalizers: Self::initial_finalizers(),
            };
            metadata.deletion_mark = Some(mark);

            // Attempt actual deletion if there are no finalizers.
            if metadata.may_be_deleted() {
                return Self::attempt_actual_delete_synced(t, db).await;
            }

            let t_version = metadata.resource_version.value();
            metadata.resource_version.inc()?;

            let db_key = t.get_db_key();
            let txn = Txn::new()
                .when(vec![Compare::version(
                    db_key.as_str(),
                    CompareOp::Equal,
                    t_version,
                )])
                .and_then(vec![TxnOp::put(
                    db_key.as_str(),
                    to_json!(&t).to_string(),
                    None,
                )]);

            let r = db.txn(txn).await?;
            Self::map_txn_response(&r)
        } else {
            Ok(())
        }
    }

    /// Tries to remove the object from the DB. Implement [Self::delete_hook] to perform
    /// any side effects during deletion.
    async fn attempt_actual_delete_synced(t: T, db: &'db Database) -> Result<()> {
        if !t.metadata().may_be_deleted() {
            return Err(Error::Application);
        }

        // Collect all finalizer related transaction conditions. This should ensure that no
        // new references to the object were created after finalizers have been removed.
        // Option check, but useful to detect application bugs.
        let t_version = t.metadata().resource_version.value();
        let t_db_key = t.get_db_key();
        let mut txn_conditions = Self::all_finalizer_conditions(&t, db).await?;
        let (mut more_txn_conditions, mut txn_ops) = Self::delete_hook(t, db).await?;
        txn_conditions.append(&mut more_txn_conditions);
        txn_conditions.push(Compare::version(
            t_db_key.as_str(),
            CompareOp::Equal,
            t_version,
        ));

        txn_ops.push(TxnOp::delete(t_db_key.as_str(), None));
        let txn = Txn::new().when(txn_conditions).and_then(txn_ops);

        let r = db.txn(txn).await?;
        Self::map_txn_response(&r).map_err(|_| Error::Application)
    }

    /// Enables side effects during (actual) object deletion. The transaction conditions and
    /// transaction operations returned will be included in the delete transaction. Use with care.
    async fn delete_hook(_t: T, _db: &'db Database) -> Result<(Vec<Compare>, Vec<TxnOp>)> {
        Ok((vec![], vec![]))
    }

    /// Dispatches update operations and distinguishes between updates concerning the object
    /// deletion process (related to finalizers) and "regular" updates.
    async fn dispatch_update_synced(proposed_t: T, db: &'db Database) -> Result<()> {
        let t_db_key = proposed_t.get_db_key();
        let current_t = Self::fetch_one_from_db_synced(t_db_key, db).await?;

        let b1 = current_t.metadata().deletion_mark.is_some();
        let b2 = proposed_t.metadata().deletion_mark.is_some();

        match (b1, b2) {
            (false, false) => Self::store_regular_update_synced(&current_t, proposed_t, db).await,
            (false, true) => {
                // The advantage of a dedicated endpoint handler to *trigger* the deletion process is that
                // we can specify finalizers by our own and don't have to deal with risky client data.

                Err(TransitionError(
                    "DeletionMark must be requested via HTTP delete request!".to_string(),
                )
                .into())
            }
            (true, false) => Err(TransitionError("Deletion cannot be undone!".to_string()).into()),
            (true, true) => {
                // We are already in a deletion process. Only fields related to deletion may be updated.
                Self::store_finalizer_update_synced(&current_t, proposed_t, db).await
            }
        }
    }

    /// Tries to update a `T` which is not undergoing deletion.
    async fn store_regular_update_synced(
        current_t: &T,
        mut proposed_t: T,
        db: &'db Database,
    ) -> Result<()> {
        T::validate_fields_before_update(current_t, &proposed_t)?;

        if current_t.metadata().deletion_mark.is_some()
            || proposed_t.metadata().deletion_mark.is_some()
        {
            return Err(Error::Application);
        }

        let proposed_t_db_key = proposed_t.get_db_key();
        let mut txn_conditions =
            Self::referential_integrity_conditions(Some(current_t), &proposed_t, db).await?;
        txn_conditions.push(Compare::version(
            proposed_t_db_key.as_str(),
            CompareOp::Equal,
            proposed_t.metadata().resource_version.value(),
        ));

        proposed_t.metadata_mut().resource_version.inc()?;
        let txn = Txn::new().when(vec![]).and_then(vec![TxnOp::put(
            proposed_t_db_key.as_str(),
            to_json!(&proposed_t).to_string(),
            None,
        )]);

        let r = db.txn(txn).await?;
        Self::map_txn_response(&r)
    }

    /// Store a finalizer update. This function should be called if an update should be performed
    /// and the object is already marked for deletion, which prohibits anything else but changes
    /// related to the deletion. Attempts actual deletion at the end if no finalizers is left after
    /// the update.
    async fn store_finalizer_update_synced(
        current_t: &T,
        mut proposed_t: T,
        db: &'db Database,
    ) -> Result<()> {
        MetaData::validate_fields_before_finalizer_update(
            current_t.metadata(),
            proposed_t.metadata(),
        )?;

        let current_fs = &current_t
            .metadata()
            .deletion_mark
            .as_ref()
            .ok_or(Error::Application)?
            .finalizers;
        let proposed_fs = &proposed_t
            .metadata()
            .deletion_mark
            .as_ref()
            .ok_or(Error::Application)?
            .finalizers;

        let removed_finalizer = Finalizers::identify_removed_finalizer(current_fs, proposed_fs)?;

        let db_key = proposed_t.get_db_key();
        let (_controller, mut finalizer_conditions) =
            Self::finalizer_condition_by_key(&proposed_t, &removed_finalizer, db).await?;

        // TODO check that this request was issued by a controller where ControllerKind matches _controller.

        // Perform transaction
        finalizer_conditions.push(Compare::version(
            db_key.as_str(),
            CompareOp::Equal,
            proposed_t.metadata().resource_version.value(),
        ));
        proposed_t.metadata_mut().resource_version.inc()?;

        let txn = Txn::new()
            .when(finalizer_conditions)
            .and_then(vec![TxnOp::put(
                db_key.as_str(),
                to_json!(&proposed_t).to_string(),
                None,
            )]);

        let r = db.txn(txn).await?;
        if !r.succeeded() {
            return Err(TransitionError(
                "A precondition of the transaction has failed.".to_string(),
            )
            .into());
        }

        if proposed_t.metadata().may_be_deleted() {
            let _ = Self::attempt_actual_delete_synced(proposed_t, db).await;
        }

        Ok(())
    }

    /// Parses an Etcd watch event into an `SclEvent` containing a T with synchronized resource version.
    fn parse_db_event(db_event: &EtcdEvent) -> Result<SclEvent<T>> {
        // Anonymous helper function to obtain an SclObject from a KeyValue
        let get_obj = |kv: Option<&KeyValue>| Self::from_kv(kv.ok_or(Error::Application)?);
        // Assign event type information.
        match db_event.event_type() {
            etcd_client::EventType::Put if db_event.prev_kv().is_none() => {
                Ok(SclEvent::Created(get_obj(db_event.kv())?))
            }
            etcd_client::EventType::Put => Ok(SclEvent::Updated(get_obj(db_event.kv())?)),
            etcd_client::EventType::Delete => Ok(SclEvent::Deleted(get_obj(db_event.prev_kv())?)), // Note: `prev_key` requires a WatchOption.
        }
    }
}

pub async fn watch_events<'db, 't: 'db, T>(
    db: &Database,
    mut shutdown_hook: watch::Receiver<()>,
    event_sender: mpsc::Sender<std::result::Result<String, String>>,
) -> Result<()>
where
    T: 't + SynchronizedAccess<'db, 't, T> + SclObject + Send + Sync,
{
    let options = WatchOptions::new().with_prefix().with_prev_key();
    let (_watcher, mut stream) = db.watch(T::db_key(None, None), Some(options)).await?;

    loop {
        select! {
            resp = stream.next() => {
                let resp: WatchResponse = match resp {
                    None => continue,
                    Some(r) => match r {
                        Ok(r) => r,
                        Err(e) => {
                            // TODO Recover connection
                            error!("An error has occurred while listening to database events: {:?}", e);
                            break;
                        },
                    },
                };

                if resp.canceled() {
                    break;
                }

                let to_json = |e| {
                    serde_json::to_string(&e).or(Err(Error::Application))
                };

                for event in resp.events() {
                    match T::parse_db_event(event).and_then(to_json) {
                        Ok(event) => {
                            let send_result = event_sender.send(Ok(event)).await;

                            if let Err(e) = send_result {
                                error!("Failed to send event to client listening to watch endpoint: {e}");
                            }
                        },
                        Err(e) => { // TODO Maybe notify client
                            error!("An error has occurred while parsing the database event: {e:?}");
                        },
                    }
                }
            },
            shutdown_hook_result = shutdown_hook.changed() => {
                match shutdown_hook_result {
                    Ok(()) => {
                        let event: SclEvent<T> = SclEvent::Info("SCL API server is shutting down. Goodbye!".to_string());

                        let event_string = match serde_json::to_string(&event) {
                            Ok(parse_result) => parse_result,
                            Err(e) => {
                                error!("An error has occurred while parsing the database event: {e}");
                                break;
                            }
                        };

                        let send_result = event_sender.send(Ok(event_string)).await;

                        if let Err(e) = send_result {
                            error!("Failed to send event to client listening to watch endpoint: {e}");
                        }

                        break;
                    }
                    Err(e) => {
                        warn!("Error while listening to shutdown hook: {:?}", e);
                        continue;
                    }
                }
            }
        }
    }

    Ok(())
}

/// Similar to [SynchronizedAccess::fetch_one_from_db_synced] but returns [MetaData] instead of `T`.
///
/// This function should work with any valid [SclObject] DB key since they all contain a [MetaData]
/// and our JSON deserialization configuration does not deny the presence of unrelated fields.
async fn fetch_metadata_by_key_synced(key: String, db: &Database) -> Result<MetaData> {
    // SynchronizedAccess::fetch_one_from_db_synced can't be reused since it requires to
    // implement [SclObject] (produces some corner cases regarding api / db path methods)
    // and [SynchronizedAccess] (with new corner cases concerning create / update / delete methods)
    // for MetaData, which is too much of a hack if we just need this function.

    let gr = db.get(key.clone(), None).await?; // TODO check `more` field?

    let kv: &KeyValue = gr.kvs().iter().next().ok_or(Error::NotFound)?; // TODO turn DB path into name.
    let rv = ResourceVersion::try_from(kv.version())?;
    let json_str = kv.value_str()?;
    let mut metadata: MetaData = serde_json::from_str(json_str)?;
    metadata.resource_version = rv;

    Ok(metadata)
}

#[cfg(test)]
pub mod test {
    use super::*;
    use crate::db::{error::EtcdPoolError, mock_db, Error, MockEtcdBackend};
    use scl_lib::api_objects::{Error as SclObjectError, MetaData, SclName, TransitionError};
    use serde::{Deserialize, Serialize};
    use serde_json::Value;
    use std::convert::TryFrom;
    use std::matches;

    #[derive(Clone, Debug, Deserialize, Serialize, Eq, Ord, PartialEq, PartialOrd)]
    #[serde(rename_all = "camelCase")]
    struct DummyObject {
        #[serde(flatten)]
        metadata: MetaData,
        create_validation_must_fail: bool,
        update_validation_must_fail: bool,
    }

    impl Default for DummyObject {
        fn default() -> Self {
            Self {
                metadata: MetaData::new(SclName::try_from("a").unwrap()),
                create_validation_must_fail: false,
                update_validation_must_fail: false,
            }
        }
    }

    impl SclObject for DummyObject {
        const PREFIX: &'static str = "/test";

        fn name(&self) -> &SclName {
            &self.metadata.name
        }

        fn metadata(&self) -> &MetaData {
            &self.metadata
        }

        fn metadata_mut(&mut self) -> &mut MetaData {
            &mut self.metadata
        }

        fn referenced_db_keys(&self) -> Vec<String> {
            vec![]
        }

        fn validate_fields_before_create(&self) -> scl_lib::api_objects::Result<()> {
            if self.create_validation_must_fail {
                Err(TransitionError::Other("Validation failed on purpose!".to_string()).into())
            } else {
                Ok(())
            }
        }

        fn validate_fields_before_update(
            _current_db_state: &Self,
            proposed_new_state: &Self,
        ) -> scl_lib::api_objects::Result<()> {
            if proposed_new_state.create_validation_must_fail {
                Err(TransitionError::Other("Validation failed on purpose!".to_string()).into())
            } else {
                Ok(())
            }
        }
    }

    #[async_trait]
    impl<'db, 't: 'db> SynchronizedAccess<'db, 't, DummyObject> for DummyObject {
        fn initial_finalizers() -> Finalizers {
            todo!()
        }

        async fn finalizer_condition_by_key(
            _t: &DummyObject,
            _finalizer: &FinalizerId,
            _db: &'db Database,
        ) -> Result<(ControllerKind, Vec<Compare>)> {
            todo!()
        }
    }

    impl From<DummyObject> for etcd_client::proto::PbKeyValue {
        fn from(obj: DummyObject) -> Self {
            Self {
                version: 1,
                value: format!("{}", to_json!(obj)).into(),
                ..Default::default()
            }
        }
    }

    pub fn json_to_pb_kvs(json: Vec<Value>, version: i64) -> Vec<etcd_client::proto::PbKeyValue> {
        json.into_iter()
            .map(|data| etcd_client::proto::PbKeyValue {
                version,
                value: format!("{}", data).into(),
                ..Default::default()
            })
            .collect::<Vec<_>>()
    }

    pub fn convert_pb_kvs_to_get_response(kvs: Vec<etcd_client::proto::PbKeyValue>) -> GetResponse {
        let range_response = etcd_client::proto::PbRangeResponse {
            header: None,
            count: kvs.len() as i64,
            kvs,
            more: false,
        };
        GetResponse(range_response)
    }

    fn convert_kvs(kvs: Vec<etcd_client::proto::PbKeyValue>) -> KeyValue {
        // The crate `visible` does not seem to work on tuple structs, so we have to do this.
        // TODO open issue to fix this.
        let gr = convert_pb_kvs_to_get_response(kvs);
        gr.kvs().first().unwrap().clone()
    }

    #[test]
    fn from_kv_negative_etcd_version_values_raise_errors() {
        let kvs = json_to_pb_kvs(vec![to_json!(DummyObject::default())], 0);
        assert!(
            matches!(
                DummyObject::from_kv(&convert_kvs(kvs)),
                Err(Error::SclObject(SclObjectError::ParsingFailed(_)))
            ),
            "Version values less than 0 must not be allowed."
        );

        let kvs = json_to_pb_kvs(vec![to_json!(DummyObject::default())], -1337);
        assert!(
            matches!(
                DummyObject::from_kv(&convert_kvs(kvs)),
                Err(Error::SclObject(SclObjectError::ParsingFailed(_)))
            ),
            "Version values less than 0 must not be allowed."
        );
    }

    #[test]
    fn from_kv_resource_version_is_defined_by_etcd() {
        let mut input = DummyObject::default();
        input.metadata.resource_version = ResourceVersion::try_from(777).unwrap();
        let kvs = json_to_pb_kvs(vec![to_json!(input)], 1337);

        let parsed = DummyObject::from_kv(&convert_kvs(kvs)).unwrap();
        assert_eq!(
            parsed.metadata.resource_version.value(),
            1337,
            "Resource version must match meta data value reported by Etcd!"
        )
    }

    #[test]
    fn from_kv_failed_json_parsing_is_detected() {
        let kvs = json_to_pb_kvs(vec![to_json!("this is rubbish")], 1337);
        assert!(
            matches!(
                DummyObject::from_kv(&convert_kvs(kvs)),
                Err(Error::SerdeJson(_))
            ),
            "Unsuccessful JSON deserialization must be detected!"
        );
    }

    #[test]
    fn from_kv_identity() {
        // Identity does not hold for version field, which may be overwritten.
        let kvs = json_to_pb_kvs(vec![to_json!(DummyObject::default())], 1);
        let parsed = DummyObject::from_kv(&convert_kvs(kvs)).unwrap();
        assert_eq!(
            parsed.metadata.name(),
            DummyObject::default().metadata.name()
        );
    }

    #[tokio::test]
    async fn fetch_from_db_synced_unrelated_access_paths_are_denied() {
        let mock: MockEtcdBackend = mock_db();
        let unrelated_access_path: String = "/scs/default".into();
        let r = DummyObject::fetch_from_db_synced(unrelated_access_path, None, &mock.into()).await;

        assert!(
            matches!(r, Err(Error::Application)),
            "Unrelated db access paths must be denied!"
        );
    }

    #[tokio::test]
    async fn fetch_from_db_synced_db_fails() {
        let mut mock: MockEtcdBackend = mock_db();
        mock.expect_get()
            .returning(|_key, _options| Err(Error::Database(Box::new(EtcdPoolError::Closed))));
        let r =
            DummyObject::fetch_from_db_synced(DummyObject::db_key(None, None), None, &mock.into())
                .await;
        assert!(matches!(r, Err(Error::Database(ref e)) if matches!(**e, EtcdPoolError::Closed)));
    }

    #[tokio::test]
    async fn fetch_from_db_synced_succeeds() {
        let mut mock: MockEtcdBackend = mock_db();
        mock.expect_get().times(1).returning(|key, options| {
            assert_eq!(key, DummyObject::db_key(None, None));
            assert!(options.is_none());
            let db_state = vec![to_json!(DummyObject::default())];
            let kvs = json_to_pb_kvs(db_state, 1);
            Ok(convert_pb_kvs_to_get_response(kvs))
        });

        // TODO test more option variants?
        let r =
            DummyObject::fetch_from_db_synced(DummyObject::db_key(None, None), None, &mock.into())
                .await
                .unwrap();
        assert_eq!(r, vec![DummyObject::default()]);
    }

    #[tokio::test]
    async fn fetch_all_from_db_synced_happy_path() {
        let mut mock: MockEtcdBackend = mock_db();
        mock.expect_get().times(1).returning(|key, options| {
            assert_eq!(key, DummyObject::db_key(None, None));
            assert!(options.is_some()); // TODO check detailed flags somehow (e.g., with_prefix, no limit / all keys)?

            let db_state = vec![
                to_json!(DummyObject::default()),
                to_json!(DummyObject::default()),
                to_json!(DummyObject::default()),
            ];

            let kvs = json_to_pb_kvs(db_state, 1);
            Ok(convert_pb_kvs_to_get_response(kvs))
        });

        let result = DummyObject::fetch_all_from_db_synced(&mock.into()).await;
        assert_eq!(
            result.unwrap(),
            vec![
                DummyObject::default(),
                DummyObject::default(),
                DummyObject::default()
            ]
        );
    }

    #[tokio::test]
    async fn fetch_all_from_db_synced_detect_invalid_db_state() {
        let mut mock: MockEtcdBackend = mock_db();
        mock.expect_get().times(1).returning(|_key, _options| {
            let db_state = vec![
                to_json!(DummyObject::default()),
                to_json!(DummyObject::default()),
                to_json!("rubbish ;-)"),
            ];

            let kvs = json_to_pb_kvs(db_state, 1);
            Ok(convert_pb_kvs_to_get_response(kvs))
        });

        let result = DummyObject::fetch_all_from_db_synced(&mock.into()).await;
        assert!(matches!(result, Err(Error::SerdeJson(_))));
    }

    #[tokio::test]
    async fn fetch_one_from_db_synced_unrelated_access_paths_are_denied() {
        // Don't assume that the *implementation* reuses `fetch_from_db_synced` with sanity checks.
        let mock: MockEtcdBackend = mock_db();
        let unrelated_access_path: String = "/scs/default".into();
        let r = DummyObject::fetch_one_from_db_synced(unrelated_access_path, &mock.into()).await;

        assert!(
            matches!(r, Err(Error::Application)),
            "Unrelated db access paths must be denied!"
        );
    }

    #[tokio::test]
    async fn fetch_one_from_db_synced_404() {
        let mut mock: MockEtcdBackend = mock_db();
        mock.expect_get().times(1).returning(|_key, options| {
            assert!(options.is_none());

            Ok(GetResponse(etcd_client::proto::PbRangeResponse {
                header: None,
                kvs: vec![],
                more: false,
                count: 1,
            }))
        });
        let r =
            DummyObject::fetch_one_from_db_synced(DummyObject::db_key(None, None), &mock.into())
                .await;
        assert!(r.is_err());
    }

    #[tokio::test]
    async fn fetch_one_from_db_synced() {
        let mut mock: MockEtcdBackend = mock_db();
        mock.expect_get().times(1).returning(|_key, _options| {
            Ok(convert_pb_kvs_to_get_response(vec![
                DummyObject::default().into()
            ]))
        });
        let r =
            DummyObject::fetch_one_from_db_synced(DummyObject::db_key(None, None), &mock.into())
                .await
                .unwrap();
        assert_eq!(r, DummyObject::default());
    }

    #[tokio::test]
    async fn store_new_synced_fails() {
        let mut mock: MockEtcdBackend = mock_db();
        mock.expect_txn().times(1).returning(|_txn| {
            let r = etcd_client::proto::PbTxnResponse {
                header: None,
                succeeded: false,
                responses: vec![], // Should carry a PutResponse in reality.
            };
            Ok(TxnResponse(r))
        });
        let db: Database = mock.into();

        let r = DummyObject::store_new_synced(DummyObject::default(), &db).await;
        assert!(matches!(r, Err(Error::Concurrency)));

        let d = DummyObject {
            create_validation_must_fail: true,
            ..DummyObject::default()
        };
        let r = DummyObject::store_new_synced(d, &db).await;
        assert!(matches!(
            r,
            Err(Error::SclObject(SclObjectError::IllegalTransition(_)))
        ));
    }

    #[tokio::test]
    async fn parse_db_event() {
        // Test object created event.
        let etcd_event = EtcdEvent(etcd_client::proto::PbEvent {
            r#type: etcd_client::EventType::Put.into(),
            kv: Some(DummyObject::default().into()),
            prev_kv: None,
        });
        let expected = SclEvent::Created(DummyObject::default());
        assert_eq!(DummyObject::parse_db_event(&etcd_event).unwrap(), expected);

        // Test object modified event.
        let etcd_event = EtcdEvent(etcd_client::proto::PbEvent {
            r#type: etcd_client::EventType::Put.into(),
            kv: Some(DummyObject::default().into()),
            prev_kv: Some(
                DummyObject {
                    metadata: MetaData::new(SclName::try_from("old-stuff").unwrap()),
                    ..Default::default()
                }
                .into(),
            ),
        });
        let expected = SclEvent::Updated(DummyObject::default());
        assert_eq!(DummyObject::parse_db_event(&etcd_event).unwrap(), expected);

        // Test object deleted event.
        let etcd_event = EtcdEvent(etcd_client::proto::PbEvent {
            r#type: etcd_client::EventType::Delete.into(),
            kv: None,
            prev_kv: Some(DummyObject::default().into()),
        });
        let expected = SclEvent::Deleted(DummyObject::default());
        assert_eq!(DummyObject::parse_db_event(&etcd_event).unwrap(), expected);

        // Test parsing event payload fails.
        let etcd_event = EtcdEvent(etcd_client::proto::PbEvent {
            r#type: etcd_client::EventType::Delete.into(),
            kv: None,
            prev_kv: Some(etcd_client::proto::PbKeyValue {
                version: 1,
                value: "Parsing this into a DummyObject should fail"
                    .to_string()
                    .into(),
                ..Default::default()
            }),
        });
        assert!(DummyObject::parse_db_event(&etcd_event).is_err());
    }

    /*
    #[tokio::test]
    async fn store_new_and_then_get_synced() {
        // TODO can't instantiate inner txn operation responses :/
    }

    #[tokio::test]
    async fn store_update_synced() {
        // TODO can't instantiate inner txn operation responses :/
    }
    */

    #[tokio::test]
    async fn default_create_hook() {
        let d = DummyObject::default();
        let r = DummyObject::create_hook(d.clone(), &mock_db().into())
            .await
            .unwrap();
        assert_eq!(r.0, d);
        assert!(r.1.is_empty());
        assert!(r.2.is_empty());
    }

    #[tokio::test]
    async fn default_delete_hook() {
        let d = DummyObject::default();
        let r = DummyObject::delete_hook(d.clone(), &mock_db().into())
            .await
            .unwrap();
        assert!(r.0.is_empty());
        assert!(r.1.is_empty());
    }

    #[tokio::test]
    async fn fetch_metadata_by_key_synced_succeeds() {
        let mut mock: MockEtcdBackend = mock_db();
        mock.expect_get().times(1).returning(|key, options| {
            assert_eq!(key, "/foo");
            assert!(options.is_none());
            let kvs = json_to_pb_kvs(vec![to_json!(DummyObject::default())], 123);
            Ok(convert_pb_kvs_to_get_response(kvs))
        });

        let m = fetch_metadata_by_key_synced("/foo".into(), &mock.into())
            .await
            .unwrap();
        let dummy = DummyObject::default();
        assert_eq!(&m.resource_version.value(), &123);
        assert_eq!(&dummy.metadata.name, &m.name);
        assert_eq!(&dummy.metadata.deletion_mark, &m.deletion_mark);
    }

    fn read_json_test_data_file<T: SclObject>(
        path: &std::path::Path,
    ) -> (etcd_client::proto::PbKeyValue, T) {
        let json_string = std::fs::read_to_string(path).unwrap();
        let mut t = serde_json::from_str::<T>(&json_string).unwrap();
        let kv = etcd_client::proto::PbKeyValue {
            version: t.metadata_mut().resource_version.value(),
            value: json_string.into(),
            ..Default::default()
        };
        (kv, t)
    }

    fn read_json_test_data_dir<T: SclObject>(
        dir: &std::path::Path,
    ) -> (Vec<etcd_client::proto::PbKeyValue>, Vec<T>) {
        let mut kvs = vec![];
        let mut ts = vec![];

        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_file() {
                let (kv, t) = read_json_test_data_file(&path);
                kvs.push(kv);
                ts.push(t);
            } else if path.is_dir() {
                let (mut new_kvs, mut new_ts) = read_json_test_data_dir(&path);
                kvs.append(&mut new_kvs);
                ts.append(&mut new_ts);
            }
        }

        (kvs, ts)
    }

    /// Reads json test data from the path and returns the parsed data as well
    /// as a mock object that is prepared to handle a get operation, returning
    /// the json test data. Useful for testing "show single object" endpoints.
    pub fn prepare_show_one_test_data<T: SclObject>(path: &str) -> (T, MockEtcdBackend) {
        let path = std::path::Path::new(path);
        let (kv, t) = read_json_test_data_file::<T>(path);
        let mut gr = Some(convert_pb_kvs_to_get_response(vec![kv]));

        let mut mock: MockEtcdBackend = mock_db();
        mock.expect_get()
            .times(1)
            .returning(move |_key, _options| Ok(gr.take().unwrap()));

        (t, mock)
    }

    /// Reads json test data from the path and returns the parsed data as well
    /// as a mock object that is prepared to handle a get operation, returning
    /// the json test data. Useful for testing "list all objects" endpoints.
    pub fn prepare_list_all_test_data<T: SclObject>(path: &str) -> (Vec<T>, MockEtcdBackend) {
        let path = std::path::Path::new(path);
        let (kvs, ts) = read_json_test_data_dir::<T>(path);
        let mut gr = Some(convert_pb_kvs_to_get_response(kvs));

        let mut mock: MockEtcdBackend = mock_db();
        mock.expect_get()
            .times(1)
            .returning(move |_key, _options| Ok(gr.take().unwrap()));

        (ts, mock)
    }
}
