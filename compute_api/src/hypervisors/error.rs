// SPDX-License-Identifier: GPL-2.0-only
use serde::{Deserialize, Serialize};

#[cfg(feature = "openapi")]
use aide::OperationIo;
#[cfg(feature = "openapi")]
use schemars::JsonSchema;

pub use api_client::Error as ChvClientError;

/// General error type for hypervisor-related errors.
#[derive(Debug, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(feature = "openapi", derive(OperationIo, JsonSchema))]
#[cfg_attr(feature = "openapi", aide(output))]
pub struct HypervisorError(pub String);

impl std::error::Error for HypervisorError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        None
    }
}

impl std::fmt::Display for HypervisorError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "Hypervisor error: {}", self.0)
    }
}

impl From<ChvClientError> for HypervisorError {
    fn from(e: ChvClientError) -> Self {
        HypervisorError(format!("Cloud Hypervisor client error: {}", e))
    }
}
