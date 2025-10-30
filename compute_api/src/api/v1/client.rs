// SPDX-License-Identifier: GPL-2.0-only
#![allow(dead_code)]

use reqwest::Client;

use tracing::log::debug;

use uuid::Uuid;

use crate::dto::{Vm, VmConfig};

type Result<T> = std::result::Result<T, reqwest::Error>;

/// An HTTP client to abstract the communication with ComputeAPI v1.
#[derive(Clone)]
pub struct ComputeApiClient {
    /// Base path of the compute endpoint.
    base_path: String,
    /// A pre-initialised instance of a [reqwest::Client].
    client: Client,
}

impl ComputeApiClient {
    pub fn new(client: Client) -> Self {
        Self {
            base_path: "/compute/v1".to_string(),
            client,
        }
    }

    /// Returns a list of all created [Vm]s.
    pub async fn get_vms(&self, url: &str) -> Result<Vec<Uuid>> {
        let url = format!("{}{}/vms", url, self.base_path);
        debug!("GET {}", url);
        self.client
            .get(url)
            .send()
            .await?
            .error_for_status()?
            .json::<Vec<Uuid>>()
            .await
    }

    /// Returns a [Vm] by its [Uuid].
    pub async fn get_vm(&self, url: &str, uuid: &Uuid) -> Result<Vm> {
        let url = format!("{}{}/vms/{}", url, self.base_path, uuid);
        debug!("GET {}", url);
        self.client
            .get(url)
            .send()
            .await?
            .error_for_status()?
            .json::<Vm>()
            .await
    }

    /// Creates a new [Vm] object under the specified [Uuid].
    pub async fn create_vm_with_uuid(
        &self,
        url: &str,
        uuid: &Uuid,
        vm_config: &VmConfig,
    ) -> Result<()> {
        let url = format!("{}{}/vms/{}", url, self.base_path, uuid);
        debug!("PUT {}: {:?}", url, vm_config);
        self.client
            .put(url)
            .json(vm_config)
            .send()
            .await?
            .error_for_status()?;

        Ok(())
    }

    /// Starts a [Vm] by its [Uuid].
    pub async fn start_vm(&self, url: &str, uuid: &Uuid) -> Result<()> {
        let url = format!("{}{}/vms/{}/start", url, self.base_path, uuid);
        debug!("PUT {}", url);
        self.client.put(url).send().await?.error_for_status()?;

        Ok(())
    }

    /// Stops a [Vm] by its [Uuid].
    pub async fn stop_vm(&self, url: &str, uuid: &Uuid) -> Result<()> {
        let url = format!("{}{}/vms/{}/stop", url, self.base_path, uuid);
        debug!("PUT {}", url);
        self.client.put(url).send().await?.error_for_status()?;

        Ok(())
    }

    /// Deletes the [Vm] by its [Uuid].
    pub async fn delete_vm(&self, url: &str, uuid: &Uuid) -> Result<()> {
        let url = format!("{}{}/vms/{}", url, self.base_path, uuid);
        debug!("DELETE {}", url);
        self.client.delete(url).send().await?.error_for_status()?;

        Ok(())
    }
}
