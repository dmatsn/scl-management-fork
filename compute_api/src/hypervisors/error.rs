// SPDX-License-Identifier: EUPL-1.2
use serde::{Deserialize, Serialize};

#[cfg(feature = "openapi")]
use aide::OperationIo;
#[cfg(feature = "openapi")]
use schemars::JsonSchema;

use crate::volumes::VolumeManagerError;
pub use api_client::Error as ChvClientError;

/// General error type for hypervisor-related errors.
#[derive(Debug, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "openapi", derive(OperationIo, JsonSchema))]
#[cfg_attr(feature = "openapi", aide(output))]
pub enum HypervisorError {
    /// The requested VM does not exist.
    VmNotFound,

    /// The user requested actions or changes are lacking in some way,
    /// e.g. volumes don't exist or are already used by other VMs.
    BadInputs(String),

    /// A VM cannot be created or updated because the Compute API
    /// reached its configured limits (vCPUs, RAM)
    InsufficientResources(String),

    /// Issues interacting with the underlying file system or OS.
    Io(String),

    /// Issues interacting with the virtual machine manager.
    Vmm(String),

    /// Rollback failed or was not attempted due to configuration.
    LiveUpdateFailedWithDrift(String),

    /// No changes were made or rollback succeeded.
    LiveUpdateFailedWithoutDrift(String),

    /// Parsing of internal state failed.
    Parsing(String),

    /// Application errors indicating logic bugs.
    Application(String),
}

impl std::error::Error for HypervisorError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        None
    }
}

impl std::fmt::Display for HypervisorError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        use HypervisorError::*;
        match self {
            VmNotFound => write!(f, "VM not found"),
            BadInputs(e) => write!(f, "Bad parameters: {}", e),
            InsufficientResources(e) => write!(f, "Insufficient resources: {}", e),
            Io(e) => write!(f, "IO error: {}", e),
            Vmm(e) => write!(f, "VMM error: {}", e),
            LiveUpdateFailedWithDrift(e) => {
                write!(f, "Live update error (config drift likely): {}", e)
            }
            LiveUpdateFailedWithoutDrift(e) => {
                write!(f, "Live update error (config drift unlikely): {}", e)
            }
            Parsing(e) => write!(f, "Parsing error: {}", e),
            Application(e) => write!(f, "Application error: {}", e),
        }
    }
}

impl From<ChvClientError> for HypervisorError {
    fn from(e: ChvClientError) -> Self {
        HypervisorError::Vmm(format!("Cloud Hypervisor client error: {}", e))
    }
}

impl From<VolumeManagerError> for HypervisorError {
    fn from(e: VolumeManagerError) -> Self {
        HypervisorError::BadInputs(e.to_string())
    }
}

impl From<HypervisorError> for String {
    fn from(e: HypervisorError) -> Self {
        e.to_string()
    }
}
