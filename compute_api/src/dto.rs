// SPDX-License-Identifier: EUPL-1.2
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::fmt::{Display, Formatter};
use std::path::PathBuf;
use std::sync::LazyLock;
use uuid::Uuid;

static MAC_REGEX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^([0-9A-Fa-f]{2}:){5}[0-9A-Fa-f]{2}$").unwrap());

/// Represents a VM object of the ComputeAPI.
#[derive(Debug, Default, Deserialize, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub struct Vm {
    pub status: VmStatus,
    pub config: VmConfig,
}

/// Represents the status of a [Vm] object of the ComputeAPI.
#[derive(Debug, Default, Deserialize, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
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
#[serde(rename_all = "snake_case")]
pub struct VmConfig {
    #[serde(default)]
    pub boot_variant: BootVariant,
    pub vcpu: u32,
    #[serde(default)]
    pub vcpu_kvm_hyperv: bool,
    pub memory_mb: u32,
    /// [`Volume`] UUIDs that the VM should use.
    #[serde(default)]
    pub block_devices: Vec<Uuid>,
    #[serde(default)]
    pub network_devices: Vec<NetworkDevice>,
    /// The desired state of the VM.
    pub target_state: TargetVmStatus,
    #[serde(default)]
    pub pci_devices: Vec<PciDevice>,
    /// If enabled, create VSock sockets in the VM's runtime directory.
    #[serde(default)]
    pub vsock: bool,
    /// List of virtiofs devices.
    #[serde(default)]
    pub virtiofs: Vec<Virtiofs>,
}

/// Represents the boot configuration of a VM in the ComputeAPI.
#[derive(Debug, Default, Deserialize, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum BootVariant {
    #[default]
    /// Boot from the first volume with a bootable EFI partition.
    CloudImage,
    /// Directly boot a kernel, with kernel cmdline and initramfs.
    DirectKernelBoot(DirectKernelBootOptions),
}

/// Represents the boot options for direct kernel boot.
#[derive(Debug, Default, Deserialize, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub struct DirectKernelBootOptions {
    /// A filesystem path to the kernel to boot.
    pub kernel: PathBuf,
    /// A kernel commandline configuration.
    pub cmdline: Option<String>,
    /// A filesystem path to an initramfs to boot with the kernel.
    pub initramfs: Option<PathBuf>,
}

#[derive(Debug, Default, Deserialize, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum TargetVmStatus {
    #[default]
    /// The VM should be running.
    Running,

    /// The VM should be stopped.
    Stopped,
}

#[derive(Debug, Default, Deserialize, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
#[serde(try_from = "String")]
pub struct MacAddress(
    #[cfg_attr(feature = "json-schema", validate(length(min = 17, max = 17)))]
    #[cfg_attr(feature = "json-schema", validate(regex(path = "MAC_REGEX")))]
    String,
);

impl TryFrom<&str> for MacAddress {
    type Error = &'static str;

    fn try_from(s: &str) -> Result<Self, &'static str> {
        if !MAC_REGEX.is_match(s) {
            return Err("Invalid MAC address format");
        }

        if s.to_lowercase() == "ff:ff:ff:ff:ff:ff" || s == "00:00:00:00:00:00" {
            return Err("Invalid MAC address: broadcast or all-zero addresses are not supported");
        }

        let first_octet =
            u8::from_str_radix(&s[0..2], 16).map_err(|_| "Invalid MAC address format")?;

        if (first_octet & 0x01) == 1 {
            return Err("Invalid MAC address: multicast addresses are not supported");
        }

        Ok(MacAddress(s.to_string()))
    }
}

impl TryFrom<String> for MacAddress {
    type Error = &'static str;

    fn try_from(s: String) -> Result<Self, &'static str> {
        MacAddress::try_from(s.as_str())
    }
}

impl Display for MacAddress {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Volume of the ComputeAPI.
#[derive(Debug, Deserialize, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub struct Volume {
    pub config: VolumeConfig,

    pub status: VolumeStatus,
}

