// SPDX-License-Identifier: EUPL-1.2
use api_client::simple_api_full_command_and_response as simple_api_command;
use async_trait::async_trait;
use log::{debug, error, info, warn};
use node_lib::manager_utils::{
    linux_networking::{ip_link, ip_netns},
    run_command,
};
use scl_lib::LogError;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::{Mutex, OwnedMutexGuard};
use uuid::Uuid;

use crate::dto::{
    BootVariant, DirectKernelBootOptions, ImageType, NetworkDevice, PciDevice, TapNetDevice,
    TargetVmStatus, Virtiofs, Vm, VmConfig, VmStatus,
};
use crate::hypervisors::HypervisorError::{Application, BadInputs};
use crate::volumes::VolumeManager;

use super::{
    systemctl_is_active, systemctl_stop, systemctl_stop_if_active, Hypervisor, HypervisorError,
    Result,
};

const CHV_SOCKET_FILE: &str = "chv.sock";
const VSOCK_SOCKET_FILE: &str = "ch.vsock";

#[derive(Debug, Deserialize, Serialize)]
pub struct CloudHypervisorConfig {
    /// Base directory where the run-time data such as PID and socket files of all VMMs are stored.
    pub runtime_dir: PathBuf,
    /// Base directory where the log output of all VMMs are stored.
    pub log_dir: PathBuf,
    /// Base directory where persistent data of all VMMs are stored.
    pub data_dir: PathBuf,
    /// Path to the hypervisor kernel firmware.
    pub kernel_firmware: PathBuf,
    /// Roll back changes automatically after live updates failed partially.
    auto_rollback: bool,
    /// Reset VMM internally to avoid configuration drifts.
    redeploy_vms_on_start: bool,
}

impl Default for CloudHypervisorConfig {
    fn default() -> Self {
        let current_dir = std::env::current_dir().unwrap();
        Self {
            runtime_dir: PathBuf::from("/run/compute-api/vms"),
            log_dir: PathBuf::from("/var/log/compute-api/vms"),
            data_dir: PathBuf::from("/var/lib/compute-api/vms"),
            kernel_firmware: current_dir.join("hypervisor-fw"),
            auto_rollback: true,
            redeploy_vms_on_start: true,
        }
    }
}

/// Represents a Cloud Hypervisor instance and implements the [Hypervisor] for realworld
/// interaction.
#[derive(Debug)]
pub struct CloudHypervisor {
    /// Base directory where the run-time data such as PID and socket files of all VMMs are stored.
    runtime_dir: PathBuf,
    /// Base directory where the log output of all VMMs are stored.
    log_dir: PathBuf,
    /// Base directory where persistent data of all VMMs are stored.
    data_dir: PathBuf,
    // Path of the Cloud Hypervisor kernel firmware file.
    default_payload: DirectKernelBootOptions,

    /// Used to reserve and free volumes.
    volume_manager: VolumeManager,

    /// Manages locks and shared resources such as vCPU and RAM across VMs.
    vm_resource_tracker: Arc<Mutex<VmResourceTracker>>,

    /// Roll back changes automatically after live updates failed partially.
    auto_rollback: bool,

    /// Starting a stopped VM will internally briefly remove the VM from the VMM.
    /// This ensures that configuration drifts from live update failures or service
    /// crashes can be recovered.
    redeploy_vms_on_start: bool,
}

// Tracks resource consumption of VMs and write accesses.
#[derive(Debug)]
struct VmResourceTracker {
    // Map of VM UUIDs to a mutex used to synchronize write changes
    // (creation, update, delete) of each VM in order to avoid some corner cases.
    write_locks: HashMap<Uuid, Arc<Mutex<()>>>,
}

impl CloudHypervisor {
    /// Constructs and returns a [CloudHypervisor] object.
    pub fn new(chv_config: &CloudHypervisorConfig, volume_manager: VolumeManager) -> Self {
        let vm_resource_tracker = Arc::new(Mutex::new(VmResourceTracker {
            write_locks: HashMap::new(),
        }));

        let default_payload = DirectKernelBootOptions {
            kernel: chv_config.kernel_firmware.clone(),
            cmdline: Some("console=ttyS0".into()),
            initramfs: None,
        };

        Self {
            runtime_dir: chv_config.runtime_dir.clone(),
            log_dir: chv_config.log_dir.clone(),
            data_dir: chv_config.data_dir.clone(),
            default_payload,
            volume_manager,
            vm_resource_tracker,
            auto_rollback: chv_config.auto_rollback,
            redeploy_vms_on_start: chv_config.redeploy_vms_on_start,
        }
    }

    /// Returns the name of the systemd unit for the cloud-hypervisor service.
    /// To ensure the uniqueness of the unit name, the UUID VM is included in the name.
    fn vmm_unit_name(uuid: &Uuid) -> String {
        format!("cloudhypervisor-{}", uuid.to_string().replace("-", ""))
    }

    /// Returns the name of the systemd slice in which all services associated with the VM are
    /// running.
    /// To ensure the uniqueness of the slice, the UUID of the VM'is included in the name. However,
    /// all hyphens (`-`) are removed, as these serve as implicit delimiters of systemd slices.
    fn vmm_slice_name(uuid: &Uuid) -> String {
        format!("vms-{}", uuid.to_string().replace("-", ""))
    }

    /// Returns the directory path where the UNIX socket to the VM is located.
    fn vmm_runtime_directory(&self, uuid: &Uuid) -> PathBuf {
        PathBuf::from(&self.runtime_dir).join(uuid.to_string())
    }

    /// Directory path where VMM related data is stored.
    fn vmm_data_directory(&self, uuid: &Uuid) -> PathBuf {
        PathBuf::from(&self.data_dir).join(uuid.to_string())
    }

    /// Returns the directory path where the logs for a VM are located.
    fn vmm_log_directory(&self, uuid: &Uuid) -> PathBuf {
        PathBuf::from(&self.log_dir).join(uuid.to_string())
    }

    /// Try to connect to the UNIX socket of the VM and return a [`UnixStream`].
    fn vmm_connect(&self, uuid: &Uuid) -> Result<UnixStream> {
        let path = self.vmm_runtime_directory(uuid).join(CHV_SOCKET_FILE);
        UnixStream::connect(path)
            .map_err(|e| HypervisorError::Io(format!("Failed to connect to socket: {}.", e)))
    }

    /// Sends a ping message to the hypervisor to check for vitality.
    fn vmm_ping(&self, socket: &mut UnixStream) -> Result<()> {
        let resp = simple_api_command(socket, "GET", "vmm.ping", None)?;
        info!("GET: vmm.ping() => {:?}", resp);
        Ok(())
    }

    /// Returns a list containing the local paths and CHV image types of the provided volume UUIDs.
    fn volume_paths_and_types(
        vol_mgr: &VolumeManager,
        vol_uuids: &[Uuid],
    ) -> Result<Vec<(PathBuf, &'static str)>> {
        vol_uuids
            .iter()
            .map(|uuid| {
                let path = vol_mgr.get_volume_file_path(uuid);
                let image_type = match vol_mgr.get_volume_image_type(uuid)? {
                    ImageType::Raw => "Raw",
                    ImageType::Qcow2 => "Qcow2",
                    ImageType::Vhd => "FixedVhd",
                    ImageType::Vhdx => "Vhdx",
                };
                Ok((path, image_type))
            })
            .collect::<Result<Vec<_>>>()
    }

