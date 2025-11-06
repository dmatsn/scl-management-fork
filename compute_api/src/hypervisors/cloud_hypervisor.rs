// SPDX-License-Identifier: EUPL-1.2
use api_client::simple_api_full_command_and_response as simple_api_command;
use async_trait::async_trait;
use log::{error, info, warn};
use node_lib::manager_utils::{linux_networking::ip_netns, run_command};
use scl_lib::LogError;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use uuid::Uuid;

use crate::dto::{NetworkDevice, PciDevice, TapNetDevice, TargetVmStatus, Vm, VmConfig, VmStatus};
use crate::volumes::VolumeManager;

use super::{kill_with_timeout, spawn_detached_process, Hypervisor, HypervisorError, Result};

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
}

impl Default for CloudHypervisorConfig {
    fn default() -> Self {
        let current_dir = std::env::current_dir().unwrap();
        Self {
            runtime_dir: PathBuf::from("/run/compute-api/vms"),
            log_dir: PathBuf::from("/var/log/compute-api/vms"),
            data_dir: PathBuf::from("/var/lib/compute-api/vms"),
            kernel_firmware: current_dir.join("hypervisor-fw"),
        }
    }
}

/// Represents a Cloud Hypervisor instance and implements the [Hypervisor] for realworld
/// interaction.
#[derive(Debug, Clone)]
pub struct CloudHypervisor {
    /// Base directory where the run-time data such as PID and socket files of all VMMs are stored.
    runtime_dir: PathBuf,
    /// Base directory where the log output of all VMMs are stored.
    log_dir: PathBuf,
    /// Base directory where persistent data of all VMMs are stored.
    data_dir: PathBuf,
    // Path of the Cloud Hypervisor kernel firmware file.
    kernel_firmware: PathBuf,

    volume_manager: VolumeManager,
}

impl CloudHypervisor {
    /// Constructs and returns a [CloudHypervisor] object.
    pub fn new(chv_config: &CloudHypervisorConfig, volume_manager: VolumeManager) -> Self {
        Self {
            runtime_dir: chv_config.runtime_dir.clone(),
            log_dir: chv_config.log_dir.clone(),
            data_dir: chv_config.data_dir.clone(),
            kernel_firmware: chv_config.kernel_firmware.clone(),
            volume_manager,
        }
    }

    /// Returns the directory path where the UNIX socket to the VM is located.
    fn vmm_runtime_directory(&self, uuid: &Uuid) -> PathBuf {
        PathBuf::from(&self.runtime_dir).join(uuid.to_string())
    }

    /// Directory path where VMM related data is stored.
    fn vmm_data_directory(&self, uuid: &Uuid) -> PathBuf {
        PathBuf::from(&self.data_dir).join(uuid.to_string())
    }

    /// Returns the [`PathBuf`] of the VMM socket file.
    ///
    /// It is assumed that there is exactly one socket file in the corresponding directory. If
    /// there are several, the first one is returned.
    fn vmm_socket_path(&self, uuid: &Uuid) -> Result<Option<PathBuf>> {
        let dir = self.vmm_runtime_directory(uuid);
        if dir.exists() {
            for entry in
                (fs::read_dir(dir).map_err(|e| HypervisorError::Io(e.to_string()))?).flatten()
            {
                if entry.path().extension().and_then(|ext| ext.to_str()) == Some("sock") {
                    return Ok(Some(entry.path()));
                }
            }
        }

        // Directory does not exist or is empty.
        Ok(None)
    }

    /// Returns the process identifier of the VMM process.
    fn vmm_pid(&self, uuid: &Uuid) -> Result<Option<i32>> {
        self.vmm_socket_path(uuid)?
            .map(|path| {
                path.file_stem()
                    .ok_or_else(|| HypervisorError::Io("Invalid PID file name.".to_string()))?
                    .to_string_lossy()
                    .parse::<i32>()
                    .map_err(|e| {
                        HypervisorError::Parsing(format!(
                            "Failed to parse PID string into i32: {}",
                            e
                        ))
                    })
            })
            .transpose()
    }

    /// Returns the directory path where the logs for a VM are located.
    fn vmm_log_directory(&self, uuid: &Uuid) -> PathBuf {
        PathBuf::from(&self.log_dir).join(uuid.to_string())
    }