/// Status of a [`Volume`].
#[derive(Debug, Deserialize, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub struct VolumeStatus {
    pub vm_usage: VolumeVmUsage,
}

/// Whether the [`Volume`] is used by some [`Vm`] or not.
#[derive(Debug, Deserialize, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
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
#[serde(rename_all = "snake_case")]
pub enum VolumeConfig {
    LocalVolume(LocalVolume),

    /// Deprecated: currently only relevant for the SCL.
    VolumePath(PathBuf),
}

/// Represents a network device.
#[derive(Debug, Deserialize, PartialEq, Clone, Serialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum NetworkDevice {
    Tap(TapNetDevice),
}

/// Represents a TAP network device.
#[derive(Debug, Default, Deserialize, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub struct TapNetDevice {
    pub name: String,
    #[serde(default)]
    pub netns: Option<String>,

    /// Guest-side MAC address.
    #[serde(default)]
    pub mac: Option<MacAddress>,
}

/// Represents a Volume object of the ComputeAPI.
#[derive(Debug, Deserialize, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum LocalVolume {
    /// An empty volume with the size specified in MebiBytes.
    Empty(u64),

    /// A volume generated from a cloud-init configuration.
    CloudInit(serde_json::Value),

    /// A volume from a remote image with the size (should be at least
    /// as large as the image) specified in MebiBytes.
    RemoteImage {
        size_mib: u64,
        url: String,
        image_type: ImageType,
    },
}

#[derive(Debug, Deserialize, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ImageType {
    /// Block device without no additional metadata.
    Raw,

    /// Successor of Qcow (QEMU Copy On Write).
    Qcow2,

    /// Virtual Hard Disk with a fixed image size.
    Vhd,

    /// Virtual Hard Disk v2.
    Vhdx,
}

/// Represents a PCI passthrough device (VFIO).
#[derive(Debug, Default, Deserialize, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub struct PciDevice {
    pub path: PathBuf,
}

/// Represents a VIRTIOFS device.
#[derive(Debug, Default, Deserialize, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub struct Virtiofs {
    /// Path on the host to be shared with the guest VM.
    pub host_path: PathBuf,
    /// Share the `host_path` directory read-only.
    #[serde(default)]
    pub readonly: bool,
    /// Mount tag that is used inside the guest VM to identify the shared file system.
    pub tag: String,
    /// Number of parallel virtiofs request queues used for I/O processing.
    #[serde(default = "default_virtiofs_num_queues")]
    pub num_queues: u32,
    /// Maximum number of requests per virtiofs queue.
    #[serde(default = "default_virtiofs_queue_size")]
    pub queue_size: u16,
}

fn default_virtiofs_num_queues() -> u32 {
    1
}

fn default_virtiofs_queue_size() -> u16 {
    1024
}

#[derive(Debug, Default, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct UuidParameter {
    /// UUID of the VM or Volume.
    pub uuid: Uuid,
}

#[derive(Debug, Default, Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
pub struct UuidQuery {
    /// UUID of the Volume.
    pub uuid: Option<Uuid>,
}

#[cfg(test)]
mod test {
    use super::MacAddress;

    #[test]
    fn mac_address_parsing() {
        assert!(MacAddress::try_from("52:54:00:aa:bb").is_err()); // Too short.
        assert!(MacAddress::try_from("52-54-00-aa-bb-cc").is_err()); // Wrong separator.
        assert!(MacAddress::try_from("52:54:00:aa:bb:wz").is_err()); // Invalid chars.
        assert!(MacAddress::try_from("52:54:00:aa:bb:cc:01").is_err()); // Too long.
        assert!(MacAddress::try_from("ff:ff:ff:ff:ff:ff").is_err()); // Broadcast.
        assert!(MacAddress::try_from("00:00:00:00:00:00").is_err()); // All-zero.
        assert!(MacAddress::try_from("01:00:5e:00:00:01").is_err()); // Multicast.

        assert!(MacAddress::try_from("50:52:54:43:4c:30").is_ok());
        assert!(MacAddress::try_from("52:54:00:aa:bb:cc").is_ok());
    }
}