    /// Translates an [`VmConfig`] object into a *Cloud Hypervisor VmConfig* JSON string.
    fn vm_create_body_from_config(
        &self,
        uuid: &Uuid,
        vm_config: &VmConfig,
        volume_paths_and_types: Vec<(PathBuf, &'static str)>,
    ) -> serde_json::Value {
        let mut disks: Vec<serde_json::Value> = Vec::new();
        for (vol_path, vol_type) in volume_paths_and_types {
            disks.push(serde_json::json!({ "path": &vol_path.to_string_lossy(), "readonly": false, "image_type": vol_type }))
        }

        let mut netdevs: Vec<serde_json::Value> = Vec::new();
        for NetworkDevice::Tap(tap) in &vm_config.network_devices {
            match &tap.mac {
                None => netdevs.push(json!({ "tap": &tap.name })),
                Some(mac) => netdevs.push(json!({ "tap": tap.name, "mac": &mac })),
            };
        }

        let mut pcidevs: Vec<serde_json::Value> = Vec::new();
        for PciDevice { path } in &vm_config.pci_devices {
            pcidevs.push(serde_json::json!({ "path": &path }));
        }

        // Create a vsock socket with a static name in the runtime directory.
        // Host listening sockets can then also be created in this directory.
        // We also hard-code the CID 3, as this CID is unimportant for
        // cloud-hypervisor's firecracker-based socket approach to vsock.
        let vsock = vm_config.vsock.then_some(serde_json::json!({
            "socket": &self.vmm_runtime_directory(uuid).join(VSOCK_SOCKET_FILE),
            "cid": 3
        }));

        let payload = match &vm_config.boot_variant {
            BootVariant::DirectKernelBoot(payload) => json!(payload),
            BootVariant::CloudImage => json!(self.default_payload),
        };

        let mut virtiofs: Vec<serde_json::Value> = Vec::new();
        for fs in &vm_config.virtiofs {
            virtiofs.push(serde_json::json!({
                "socket": self.vmm_runtime_directory(uuid).join(format!("{}-virtiofs.sock", fs.tag)),
                "tag": fs.tag,
                "num_queues": fs.num_queues,
                "queue_size": fs.queue_size,

            }))
        }

        json!({
            "cpus": {
                "boot_vcpus": vm_config.vcpu,
                "max_vcpus": vm_config.vcpu,
                "kvm_hyperv": vm_config.vcpu_kvm_hyperv,
            },
            "memory": {
                // MiB -> Byte
                "size": (vm_config.memory_mb as u64) * 1048576,
                // virtiofs requires shared=on to enable interprocess memory sharing.
                "shared": true,
            },
            "payload": payload,
            "disks": serde_json::json!(disks),
            // See local_l2_net_ctrl for IP range definitions
            "net": serde_json::json!(netdevs),
            // Enable the legacy serial console to get all kernel debug messages
            "console": { "mode": "Off" },
            "serial": { "mode": "Tty" },
            "devices": serde_json::json!(pcidevs),
            "vsock": vsock,
            "fs": serde_json::json!(virtiofs),
        })
    }

    /// Returns the [PathBuf] of the ComputeAPI [VmConfig] file.
    fn vm_config_path(&self, uuid: &Uuid) -> PathBuf {
        self.vmm_data_directory(uuid)
            .join("compute-api-vm-config.json")
    }

    /// Reads the ComputeAPI [VmConfig] from a file. Raises [`HypervisorError::VmNotFound`]
    /// when the config files does not exist.
    fn read_vm_config_file(&self, uuid: &Uuid) -> Result<VmConfig> {
        let path = self.vm_config_path(uuid);
        if path.exists() {
            serde_json::from_reader(fs::File::open(path).map_err(|e| {
                HypervisorError::Io(format!("Failed to open VM configuration file: {}", e))
            })?)
            .map_err(|e| {
                HypervisorError::Parsing(format!("Failed to parse VM configuration JSON: {}", e))
            })
        } else {
            Err(HypervisorError::VmNotFound)
        }
    }

    /// Writes the ComputeAPI [VmConfig] to a file.
    fn write_vm_config_file(&self, uuid: &Uuid, vm_config: &VmConfig) -> Result<()> {
        let compute_api_vm_config_file =
            fs::File::create(self.vm_config_path(uuid)).map_err(|e| {
                HypervisorError::Io(format!("Failed to create VM configuration file: {}", e))
            })?;
        serde_json::to_writer_pretty(compute_api_vm_config_file, &vm_config).map_err(|e| {
            HypervisorError::Io(format!(
                "Failed to write VM configuration JSON to file: {}",
                e
            ))
        })
    }

    /// Start Cloud Hypervisor VMM process.
    fn vmm_start(&self, uuid: &Uuid, vm_config: &VmConfig) -> Result<()> {
        // Check if the VMM is already up and running.
        let unit_name = Self::vmm_unit_name(uuid);
        if systemctl_is_active(&unit_name)? {
            if let Ok(mut socket) = self.vmm_connect(uuid) {
                if self.vmm_ping(&mut socket).is_ok() {
                    warn!("Hypervisor is already running!");
                    return Ok(());
                }
            }
            // Stop the service; it is active, but the VMM is unreachable.
            systemctl_stop(&unit_name)?;
        }

        let run_dir = self.vmm_runtime_directory(uuid);
        // Remove the socket from previous runs.
        let _ = fs::remove_dir_all(&run_dir);
        // Create the directory for the socket file.
        fs::create_dir_all(&run_dir).map_err(|e| {
            HypervisorError::Io(format!("Failed to create runtime directory: {}", e))
        })?;

        // Determine netns if a TapNetDevice is specified.
        let netns = vm_config
            .network_devices
            .clone()
            .into_iter()
            .find_map(|dev| match dev {
                NetworkDevice::Tap(tap) => tap.netns,
            });

        self.systemd_run_cloud_hypervisor(uuid, netns.as_deref())?;

        // Wait a few seconds till the Cloud Hypervisor is ready.
        let hv_socket_path = run_dir.join(CHV_SOCKET_FILE);
        let retry_limit = 3;
        let mut retry_cnt = retry_limit;
        while retry_cnt > 0 {
            if let Ok(mut socket) = UnixStream::connect(&hv_socket_path) {
                if self.vmm_ping(&mut socket).is_ok() {
                    break;
                }
            }
            warn!("Failed to ping #{}.", retry_limit - retry_cnt + 1);
            std::thread::sleep(std::time::Duration::from_millis(1000));
            retry_cnt -= 1;
        }

        // If no connection could be established after N attempts, the local state is cleaned up
        // and an error is returned.
        if retry_cnt <= 0 {
            let _ = fs::remove_dir_all(run_dir).log_err();
            return Err(HypervisorError::Io("Failed to connect.".to_string()));
        }

        info!("Cloud Hypervisor started.");
        Ok(())
    }

    /// Stop the Cloud Hypervisor process.
    async fn vmm_stop(&self, uuid: &Uuid) -> Result<()> {
        let socket_dir = &self.vmm_runtime_directory(uuid);

        match self.vmm_connect(uuid) {
            // Connection established. Send shutdown request.
            Ok(mut socket) => {
                let resp = simple_api_command(&mut socket, "PUT", "vmm.shutdown", None);
                info!("PUT: vmm.shutdown() => {:?}", resp);
                // If the VMM returns a error stop the process with systemctl.
                if resp.log_err().is_err() {
                    systemctl_stop_if_active(&Self::vmm_unit_name(uuid))?;
                }
            }
            // Failed to connect to the VMM. Stop the VM with systemctl.
            Err(e) => {
                error!("Failed to connect to the Hypervisor: {}", e);
                // Log error but do not return, so that in any case the directory is deleted.
                let _ = systemctl_stop_if_active(&Self::vmm_unit_name(uuid)).log_err();
            }
        }

        // Free volumes.
        let vm_config = self.read_vm_config_file(uuid)?;
        self.volume_manager
            .free_volumes(&vm_config.block_devices)
            .await
            .map_err(|e| HypervisorError::Io(e.to_string()))?;

        // Remove VMM directories
        let _ = fs::remove_dir_all(socket_dir).log_err();
        let _ = fs::remove_dir_all(self.vmm_log_directory(uuid)).log_err();
        let _ = fs::remove_dir_all(self.vmm_data_directory(uuid)).log_err();

        info!("Cloud Hypervisor stopped.");
        Ok(())
    }

    /// Creates a VM.
    async fn vm_create(&self, uuid: &Uuid, vm_config: &VmConfig) -> Result<()> {
        // Create the VMM data directory.
        let vmm_data_dir = self.vmm_data_directory(uuid);
        fs::create_dir_all(&vmm_data_dir)
            .map_err(|e| HypervisorError::Io(format!("Failed to create data directory: {}", e)))?;

        // Reserve volumes.
        self.volume_manager
            .reserve_volumes(uuid, vmm_data_dir.as_path(), &vm_config.block_devices)
            .await
            .inspect_err(|_| {
                // One or more volumes do not exist or are used by another VM.
                // Delete VMM data directory before propagating the error.
                let _ = fs::remove_dir_all(self.vmm_data_directory(uuid)).log_err();
            })?;

        // Write the received SCL VM configuration to a file.
        self.write_vm_config_file(uuid, vm_config)?;

        // Start the VM if desired.
        if let TargetVmStatus::Running = vm_config.target_state {
            self.vm_start(uuid).await?;
        }

        Ok(())
    }

    /// Updates a running VM from `old_config` to `new_config`. The `is_rollback` flag is used in
    /// recursive calls and must only be set to `true` during rollback attempts.
    ///
    /// It is assumed that all volumes are currently reserved for the VM.
    async fn vm_live_update(
        &self,
        uuid: &Uuid,
        old_config: &VmConfig,
        new_config: &VmConfig,
        is_rollback: bool,
    ) -> Result<()> {
        // Check that live update limitations don't apply (especially via the delta).
        let chv_vm_info = self.vm_info(uuid).await?.ok_or(Application(
            "Can't run a live update against a stopped VM".to_string(),
        ))?;

        let update_instructions = LiveVmUpdateDelta::try_from(old_config, new_config)?
            .into_instructions(self, &chv_vm_info, uuid)?;
        let mut socket = self.vmm_connect(uuid)?;

        let netns = new_config.network_devices.iter().find_map(|dev| match dev {
            NetworkDevice::Tap(tap) => tap.netns.clone(),
        });

        use HypervisorError::*;
        match self.execute_live_update_instructions(
            uuid,
            netns.as_deref(),
            &mut socket,
            &update_instructions,
        ) {
            Ok(_) if !is_rollback => {
                info!("Live update of {} succeeded", uuid);
                Ok(())
            }
            Ok(_) => {
                info!("Auto rollback of {} succeeded", uuid);

                // Since the original update request failed, we still need to return an error to the user.
                Err(LiveUpdateFailedWithoutDrift(
                    "Live update failed, but the VM should be in the same state as before."
                        .to_string(),
                ))
            }
            Err((0, e)) if !is_rollback => {
                // Even if auto_rollback is configured, we can't roll back 0 changes.
                warn!("Live update of {} failed with 0 changes: {}", uuid, e);
                Err(LiveUpdateFailedWithoutDrift(format!(
                    "Failed because of {e}"
                )))
            }
            Err((_, e)) => {
                match (self.auto_rollback, is_rollback) {
                    (false, false) => {
                        // Update failed and rollback is disabled.
                        warn!("Live update of {uuid} failed and configuration drift occurred: {e}");
                        let msg = r#"Live update partially failed and configuration drift is likely. "
                       "You can recover by stopping the VM and performing another update."#;
                        Err(LiveUpdateFailedWithDrift(msg.to_string()))
                    }
                    (true, false) => {
                        // Update failed but rollbacks are allowed. We roll back via a live update from
                        // vm.info -> old_config.
                        warn!("Attempting rollback of {} due to {}", uuid, e);
                        let chv_vm_info = self.vm_info(uuid).await?.ok_or(Application(
                            "Can't run a live update against a stopped VM".to_string(),
                        ))?;
                        Box::pin(self.vm_live_update(
                            uuid,
                            &chv_vm_info.to_vm_config(old_config)?,
                            old_config,
                            true,
                        ))
                        .await
                    }
                    (_, true) => {
                        warn!("Rollback of {} failed due to {}", uuid, e);
                        let msg = r#"Live update failed and rollback was not able to recover. "
                              "Please recover by stopping the VM and performing another update."#;
                        Err(LiveUpdateFailedWithDrift(msg.to_string()))
                    }
                }
            }
        }
    }

    /// Executes the [`UpdateInstruction`]s created by [`LiveVmUpdateDelta::to_vmm_request_parts`] via
    /// the provided `socket`. In case of errors, returns the number of successful instructions and
    /// the error.
    fn execute_live_update_instructions(
        &self,
        vm_uuid: &Uuid,
        netns: Option<&str>,
        socket: &mut UnixStream,
        instructions: &[UpdateInstruction],
    ) -> std::result::Result<(), (usize, HypervisorError)> {
        use UpdateInstruction::*;

        for (i, action) in instructions.iter().enumerate() {
            match action {
                CloudHypervisor(CloudHypervisorInstruction { endpoint, body }) => {
                    let msg =
                        format!("Live update of VM {vm_uuid} for PUT {endpoint} with body {body}");
                    match simple_api_command(socket, "PUT", endpoint, Some(&body.to_string())) {
                        Ok(resp) => {
                            info!("{msg} succeeded => {:?}", resp)
                        }
                        Err(e) => {
                            warn!("{msg} failed: {e}");
                            return Err((i, HypervisorError::from(e)));
                        }
                    }
                }
                VirtiofsdStart(virtiofs_dev) => {
                    self.virtiofsd_start(vm_uuid, virtiofs_dev, netns)
                        .map_err(|e| (i, e))?;
                }
            }
        }

        Ok(())
    }

    /// Deletes the VM using `vm.delete`. Does not stop the VMM.
    async fn vm_delete(&self, uuid: &Uuid) -> Result<()> {
        if !self.vm_config_path(uuid).exists() {
            return Err(HypervisorError::VmNotFound);
        }

        if let Ok(mut socket) = self.vmm_connect(uuid) {
            let resp = simple_api_command(&mut socket, "PUT", "vm.delete", None)?;
            info!("PUT: vm.delete() => {:?}", resp);
        }

        Ok(())
    }

    /// Stops the vm.
    async fn vm_stop(&self, uuid: &Uuid, graceful: bool) -> Result<()> {
        let mut vm_config = self.read_vm_config_file(uuid)?;
        if vm_config.target_state != TargetVmStatus::Stopped {
            vm_config.target_state = TargetVmStatus::Stopped;
            self.write_vm_config_file(uuid, &vm_config)?;
        }

        // Return if the VM is already stopped.
        let status = self.vm_status(uuid).await?;
        if status.status == VmStatus::Stopped {
            return Ok(());
        }

        let mut socket = self.vmm_connect(uuid)?;
        let command = if graceful {
            "vm.power-button"
        } else {
            "vm.shutdown"
        };
        let resp = simple_api_command(&mut socket, "PUT", command, None)?;
        info!("PUT: {}() => {:?}", command, resp);
        Ok(())
    }

    /// Partial validation of [`VmConfig`]. Does not check anything related to volumes.
    fn validate_vm_config_partially(vm_config: &VmConfig) -> Result<()> {
        // TODO extend validation as much as possible to prevent errors:
        // - check if tap device is already used by another VM
        // - check if pci device is already used by another VM

        if vm_config.block_devices.is_empty() {
            return Err(BadInputs("VM needs at least 1 volume".to_string()));
        }

        if vm_config.network_devices.is_empty() {
            return Err(BadInputs("VM needs at least 1 network device".to_string()));
        }

        for NetworkDevice::Tap(TapNetDevice { name, netns, .. }) in &vm_config.network_devices {
            if !ip_link::device_exists(run_command, name, netns.as_deref())
                .map_err(|e| HypervisorError::Io(e.to_string()))?
            {
                let netns = netns.as_deref().unwrap_or("default");
                info!("Tap device {name} in netns {netns} does not exist an will be created by the hypervisor.");
            }
        }

        for PciDevice { path } in &vm_config.pci_devices {
            if !path.exists() {
                return Err(BadInputs(format!(
                    "PCI devices {} does not exist",
                    path.to_string_lossy()
                )));
            }
        }

        // exists() and try_exists() are equivalent for our use-case here;
        // we don't really want to know if a file exists, we want to know if our process can access it.
        if let BootVariant::DirectKernelBoot(payload) = &vm_config.boot_variant {
            if !payload.kernel.exists() {
                return Err(BadInputs(format!(
                    "Path to kernel {} does not exist",
                    payload.kernel.to_string_lossy()
                )));
            }
            if let Some(path) = &payload.initramfs {
                if !path.exists() {
                    return Err(BadInputs(format!(
                        "Path to initramfs {} does not exist",
                        path.to_string_lossy()
                    )));
                }
            }
        }

        // Validate virtiofs devices.
        for (i, fs) in vm_config.virtiofs.iter().enumerate() {
            // virtiofs num_queues must not exceed boot vCPUs.
            if fs.num_queues > vm_config.vcpu {
                return Err(BadInputs(format!(
                    "virtiofs num_queues ({}) must not exceed boot vCPUs ({})",
                    fs.num_queues, vm_config.vcpu
                )));
            }
            // Ensure unique virtiofs mount tags.
            if vm_config.virtiofs[..i].iter().any(|x| x.tag == fs.tag) {
                return Err(BadInputs(format!(
                    "Duplicate virtiofs mount tag detected: {}",
                    fs.tag
                )));
            }
        }

        Ok(())
    }

    /// Returns the CHV's [`chv_api_types::VmInfo`] for the given UUID, or `None` if the VM is not running.
    /// Raises an error if the VM does not exist.
    async fn vm_info(&self, uuid: &Uuid) -> Result<Option<chv_api_types::VmInfo>> {
        if !self.vm_config_path(uuid).exists() {
            return Err(HypervisorError::VmNotFound);
        }

        match self.vmm_connect(uuid) {
            // If it is possible to connect to the socket, the VMM process exists and the
            // status of the VM can be determined from the response of an info request.
            Ok(mut socket) => match simple_api_command(&mut socket, "GET", "vm.info", None) {
                Err(api_client::Error::ServerResponse(
                    api_client::StatusCode::InternalServerError,
                    Some(m),
                )) if m.contains("VM is not created") => Ok(None),
                Err(e) => Err(HypervisorError::from(e)),
                Ok(None) => Ok(None),
                Ok(Some(resp)) => {
                    info!("GET: vm.info() => {:?}", resp);
                    let info: chv_api_types::VmInfo = serde_json::from_str(&resp).map_err(|e| {
                        HypervisorError::Parsing(format!("Failed to parse JSON string: {}", e))
                    })?;
                    Ok(Some(info))
                }
            },
            // If the connection fails, the VMStatus is Stopped.
            Err(_) => Ok(None),
        }
    }

    /// Runs the cloud-hypervisor using `systemd-run` to create a transient service managed by
    /// systemd inside the computeapi slice.
    fn systemd_run_cloud_hypervisor(&self, uuid: &Uuid, netns: Option<&str>) -> Result<()> {
        use std::fs;
        use std::process::Command;
        use std::time::{SystemTime, UNIX_EPOCH};

        if systemctl_is_active(&Self::vmm_unit_name(uuid))? {
            return Ok(());
        }

        let unit_name = Self::vmm_unit_name(uuid);
        let log_dir = self.vmm_log_directory(uuid).to_string_lossy().into_owned();
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_else(|e| e.duration())
            .as_millis();

        fs::create_dir_all(self.vmm_log_directory(uuid))
            .map_err(|e| HypervisorError::Io(format!("Failed to create log directory: {}", e)))?;

        let mut systemd_run = Command::new("systemd-run");
        systemd_run.args([
            "--slice-inherit",
            &format!("--slice={}", Self::vmm_slice_name(uuid)),
            &format!("--unit={unit_name}"),
            &format!("--property=StandardOutput=append:{log_dir}/{unit_name}_{now}_stdout.log"),
            &format!("--property=StandardError=append:{log_dir}/{unit_name}_{now}_stderr.log"),
        ]);
        if let Some(netns) = netns {
            systemd_run.arg(format!(
                "--property=NetworkNamespacePath=/var/run/netns/{netns}",
            ));
        }

        systemd_run.args([
            "cloud-hypervisor",
            "-v",
            "--api-socket",
            &self
                .vmm_runtime_directory(uuid)
                .join(CHV_SOCKET_FILE)
                .to_string_lossy(),
        ]);

        systemd_run
            .spawn()
            .map_err(|e| HypervisorError::Io(format!("Failed to start system service: {}", e)))?;

        Ok(())
    }

    /// Starts virtiofsd for all configured virtiofs devices.
    fn virtiofsd_start(
        &self,
        uuid: &Uuid,
        fs_config: &Virtiofs,
        netns: Option<&str>,
    ) -> Result<()> {
        std::fs::create_dir_all(&fs_config.host_path).map_err(|e| {
            HypervisorError::Io(format!("Failed to create virtiofs host directory: {e}"))
        })?;
        self.systemd_run_virtiofsd(uuid, fs_config, netns)?;

        Ok(())
    }

    /// Runs virtiofsd using `systemd-run` to create a transient service managed by systemd inside
    /// the computeapi slice.
    fn systemd_run_virtiofsd(
        &self,
        uuid: &Uuid,
        fs_config: &Virtiofs,
        netns: Option<&str>,
    ) -> Result<()> {
        use std::process::Command;
        let vmm_unit_name = Self::vmm_unit_name(uuid);
        let unit_name = format!(
            "virtiofs-{}-{}",
            uuid.to_string().replace("-", ""),
            fs_config.tag
        );

        if systemctl_is_active(&unit_name)? {
            return Ok(());
        }

        // Determine netns if a TapNetDevice is specified.
        let mut systemd_run = Command::new("systemd-run");

        systemd_run.args([
            "--slice-inherit",
            &format!("--slice={}", Self::vmm_slice_name(uuid)),
            &format!("--unit={unit_name}"),
            &format!("--property=Before={vmm_unit_name}.service"),
            &format!("--property=PartOf={vmm_unit_name}.service"),
        ]);
        if let Some(netns) = netns {
            systemd_run.arg(format!(
                "--property=NetworkNamespacePath=/var/run/netns/{netns}"
            ));
        }

        systemd_run.args([
            "virtiofsd",
            "--shared-dir",
            &fs_config.host_path.to_string_lossy(),
            "--tag",
            &fs_config.tag,
            "--socket-path",
            &self
                .vmm_runtime_directory(uuid)
                .join(format!("{}-virtiofs.sock", fs_config.tag))
                .to_string_lossy(),
        ]);

        if fs_config.readonly {
            systemd_run.arg("--readonly");
        }

        systemd_run
            .spawn()
            .map_err(|e| HypervisorError::Io(format!("Failed to start system service: {}", e)))?;

        Ok(())
    }
}

#[async_trait]
impl Hypervisor for CloudHypervisor {
    async fn vm_list(&self) -> Result<Vec<Uuid>> {
        log::debug!("VM List.");
        let mut vms: Vec<Uuid> = vec![];
        let directory = match fs::read_dir(&self.data_dir) {
            Ok(dir) => dir,
            Err(_) => return Ok(vms), // The directory does not exist, thus no VM exists.
        };

        for file in directory {
            vms.push(
                file.map_err(|e| HypervisorError::Io(format!("Not a DirEntry: {e}")))?
                    .file_name()
                    .to_string_lossy()
                    .parse()
                    .map_err(|e| HypervisorError::Parsing(format!("Failed to parse UUID: {e}")))?,
            )
        }

        Ok(vms)
    }

