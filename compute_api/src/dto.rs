// SPDX-License-Identifier: GPL-2.0-only
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use uuid::Uuid;

/// Represents a VM object of the ComputeAPI.
#[derive(Debug, Default, Deserialize, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "openapi", derive(aide::OperationIo, schemars::JsonSchema))]
#[cfg_attr(feature = "openapi", aide(output))]
#[serde(rename_all = "snake_case")]
pub struct Vm {
    pub status: VmStatus,
    pub config: VmConfig,
}

/// Represents the status of a [Vm] object of the ComputeAPI.
#[derive(Debug, Default, Deserialize, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "openapi", derive(aide::OperationIo, schemars::JsonSchema))]
#[cfg_attr(feature = "openapi", aide(output))]
#[serde(rename_all = "snake_case")]
pub enum VmStatus {
    Failed,
    #[default]
    Stopped,
    Running,
}

/// Represents the configuration of a [Vm] object of the ComputeAPI.
#[derive(Debug, Default, Deserialize, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "openapi", derive(aide::OperationIo, schemars::JsonSchema))]
#[cfg_attr(feature = "openapi", aide(output))]
#[serde(rename_all = "snake_case")]
pub struct VmConfig {
    pub vcpu: u32,
    pub memory_mb: u32,
    #[serde(default)]
    pub block_devices: Vec<BlockDevice>,
    #[serde(default)]
    pub network_devices: Vec<NetworkDevice>,
}

/// Represents a block device.
#[derive(Debug, Deserialize, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "openapi", derive(aide::OperationIo, schemars::JsonSchema))]
#[cfg_attr(feature = "openapi", aide(output))]
#[serde(rename_all = "snake_case")]
pub enum BlockDevice {
    LocalVolume(LocalVolume),
    VolumePath(PathBuf),
}

/// Represents a network device.
#[derive(Debug, Deserialize, PartialEq, Clone, Serialize)]
#[cfg_attr(feature = "openapi", derive(aide::OperationIo, schemars::JsonSchema))]
#[cfg_attr(feature = "openapi", aide(output))]
#[serde(rename_all = "snake_case")]
pub enum NetworkDevice {
    Tap(TapNetDevice),
}

/// Represents a TAP network device.
#[derive(Debug, Default, Deserialize, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "openapi", derive(aide::OperationIo, schemars::JsonSchema))]
#[cfg_attr(feature = "openapi", aide(output))]
#[serde(rename_all = "snake_case")]
pub struct TapNetDevice {
    pub name: String,
    #[serde(default)]
    pub netns: Option<String>,
}

/// Represents a Volume object of the ComputeAPI.
#[derive(Debug, Deserialize, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "openapi", derive(aide::OperationIo, schemars::JsonSchema))]
#[cfg_attr(feature = "openapi", aide(output))]
#[serde(rename_all = "snake_case")]
pub enum LocalVolume {
    Empty(u64),
    CloudInit(serde_json::Value),
    RemoteImage { size_mib: u64, url: String },
}

#[derive(Debug, Default, Deserialize)]
#[cfg_attr(feature = "openapi", derive(aide::OperationIo, schemars::JsonSchema))]
#[cfg_attr(feature = "openapi", aide(output))]
pub struct UuidParameter {
    /// UUID of the VM.
    pub uuid: Uuid,
}
