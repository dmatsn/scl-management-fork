// SPDX-License-Identifier: EUPL-1.2
mod cloud_hypervisor;
mod error;

use std::process::Command;

use async_trait::async_trait;
use tokio::sync::OwnedMutexGuard;
use uuid::Uuid;

use crate::dto::{Vm, VmConfig};

pub use self::cloud_hypervisor::{CloudHypervisor, CloudHypervisorConfig};
pub use self::error::HypervisorError;

type Result<T> = std::result::Result<T, HypervisorError>;

/// Trait to wrap Hypervisor I/O operations.
#[async_trait]
pub trait Hypervisor: Send + Sync {
    /// Wraps all I/O operations required to list all [Vm] UUIDs.
    async fn vm_list(&self) -> Result<Vec<Uuid>>;

    /// Wraps all I/O operations required to create or update a [Vm] based on the UUID.
    async fn vm_put(&self, uuid: &Uuid, vm_config: &VmConfig) -> Result<()>;

    /// Wraps all I/O operations required to delete a [Vm].
    async fn vm_delete(&self, uuid: &Uuid) -> Result<()>;

    /// Wraps all I/O operations required to start/run a [Vm]  based on the UUID.
    async fn vm_start(&self, uuid: &Uuid) -> Result<()>;

    /// Wraps all I/O operations required to obtain the current [Vm] based on the UUID.
    async fn vm_status(&self, uuid: &Uuid) -> Result<Vm>;

    /// Wraps all I/O operations required to stop a [Vm] based on the UUID.
    async fn vm_stop(&self, uuid: &Uuid) -> Result<()>;

    /// Wraps all I/O operations required to stop a [Vm] gracefully based on the UUID.
    async fn vm_graceful_shutdown(&self, uuid: &Uuid) -> Result<()>;

    /// Acquires a write lock that should guard all operations that create, change, or delete a VM.
    async fn write_lock(&self, uuid: &Uuid) -> OwnedMutexGuard<()>;
}

/// Returns true if the systemd service associated with the `unit_name` is active, otherwise false.
pub fn systemctl_is_active(unit_name: &str) -> Result<bool> {
    Ok(Command::new("systemctl")
        .arg("is-active")
        .arg(unit_name)
        .status()
        .map_err(|e| HypervisorError::Io(format!("Failed run systemctl is-active: {}", e)))?
        .success())
}

/// Stops the systemd service associated with the `unit_name` by executing `systemctl stop`.
pub fn systemctl_stop(unit_name: &str) -> Result<()> {
    Command::new("systemctl")
        .arg("stop")
        .arg(unit_name)
        .spawn()
        .map_err(|e| {
            HypervisorError::Io(format!("Failed to stop cloud-hypervisor service: {}", e))
        })?;

    Ok(())
}

/// Stops the systemd service associated with `unit_name`, but first checks whether it is actually
/// running.
pub fn systemctl_stop_if_active(unit_name: &str) -> Result<()> {
    if systemctl_is_active(unit_name)? {
        systemctl_stop(unit_name)?;
    }

    Ok(())
}