    async fn vm_start(&self, uuid: &Uuid) -> Result<()> {
        let mut vm_config = self.read_vm_config_file(uuid)?;
        if vm_config.target_state != TargetVmStatus::Running {
            vm_config.target_state = TargetVmStatus::Running;
            self.write_vm_config_file(uuid, &vm_config)?;
        }

        // Return if the VM is already running.
        if let Ok(Vm {
            status: VmStatus::Running,
            ..
        }) = self.vm_status(uuid).await
        {
            debug!("VM START: nothing to do, VM is already running!");
            return Ok(());
        }

        // Create and return network namespace.
        let netns = vm_config.network_devices.iter().find_map(|dev| match dev {
            NetworkDevice::Tap(tap) => {
                if let Some(netns) = &tap.netns {
                    let _ = ip_netns::create_network_namespace_and_enable_lo(run_command, netns);
                }
                tap.netns.clone()
            }
        });

        // Start the VMM process.
        self.vmm_start(uuid, &vm_config)?;
        let mut socket = self.vmm_connect(uuid)?;
        // Start potential virtiofsd processes.
        for fs_config in &vm_config.virtiofs {
            self.virtiofsd_start(uuid, fs_config, netns.as_deref())?;
        }

        if self.redeploy_vms_on_start {
            info!("Remove VM from VMM for complete redeployment");
            let _ = CloudHypervisor::vm_delete(self, uuid).await;
        }

        // Create the VM if it does not exist.
        if simple_api_command(&mut socket, "GET", "vm.info", None).is_err() {
            // Prepare volume paths and CHV image types.
            let volume_parts =
                Self::volume_paths_and_types(&self.volume_manager, &vm_config.block_devices)?;
            let vmm_config = self
                .vm_create_body_from_config(uuid, &vm_config, volume_parts)
                .to_string();

            let resp = simple_api_command(&mut socket, "PUT", "vm.create", Some(&vmm_config))?;
            info!("PUT: vm.create({}) => {:?}", vmm_config, resp);
        }

        // Start the VM.
        let resp = simple_api_command(&mut socket, "PUT", "vm.boot", None).log_err()?;
        info!("PUT: vm.boot() => {:?}", resp);
        Ok(())
    }

