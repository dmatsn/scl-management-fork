// SPDX-License-Identifier: EUPL-1.2
#![allow(dead_code)]

mod error;

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::sync::Mutex;
use tracing::log::{error, info, warn};
use uuid::Uuid;

use self::error::Result;
pub use self::error::VolumeManagerError;
use crate::dto::{LocalVolume, Volume, VolumeConfig, VolumeStatus, VolumeVmUsage};

/// File name where the user-provided cloud-init network content gets stored.
const NETWORK_CONFIG_FILE: &str = "network.yaml";
/// File name where the user-provided source URL of volumes gets stored.
const URL_FILE: &str = "url.txt";
/// File name where the user-provided cloud-init user data content gets stored.
const USER_DATA_FILE: &str = "user-data.yaml";
/// File name of the resulting volume.
const VOLUME_FILE: &str = "volume";

#[derive(Clone, Debug)]
pub struct VolumeManager {
    /// Where all volume data will be stored.
    root_dir: PathBuf,

    /// Mutex that guards all volume-related IO operations to keep the relation
    /// between volumes and VMs consistent.
    fs_lock: Arc<Mutex<()>>,
}

impl VolumeManager {
    pub fn new(root_dir: &Path) -> Self {
        Self {
            root_dir: root_dir.to_owned(),
            fs_lock: Arc::new(Mutex::new(())),
        }
    }

    /// Returns the directory path where the volume and related data is stored.
    ///
    /// Does not check if the path exists.
    pub fn get_volume_dir_path(&self, uuid: &Uuid) -> PathBuf {
        let uuid_path = PathBuf::from(uuid.to_string());
        self.root_dir.clone().join(uuid_path)
    }

    /// Returns the path where the volume file is located. Perfect for hypervisors.
    ///
    /// Does not check if the path exists.
    pub fn get_volume_file_path(&self, uuid: &Uuid) -> PathBuf {
        let uuid_path = PathBuf::from(uuid.to_string());
        self.root_dir.clone().join(uuid_path).join(VOLUME_FILE)
    }

    /// Returns a list of all volume identifiers.
    pub async fn get_volumes_uuid(&self) -> Result<Vec<Uuid>> {
        log::debug!("VolumeManager: Get volumes.");

        let mut uuids = vec![];
        let vols = get_volume_dirs(self.root_dir.as_path())?;
        for vol in vols {
            let dir_name = match vol.file_name() {
                Some(dir_name) => dir_name.to_string_lossy(),
                None => break, // Skip "..".
            };
            match Uuid::parse_str(&dir_name) {
                Ok(uuid) => uuids.push(uuid),
                Err(_) => {
                    // There could be unsupported files, but we don't want to fail because
                    // of that.
                    warn!(
                        "Encountered unexpected file while scanning for volumes: {}",
                        vol.to_string_lossy()
                    )
                }
            };
        }

        Ok(uuids)
    }

    /// Returns the [`Volume`] for the given [`Uuid`] or raises [`VolumeManagerError::VolumeDoesNotExist`]
    /// if the volumes does not exist.
    pub async fn get_volume(&self, uuid: &Uuid) -> Result<Volume> {
        log::debug!("VolumeManager: Get volume.");

        let vol_file = self.get_volume_file_path(uuid);
        let cfg = read_volume_config_from_fs(vol_file.as_path())?;

        let vm_usage = {
            let _guard = self.fs_lock.lock().await;
            match self.danger_get_volume_vm_usage(uuid)? {
                None => VolumeVmUsage::NotAssociated,
                Some(u) => VolumeVmUsage::UsedByVm(u),
            }
        };

        Ok(Volume {
            config: VolumeConfig::LocalVolume(cfg),
            status: VolumeStatus { vm_usage },
        })
    }

    /// Deletes the [`Volume`] for the given [`Uuid`] or raises [`VolumeManagerError::VolumeDoesNotExist`]
    /// if the volumes does not exist.
    pub async fn delete_volume(&self, uuid: &Uuid) -> Result<()> {
        log::debug!("VolumeManager: Delete volume.");

        let vol_dir = self.get_volume_dir_path(uuid);
        let _guard = self.fs_lock.lock().await;
        match self.danger_get_volume_vm_usage(uuid)? {
            None => fs::remove_dir_all(vol_dir.as_path()).map_err(VolumeManagerError::Io),
            Some(_p) => Err(VolumeManagerError::VolumeIsBusy),
        }
    }

