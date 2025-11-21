// SPDX-License-Identifier: GPL-2.0-only
use async_trait::async_trait;

use api_client::simple_api_full_command_and_response as simple_api_command;
use log::{error, info, warn};

use scl_lib::LogError;

use serde::{Deserialize, Serialize};

use serde_json::{json, Value};

use std::fs;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;

use uuid::Uuid;

use crate::dto::{BlockDevice, NetworkDevice, Vm, VmConfig, VmStatus};
use crate::volumes;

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
}

impl CloudHypervisor {
    /// Constructs and returns a [CloudHypervisor] object.
    pub fn new(
        runtime_dir: impl Into<PathBuf>,
        log_dir: impl Into<PathBuf>,
        data_dir: impl Into<PathBuf>,
        kernel_firmware: impl Into<PathBuf>,
    ) -> Self {
        Self {
            runtime_dir: runtime_dir.into(),
            log_dir: log_dir.into(),
            data_dir: data_dir.into(),
            kernel_firmware: kernel_firmware.into(),
        }
    }

    /// Constructs and returns a [CloudHypervisor] object from a [CloudHypervisorConfig].
    pub fn from_config(config: &CloudHypervisorConfig) -> Self {
        Self::new(
            &config.runtime_dir,
            &config.log_dir,
            &config.data_dir,
            &config.kernel_firmware,
        )
    }

    /// Returns the directory path where the UNIX socket to the VM is located.
    fn vmm_runtime_directory(&self, uuid: &Uuid) -> PathBuf {
        PathBuf::from(&self.runtime_dir).join(uuid.to_string())
    }

    /// Directory path where VMM related data is stored.
    fn vmm_data_directory(&self, uuid: &Uuid) -> PathBuf {
        PathBuf::from(&self.data_dir).join(uuid.to_string())
    }

    /// Returns the [PathBuf] of the VMM socket file.
    ///
    /// It is assumed that there is exactly one socket file in the corresponding directory. If
    /// there are several, the first one is returned.
    fn vmm_socket_path(&self, uuid: &Uuid) -> Result<PathBuf> {
        for entry in (fs::read_dir(self.vmm_runtime_directory(uuid))
            .map_err(|e| HypervisorError(e.to_string()))?)
        .flatten()
        {
            if entry.path().extension().and_then(|ext| ext.to_str()) == Some("sock") {
                return Ok(entry.path());
            }
        }
        Err(HypervisorError("Socket file does not exist.".to_string()))
    }

    /// Returns the process identifier of the VMM process.
    fn vmm_pid(&self, uuid: &Uuid) -> Result<i32> {
        self.vmm_socket_path(uuid)?
            .file_stem()
            .ok_or_else(|| HypervisorError("Invalid PID file name.".to_string()))?
            .to_string_lossy()
            .parse()
            .map_err(|e| HypervisorError(format!("Failed to parse PID string into i32: {}", e)))
    }

    /// Returns the directory path where the logs for a VM are located.
    fn vmm_log_directory(&self, uuid: &Uuid) -> PathBuf {
        PathBuf::from(&self.log_dir).join(uuid.to_string())
    }

    /// Returns the directory path where the volumes for a VM are located.
    fn vmm_volume_directory(&self, uuid: &Uuid) -> PathBuf {
        PathBuf::from(&self.data_dir).join(format!("{}/volumes", uuid))
    }