    async fn vm_put(&self, uuid: &Uuid, vm_config: &VmConfig) -> Result<()> {
        CloudHypervisor::validate_vm_config_partially(vm_config)?;

        // LATER: check / reserve vCPU / RAM resources here.

        // If no persistent file exists: Create VM and return.
        if !self.vm_config_path(uuid).exists() {
            return self.vm_create(uuid, vm_config).await; // Also handles volumes.
        }

        let vm_status = self.vm_status(uuid).await?;
        let target_status = &vm_config.target_state;
        let vmm_data_dir = self.vmm_data_directory(uuid);

        // Ensure that all volumes of the new config can be used by this VM.
        self.volume_manager
            .reserve_volumes(uuid, vmm_data_dir.as_path(), &vm_config.block_devices)
            .await?;

        let (unused_old_vols, newly_added_vols) = LiveVmUpdateDelta::exclusive_elements(
            &vm_status.config.block_devices, // Volumes of current config.
            &vm_config.block_devices,        // Volumes of new config.
        );
        let free_unused_old_volumes = || async {
            self.volume_manager
                .free_volumes(&unused_old_vols)
                .await
                .map_err(|e| HypervisorError::Io(e.to_string()))
        };

        use VmStatus::*;
        // Note: Releasing volumes that are not required anymore can be recovered by
        // a service restart, thus we do it after the new VmConfig has been written to disk.
        match (vm_status.status, target_status) {
            (Stopped | Failed, TargetVmStatus::Stopped) => {
                CloudHypervisor::vm_delete(self, uuid).await?; // VM gets fully re-created during next start.
                self.write_vm_config_file(uuid, vm_config)?;
                free_unused_old_volumes().await?;
            }
            (Stopped | Failed, TargetVmStatus::Running) => {
                CloudHypervisor::vm_delete(self, uuid).await?; // VM gets fully re-created during next start.
                self.write_vm_config_file(uuid, vm_config)?;
                free_unused_old_volumes().await?;
                self.vm_start(uuid).await?;
            }
            (Running, TargetVmStatus::Stopped) => {
                self.vm_graceful_shutdown(uuid).await?;
                CloudHypervisor::vm_delete(self, uuid).await?; // VM gets fully re-created during next start.
                self.write_vm_config_file(uuid, vm_config)?;
                free_unused_old_volumes().await?;
            }
            (Running, TargetVmStatus::Running) => {
                use HypervisorError::*;
                match self
                    .vm_live_update(uuid, &vm_status.config, vm_config, false)
                    .await
                {
                    e @ Err(LiveUpdateFailedWithoutDrift(_)) => {
                        // Undo the reservation for volumes that were exclusive for the new VmConfig.
                        self.volume_manager
                            .free_volumes(&newly_added_vols)
                            .await
                            .map_err(|e| HypervisorError::Io(e.to_string()))?;
                        e?
                    }
                    e @ Err(_) => {
                        // We don't know what exactly went wrong, so we don't release any volumes.
                        e?
                    }
                    Ok(_) => {
                        self.write_vm_config_file(uuid, vm_config)?;
                        free_unused_old_volumes().await?
                    }
                }
            }
        }

        info!("Update of {uuid} succeeded!");
        Ok(())
    }

    async fn vm_delete(&self, uuid: &Uuid) -> Result<()> {
        CloudHypervisor::vm_delete(self, uuid).await?;
        self.vmm_stop(uuid).await?;

        // Remove the VM's UUID from our write locks - mainly to free some memory.
        let mut tracker = self.vm_resource_tracker.lock().await;
        tracker.write_locks.remove(uuid);

        Ok(())
    }

    async fn vm_status(&self, uuid: &Uuid) -> Result<Vm> {
        // If the VM configuration cannot be read because the configuration file does not exist,
        // the VM does not exist either and an error is returned.
        let config = self.read_vm_config_file(uuid)?;

        let status = if let Some(status) = self.vm_info(uuid).await? {
            status.to_vm_status()
        } else {
            VmStatus::Stopped
        };

        Ok(Vm { status, config })
    }

    async fn vm_stop(&self, uuid: &Uuid) -> Result<()> {
        CloudHypervisor::vm_stop(self, uuid, false).await
    }

    async fn vm_graceful_shutdown(&self, uuid: &Uuid) -> Result<()> {
        CloudHypervisor::vm_stop(self, uuid, true).await
    }

    async fn write_lock(&self, uuid: &Uuid) -> OwnedMutexGuard<()> {
        let vm_lock = {
            // Lock outer structure in order to access the map.
            let mut tracker = self.vm_resource_tracker.lock().await;

            // Retrieve the lock; create VM entry if necessary.
            tracker
                .write_locks
                .entry(*uuid)
                .or_insert_with(|| Arc::new(Mutex::new(())))
                .clone()
        }; // Released map lock.

        // Return an owned handle of the mutex that can be held across .awaits.
        vm_lock.lock_owned().await
    }
}

/// Captures the logical delta instructions used to update a VM from an old [`VmConfig`]
/// to a new [`VmConfig`]. Ignores the target state.
#[derive(Debug, Default, PartialEq)]
struct LiveVmUpdateDelta {
    /// Network devices to add.
    attach_net_devs: Vec<NetworkDevice>,
    /// Network devices to remove.
    detach_net_devs: Vec<NetworkDevice>,
    /// Volumes to add.
    attach_volumes: Vec<Uuid>,
    /// Volumes to remove.
    detach_volumes: Vec<Uuid>,
    /// PCI devices to add.
    attach_pci_devs: Vec<PciDevice>,
    /// PCI devices to remove.
    detach_pci_devs: Vec<PciDevice>,
    // Virtiofs devices to add.
    attach_fs_devs: Vec<Virtiofs>,
    // Virtiofs devices to remove.
    detach_fs_devs: Vec<Virtiofs>,
    /// New vCPU and RAM MiB amount. None if it should remain unchanged.
    new_vcpu_and_ram_mib: Option<(u32, u32)>,
    /// Tristate: If None, unchanged; bool defines new state.
    new_vsock_state: Option<bool>,
}

#[derive(Debug, PartialEq)]
enum UpdateInstruction {
    VirtiofsdStart(Virtiofs),
    CloudHypervisor(CloudHypervisorInstruction),
}

#[derive(Debug, PartialEq)]
struct CloudHypervisorInstruction {
    endpoint: &'static str,
    body: Value,
}

impl LiveVmUpdateDelta {
    /// Returns the set differences `vec_a - vec_b` and `vec_b - vec_a` as a tuple.
    fn exclusive_elements<T: Clone + PartialEq>(vec_a: &[T], vec_b: &[T]) -> (Vec<T>, Vec<T>) {
        let only_in_a = vec_a
            .iter()
            .filter(|a| !vec_b.contains(a))
            .cloned()
            .collect();
        let only_in_b = vec_b
            .iter()
            .filter(|b| !vec_a.contains(b))
            .cloned()
            .collect();
        (only_in_a, only_in_b)
    }

    fn try_from(old: &VmConfig, new: &VmConfig) -> Result<Self> {
        if let TargetVmStatus::Stopped = new.target_state {
            return Err(Application(
                "VM is stopped, no need for live updates!".to_string(),
            ));
        }

        if new.boot_variant != old.boot_variant {
            return Err(BadInputs("Can't change payload during updates".to_string()));
        }

        if new.vcpu > old.vcpu || new.memory_mb > old.memory_mb {
            return Err(BadInputs("Can't hot-plug more vCPU cores or RAM that initially configured. Please stop the VM and try again.".to_string()));
        }

        if new.vcpu_kvm_hyperv != old.vcpu_kvm_hyperv {
            return Err(BadInputs(
                "Can't change Hyper-V emulation flag during updates".to_string(),
            ));
        }

        let net_dev_diff = Self::exclusive_elements(&old.network_devices, &new.network_devices);
        let vol_dev_diff = Self::exclusive_elements(&old.block_devices, &new.block_devices);
        let pci_dev_diff = Self::exclusive_elements(&old.pci_devices, &new.pci_devices);

        for fs in old.virtiofs.iter() {
            // Detect in-place modifications by checking for devices with the same tag but
            // different configuration.
            if new.virtiofs.iter().any(|x| x.tag == fs.tag && x != fs) {
                return Err(BadInputs(format!(
                    "In-place modification of virtiofs devices is not supported: {}",
                    fs.tag
                )));
            }
        }

        let fs_dev_diff = Self::exclusive_elements(&old.virtiofs, &new.virtiofs);

        let new_vcpu_and_ram = if (old.vcpu, old.memory_mb) == (new.vcpu, new.memory_mb) {
            None
        } else {
            Some((new.vcpu, new.memory_mb))
        };

        let new_vsock_state = if !(old.vsock) && new.vsock {
            Some(true)
        } else if old.vsock && !(new.vsock) {
            Some(false)
        } else {
            None
        };

        Ok(Self {
            detach_net_devs: net_dev_diff.0,
            attach_net_devs: net_dev_diff.1,
            detach_volumes: vol_dev_diff.0,
            attach_volumes: vol_dev_diff.1,
            detach_pci_devs: pci_dev_diff.0,
            attach_pci_devs: pci_dev_diff.1,
            detach_fs_devs: fs_dev_diff.0,
            attach_fs_devs: fs_dev_diff.1,
            new_vcpu_and_ram_mib: new_vcpu_and_ram,
            new_vsock_state,
        })
    }