    /// Create the [`Volume`] for the given [`Uuid`]. Raises [`VolumeManagerError::UpdateDenied`]
    /// if a volume for the same UUID already exists.
    pub async fn create_volume(&self, uuid: &Uuid, cfg: &VolumeConfig) -> Result<PathBuf> {
        log::debug!("VolumeManage: Create volume.");

        // Deny any updates to existing volumes.
        let vol_dir = self.get_volume_dir_path(uuid);
        if vol_dir.exists() {
            return Err(VolumeManagerError::UpdateDenied);
        }

        let _guard = self.fs_lock.lock().await;
        match cfg {
            VolumeConfig::VolumePath(_p) => {
                error!("SCL-style Volume paths are currently not supported!");
                Err(VolumeManagerError::Unsupported)
            }
            VolumeConfig::LocalVolume(l) => create_volume(vol_dir.as_path(), l).await,
        }
    }

    /// Mark volumes as free / not used by VMs.
    pub async fn free_volumes(&self, uuids: &[Uuid]) -> Result<()> {
        let _guard = self.fs_lock.lock().await;

        for volume_uuid in uuids {
            self.danger_set_volume_vm_usage(volume_uuid, None)?;
        }

        Ok(())
    }

    /// Reserve all volumes for the specified VM.
    ///
    /// A symlink pointing to `vm_dir` will be created to persist the reservation.
    ///
    /// Fails if:
    ///
    /// - the volume does not exist, or
    /// - the volume is used by a different VM.
    pub async fn reserve_volumes(
        &self,
        vm_uuid: &Uuid,
        vm_dir: &Path,
        vol_uuids: &[Uuid],
    ) -> Result<()> {
        let _guard = self.fs_lock.lock().await;

        // Check that all volumes must point to this VM or to no VM.
        for uuid in vol_uuids {
            if let Some(target_vm_uuid) = self.danger_get_volume_vm_usage(uuid)? {
                if target_vm_uuid != *vm_uuid {
                    // The volume is used by another VM. Abort!
                    return Err(VolumeManagerError::VolumeIsBusy);
                }
            }
        }

        for uuid in vol_uuids {
            self.danger_set_volume_vm_usage(uuid, Some(vm_dir))?;
        }

        Ok(())
    }

    /// Returns the UUID of the VM that uses the volume, if any.
    pub async fn get_volume_vm_usage(&self, uuid: &Uuid) -> Result<Option<Uuid>> {
        let _guard = self.fs_lock.lock().await;
        self.danger_get_volume_vm_usage(uuid)
    }

    /// Returns the UUID of the VM that uses the volume, if any.
    ///
    /// Danger: This function does not lock the file system.
    fn danger_get_volume_vm_usage(&self, uuid: &Uuid) -> Result<Option<Uuid>> {
        let vol_dir = self.get_volume_dir_path(uuid);
        if !vol_dir.exists() {
            return Err(VolumeManagerError::VolumeDoesNotExist);
        }

        let symlink_path = vol_dir.join("used_by_vm");
        if !symlink_path.exists() {
            Ok(None)
        } else {
            let target = fs::read_link(symlink_path)?;
            let target_dir_name = match target.file_name() {
                Some(t) => t.to_string_lossy(),
                None => return Err(VolumeManagerError::ApplicationError),
            };
            let uuid = Uuid::parse_str(&target_dir_name)?;
            Ok(Some(uuid))
        }
    }

    /// Updates the association of a Volume to a VM. Idempotent.
    ///
    /// Danger: This function does not lock the file system.
    fn danger_set_volume_vm_usage(
        &self,
        volume_uuid: &Uuid,
        target_path: Option<&Path>,
    ) -> Result<()> {
        let symlink_path = self.get_volume_dir_path(volume_uuid).join("used_by_vm");
        match (symlink_path.exists(), target_path) {
            (false, None) => (),
            (true, None) => fs::remove_file(symlink_path)?,
            (false, Some(p)) => {
                std::os::unix::fs::symlink(p, symlink_path)?;
            }
            (true, Some(new_target)) => {
                // Check current target against new target to enable idempotency.
                let current_target = fs::read_link(symlink_path)?;
                if new_target == current_target {
                    // The symlink already points to the VM, nothing to do.
                } else {
                    error!("Application error: rebinding symlinks like that is not permitted!");
                    return Err(VolumeManagerError::ApplicationError);
                }
            }
        };
        Ok(())
    }
}

