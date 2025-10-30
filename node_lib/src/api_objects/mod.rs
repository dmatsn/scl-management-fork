// SPDX-License-Identifier: GPL-2.0-only
pub mod net_l2;

use serde::{Deserialize, Serialize};

#[cfg(feature = "openapi")]
use aide::OperationIo;
#[cfg(feature = "openapi")]
use schemars::JsonSchema;

/// Data type for wrapping additional informational messages.
#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[cfg_attr(feature = "openapi", derive(OperationIo, JsonSchema))]
#[cfg_attr(feature = "openapi", aide(output))]
#[serde(rename_all = "camelCase")]
pub struct NodeInfo {
    pub message: String,
}

impl NodeInfo {
    /// Constructs a [NodeInfo] from a [&str] slice.
    pub fn new(msg: &str) -> Self {
        Self {
            message: msg.into(),
        }
    }
}