    // Converts the logical delta into a list of [`UpdateInstructions`] to be executed on the host
    // machine in order to achieve the desired target state of the live-update.
    fn into_instructions(
        self,
        hv: &CloudHypervisor,
        chv_vm_info: &chv_api_types::VmInfo,
        uuid: &Uuid,
    ) -> Result<Vec<UpdateInstruction>> {
        let virtiofsd_start: Vec<UpdateInstruction> = self
            .attach_fs_devs
            .iter()
            .map(|dev| UpdateInstruction::VirtiofsdStart(dev.clone()))
            .collect();

        let vm_actions: Vec<UpdateInstruction> = self
            .to_vmm_request_parts(chv_vm_info, uuid, hv)?
            .into_iter()
            .map(UpdateInstruction::CloudHypervisor)
            .collect();

        // Order is important to run virtiofsd services first before the VMM is updated
        Ok(std::iter::empty()
            .chain(virtiofsd_start)
            .chain(vm_actions)
            .collect())
    }

    /// Converts the logical delta into a list of CHV API request parts,
    /// with the first element being the VMM `PUT` endpoint like `"vm.add-net"` and the
    /// second element being the JSON body that should be used as a request body.
    fn to_vmm_request_parts(
        &self,
        chv_vm_info: &chv_api_types::VmInfo,
        uuid: &Uuid,
        hv: &CloudHypervisor,
    ) -> Result<Vec<CloudHypervisorInstruction>> {
        let mut instructions = vec![];

        // Add instructions for attaching network devices.
        for NetworkDevice::Tap(tap) in &self.attach_net_devs {
            let req_body = match &tap.mac {
                None => json!({ "tap": &tap.name }),
                Some(mac) => json!({ "tap": tap.name, "mac": &mac }),
            };
            instructions.push(CloudHypervisorInstruction {
                endpoint: "vm.add-net",
                body: req_body,
            });
        }

        // Add instructions for attaching volumes.
        let add_vols =
            CloudHypervisor::volume_paths_and_types(&hv.volume_manager, &self.attach_volumes)?;
        for (vol_path, vol_type) in add_vols {
            let req_body = json!({ "path": vol_path.to_string_lossy(), "readonly": false, "image_type": vol_type });
            instructions.push(CloudHypervisorInstruction {
                endpoint: "vm.add-disk",
                body: req_body,
            });
        }

        // Add instructions for attaching PCI devices.
        for pci_dev in &self.attach_pci_devs {
            let req_body = json!({ "path": &pci_dev.path });
            instructions.push(CloudHypervisorInstruction {
                endpoint: "vm.add-device",
                body: req_body,
            });
        }

        // Add instructions for attaching virtiofs devices.
        for fs_dev in &self.attach_fs_devs {
            let req_body = json!({
                "tag": fs_dev.tag,
                "socket": hv.vmm_runtime_directory(uuid).join(format!("{}-virtiofs.sock", fs_dev.tag)),
                "num_queues": fs_dev.num_queues,
                "queue_size": fs_dev.queue_size,
            });
            instructions.push(CloudHypervisorInstruction {
                endpoint: "vm.add-fs",
                body: req_body,
            });
        }

        // Add instructions for detaching disks and network devices via their internal IDs.
        let ids_to_remove: Vec<String> = self
            .detach_net_devs
            .iter()
            .map(|NetworkDevice::Tap(TapNetDevice { name, .. })| {
                chv_vm_info
                    .get_net_device_id(name)
                    .ok_or(Application(format!("Tap {} not found in vm.info", name)))
            })
            .chain(self.detach_volumes.iter().map(|uuid| {
                chv_vm_info
                    .get_disk_id(uuid)
                    .ok_or(Application(format!("Uuid {} not found in vm.info", uuid)))
            }))
            .chain(self.detach_pci_devs.iter().map(|dev| {
                chv_vm_info
                    .get_pci_device_id(&dev.path)
                    .ok_or(Application(format!(
                        "PCI device {} not found in vm.info",
                        &dev.path.to_string_lossy()
                    )))
            }))
            .chain(self.detach_fs_devs.iter().map(|dev| {
                chv_vm_info
                    .get_fs_device_id(&dev.tag)
                    .ok_or(Application(format!(
                        "Virtiofs device {} not found in vm.info",
                        &dev.tag
                    )))
            }))
            .collect::<std::result::Result<Vec<_>, HypervisorError>>()?;

        for device_id in ids_to_remove {
            instructions.push(CloudHypervisorInstruction {
                endpoint: "vm.remove-device",
                body: json!({"id": device_id}),
            });
        }

        // Add instructions for adjusting vCPU / RAM. It's important that this is
        // the last update instruction since it can effectively break rollbacks
        // otherwise (see LiveVmUpdateDelta::try_from).
        if let Some((vcpu, ram_mib)) = &self.new_vcpu_and_ram_mib {
            let req_body = json!({
                "desired_vcpus": vcpu,
                "desired_ram": (*ram_mib as u64) * 1024 * 1024 // Convert MiB to Byte.
            });
            instructions.push(CloudHypervisorInstruction {
                endpoint: "vm.resize",
                body: req_body,
            });
        }

        match self.new_vsock_state {
            Some(true) => {
                let req_body = serde_json::json!({
                    "socket": &hv.vmm_runtime_directory(uuid).join(VSOCK_SOCKET_FILE),
                    "cid": 3
                });
                instructions.push(CloudHypervisorInstruction {
                    endpoint: "vm.add-vsock",
                    body: req_body,
                });
            }
            Some(false) => {
                instructions.push(CloudHypervisorInstruction {
                    endpoint: "vm.remove-device",
                    body: json!({"id": chv_vm_info.get_vsock_device_id()}),
                });
            }
            None => {}
        }

        Ok(instructions)
    }
}

/// API resources communicated via the CHV API. Any fields that are currently not relevant
/// for the Compute API were omitted.
mod chv_api_types {
    use super::Result;
    use crate::dto::{
        MacAddress, NetworkDevice, PciDevice, TapNetDevice, TargetVmStatus, Virtiofs, VmConfig,
        VmStatus,
    };
    use crate::hypervisors::HypervisorError;
    use serde::Deserialize;
    use std::collections::HashMap;
    use std::path::{Path, PathBuf};
    use uuid::Uuid;

    #[derive(Debug, PartialEq, Deserialize)]
    pub struct VmInfo {
        pub config: Config,
        pub state: State,
    }

    #[derive(Debug, PartialEq, Deserialize)]
    pub enum State {
        Created,
        Running,
        Shutdown,
        Paused,
    }

    #[derive(Debug, PartialEq, Deserialize)]
    pub struct Config {
        pub cpus: Cpus,
        pub memory: Memory,
        #[serde(default, deserialize_with = "null_to_empty_vec")]
        pub disks: Vec<Disk>,
        #[serde(default, deserialize_with = "null_to_empty_vec")]
        pub net: Vec<Net>,
        #[serde(default, deserialize_with = "null_to_empty_vec")]
        pub devices: Vec<Device>,
        #[serde(default)]
        pub vsock: Option<VsockDevice>,
        #[serde(default, deserialize_with = "null_to_empty_vec")]
        pub fs: Vec<FsConfig>,
    }

    #[derive(Debug, PartialEq, Deserialize)]
    pub struct VsockDevice {
        pub id: String,
        pub cid: i32,
        pub socket: String,
    }

    /// Reduces `Option<Vec<T>>` to `Vec<T>`.
    fn null_to_empty_vec<'de, D, T>(deserializer: D) -> std::result::Result<Vec<T>, D::Error>
    where
        D: serde::Deserializer<'de>,
        T: Deserialize<'de>,
    {
        Ok(Option::<Vec<T>>::deserialize(deserializer)?.unwrap_or_default())
    }

    #[derive(Debug, PartialEq, Deserialize)]
    pub struct Cpus {
        pub boot_vcpus: u32,
        #[serde(default)]
        pub kvm_hyperv: bool,
    }

    #[derive(Debug, PartialEq, Deserialize)]
    pub struct Memory {
        pub size: u64,
    }

    #[derive(Debug, PartialEq, Deserialize)]
    pub struct Disk {
        pub path: PathBuf,
        pub id: String,
    }

    #[derive(Debug, PartialEq, Deserialize)]
    pub struct Net {
        pub tap: String,
        pub mac: Option<MacAddress>,
        pub host_mac: Option<MacAddress>,
        pub id: String,
    }

    #[derive(Debug, PartialEq, Deserialize)]
    pub struct Device {
        pub path: PathBuf,
        pub id: String,
    }

    #[derive(Debug, PartialEq, Deserialize)]
    pub struct FsConfig {
        pub tag: String,
        pub socket: PathBuf,
        pub num_queues: u32,
        pub queue_size: u16,
        pub id: String,
    }

    impl VmInfo {
        pub fn to_vm_status(&self) -> VmStatus {
            match self.state {
                State::Created => VmStatus::Stopped,
                State::Paused => VmStatus::Stopped,
                State::Running => VmStatus::Running,
                State::Shutdown => VmStatus::Stopped,
            }
        }

        /// Only intended for detecting configuration drifts!
        ///
        /// Note: `target_state` value is arbitrary and should be ignored.
        pub fn to_vm_config(&self, with_old_vm_config: &VmConfig) -> Result<VmConfig> {
            // Retrieve volume UUIDs from full disk paths.
            let block_devices: Result<Vec<Uuid>> = self
                .config
                .disks
                .iter()
                .map(|disk| {
                    disk.path
                        .parent()
                        .and_then(|p| p.file_name())
                        .and_then(|name| Uuid::parse_str(&name.to_string_lossy()).ok())
                        .ok_or(HypervisorError::Io(
                            "Unexpected volume path reported by vm.info".to_string(),
                        ))
                })
                .collect();

            let network_devices: Vec<NetworkDevice> = self
                .config
                .net
                .iter()
                .map(|net| {
                    NetworkDevice::Tap(TapNetDevice {
                        name: net.tap.clone(),
                        netns: None,
                        mac: net.mac.clone(),
                    })
                })
                .collect();

            let pci_devices: Vec<PciDevice> = self
                .config
                .devices
                .iter()
                .map(|dev| PciDevice {
                    path: dev.path.clone(),
                })
                .collect();

            let virtiofs: Vec<Virtiofs> = {
                let virtiofs_host_paths: HashMap<&str, (&PathBuf, bool)> = with_old_vm_config
                    .virtiofs
                    .iter()
                    .map(|fs| (fs.tag.as_str(), (&fs.host_path, fs.readonly)))
                    .collect();
                self
                .config
                .fs
                .iter()
                .map(|fs| {
                    let (host_path, readonly) = virtiofs_host_paths
                        .get(fs.tag.as_str())
                        .ok_or(HypervisorError::Application(
                            "The virtiofs tag used by CloudHypervisor does not exist in the ComputeAPI configuration.".to_string()
                        ))?;
                    Ok(Virtiofs {
                        // Use the host_path from the old_config, because we cannot determine the
                        // host_path from FsConfig.
                        host_path: host_path.to_path_buf(),
                        readonly: *readonly,
                        tag: fs.tag.clone(),
                        num_queues: fs.num_queues,
                        queue_size: fs.queue_size,
                    })
                })
                .collect::<Result<Vec<Virtiofs>>>()?
            };

            Ok(VmConfig {
                vcpu: self.config.cpus.boot_vcpus,
                vcpu_kvm_hyperv: self.config.cpus.kvm_hyperv,
                memory_mb: (self.config.memory.size / (1024 * 1024)) as u32,
                block_devices: block_devices?,
                network_devices,
                boot_variant: with_old_vm_config.boot_variant.clone(),
                pci_devices,
                vsock: self.config.vsock.is_some(),
                target_state: TargetVmStatus::Running, // TODO ???
                virtiofs,
            })
        }