/// Returns all file paths stored under the provided `volumes_root` [`Path`].
fn get_volume_dirs(volumes_root: &Path) -> Result<Vec<PathBuf>> {
    let mut vols = vec![];
    let directory = match fs::read_dir(volumes_root) {
        Ok(dir) => dir,
        Err(_) => return Ok(vols),
    };

    for file in directory {
        let vol_dir = file?.path();
        vols.push(vol_dir);
    }

    Ok(vols)
}

/// Returns the [`LocalVolume`] of the provided `vol_path` [`Path`].
fn read_volume_config_from_fs(vol_path: &Path) -> Result<LocalVolume> {
    if !vol_path.exists() {
        return Err(VolumeManagerError::VolumeDoesNotExist);
    }

    let vol_dir = {
        use std::io::{Error, ErrorKind};
        vol_path.parent().ok_or(VolumeManagerError::Io(Error::new(
            ErrorKind::NotFound,
            "Volume directory does not exist.",
        )))?
    };

    // Determine the size of the data carrier and convert to MiB.
    let size_mib = bytes_to_mib(fs::metadata(vol_path)?.len());
    log::debug!("Volume size: {}", size_mib);

    // Determine the variant of the volume by checking if:
    // a) URL_FILE file exists -> LocalVolume::RemoteImage
    // b) USER_DATA_FILE && NETWORK_CONFIG_FILE files exists -> LocalVolume::CloudInit
    // c) no meta file exists -> LocalVolume::Empty
    let volume = {
        let url_path = vol_dir.join(URL_FILE);
        let user_data_path = vol_dir.join(USER_DATA_FILE);
        let network_config_path = vol_dir.join(NETWORK_CONFIG_FILE);

        if url_path.exists() {
            log::debug!("{} exists -> LocalVolume::RemoteImage", URL_FILE);
            LocalVolume::RemoteImage {
                size_mib,
                url: fs::read_to_string(url_path)?,
            }
        } else if user_data_path.exists() && network_config_path.exists() {
            log::debug!(
                "{} && {} exist -> LocalVolume::CloudInit",
                USER_DATA_FILE,
                NETWORK_CONFIG_FILE
            );

            use serde_json::Value;
            let user_data_file = File::open(user_data_path)?;
            let user_data: Value = serde_yaml::from_reader(user_data_file).unwrap_or(Value::Null);

            let network_config_file = File::open(network_config_path)?;
            let network_config: Value =
                serde_yaml::from_reader(network_config_file).unwrap_or(Value::Null);

            let cloud_init_config = serde_json::json!({
                "user-data": user_data,
                "network": network_config
            });

            LocalVolume::CloudInit(cloud_init_config)
        } else {
            log::debug!("No meta file exists -> LocalVolume::Empty");
            LocalVolume::Empty(size_mib)
        }
    };

    Ok(volume)
}

/// Creates a new [`LocalVolume`] on the disk and returns the [`PathBuf`] where it is stored.
async fn create_volume(vol_dir: &Path, volume: &LocalVolume) -> Result<PathBuf> {
    fs::create_dir_all(vol_dir)?;

    use LocalVolume::*;
    match volume {
        Empty(size_mib) => create_empty_volume(vol_dir, *size_mib),
        RemoteImage { size_mib, url } => {
            create_volume_from_remote_image(vol_dir, *size_mib, url).await
        }
        CloudInit(config) => create_volume_from_cloud_init(vol_dir, config),
    }
    .map_err(|e| {
        log::warn!("Local volume creation failed, cleaning up directory: {}", e);
        if let Err(io_e) = fs::remove_dir_all(vol_dir).map_err(VolumeManagerError::Io) {
            io_e
        } else {
            e
        }
    })
}

/// Conversion from Bytes to MebiBytes.
fn bytes_to_mib(bytes: u64) -> u64 {
    bytes / 1024 / 1024
}

/// Conversion from MebiBytes to Bytes.
fn mib_to_bytes(mib: u64) -> u64 {
    mib * 1024 * 1024
}

/// Sends a HEAD request to determine the size of the image file at the specified URL.
async fn fetch_image_size(client: &reqwest::Client, url: &str) -> Result<Option<u64>> {
    // Getting the content_length of a HEAD Responsealways returns Some(0).
    // To fix this, we need to read the value of the header directly.
    // https://github.com/seanmonstar/reqwest/issues/843
    Ok(client
        .head(url)
        .send()
        .await?
        .error_for_status()?
        .headers()
        .get("content-length")
        .and_then(|cl| cl.to_str().ok())
        .and_then(|cl| cl.parse().ok()))
}

