// SPDX-License-Identifier: EUPL-1.2
#![allow(dead_code)]

use reqwest::Client;

use tracing::log::debug;

use uuid::Uuid;

use crate::dto::{Vm, VmConfig, Volume, VolumeConfig};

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

    /// Returns a list of all created [`Volume`]s.
    pub async fn get_volumes(&self, url: &str) -> Result<Vec<Uuid>> {
        let url = format!("{}{}/volumes", url, self.base_path);
        debug!("GET {}", url);
        self.client
            .get(url)
            .send()
            .await?
            .error_for_status()?
            .json::<Vec<Uuid>>()
            .await
    }

    /// Returns a [`Volume`] by its [`Uuid`].
    pub async fn get_volume(&self, url: &str, uuid: &Uuid) -> Result<Volume> {
        let url = format!("{}{}/volumes/{}", url, self.base_path, uuid);
        debug!("GET {}", url);
        self.client
            .get(url)
            .send()
            .await?
            .error_for_status()?
            .json::<Volume>()
            .await
    }

    /// Creates a new [`Volume`] object under the specified [`Uuid`].
    pub async fn create_volume_with_uuid(
        &self,
        url: &str,
        uuid: &Uuid,
        volume_config: &VolumeConfig,
    ) -> Result<()> {
        let url = format!("{}{}/volumes?uuid={}", url, self.base_path, uuid);
        debug!("POST {}: {:?}", url, volume_config);
        self.client
            .post(url)
            .json(volume_config)
            .send()
            .await?
            .error_for_status()?;

        Ok(())
    }

    /// Deletes the [`Volume`] by its [`Uuid`].
    pub async fn delete_volume(&self, url: &str, uuid: &Uuid) -> Result<()> {
        let url = format!("{}{}/volumes/{}", url, self.base_path, uuid);
        debug!("DELETE {}", url);
        self.client.delete(url).send().await?.error_for_status()?;

        Ok(())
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

    /// Updates the [Vm] with the specified [Uuid].
    ///
    /// Note that several limitations apply. They are documented in the Node API architecture
    /// section of published SCL docs.
    pub async fn update_vm(&self, url: &str, uuid: &Uuid, vm_config: &VmConfig) -> Result<()> {
        self.create_vm_with_uuid(url, uuid, vm_config).await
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

    /// Gracefully stops a [Vm] by its [Uuid].
    pub async fn shutdown_vm(&self, url: &str, uuid: &Uuid) -> Result<()> {
        let url = format!("{}{}/vms/{}/shutdown", url, self.base_path, uuid);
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