    /// Try to connect to the UNIX socket of the VM and  returns a [UnixStream].
    fn vmm_connect(&self, uuid: &Uuid) -> Result<UnixStream> {
        UnixStream::connect(self.vmm_socket_path(uuid)?)
            .map_err(|e| HypervisorError(format!("Failed to connect to socket: {}.", e)))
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
                    HypervisorError(format!("Failed to open VMM configuration file: {}", e))
                })?,
            &vmm_config,
        )
        .map_err(|e| HypervisorError(format!("Failed to write VMM configuration JSON: {}", e)))
    }

    /// Reads the Cloud Hypervisor VMM configuration JSON from file.
    fn read_chv_vmm_config_file(&self, uuid: &Uuid) -> Result<serde_json::Value> {
        serde_json::from_reader(
            fs::File::open(self.vmm_config_path(uuid)).map_err(|e| {
                HypervisorError(format!("Failed to open VM configuration file: {}", e))
            })?,
        )
        .map_err(|e| HypervisorError(format!("Failed to parse VM configuration JSON: {}", e)))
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
        for dev in &vm_config.block_devices {
            if let BlockDevice::VolumePath(path) = dev {
                disks.push(serde_json::json!({ "path": &path, "readonly": false }))
            }
        }

        let mut netdevs: Vec<serde_json::Value> = Vec::new();
        for NetworkDevice::Tap(tap) in &vm_config.network_devices {
            netdevs.push(serde_json::json!({ "tap": &tap.name }));
        }

        json!({
            "cpus": {
                "boot_vcpus": vm_config.vcpu,
                "max_vcpus": vm_config.vcpu,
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
        })
    }

    /// Returns the [PathBuf] of the ComputeAPI [VmConfig] file.
    fn vm_config_path(&self, uuid: &Uuid) -> PathBuf {
        self.vmm_data_directory(uuid)
            .join("compute-api-vm-config.json")
    }

    /// Reads the ComputeAPI [VmConfig] from a file.
    fn read_vm_config_file(&self, uuid: &Uuid) -> Result<VmConfig> {
        serde_json::from_reader(
            fs::File::open(self.vm_config_path(uuid)).map_err(|e| {
                HypervisorError(format!("Failed to open VM configuration file: {}", e))
            })?,
        )
        .map_err(|e| HypervisorError(format!("Failed to parse VM configuration JSON: {}", e)))
    }

    /// Writes the ComputeAPI [VmConfig] to a file.
    fn write_vm_config_file(&self, uuid: &Uuid, vm_config: &VmConfig) -> Result<()> {
        let compute_api_vm_config_file =
            fs::File::create(self.vm_config_path(uuid)).map_err(|e| {
                HypervisorError(format!("Failed to create VM configuration file: {}", e))
            })?;
        serde_json::to_writer_pretty(compute_api_vm_config_file, &vm_config).map_err(|e| {
            HypervisorError(format!(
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
        fs::create_dir_all(socket_dir)
            .map_err(|e| HypervisorError(format!("Failed to create socket directory: {}", e)))?;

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
            return Err(HypervisorError("Failed to connect.".to_string()));
        }

        // Rename socket file to encode PID of the HV process.
        let pid_socket_path = format!("{}/{}.sock", &socket_dir_str, child.id());
        if let Err(e) = fs::rename(hv_socket_path, pid_socket_path) {
            let _ = child.kill().log_err();
            let _ = fs::remove_dir_all(socket_dir).log_err();
            return Err(HypervisorError(format!(
                "Failed to rename socket file: {}",
                e
            )));
        }

        info!("Cloud Hypervisor started.");
        Ok(())
    }

    /// Stop the Cloud Hypervisor process.
    fn vmm_stop(&self, uuid: &Uuid) -> Result<()> {
        let socket_dir = &self.vmm_runtime_directory(uuid);

        match self.vmm_connect(uuid) {
            // Connection established. Send shutdown request
            Ok(mut socket) => {
                let resp = simple_api_command(&mut socket, "PUT", "vmm.shutdown", None);
                info!("PUT: vmm.shutdown() => {:?}", resp);
                // If the VMM returns a error kill the process by sending a signal
                if resp.log_err().is_err() {
                    let _ = kill_with_timeout(self.vmm_pid(uuid)?, 1).log_err();
                }
            }
            // Failed to connect to the VMM. Kill the process by sending a signal
            Err(e) => {
                error!("Failed to connect to the Hypervisor: {}", e);
                // Log error but do not return, so that in any case the directory is deleted.
                let _ = kill_with_timeout(self.vmm_pid(uuid)?, 1).log_err();
            }
        }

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
            Err(_) => return Ok(vms),
        };

        for file in directory {
            vms.push(
                file.map_err(|e| HypervisorError(format!("Not a DirEntry: {e}")))?
                    .file_name()
                    .to_string_lossy()
                    .parse()
                    .map_err(|e| HypervisorError(format!("Failed to parse UUID: {e}")))?,
            )
        }

        Ok(vms)
    }

    async fn vm_start(&self, uuid: &Uuid) -> Result<()> {
        // Start the VMM process
        self.vmm_start(uuid, &self.read_vm_config_file(uuid)?)?;

        let mut socket = self.vmm_connect(uuid)?;

        // Create the VM if it does not exist.
        if simple_api_command(&mut socket, "GET", "vm.info", None).is_err() {
            let vmm_config = self.read_chv_vmm_config_file(uuid)?.to_string();
            let resp = simple_api_command(&mut socket, "PUT", "vm.create", Some(&vmm_config))?;
            info!("PUT: vm.create({}) => {:?}", vmm_config, resp);
        }

        // Start the VM
        let resp = simple_api_command(&mut socket, "PUT", "vm.boot", None)?;
        info!("PUT: vm.boot() => {:?}", resp);
        Ok(())
    }

    async fn vm_create(&self, uuid: &Uuid, vm_config: &VmConfig) -> Result<()> {
        // Create the VMM data directory.
        fs::create_dir_all(self.vmm_data_directory(uuid))
            .map_err(|e| HypervisorError(format!("Failed to create data directory: {}", e)))?;

        // Write the received SCL VM configuration to a file.
        self.write_vm_config_file(uuid, vm_config)?;

        let vmm_config_path = self.vmm_config_path(uuid);
        // If the VMM configuration file exist, use the old configuration as the VM has already been created.
        if !vmm_config_path.exists() {
            // The VMM configuration file does not exist, so:
            //    1. Create volumes
            //    2. Generate the VMM configuration
            //    3. Write it to a file

            // Create LocalVolumes
            let vmm_volume_dir = self.vmm_volume_directory(uuid);
            let _ = fs::create_dir_all(&vmm_volume_dir);
            let mut local_volume_paths = Vec::new();
            for dev in &vm_config.block_devices {
                if let BlockDevice::LocalVolume(vol) = dev {
                    let vol_uuid = Uuid::new_v4();
                    let vol_dir = PathBuf::from(&vmm_volume_dir).join(vol_uuid.to_string());
                    let vol_path = volumes::create_volume(&vol_dir, vol)
                        .await
                        .map_err(|e| HypervisorError(e.to_string()))?;
                    local_volume_paths.push(vol_path);
                }
            }
            // Generate the CHV VMM config using the VM config and the local volumes.
            let vmm_config = self.vm_create_body_from_config(vm_config, local_volume_paths);
            // Writes the VMM configuration to a file in order to reuse it for restoring the VM.
            self.write_chv_vmm_config_file(uuid, &vmm_config)?;
        }

        Ok(())
    }

    async fn vm_delete(&self, uuid: &Uuid) -> Result<()> {
        let mut socket = self.vmm_connect(uuid)?;
        let resp = simple_api_command(&mut socket, "PUT", "vm.delete", None)?;
        info!("PUT: vm.delete() => {:?}", resp);
        self.vmm_stop(uuid)?;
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
                    .ok_or_else(|| HypervisorError("VM not found.".to_string()))?;

                info!("GET: vm.info() => {:?}", resp);

                let info: Value = serde_json::from_str(&resp)
                    .map_err(|e| HypervisorError(format!("Failed to parse JSON string: {}", e)))?;

                match info["state"].as_str() {
                    // Maps the CHV state `Created` to Compute API `Stopped` because the is no `Created` state.
                    Some("Created") => VmStatus::Stopped,
                    Some("Paused") => VmStatus::Stopped,
                    Some("Running") => VmStatus::Running,
                    Some("Shutdown") => VmStatus::Stopped,
                    _ => return Err(HypervisorError("Invalid local state".to_string())),
                }
            }
            // If the connection fails, the VMStatus is Stopped.
            Err(_) => VmStatus::Stopped,
        };

        Ok(Vm { status, config })
    }

    async fn vm_stop(&self, uuid: &Uuid) -> Result<()> {
        let mut socket = self.vmm_connect(uuid)?;
        let resp = simple_api_command(&mut socket, "PUT", "vm.shutdown", None)?;
        info!("PUT: vm.shutdown() => {:?}", resp);
        Ok(())
    }
}

