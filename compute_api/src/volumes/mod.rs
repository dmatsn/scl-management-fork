// SPDX-License-Identifier: GPL-2.0-only
#![allow(dead_code)]

mod error;

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use tracing::log::info;

use crate::dto::LocalVolume;

use self::error::Result;
pub use self::error::VolumeManagerError;

const NETWORK_CONFIG_FILE: &str = "network.yaml";
const URL_FILE: &str = "url.txt";
const USER_DATA_FILE: &str = "user-data.yaml";
const VOLUME_FILE: &str = "volume";

/// Returns all [LocalVolume]s stored under the provided `volumes_root` [Path].
pub fn get_volumes(volumes_root: &Path) -> Result<Vec<(PathBuf, LocalVolume)>> {
    log::debug!("VolumeManager: Get volumes.");
    let mut vols = vec![];
    let directory = match fs::read_dir(volumes_root) {
        Ok(dir) => dir,
        Err(_) => return Ok(vols),
    };

    for file in directory {
        let vol_dir = file?.path();
        let vol = get_volume(&vol_dir)?;
        vols.push((vol_dir, vol));
    }

    Ok(vols)
}

/// Returns the [LocalVolume] of the provided `vol_path` [Path].
pub fn get_volume(vol_path: &Path) -> Result<LocalVolume> {
    log::debug!("VolumeManager: Get volume.");

    let vol_dir = {
        use std::io::{Error, ErrorKind};
        if !vol_path.exists() {
            Err(VolumeManagerError::Io(Error::new(
                ErrorKind::NotFound,
                "Volume does not exist.",
            )))?;
        }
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

/// Creates a new [LocalVolume] physically and returns the [PathBuf] where it is stored.
pub async fn create_volume(vol_dir: &Path, volume: &LocalVolume) -> Result<PathBuf> {
    log::debug!("VolumeManage: Create volume.");
    fs::create_dir_all(vol_dir)?;

    use LocalVolume::*;
    match volume {
        Empty(size_mib) => create_empty_volume(vol_dir, *size_mib),
        RemoteImage { size_mib, url } => {
            create_volume_from_remote_image(vol_dir, *size_mib, url).await
        }
        CloudInit(config) => create_volume_from_cloud_init(vol_dir, config),
    }
}

/// Deletes the [LocalVolume] and all it's metadata of the provided [Path].
pub fn delete_volume(vol_dir: &Path) -> Result<()> {
    log::debug!("VolumeManager: Delete volume.");
    Ok(fs::remove_dir_all(vol_dir)?)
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

/// Allocate storage space for the file at [Path].
///
/// If the file does not exist, create it.
fn allocate(path: &Path, size_bytes: u64) -> Result<()> {
    Ok(fs::OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .open(path)?
        .set_len(size_bytes)?)
}

/// Resize file at [Path] to desired `size_bytes`.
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

/// Create an empty [LocalVolume] file with a desired `size_mib] at the specified `vol_dir`
/// [Path].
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

/// Create a LocalVolume file with a desired `size_mib` at the specified `vol_dir` [Path] from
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
pub fn create_volume_from_cloud_init(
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
    let _cmd = std::process::Command::new("cloud-localds")
        .args([
            "--network-config",
            &network_path.to_string_lossy(),
            &vol_path.to_string_lossy(),
            &user_data_path.to_string_lossy(),
        ])
        .output()
        .map_err(|e| CloudInitError(format!("Failed to execute `cloud-localds`: {}", e)))?;

    Ok(vol_path)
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