        pub fn get_disk_id(&self, volume_uuid: &Uuid) -> Option<String> {
            self.config
                .disks
                .iter()
                .find(|disk| {
                    disk.path
                        .to_string_lossy()
                        .contains(&volume_uuid.to_string())
                })
                .map(|disk| disk.id.clone())
        }

        pub fn get_net_device_id(&self, tap_name: &str) -> Option<String> {
            self.config
                .net
                .iter()
                .find(|net| net.tap == tap_name)
                .map(|net| net.id.clone())
        }

        pub fn get_pci_device_id(&self, pci_path: &Path) -> Option<String> {
            self.config
                .devices
                .iter()
                .find(|dev| dev.path == pci_path)
                .map(|dev| dev.id.clone())
        }

        pub fn get_fs_device_id(&self, tag: &str) -> Option<String> {
            self.config
                .fs
                .iter()
                .find(|dev| dev.tag == tag)
                .map(|dev| dev.id.clone())
        }

        pub fn get_vsock_device_id(&self) -> Option<String> {
            self.config.vsock.as_ref().map(|dev| dev.id.clone())
        }
    }

    #[cfg(test)]
    pub mod test {
        use super::*;
        use crate::dto::BootVariant;
        use serde_json::Value;
        use uuid::Uuid;

        /// Example response returned from the `vm.info` endpoint.
        fn chv_vm_info_value() -> Value {
            let vm_info = r#"
            {
              "config": {
                "cpus": {
                  "boot_vcpus": 1,
                  "max_vcpus": 1,
                  "topology": null,
                  "kvm_hyperv": false,
                  "max_phys_bits": 46,
                  "affinity": null,
                  "features": {
                    "amx": false
                  }
                },
                "memory": {
                  "size": 1073741824,
                  "mergeable": false,
                  "hotplug_method": "Acpi",
                  "hotplug_size": null,
                  "hotplugged_size": null,
                  "shared": false,
                  "hugepages": false,
                  "hugepage_size": null,
                  "prefault": false,
                  "zones": null,
                  "thp": true
                },
                "payload": {
                  "firmware": null,
                  "kernel": "/nix/store/fszj8lhq3ggsjwa89w2b4xyvi9z69gfc-cloud-hypervisor-rust-fw-0.5.0/hypervisor-fw",
                  "cmdline": "console=ttyS0",
                  "initramfs": null
                },
                "rate_limit_groups": null,
                "disks": [
                  {
                    "path": "/foo/00000000-0000-0000-0000-000000000005/volume",
                    "readonly": false,
                    "direct": false,
                    "iommu": false,
                    "num_queues": 1,
                    "queue_size": 128,
                    "vhost_user": false,
                    "vhost_socket": null,
                    "rate_limit_group": null,
                    "rate_limiter_config": null,
                    "id": "_disk42",
                    "disable_io_uring": false,
                    "disable_aio": false,
                    "pci_segment": 0,
                    "serial": null,
                    "queue_affinity": null
                  },
                  {
                    "path": "/foo/00000000-0000-0000-0000-000000000007/volume",
                    "readonly": false,
                    "direct": false,
                    "iommu": false,
                    "num_queues": 1,
                    "queue_size": 128,
                    "vhost_user": false,
                    "vhost_socket": null,
                    "rate_limit_group": null,
                    "rate_limiter_config": null,
                    "id": "_disk84",
                    "disable_io_uring": false,
                    "disable_aio": false,
                    "pci_segment": 0,
                    "serial": null,
                    "queue_affinity": null
                  }
                ],
                "net": [
                  {
                    "tap": "tapvm01",
                    "ip": null,
                    "mask": null,
                    "mac": "50:52:54:43:4c:31",
                    "host_mac": "2a:af:74:b0:76:fa",
                    "mtu": null,
                    "iommu": false,
                    "num_queues": 2,
                    "queue_size": 256,
                    "vhost_user": false,
                    "vhost_socket": null,
                    "vhost_mode": "Client",
                    "id": "_net33",
                    "fds": null,
                    "rate_limiter_config": null,
                    "pci_segment": 0,
                    "offload_tso": true,
                    "offload_ufo": true,
                    "offload_csum": true
                  }
                ],
                "rng": {
                  "src": "/dev/urandom",
                  "iommu": false
                },
                "balloon": null,
                "fs": [
                  {
                     "tag": "testTag",
                     "socket": "/run/compute_api/00000000-0000-0000-0000-000000000000/testTag-virtiofs.sock",
                     "num_queues": 1,
                     "queue_size": 1024,
                     "id": "_fs42"
                  }
                ],
                "pmem": null,
                "serial": {
                  "file": null,
                  "mode": "Tty",
                  "iommu": false,
                  "socket": null
                },
                "console": {
                  "file": null,
                  "mode": "Off",
                  "iommu": false,
                  "socket": null
                },
                "debug_console": {
                  "file": null,
                  "mode": "Off",
                  "iobase": 233
                },
                "devices": [
                  {
                    "path": "/blubb",
                    "id": "_device9001"
                  },
                  {
                    "path": "/beep",
                    "id": "_device9002"
                  }
                ],
                "user_devices": null,
                "vdpa": null,
                "vsock": null,
                "pvpanic": false,
                "iommu": false,
                "numa": null,
                "watchdog": false,
                "pci_segments": null,
                "platform": null,
                "tpm": null,
                "landlock_enable": false,
                "landlock_rules": null
              },
              "state": "Running",
              "memory_actual_size": 1073741824,
              "device_tree": {
                "_virtio-pci-_disk0": {
                  "id": "_virtio-pci-_disk0",
                  "resources": [
                    {
                      "PciBar": {
                        "index": 0,
                        "base": 3891789824,
                        "size": 524288,
                        "type_": "Mmio32",
                        "prefetchable": false
                      }
                    }
                  ],
                  "parent": null,
                  "children": ["_disk0"],
                  "pci_bdf": "0000:00:01.0"
                },
                "_disk0": {
                  "id": "_disk0",
                  "resources": [],
                  "parent": "_virtio-pci-_disk0",
                  "children": [],
                  "pci_bdf": null
                },
                "_virtio-pci-_disk1": {
                  "id": "_virtio-pci-_disk1",
                  "resources": [
                    {
                      "PciBar": {
                        "index": 0,
                        "base": 3891265536,
                        "size": 524288,
                        "type_": "Mmio32",
                        "prefetchable": false
                      }
                    }
                  ],
                  "parent": null,
                  "children": ["_disk1"],
                  "pci_bdf": "0000:00:02.0"
                },
                "_disk1": {
                  "id": "_disk1",
                  "resources": [],
                  "parent": "_virtio-pci-_disk1",
                  "children": [],
                  "pci_bdf": null
                },
                "_virtio-pci-_net2": {
                  "id": "_virtio-pci-_net2",
                  "resources": [
                    {
                      "PciBar": {
                        "index": 0,
                        "base": 70364448686080,
                        "size": 524288,
                        "type_": "Mmio64",
                        "prefetchable": false
                      }
                    }
                  ],
                  "parent": null,
                  "children": ["_net2"],
                  "pci_bdf": "0000:00:03.0"
                },
                "_net2": {
                  "id": "_net2",
                  "resources": [],
                  "parent": "_virtio-pci-_net2",
                  "children": [],
                  "pci_bdf": null
                },
                "_virtio-pci-__rng": {
                  "id": "_virtio-pci-__rng",
                  "resources": [
                    {
                      "PciBar": {
                        "index": 0,
                        "base": 70364448161792,
                        "size": 524288,
                        "type_": "Mmio64",
                        "prefetchable": false
                      }
                    }
                  ],
                  "parent": null,
                  "children": ["__rng"],
                  "pci_bdf": "0000:00:04.0"
                },
                "__rng": {
                  "id": "__rng",
                  "resources": [],
                  "parent": "_virtio-pci-__rng",
                  "children": [],
                  "pci_bdf": null
                },
                "__serial": {
                  "id": "__serial",
                  "resources": [],
                  "parent": null,
                  "children": [],
                  "pci_bdf": null
                },
                "__ioapic": {
                  "id": "__ioapic",
                  "resources": [],
                  "parent": null,
                  "children": [],
                  "pci_bdf": null
                }
              }
            }
            "#;
            serde_json::from_str(vm_info).unwrap()
        }

        pub fn chv_vm_info() -> VmInfo {
            VmInfo {
                config: Config {
                    cpus: Cpus {
                        boot_vcpus: 1,
                        kvm_hyperv: false,
                    },
                    memory: Memory { size: 1073741824 },
                    disks: vec![
                        Disk {
                            path: PathBuf::from("/foo/00000000-0000-0000-0000-000000000005/volume"),
                            id: "_disk42".to_string(),
                        },
                        Disk {
                            path: PathBuf::from("/foo/00000000-0000-0000-0000-000000000007/volume"),
                            id: "_disk84".to_string(),
                        },
                    ],
                    net: vec![Net {
                        tap: "tapvm01".to_string(),
                        mac: Some(MacAddress::try_from("50:52:54:43:4c:31").unwrap()),
                        host_mac: Some(MacAddress::try_from("2a:af:74:b0:76:fa").unwrap()),
                        id: "_net33".to_string(),
                    }],
                    devices: vec![
                        Device {
                            path: PathBuf::from("/blubb"),
                            id: "_device9001".to_string(),
                        },
                        Device {
                            path: PathBuf::from("/beep"),
                            id: "_device9002".to_string(),
                        },
                    ],
                    vsock: None,
                    fs: vec![
                        FsConfig {
                            tag: "testTag".to_string(),
                            socket: PathBuf::from("/run/compute_api/00000000-0000-0000-0000-000000000000/testTag-virtiofs.sock"),
                            num_queues: 1,
                            queue_size: 1024,
                            id: "_fs42".to_string(),
                        }
                    ],
                },
                state: State::Running,
            }
        }