#[cfg(test)]
mod test {

    use super::*;

    use crate::dto::TapNetDevice;

    fn vm_config() -> VmConfig {
        VmConfig {
            vcpu: 1,
            memory_mb: 4096,
            block_devices: vec![
                BlockDevice::VolumePath(PathBuf::from("./volumes/vol01")),
                BlockDevice::VolumePath(PathBuf::from("./volumes/cloud-init.iso")),
            ],
            network_devices: vec![NetworkDevice::Tap(TapNetDevice {
                name: "tapvm01".to_string(),
                netns: None,
            })],
        }
    }

    #[test]
    fn test_cloud_hypervisor_socket_directroy() {
        let config = CloudHypervisorConfig {
            runtime_dir: "/run/compute-api/vms".into(),
            ..Default::default()
        };
        let hv = CloudHypervisor::from_config(&config);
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
        let hv = CloudHypervisor::from_config(&hv_config);

        let vm_create_body = r#"{"console":{"mode":"Off"},"cpus":{"boot_vcpus":1,"max_vcpus":1},"disks":[{"path":"./volumes/vol01","readonly":false},{"path":"./volumes/cloud-init.iso","readonly":false}],"memory":{"size":4294967296},"net":[{"tap":"tapvm01"}],"payload":{"cmdline":"console=ttyS0","kernel":"./hypervisor-fw"},"serial":{"mode":"Tty"}}"#;

        assert_eq!(
            hv.vm_create_body_from_config(&vm_config(), vec![])
                .to_string(),
            vm_create_body
        );
    }
}