/// Downloads the image file from the provided URL.
async fn fetch_image(client: &reqwest::Client, url: &str) -> Result<reqwest::Response> {
    client
        .get(url)
        .send()
        .await
        .map_err(VolumeManagerError::Http)?
        .error_for_status()
        .map_err(VolumeManagerError::Http)
}

/// Allocate storage space for the file at [`Path`].
///
/// If the file does not exist, create it.
pub fn allocate(path: &Path, size_bytes: u64) -> Result<()> {
    Ok(fs::OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .open(path)?
        .set_len(size_bytes)?)
}

/// Resize file at [`Path`] to desired `size_bytes`.
//
// TODO: I would like to implement this without calling qemu-img
// https://users.rust-lang.org/t/rust-create-sparse-file/57276/4
// ```rs
// let mut file = File::create("sparse.rs").unwrap();
// file.seek(SeekFrom::Start(1140549487)).unwrap();
// file.write_all(&[0]).unwrap();
// ```
fn resize(path: &Path, size_bytes: u64) -> Result<std::process::ExitStatus> {
    // Mixing different types of arguments requires multiple chained calls to
    // `.arg()` and `.args()` because each can receive only a single type
    // implementing `AsRef<OsStr>`.
    let size_bytes = size_bytes.to_string();
    let mut cmd = std::process::Command::new("qemu-img");
    Ok(cmd
        .args(["resize", "-f", "raw"])
        .arg(path)
        .arg(size_bytes)
        .status()?)
}

/// Create an empty [`LocalVolume`] file with a desired `size_mib` at the specified `vol_dir`
/// [`Path`].
fn create_empty_volume(vol_dir: &Path, size_mib: u64) -> Result<PathBuf> {
    let vol_path = vol_dir.join("volume");
    let size_bytes = mib_to_bytes(size_mib);
    info!(
        "allocate {} bytes of empty disk space for {}",
        size_bytes,
        vol_path.to_string_lossy()
    );

    allocate(&vol_path, size_bytes)?;
    resize(&vol_path, size_bytes)?;

    Ok(vol_path)
}

/// Create a LocalVolume file with a desired `size_mib` at the specified `vol_dir` [`Path`] from
/// image data at `url`.
async fn create_volume_from_remote_image(
    vol_dir: &Path,
    size_mib: u64,
    url: &str,
) -> Result<PathBuf> {
    log::debug!("create_volume_from_remote_image");
    let size_in_bytes = mib_to_bytes(size_mib);
    // Write the URL of the remote image to a file to be able to reconstruct the local state of
    // the volume.
    fs::write(vol_dir.join(URL_FILE), url)?;

    let vol_path = vol_dir.join("volume");
    log::info!("fetch size of {}", url);

    let client = reqwest::Client::new();
    // Determine the remote image's size before fetching its data.
    let remote_image_size = fetch_image_size(&client, url)
        .await?
        .ok_or(VolumeManagerError::UncertainRemoteImageSize)?;

    // Ensure the volume can hold the entirety of the remote image.
    if remote_image_size > size_in_bytes {
        return Err(VolumeManagerError::RemoteImageExceedsVolumeSize);
    }

    log::info!(
        "allocate {} bytes of disk space for {}",
        size_in_bytes,
        vol_path.to_string_lossy()
    );

    allocate(&vol_path, size_in_bytes)?;

    log::info!("fetch image data from {}", url);
    let mut response = fetch_image(&client, url).await?;

    log::info!("write image data to {}", vol_path.to_string_lossy());
    let mut file = File::create(&vol_path)?;

    while let Some(bytes) = response.chunk().await? {
        file.write_all(bytes.as_ref())?;
    }

    log::info!(
        "resize {} to {} bytes",
        vol_path.to_string_lossy(),
        size_in_bytes
    );
    resize(&vol_path, size_in_bytes)?;

    Ok(vol_path)
}

