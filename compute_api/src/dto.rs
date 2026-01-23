// SPDX-License-Identifier: EUPL-1.2
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use uuid::Uuid;

/// Represents a VM object of the ComputeAPI.
#[derive(Debug, Default, Deserialize, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "openapi", derive(aide::OperationIo))]
#[cfg_attr(feature = "openapi", aide(output))]
#[serde(rename_all = "snake_case")]
pub struct Vm {
    pub status: VmStatus,
    pub config: VmConfig,
}

/// Represents the status of a [Vm] object of the ComputeAPI.
#[derive(Debug, Default, Deserialize, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "openapi", derive(aide::OperationIo))]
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
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "openapi", derive(aide::OperationIo))]
#[cfg_attr(feature = "openapi", aide(output))]
#[serde(rename_all = "snake_case")]
pub struct VmConfig {
    pub vcpu: u32,
    pub memory_mb: u32,
    /// [`Volume`] UUIDs that the VM should use.
    #[serde(default)]
    pub block_devices: Vec<Uuid>,
    #[serde(default)]
    pub network_devices: Vec<NetworkDevice>,
    /// The desired state of the VM.
    pub target_state: TargetVmStatus,
}

#[derive(Debug, Default, Deserialize, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "openapi", derive(aide::OperationIo))]
#[cfg_attr(feature = "openapi", aide(output))]
#[serde(rename_all = "snake_case")]
pub enum TargetVmStatus {
    #[default]
    /// The VM should be running.
    Running,

    /// The VM should be stopped.
    Stopped,
}

/// Volume of the ComputeAPI.
#[derive(Debug, Deserialize, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "openapi", derive(aide::OperationIo))]
#[cfg_attr(feature = "openapi", aide(output))]
#[serde(rename_all = "snake_case")]
pub struct Volume {
    pub config: VolumeConfig,

    pub status: VolumeStatus,
}

/// Status of a [`Volume`].
#[derive(Debug, Deserialize, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "openapi", derive(aide::OperationIo))]
#[cfg_attr(feature = "openapi", aide(output))]
#[serde(rename_all = "snake_case")]
pub struct VolumeStatus {
    pub vm_usage: VolumeVmUsage,
}

/// Whether the [`Volume`] is used by some [`Vm`] or not.
#[derive(Debug, Deserialize, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "openapi", derive(aide::OperationIo))]
#[cfg_attr(feature = "openapi", aide(output))]
#[serde(rename_all = "snake_case")]
pub enum VolumeVmUsage {
    /// The VM with the uuid is configured to use the volume.
    UsedByVm(Uuid),

    /// The Volume is currently not used by any VM.
    NotAssociated,
}

/// Initial configuration of a [`Volume`] requested by a user.
#[derive(Debug, Deserialize, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "openapi", derive(aide::OperationIo))]
#[cfg_attr(feature = "openapi", aide(output))]
#[serde(rename_all = "snake_case")]
pub enum VolumeConfig {
    LocalVolume(LocalVolume),

    /// Deprecated: currently only relevant for the SCL.
    VolumePath(PathBuf),
}

/// Represents a network device.
#[derive(Debug, Deserialize, PartialEq, Clone, Serialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "openapi", derive(aide::OperationIo))]
#[cfg_attr(feature = "openapi", aide(output))]
#[serde(rename_all = "snake_case")]
pub enum NetworkDevice {
    Tap(TapNetDevice),
}

/// Represents a TAP network device.
#[derive(Debug, Default, Deserialize, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "openapi", derive(aide::OperationIo))]
#[cfg_attr(feature = "openapi", aide(output))]
#[serde(rename_all = "snake_case")]
pub struct TapNetDevice {
    pub name: String,
    #[serde(default)]
    pub netns: Option<String>,
}

/// Represents a Volume object of the ComputeAPI.
#[derive(Debug, Deserialize, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "openapi", derive(aide::OperationIo))]
#[cfg_attr(feature = "openapi", aide(output))]
#[serde(rename_all = "snake_case")]
pub enum LocalVolume {
    /// An empty volume with the size specified in MebiBytes.
    Empty(u64),

    /// A volume generated from a cloud-init configuration.
    CloudInit(serde_json::Value),

    /// A volume from a remote image with the size (should be at least
    /// as large as the image) specified in MebiBytes.
    RemoteImage { size_mib: u64, url: String },
}

#[derive(Debug, Default, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "openapi", derive(aide::OperationIo))]
#[cfg_attr(feature = "openapi", aide(output))]
pub struct UuidParameter {
    /// UUID of the VM or Volume.
    pub uuid: Uuid,
}

#[derive(Debug, Default, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "openapi", derive(aide::OperationIo))]
#[cfg_attr(feature = "openapi", aide(output))]
pub struct UuidQuery {
    /// UUID of the Volume.
    pub uuid: Option<Uuid>,
}