        #[test]
        fn test_vm_info_from_json() {
            let info: VmInfo = serde_json::from_value(chv_vm_info_value()).unwrap();
            let expected = chv_vm_info();
            assert_eq!(info, expected);

            // Test ID retrieval.
            let disk_uuid = Uuid::parse_str("00000000-0000-0000-0000-000000000007").unwrap();
            assert_eq!(info.get_disk_id(&disk_uuid), Some("_disk84".to_string()));
            assert_eq!(
                info.get_net_device_id("tapvm01"),
                Some("_net33".to_string())
            );
            assert_eq!(info.get_net_device_id("tap03"), None);
            assert_eq!(
                info.get_pci_device_id(Path::new("/beep")),
                Some("_device9002".to_string())
            );
            assert_eq!(info.get_pci_device_id(Path::new("/lol")), None);
        }

        #[test]
        fn test_vm_info_to_vm_config() {
            let virtiofs_host_path = PathBuf::from("/virtiofs/host/path");
            let expected = VmConfig {
                vcpu: 1,
                vcpu_kvm_hyperv: false,
                memory_mb: 1024,
                block_devices: vec![
                    Uuid::parse_str("00000000-0000-0000-0000-000000000005").unwrap(),
                    Uuid::parse_str("00000000-0000-0000-0000-000000000007").unwrap(),
                ],
                network_devices: vec![NetworkDevice::Tap(TapNetDevice {
                    name: "tapvm01".to_string(),
                    netns: None,
                    mac: Some(MacAddress::try_from("50:52:54:43:4c:31").unwrap()),
                })],
                target_state: TargetVmStatus::Running, // Default.
                pci_devices: vec![
                    PciDevice {
                        path: PathBuf::from("/blubb"),
                    },
                    PciDevice {
                        path: PathBuf::from("/beep"),
                    },
                ],
                vsock: false,
                boot_variant: BootVariant::CloudImage,
                virtiofs: vec![Virtiofs {
                    host_path: virtiofs_host_path.clone(),
                    tag: "testTag".to_string(),
                    num_queues: 1,
                    queue_size: 1024,
                    ..Default::default()
                }],
            };

            assert_eq!(expected, chv_vm_info().to_vm_config(&expected).unwrap());
        }
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::dto::{MacAddress, TapNetDevice};
    use crate::volumes;

    fn vm_config() -> VmConfig {
        VmConfig {
            vcpu: 1,
            vcpu_kvm_hyperv: true,
            memory_mb: 4096,
            block_devices: vec![
                Uuid::parse_str("00000000-0000-0000-0000-000000000001").unwrap(),
                Uuid::parse_str("00000000-0000-0000-0000-000000000002").unwrap(),
            ],
            network_devices: vec![NetworkDevice::Tap(TapNetDevice {
                name: "tapvm01".to_string(),
                ..Default::default()
            })],
            target_state: TargetVmStatus::Running,
            pci_devices: vec![PciDevice {
                path: PathBuf::from("/sys/bus/pci/devices/0000:03:00.0/"),
            }],
            vsock: false,
            virtiofs: vec![
                Virtiofs {
                    host_path: PathBuf::from("/tmp/virtiofs1"),
                    tag: String::from("tag1"),
                    num_queues: 1,
                    queue_size: 1024,
                    ..Default::default()
                },
                Virtiofs {
                    host_path: PathBuf::from("/tmp/virtiofs42"),
                    tag: String::from("tag42"),
                    num_queues: 1,
                    queue_size: 1024,
                    ..Default::default()
                },
            ],
            ..Default::default()
        }
    }

    fn vol_manager(root_path: &str) -> VolumeManager {
        VolumeManager::new(&PathBuf::from(root_path))
    }

    fn _prepare_mock_volumes(vol_manager: &VolumeManager, uuids: &Vec<Uuid>) {
        for uuid in uuids {
            // Create the directory.
            let dir_path = vol_manager.get_volume_dir_path(uuid);
            fs::create_dir_all(&dir_path).unwrap();

            // Create a fake volume.
            let file_path = vol_manager.get_volume_file_path(uuid);
            let _ = volumes::allocate(&file_path, 1);
        }
    }

    #[test]
    fn test_cloud_hypervisor_socket_directory() {
        let config = CloudHypervisorConfig {
            runtime_dir: "/run/compute-api/vms".into(),
            ..Default::default()
        };
        let hv = CloudHypervisor::new(&config, vol_manager("/run/compute-api/volumes"));
        assert_eq!(
            hv.vmm_runtime_directory(&Uuid::nil()),
            PathBuf::from(format!("/run/compute-api/vms/{}", Uuid::nil()))
        );
    }

    #[test]
    fn test_cloud_hypervisor_vm_create_body_from_spec() {
        let hv_config = CloudHypervisorConfig {
            kernel_firmware: "./hypervisor-fw".into(),
            ..Default::default()
        };

        let hv = CloudHypervisor::new(&hv_config, vol_manager("/run/compute-api/volumes"));

        let mut config = vm_config();
        let disk_paths: Vec<_> = config
            .block_devices
            .iter()
            .map(|u| (hv.volume_manager.get_volume_file_path(u), "Raw"))
            .collect();

        let uuid = Uuid::nil();

        let expected_vm_create_body = r#"
        {
            "console": {
                "mode": "Off"
            },
            "cpus": {
                "boot_vcpus": 1,
                "kvm_hyperv": true,
                "max_vcpus": 1
            },
            "devices": [
                {
                    "path": "/sys/bus/pci/devices/0000:03:00.0/"
                }
            ],
            "disks": [
                {
                    "path": "/run/compute-api/volumes/00000000-0000-0000-0000-000000000001/volume",
                    "readonly": false,
                    "image_type": "Raw"
                },
                {
                    "path": "/run/compute-api/volumes/00000000-0000-0000-0000-000000000002/volume",
                    "readonly": false,
                    "image_type": "Raw"
                }
            ],
            "fs": [
                {
                    "socket": "/run/compute-api/vms/00000000-0000-0000-0000-000000000000/tag1-virtiofs.sock",
                    "tag": "tag1",
                    "num_queues": 1,
                    "queue_size": 1024
                },
                {
                    "socket": "/run/compute-api/vms/00000000-0000-0000-0000-000000000000/tag42-virtiofs.sock",
                    "tag": "tag42",
                    "num_queues": 1,
                    "queue_size": 1024
                }
            ],
            "memory": {
                "shared": true,
                "size": 4294967296
            },
            "net": [
                {
                    "tap": "tapvm01"
                }
            ],
            "payload": {
                "cmdline": "console=ttyS0",
                "kernel": "./hypervisor-fw",
                "initramfs": null
            },
            "serial": {
                "mode": "Tty"
            },
            "vsock": null
        }
        "#;
        let mut expected_json: Value = serde_json::from_str(expected_vm_create_body).unwrap();
        assert_eq!(
            hv.vm_create_body_from_config(&uuid, &config, disk_paths.clone()),
            expected_json
        );

        // Specify a mac address for the tap device.
        config.network_devices = vec![NetworkDevice::Tap(TapNetDevice {
            name: "tapvm01".to_string(),
            netns: None,
            mac: Some(MacAddress::try_from("50:52:54:43:4c:30").unwrap()),
        })];
        expected_json["net"][0]["mac"] = "50:52:54:43:4c:30".into();
        assert_eq!(
            hv.vm_create_body_from_config(&uuid, &config, disk_paths.clone()),
            expected_json
        );
        config.vsock = true;
        let path = hv.vmm_runtime_directory(&uuid).join(VSOCK_SOCKET_FILE);
        expected_json["vsock"] = json!({"cid": 3, "socket": path.to_string_lossy()});
        assert_eq!(
            hv.vm_create_body_from_config(&uuid, &config, disk_paths.clone()),
            expected_json
        );
    }

    #[test]
    fn test_vm_config_diff() {
        // Check empty diff.
        let diff = LiveVmUpdateDelta::try_from(&vm_config(), &vm_config()).unwrap();
        assert_eq!(LiveVmUpdateDelta::default(), diff);

        // Check a diff with many changes.
        let old_net_devs = vec![
            NetworkDevice::Tap(TapNetDevice {
                name: "tapvm02".to_string(),
                ..Default::default()
            }),
            NetworkDevice::Tap(TapNetDevice {
                name: "tapvm03".to_string(),
                ..Default::default()
            }),
        ];
        let old_config = VmConfig {
            vcpu: 3,
            vcpu_kvm_hyperv: true,
            memory_mb: 8000,
            block_devices: vec![
                Uuid::parse_str("00000000-0000-0000-0000-000000000002").unwrap(),
                Uuid::parse_str("00000000-0000-0000-0000-000000000003").unwrap(),
            ],
            network_devices: old_net_devs.clone(),
            target_state: TargetVmStatus::Running,
            pci_devices: vec![
                PciDevice {
                    path: "/foo/bar".into(),
                },
                PciDevice {
                    path: "/foo/baz".into(),
                },
            ],
            vsock: false,
            virtiofs: vec![
                // Same host_path, different tag
                Virtiofs {
                    host_path: PathBuf::from("/tmp/virtiofs1"),
                    tag: String::from("tag-old"),
                    num_queues: 2,
                    queue_size: 1024,
                    ..Default::default()
                },
            ],
            ..Default::default()
        };

        let diff = LiveVmUpdateDelta::try_from(&old_config, &vm_config()).unwrap();
        let expected = LiveVmUpdateDelta {
            detach_net_devs: old_net_devs,
            attach_net_devs: vec![NetworkDevice::Tap(TapNetDevice {
                name: "tapvm01".to_string(),
                ..Default::default()
            })],
            detach_volumes: vec![Uuid::parse_str("00000000-0000-0000-0000-000000000003").unwrap()],
            attach_volumes: vec![Uuid::parse_str("00000000-0000-0000-0000-000000000001").unwrap()],
            detach_pci_devs: vec![
                PciDevice {
                    path: "/foo/bar".into(),
                },
                PciDevice {
                    path: "/foo/baz".into(),
                },
            ],
            attach_pci_devs: vec![PciDevice {
                path: "/sys/bus/pci/devices/0000:03:00.0/".into(),
            }],
            new_vcpu_and_ram_mib: Some((1, 4096)),
            new_vsock_state: None,
            attach_fs_devs: vec![
                Virtiofs {
                    host_path: PathBuf::from("/tmp/virtiofs1"),
                    tag: String::from("tag1"),
                    num_queues: 1,
                    queue_size: 1024,
                    ..Default::default()
                },
                Virtiofs {
                    host_path: PathBuf::from("/tmp/virtiofs42"),
                    tag: String::from("tag42"),
                    num_queues: 1,
                    queue_size: 1024,
                    ..Default::default()
                },
            ],
            detach_fs_devs: vec![Virtiofs {
                host_path: PathBuf::from("/tmp/virtiofs1"),
                tag: String::from("tag-old"),
                num_queues: 2,
                queue_size: 1024,
                ..Default::default()
            }],
        };
        assert_eq!(expected, diff);

        let other_config = VmConfig {
            vcpu: 2,
            ..vm_config()
        };
        let diff = LiveVmUpdateDelta::try_from(&vm_config(), &other_config);
        assert!(diff.is_err());

        let other_config = VmConfig {
            memory_mb: 9000,
            ..vm_config()
        };
        let diff = LiveVmUpdateDelta::try_from(&vm_config(), &other_config);
        assert!(diff.is_err());

        let other_config = VmConfig {
            virtiofs: vec![
                // Same tag, different host_path
                Virtiofs {
                    host_path: PathBuf::from("/tmp/virtiofs-new"),
                    tag: String::from("tag1"),
                    num_queues: 1,
                    queue_size: 1024,
                    ..Default::default()
                },
            ],
            ..vm_config()
        };
        let diff = LiveVmUpdateDelta::try_from(&vm_config(), &other_config);
        assert!(diff.is_err());
    }