/// Creates a cloud-init image.
///
/// The JSON configuration is converted to YAML, written to disk and the `cloud-loacalds` tool is
/// used to create the image.
fn create_volume_from_cloud_init(
    vol_dir: &Path,
    cloud_init_config: &serde_json::Value,
) -> Result<PathBuf> {
    use VolumeManagerError::CloudInit as CloudInitError;

    let vol_path = vol_dir.join("volume");

    if !cloud_init_config.is_object() {
        return Err(CloudInitError(format!(
            "cloud_init_config is not a JSON object: {}",
            cloud_init_config
        )));
    }

    // Transfrom JSON into YAML
    let config_yaml = serde_yaml::to_value(cloud_init_config)
        .map_err(|e| CloudInitError(format!("Failed to transform JSON to YAML: {}", e)))?;

    // Create USER_DATA_FILE_NAME file
    let user_data_path = vol_dir.join(USER_DATA_FILE);
    let mut user_data_file = File::create(&user_data_path)
        .map_err(|e| CloudInitError(format!("Failed to create {}: {}", USER_DATA_FILE, e)))?;
    if let Some(user_data) = config_yaml.get("user-data") {
        user_data_file
            .write_all(b"#cloud-config\n")
            .map_err(|e| CloudInitError(format!("Failed to write #cloud-config string: {}", e)))?;
        serde_yaml::to_writer(user_data_file, user_data).map_err(|e| {
            CloudInitError(format!("Failed to write {} YAML: {}", USER_DATA_FILE, e))
        })?;
    }

    // Create NETWORK_CONFIG_FILE file
    let network_path = vol_dir.join(NETWORK_CONFIG_FILE);
    let network_file = File::create(&network_path)
        .map_err(|e| CloudInitError(format!("Failed to create {}: {}", NETWORK_CONFIG_FILE, e)))?;
    if let Some(network_conf) = config_yaml.get("network") {
        serde_yaml::to_writer(network_file, network_conf)
            .map_err(|e| CloudInitError(format!("Failed to write network YAML: {}", e)))?;
    }

    // Generate cloud-init.iso
    let output = std::process::Command::new("cloud-localds")
        .args([
            "--network-config",
            &network_path.to_string_lossy(),
            &vol_path.to_string_lossy(),
            &user_data_path.to_string_lossy(),
        ])
        .output()
        .map_err(|e| CloudInitError(format!("Failed to execute cloud-localds: {}", e)))?;
    if !output.status.success() {
        Err(VolumeManagerError::CloudInit(format!(
            "cloud-localds exited with {}: {}",
            output.status,
            String::from_utf8_lossy(output.stderr.as_slice())
        )))
    } else {
        Ok(vol_path)
    }
}

#[cfg(test)]
mod test {

    use super::*;

    #[test]
    fn test_create_volume_from_cloud_init() {
        use std::fs;

        let cloud_init_config = serde_json::json!({
            "user-data": {
                "system_info": {
                    "default_user": {
                        "name": "scl",
                        "home": "/home/scl"
                    }
                },
                "password": "scl",
                "chpasswd": {
                    "expire": false
                },
                "ssh_pwauth": true
            }, "network": {
                "version": 2,
                "ethernets": {
                    "id0": {
                        "match": {
                            "name": "ens*"
                        },
                         "addresses": ["192.168.10.42/24"],
                         "gateway4": "192.168.10.1"
                    }
                }
            }
        });
        create_volume_from_cloud_init(Path::new("/tmp"), &cloud_init_config).unwrap();

        // Check if user-data.yaml file exist and is valid.
        let user_data_path = Path::new("/tmp/user-data.yaml");
        assert!(user_data_path.exists());
        let user_data: serde_yaml::Value = {
            let user_data_file = File::open(user_data_path).unwrap();
            serde_yaml::from_reader(user_data_file).unwrap()
        };
        assert_eq!(
            serde_json::to_value(user_data).unwrap(),
            cloud_init_config["user-data"]
        );

        // Check if network.yaml file exist and is valid.
        let network_path = Path::new("/tmp/network.yaml");
        assert!(network_path.exists());
        let network: serde_yaml::Value = {
            let network_file = File::open(network_path).unwrap();
            serde_yaml::from_reader(network_file).unwrap()
        };
        assert_eq!(
            serde_json::to_value(network).unwrap(),
            cloud_init_config["network"]
        );

        // Check if cloud-init.iso file exist.
        let cloud_init_path = Path::new("/tmp/volume");
        assert!(cloud_init_path.exists());

        // Clean up. Don't care if it fails.
        let _ = fs::remove_file(user_data_path);
        let _ = fs::remove_file(network_path);
        let _ = fs::remove_file(cloud_init_path);
    }
}