    /// Try to connect to the UNIX socket of the VM and return a [`UnixStream`].
    fn vmm_connect(&self, uuid: &Uuid) -> Result<UnixStream> {
        let path = self
            .vmm_socket_path(uuid)?
            .ok_or(HypervisorError::Io("Socket file does not exist".into()))?;
        UnixStream::connect(path)
            .map_err(|e| HypervisorError::Io(format!("Failed to connect to socket: {}.", e)))
    }

    /// Sends a ping message to the hypervisor to check for vitality.
    fn vmm_ping(&self, socket: &mut UnixStream) -> Result<()> {
        let resp = simple_api_command(socket, "GET", "vmm.ping", None)?;
        info!("GET: vmm.ping() => {:?}", resp);
        Ok(())
    }

    /// Returns the [PathBuf] of the VMM configuration file.
    fn vmm_config_path(&self, uuid: &Uuid) -> PathBuf {
        self.vmm_data_directory(uuid).join("chv-vmm-config.json")
    }

    /// Writes the Cloud Hypervisor VMM configuration JSON to a file.
    fn write_chv_vmm_config_file(&self, uuid: &Uuid, vmm_config: &serde_json::Value) -> Result<()> {
        serde_json::to_writer_pretty(
            fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .open(self.vmm_config_path(uuid))
                .map_err(|e| {
                    HypervisorError::Io(format!("Failed to open VMM configuration file: {}", e))
                })?,
            &vmm_config,
        )
        .map_err(|e| HypervisorError::Io(format!("Failed to write VMM configuration JSON: {}", e)))
    }

    /// Reads the Cloud Hypervisor VMM configuration JSON from file.
    fn read_chv_vmm_config_file(&self, uuid: &Uuid) -> Result<serde_json::Value> {
        serde_json::from_reader(fs::File::open(self.vmm_config_path(uuid)).map_err(|e| {
            HypervisorError::Io(format!("Failed to open VM configuration file: {}", e))
        })?)
        .map_err(|e| {
            HypervisorError::Parsing(format!("Failed to parse VM configuration JSON: {}", e))
        })
    }