    #[test]
    fn test_vm_config_diff_to_chv_api_instructions() {
        let (vol_manager, _) = volumes::test::temp_vol_manager_with_dummy_vols();
        let hv_config = CloudHypervisorConfig {
            kernel_firmware: "./hypervisor-fw".into(),
            ..Default::default()
        };

        let hv = CloudHypervisor::new(&hv_config, vol_manager);

        let empty_chv_info = chv_api_types::VmInfo {
            config: chv_api_types::Config {
                cpus: chv_api_types::Cpus {
                    boot_vcpus: 1,
                    kvm_hyperv: false,
                },
                memory: chv_api_types::Memory { size: 0 },
                disks: vec![],
                net: vec![],
                devices: vec![],
                vsock: None,
                fs: vec![],
            },
            state: chv_api_types::State::Running,
        };

        let uuid = Uuid::nil();

        // Test adding network devices.
        // See https://github.com/cloud-hypervisor/cloud-hypervisor/blob/stable/v51.x/vmm/src/api/openapi/cloud-hypervisor.yaml#L302.
        let net_devs = vec![
            NetworkDevice::Tap(TapNetDevice {
                name: "tapvm01".to_string(),
                ..Default::default()
            }),
            NetworkDevice::Tap(TapNetDevice {
                name: "tapvm02".to_string(),
                mac: Some(MacAddress::try_from("50:52:54:43:4c:30").unwrap()),
                ..Default::default()
            }),
        ];
        let diff = LiveVmUpdateDelta {
            attach_net_devs: net_devs.clone(),
            ..Default::default()
        };
        let instr = diff
            .to_vmm_request_parts(&empty_chv_info, &uuid, &hv)
            .unwrap();
        let expected_instr = vec![
            CloudHypervisorInstruction {
                endpoint: "vm.add-net",
                body: json!({ "tap": "tapvm01" }),
            },
            CloudHypervisorInstruction {
                endpoint: "vm.add-net",
                body: json!({ "tap": "tapvm02", "mac": "50:52:54:43:4c:30" }),
            },
        ];
        assert_eq!(instr, expected_instr);

        // Test adding volumes.
        // See https://github.com/cloud-hypervisor/cloud-hypervisor/blob/stable/v51.x/vmm/src/api/openapi/cloud-hypervisor.yaml#L236.
        let uuid5 = Uuid::parse_str("00000000-0000-0000-0000-000000000005").unwrap();
        let uuid7 = Uuid::parse_str("00000000-0000-0000-0000-000000000007").unwrap();
        let uuid8 = Uuid::parse_str("00000000-0000-0000-0000-000000000008").unwrap();
        let diff = LiveVmUpdateDelta {
            attach_volumes: vec![uuid5, uuid7, uuid8],
            ..Default::default()
        };
        let instr = diff.into_instructions(&hv, &empty_chv_info, &uuid).unwrap();
        let expected_instr = vec![
            UpdateInstruction::CloudHypervisor(CloudHypervisorInstruction {
                endpoint: "vm.add-disk",
                body: json!({ "path": &hv.volume_manager.get_volume_file_path(&uuid5), "readonly": false, "image_type": "Raw" }),
            }),
            UpdateInstruction::CloudHypervisor(CloudHypervisorInstruction {
                endpoint: "vm.add-disk",
                body: json!({ "path": &hv.volume_manager.get_volume_file_path(&uuid7), "readonly": false, "image_type": "Qcow2" }),
            }),
            UpdateInstruction::CloudHypervisor(CloudHypervisorInstruction {
                endpoint: "vm.add-disk",
                body: json!({ "path": &hv.volume_manager.get_volume_file_path(&uuid8), "readonly": false, "image_type": "Vhdx" }),
            }),
        ];
        assert_eq!(instr, expected_instr);

        // Test adding PCI devices.
        // See https://github.com/cloud-hypervisor/cloud-hypervisor/blob/stable/v51.x/vmm/src/api/openapi/cloud-hypervisor.yaml#L198.
        let pci_devices = vec![
            PciDevice {
                path: "/blubb".into(),
            },
            PciDevice {
                path: "/beep".into(),
            },
        ];
        let diff = LiveVmUpdateDelta {
            attach_pci_devs: pci_devices.clone(),
            ..Default::default()
        };
        let instr = diff.into_instructions(&hv, &empty_chv_info, &uuid).unwrap();
        let expected_instr = vec![
            UpdateInstruction::CloudHypervisor(CloudHypervisorInstruction {
                endpoint: "vm.add-device",
                body: json!({ "path": "/blubb"}),
            }),
            UpdateInstruction::CloudHypervisor(CloudHypervisorInstruction {
                endpoint: "vm.add-device",
                body: json!({ "path": "/beep"}),
            }),
        ];
        assert_eq!(instr, expected_instr);

        // Test update of vCPUs or RAM.
        // See https://github.com/cloud-hypervisor/cloud-hypervisor/blob/stable/v51.x/vmm/src/api/openapi/cloud-hypervisor.yaml#L148.
        let diff = LiveVmUpdateDelta {
            new_vcpu_and_ram_mib: Some((42, 4048)),
            ..Default::default()
        };
        let instr = diff.into_instructions(&hv, &empty_chv_info, &uuid).unwrap();
        let expected_instr = vec![UpdateInstruction::CloudHypervisor(
            CloudHypervisorInstruction {
                endpoint: "vm.resize",
                body: json!({ "desired_vcpus": 42, "desired_ram": 4048_u64 * 1024 * 1024 }),
            },
        )];
        assert_eq!(instr, expected_instr);

        // Test adding virtiofs devices.
        let fs = Virtiofs {
            host_path: PathBuf::from("/tmp/test"),
            tag: "testTag".to_string(),
            num_queues: 1,
            queue_size: 1024,
            ..Default::default()
        };
        let diff = LiveVmUpdateDelta {
            attach_fs_devs: vec![fs.clone()],
            ..Default::default()
        };
        let instr = diff.into_instructions(&hv, &empty_chv_info, &uuid).unwrap();
        let expected_instr = vec![
            UpdateInstruction::VirtiofsdStart(fs.clone()),
            UpdateInstruction::CloudHypervisor(CloudHypervisorInstruction {
                endpoint: "vm.add-fs",
                body: json!({"num_queues": 1, "queue_size": 1024, "socket": "/run/compute-api/vms/00000000-0000-0000-0000-000000000000/testTag-virtiofs.sock", "tag": "testTag"}),
            }),
        ];
        assert_eq!(instr, expected_instr);

        // Test removal of networks, volumes and virtiofs.
        // See https://github.com/cloud-hypervisor/cloud-hypervisor/blob/stable/v51.x/vmm/src/api/openapi/cloud-hypervisor.yaml#L220.
        let diff = LiveVmUpdateDelta {
            detach_volumes: vec![uuid5, uuid7],
            detach_net_devs: vec![NetworkDevice::Tap(TapNetDevice {
                name: "tapvm01".to_string(),
                ..Default::default()
            })],
            detach_pci_devs: pci_devices,
            detach_fs_devs: vec![fs.clone()],
            ..Default::default()
        };

        let instr = diff
            .into_instructions(&hv, &chv_api_types::test::chv_vm_info(), &uuid)
            .unwrap();
        let expected_instr = vec![
            UpdateInstruction::CloudHypervisor(CloudHypervisorInstruction {
                endpoint: "vm.remove-device",
                body: json!({ "id": "_net33" }),
            }),
            UpdateInstruction::CloudHypervisor(CloudHypervisorInstruction {
                endpoint: "vm.remove-device",
                body: json!({ "id": "_disk42" }),
            }),
            UpdateInstruction::CloudHypervisor(CloudHypervisorInstruction {
                endpoint: "vm.remove-device",
                body: json!({ "id": "_disk84" }),
            }),
            UpdateInstruction::CloudHypervisor(CloudHypervisorInstruction {
                endpoint: "vm.remove-device",
                body: json!({ "id": "_device9001" }),
            }),
            UpdateInstruction::CloudHypervisor(CloudHypervisorInstruction {
                endpoint: "vm.remove-device",
                body: json!({ "id": "_device9002" }),
            }),
            UpdateInstruction::CloudHypervisor(CloudHypervisorInstruction {
                endpoint: "vm.remove-device",
                body: json!({ "id": "_fs42" }),
            }),
        ];
        assert_eq!(instr, expected_instr);

        let diff = LiveVmUpdateDelta {
            new_vsock_state: Some(true),
            ..Default::default()
        };

        let instr = diff
            .to_vmm_request_parts(&chv_api_types::test::chv_vm_info(), &uuid, &hv)
            .unwrap();

        let path = hv.vmm_runtime_directory(&uuid).join(VSOCK_SOCKET_FILE);

        let expected_instr = vec![CloudHypervisorInstruction {
            endpoint: "vm.add-vsock",
            body: json!({"cid": 3, "socket": path.to_string_lossy()}),
        }];

        assert_eq!(instr, expected_instr);

        volumes::test::clean_up_temp_vol_files(hv.volume_manager);
    }
}