    /// Translates an [VmConfig] object into a *Cloud Hypervisor VmConfig* JSON string.
    fn vm_create_body_from_config(
        &self,
        vm_config: &VmConfig,
        local_volumes: Vec<PathBuf>,
    ) -> serde_json::Value {
        let mut disks: Vec<serde_json::Value> = Vec::new();
        for vol in local_volumes {
            disks.push(serde_json::json!({ "path": &vol.to_string_lossy(), "readonly": false }))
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

        json!({
            "cpus": {
                "boot_vcpus": vm_config.vcpu,
                "max_vcpus": vm_config.vcpu,
                "kvm_hyperv": vm_config.vcpu_kvm_hyperv,
            },
            "memory": {
                // MiB -> Byte
                "size": (vm_config.memory_mb as u64) * 1048576,
            },
            "payload": {
                "kernel": &self.kernel_firmware,
                "cmdline": "console=ttyS0",
            },
            "disks": serde_json::json!(disks),
            // See local_l2_net_ctrl for IP range definitions
            "net": serde_json::json!(netdevs),
            // Enable the legacy serial console to get all kernel debug messages
            "console": { "mode": "Off" },
            "serial": { "mode": "Tty" },
            "devices": serde_json::json!(pcidevs),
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
        let socket_dir = &self.vmm_runtime_directory(uuid);
        let log_dir = &self.vmm_log_directory(uuid);

        // Check if the VMM is already up and running.
        if let Ok(mut socket) = self.vmm_connect(uuid) {
            if self.vmm_ping(&mut socket).is_ok() {
                warn!("Hypervisor is already running!");
                return Ok(());
            }
        }

        // Remove the socket from previous runs.
        let _ = fs::remove_dir_all(socket_dir);

        // Create the directory for the socket file.
        fs::create_dir_all(socket_dir).map_err(|e| {
            HypervisorError::Io(format!("Failed to create socket directory: {}", e))
        })?;

        let socket_dir_str = socket_dir.to_string_lossy();
        let log_dir_str = log_dir.to_string_lossy();

        let hv_socket_path = format!("{}/hv.socket", &socket_dir_str);
        // Determine netns if a TapNetDevice is specified.
        let netns = vm_config
            .network_devices
            .clone()
            .into_iter()
            .find_map(|dev| match dev {
                NetworkDevice::Tap(tap) => tap.netns,
            });
        let mut child = spawn_detached_process(
            "cloud-hypervisor",
            &["-v", "--api-socket", &hv_socket_path],
            netns.as_deref(),
            &log_dir_str,
        )?;

        // Wait a few seconds till the Cloud Hypervisor is ready.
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
            let _ = child.kill().log_err();
            let _ = fs::remove_dir_all(socket_dir).log_err();
            return Err(HypervisorError::Io("Failed to connect.".to_string()));
        }

        // Rename socket file to encode PID of the HV process.
        let pid_socket_path = format!("{}/{}.sock", &socket_dir_str, child.id());
        if let Err(e) = fs::rename(hv_socket_path, pid_socket_path) {
            let _ = child.kill().log_err();
            let _ = fs::remove_dir_all(socket_dir).log_err();
            return Err(HypervisorError::Io(format!(
                "Failed to rename socket file: {}",
                e
            )));
        }

        info!("Cloud Hypervisor started.");
        Ok(())
    }

    /// Stop the Cloud Hypervisor process.
    async fn vmm_stop(&self, uuid: &Uuid) -> Result<()> {
        let socket_dir = &self.vmm_runtime_directory(uuid);
        if let Some(pid) = self.vmm_pid(uuid)? {
            match self.vmm_connect(uuid) {
                // Connection established. Send shutdown request
                Ok(mut socket) => {
                    let resp = simple_api_command(&mut socket, "PUT", "vmm.shutdown", None);
                    info!("PUT: vmm.shutdown() => {:?}", resp);
                    // If the VMM returns a error kill the process by sending a signal
                    if resp.log_err().is_err() {
                        let _ = kill_with_timeout(pid, 1).log_err();
                    }
                }
                // Failed to connect to the VMM. Kill the process by sending a signal
                Err(e) => {
                    error!("Failed to connect to the Hypervisor: {}", e);
                    // Log error but do not return, so that in any case the directory is deleted.
                    let _ = kill_with_timeout(pid, 1).log_err();
                }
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
        let status = self.vm_status(uuid).await?;
        if status.status == VmStatus::Running {
            return Ok(());
        }

        // Make sure the network namespace exists.
        for net_dev in &vm_config.network_devices {
            if let NetworkDevice::Tap(TapNetDevice {
                netns: Some(netns), ..
            }) = net_dev
            {
                let _ = ip_netns::create_network_namespace_and_enable_lo(run_command, netns);
            }
        }

        // Start the VMM process.
        self.vmm_start(uuid, &vm_config)?;

        let mut socket = self.vmm_connect(uuid)?;

        // Create the VM if it does not exist.
        if simple_api_command(&mut socket, "GET", "vm.info", None).is_err() {
            let vmm_config = self.read_chv_vmm_config_file(uuid)?.to_string();
            let resp = simple_api_command(&mut socket, "PUT", "vm.create", Some(&vmm_config))?;
            info!("PUT: vm.create({}) => {:?}", vmm_config, resp);
        }

        // Start the VM.
        let resp = simple_api_command(&mut socket, "PUT", "vm.boot", None)?;
        info!("PUT: vm.boot() => {:?}", resp);
        Ok(())
    }

    async fn vm_create(&self, uuid: &Uuid, vm_config: &VmConfig) -> Result<()> {
        // The current logic does not support proper VM-updates, yet.
        if self.vm_config_path(uuid).exists() {
            return Err(HypervisorError::BadInputs(
                "VM updates are not permitted".to_string(),
            ));
        }

        if vm_config.block_devices.is_empty() {
            return Err(HypervisorError::BadInputs(
                "VM needs at least 1 volume".to_string(),
            ));
        }

        if vm_config.network_devices.is_empty() {
            return Err(HypervisorError::BadInputs(
                "VM needs at least 1 network device".to_string(),
            ));
        }

        // Create the VMM data directory.
        let vmm_data_dir = self.vmm_data_directory(uuid);
        fs::create_dir_all(&vmm_data_dir)
            .map_err(|e| HypervisorError::Io(format!("Failed to create data directory: {}", e)))?;

        // Reserve volumes.
        if let Err(e) = self
            .volume_manager
            .reserve_volumes(uuid, vmm_data_dir.as_path(), &vm_config.block_devices)
            .await
        {
            // One or more volumes do not exist or are used by another VM.
            // Delete VMM data directory before propagating the error.
            let _ = fs::remove_dir_all(self.vmm_data_directory(uuid)).log_err();
            return Err(e.into());
        }

        let volume_paths = vm_config
            .block_devices
            .iter()
            .map(|uuid| self.volume_manager.get_volume_file_path(uuid))
            .collect::<Vec<_>>();

        // Write the received SCL VM configuration to a file.
        self.write_vm_config_file(uuid, vm_config)?;

        // Generate the CHV VMM config and store it in a file.
        let vmm_config = self.vm_create_body_from_config(vm_config, volume_paths);
        self.write_chv_vmm_config_file(uuid, &vmm_config)?;

        // Start the VM if desired.
        if let TargetVmStatus::Running = vm_config.target_state {
            self.vm_start(uuid).await?;
        }

        Ok(())
    }

    async fn vm_delete(&self, uuid: &Uuid) -> Result<()> {
        let _ = self.read_vm_config_file(uuid)?;
        if let Ok(mut socket) = self.vmm_connect(uuid) {
            let resp = simple_api_command(&mut socket, "PUT", "vm.delete", None)?;
            info!("PUT: vm.delete() => {:?}", resp);
        }
        self.vmm_stop(uuid).await?;
        Ok(())
    }

    async fn vm_status(&self, uuid: &Uuid) -> Result<Vm> {
        // If the VM configuration cannot be read because the configuration file does not exist,
        // the VM does not exist either and an error is returned.
        let config = self.read_vm_config_file(uuid)?;

        let status = match self.vmm_connect(uuid) {
            // If it is possible to connect to the socket, the VMM process exists and the
            // status of the VM can be determined from the response of an info request.
            Ok(mut socket) => {
                let resp = simple_api_command(&mut socket, "GET", "vm.info", None)?
                    .ok_or_else(|| HypervisorError::Vmm("VM not found.".to_string()))?;

                info!("GET: vm.info() => {:?}", resp);

                let info: Value = serde_json::from_str(&resp).map_err(|e| {
                    HypervisorError::Parsing(format!("Failed to parse JSON string: {}", e))
                })?;

                match info["state"].as_str() {
                    // Maps the CHV state `Created` to Compute API `Stopped` because the is no `Created` state.
                    Some("Created") => VmStatus::Stopped,
                    Some("Paused") => VmStatus::Stopped,
                    Some("Running") => VmStatus::Running,
                    Some("Shutdown") => VmStatus::Stopped,
                    _ => return Err(HypervisorError::Parsing("Invalid local state".to_string())),
                }
            }
            // If the connection fails, the VMStatus is Stopped.
            Err(_) => VmStatus::Stopped,
        };

        Ok(Vm { status, config })
    }

    async fn vm_stop(&self, uuid: &Uuid) -> Result<()> {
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
        let resp = simple_api_command(&mut socket, "PUT", "vm.shutdown", None)?;
        info!("PUT: vm.shutdown() => {:?}", resp);
        Ok(())
    }

    async fn vm_graceful_shutdown(&self, uuid: &Uuid) -> Result<()> {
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
        let resp = simple_api_command(&mut socket, "PUT", "vm.power-button", None)?;
        info!("PUT: vm.power-button() => {:?}", resp);
        Ok(())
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
    fn test_cloud_hypervisor_socket_directroy() {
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
            .map(|u| hv.volume_manager.get_volume_file_path(u))
            .collect();

        let expected_vm_create_body = r#"
        {
            "console": {
                "mode": "Off"
            },
            "cpus": {
                "boot_vcpus": 1,
                "kvm_hyperv":true,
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
                    "readonly": false
                },
                {
                    "path": "/run/compute-api/volumes/00000000-0000-0000-0000-000000000002/volume",
                    "readonly": false
                }
            ],
            "memory": {
                "size": 4294967296
            },
            "net": [
                {
                    "tap": "tapvm01"
                }
            ],
            "payload": {
                "cmdline": "console=ttyS0",
                "kernel": "./hypervisor-fw"
            },
            "serial": {
                "mode": "Tty"
            }
        }
        "#;
        let mut expected_json: Value = serde_json::from_str(expected_vm_create_body).unwrap();
        assert_eq!(
            hv.vm_create_body_from_config(&config, disk_paths.clone()),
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
            hv.vm_create_body_from_config(&config, disk_paths.clone()),
            expected_json
        );
    }
}
