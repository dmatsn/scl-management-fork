// SPDX-License-Identifier: GPL-2.0-only
use scl_lib::api_objects::{FinalizerId, Url, Volume, VolumeStatus};
use scl_lib::client::{async_trait, SclClient, SclRequest};
use scl_lib::controller_utils::{ControllerBasicError, SclObjectController};

use std::fs::{create_dir_all, remove_file, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::convenience_traits::ConvenientFinalizers;
use crate::error::{Error, Result, UnexpectedState};
use crate::volume_helpers::id;

// Scale factor for "Mebi-" prefix (e.g. Mebibytes).
const MEBI_SCALE: u64 = 1024 * 1024;

/// Convert MiB (Mebibytes) to bytes.
fn mib_to_bytes(mib: u64) -> u64 {
    mib * MEBI_SCALE
}

/// Represents a client that can fetch the size and data of a remote image identified by its URL.
#[async_trait]
pub trait RemoteImageClient {
    /// Fetch the size in bytes of remote image data at `url`.
    async fn fetch_size(&self, url: &Url) -> Result<Option<u64>>;

    // I am aware that `fetch_data()` leaks an implementation detail (the response type);
    // this is a compromise. I'd much rather have `fetch_data()` return a stream/an
    // iterable that generalizes response.chunk(). This is an async method on a
    // mutable object, however, and was too complex and time-consuming to be worth
    // the effort for me. Responses can likely be mocked with From<http::Response>.

    /// Fetch image data of a remote image from `url`.
    async fn fetch_data(&self, url: &Url) -> Result<reqwest::Response>;
}

#[async_trait]
impl RemoteImageClient for reqwest::Client {
    async fn fetch_size(&self, url: &Url) -> Result<Option<u64>> {
        // Getting the content_length of a HEAD Responsealways returns Some(0).
        // To fix this, we need to read the value of the header directly.
        // https://github.com/seanmonstar/reqwest/issues/843
        Ok(self
            .head(url.as_ref())
            .send()
            .await?
            .error_for_status()?
            .headers()
            .get("content-length")
            .and_then(|cl| cl.to_str().ok())
            .and_then(|cl| cl.parse().ok()))
    }

    async fn fetch_data(&self, url: &Url) -> crate::error::Result<reqwest::Response> {
        Ok(self.get(url.as_ref()).send().await?.error_for_status()?)
    }
}

/// Resize file at `path` to desired `size`.
pub fn resize(path: &Path, size_in_bytes: u64) -> Command {
    // Mixing different types of arguments requires multiple chained calls to
    // `.arg()` and `.args()` because each can receive only a single type
    // implementing `AsRef<OsStr>`.
    let size_in_bytes = size_in_bytes.to_string();
    let mut cmd = Command::new("qemu-img");
    cmd.args(["resize", "-f", "raw"])
        .arg(path)
        .arg(size_in_bytes);

    cmd
}

/// Allocate storage space for the file at `path`.
///
/// If the file does not exist, create it.
pub fn allocate(path: &Path, size_in_bytes: u64) -> Result<()> {
    let file = OpenOptions::new()
        .create(true)
        .truncate(true)
        .write(true)
        .open(path)?;
    file.set_len(size_in_bytes).map_err(Error::AllocationFailed)
}

/// Create an empty local image file for a volume.
///
/// Create an empty local image file with a desired size at the specified `path`.
fn create_empty(path: &Path, size_in_bytes: u64) -> Result<()> {
    log::info!(
        "allocate {} bytes of empty disk space for {}",
        size_in_bytes,
        path.to_string_lossy()
    );

    allocate(path, size_in_bytes)?;

    let mut cmd = resize(path, size_in_bytes);
    let status = cmd.status()?;
    if !status.success() {
        return Err(Error::ResizeFailed { status });
    }

    Ok(())
}

/// Create an image file at `path` with data from `url`.
///
/// Create a local image file with a desired size at the specified `path` from
/// image data at `url`.
async fn create_from_remote_image<C>(
    path: &Path,
    size_in_bytes: u64,
    url: &Url,
    image_client: &C,
) -> Result<()>
where
    C: RemoteImageClient,
{
    log::info!("fetch size of {}", url.as_ref());

    // Determine the remote image's size before fetching its data.
    let remote_image_size = image_client
        .fetch_size(url)
        .await?
        .ok_or(Error::UncertainRemoteImageSize)?;

    // Ensure the volume can hold the entirety of the remote image.
    if remote_image_size > size_in_bytes {
        return Err(Error::RemoteImageExceedsVolumeSize);
    }

    log::info!(
        "allocate {} bytes of disk space for {}",
        size_in_bytes,
        path.to_string_lossy()
    );

    allocate(path, size_in_bytes)?;

    log::info!("fetch image data from {}", url.as_ref());
    let mut response = image_client.fetch_data(url).await?;

    log::info!("write image data to {}", path.to_string_lossy());
    let mut file = File::create(path)?;
    while let Some(bytes) = response.chunk().await? {
        file.write_all(bytes.as_ref())?;
    }

    log::info!(
        "resize {} to {} bytes",
        path.to_string_lossy(),
        size_in_bytes
    );
    let mut cmd = resize(path, size_in_bytes);
    let status = cmd.status()?;
    if !status.success() {
        return Err(Error::ResizeFailed { status });
    }

    Ok(())
}

pub fn delete(path: &Path) -> Result<()> {
    remove_file(path)?;
    Ok(())
}

/// Represents an action to perform on local volume state.
#[derive(PartialEq, Eq, Debug)]
pub enum Action {
    /// Create the volume.
    Create(Content),
    /// Delete the volume.
    Delete,
    /// Report an unexpected state to the SCL API.
    Report(UnexpectedState),
    /// Do nothing.
    None,
    /// Wait until all dependent VMs have stopped.
    ///
    /// TODO: This represents temporary behavior and is not intended as a part of the
    /// storage controller. Remove this once the desired behavior is implemented
    /// elsewhere.
    WaitForVMsToStop,
}

#[derive(PartialEq, Eq, Debug)]
pub enum Content {
    Empty { size_in_bytes: u64 },
    FromRemote { source: Url, size_in_bytes: u64 },
}

#[derive(PartialEq, Eq, Debug)]
pub enum State {
    Present,
    Absent,
}

#[derive(PartialEq, Debug)]
enum TargetState {
    Present,
    Absent,
    DoNotCare,
}

/// Produce the actual state of a volume from filesystem information.
fn check_actual_state(local_path: &Path) -> State {
    if local_path.exists() {
        State::Present
    } else {
        State::Absent
    }
}

/// Produce the target state of a volume from a volume object.
fn check_target_state(volume: &Volume) -> TargetState {
    if volume.is_marked_for_deletion() {
        match volume.peek_finalizer() {
            Some(FinalizerId::CleanUpVolumeState) => TargetState::Absent,
            _ => TargetState::DoNotCare,
        }
    } else if volume.status == VolumeStatus::Pending {
        TargetState::Present
    } else {
        TargetState::DoNotCare
    }
}

/// Determine what to do for a given target and actual state.
fn plan_changes(volume: &Volume, actual_state: &State) -> Action {
    use State::*;

    // TODO: this represents temporary behavior and is not intended as a part of the
    // storage controller. Remove this once the desired behavior is implemented
    // elsewhere.
    if matches!(volume.peek_finalizer(), Some(FinalizerId::ForceRemoveVMs)) {
        return Action::WaitForVMsToStop;
    }

    if volume.status == VolumeStatus::Pending && *actual_state == Present {
        return Action::Report(UnexpectedState::PendingVolumeWithFile);
    }

    let target_state = check_target_state(volume);
    match (target_state, actual_state) {
        (_, Absent) if volume.status == VolumeStatus::Active => {
            Action::Report(UnexpectedState::ActiveVolumeWithoutFile)
        }
        (TargetState::Present, Absent) => {
            // Do not schedule another _Action::Create_ if the volume has failed
            // a previous state transition. The failure might be the result of an
            // unrecoverable error and a retry would not improve the situation.
            if matches!(volume.status, VolumeStatus::Failed(_)) {
                Action::None
            } else {
                let content = match volume.url {
                    Some(ref url) => Content::FromRemote {
                        source: url.clone(),
                        size_in_bytes: mib_to_bytes(volume.size_mib),
                    },
                    None => Content::Empty {
                        size_in_bytes: mib_to_bytes(volume.size_mib),
                    },
                };
                Action::Create(content)
            }
        }
        (TargetState::Absent, Present) => Action::Delete,
        (_, _) => Action::None,
    }
}

pub struct VolumeHandler<'c, I>
where
    I: RemoteImageClient,
{
    root: PathBuf,
    api_client: &'c SclClient,
    image_client: I,
}

impl<'c, I> VolumeHandler<'c, I>
where
    I: RemoteImageClient,
{
    pub fn new(root: PathBuf, api_client: &'c SclClient, image_client: I) -> Self {
        VolumeHandler {
            root,
            api_client,
            image_client,
        }
    }

    async fn synchronize(&self, volume: &mut Volume) -> Result<()> {
        let id = id(volume);
        let path = volume.file_path(&self.root);

        // path.parent() can never return None, as path is always
        // of format {volume_root}/{sc_name}/{vol_name}
        create_dir_all(path.parent().unwrap()).map_err(Error::Io)?;

        let actual_state = check_actual_state(&path);
        let action = plan_changes(volume, &actual_state);

        let mut updated_volume: Option<&Volume> = None;

        let result = match action {
            Action::None => {
                log::info!("volume state for {} is in sync, nothing to do", id);
                Ok(())
            }

            // do not take any other action; fail and report error to the SCL API
            Action::Report(state) => Err(state.into()),

            // TODO: `WaitForVMsToStop` reflects temporary behavior of the storage
            // controller and should be removed in the future. This was implemented
            // as a crutch to achieve processing of all volume finalizers and should
            // be implemented outside of the volume controller.
            // Remove this action once the intended behavior is implemented.
            Action::WaitForVMsToStop => {
                volume.pop_finalizer();
                updated_volume = Some(volume);
                Ok(())
            }

            Action::Create(Content::FromRemote {
                ref source,
                size_in_bytes,
            }) => {
                log::info!("create image file for volume {} from remote image", id);
                let result =
                    create_from_remote_image(&path, size_in_bytes, source, &self.image_client)
                        .await;
                if result.is_ok() {
                    volume.status = VolumeStatus::Active;
                    updated_volume = Some(volume);
                }
                result
            }

            Action::Create(Content::Empty { size_in_bytes }) => {
                log::info!("create empty image file for volume {}", id);
                let result = create_empty(&path, size_in_bytes);
                if result.is_ok() {
                    volume.status = VolumeStatus::Active;
                    updated_volume = Some(volume);
                }
                result
            }

            Action::Delete => {
                log::info!("delete image file for volume {}", id);
                let result = delete(&path);
                if result.is_ok() {
                    volume.pop_finalizer();
                    updated_volume = Some(volume);
                }
                result
            }
        };

        // Set the status on the API object to `Failed` if performing the action
        // resulted in an error.
        if let Err(ref error) = result {
            log::error!("synchronization failed: {}", error);
            volume.status = VolumeStatus::Failed(error.to_string());
            updated_volume = Some(volume);
        }

        // Do not send an update if no action was performed.
        if let Some(volume) = updated_volume {
            log::info!("update volume {} in SCL API", id);
            self.api_client
                .update(
                    &SclRequest::new()
                        .sc(volume.separation_context.as_str())
                        .obj_name(volume.metadata.name())
                        .body(volume),
                )
                .await?;
        }

        result
    }
}

#[async_trait]
impl<'c, I> SclObjectController<Volume> for VolumeHandler<'c, I>
where
    I: RemoteImageClient + Send + Sync,
{
    fn client(&self) -> &SclClient {
        self.api_client
    }

    async fn synchronize_all(&self) -> std::result::Result<(), ControllerBasicError> {
        for mut volume in self.api_client.list(&SclRequest::new()).await? {
            log::info!("synchronize state for volume {}", id(&volume));
            let result = self.synchronize(&mut volume).await;
            match result {
                Ok(_) => {
                    log::info!("synchronized state of volume {} successfully", id(&volume))
                }
                Err(ref error) => log::error!(
                    "failed to synchronize state of volume {}: {}",
                    id(&volume),
                    error
                ),
            };
        }

        Ok(())
    }
}

#[cfg(test)]
mod test {
    use scl_lib::api_objects::{DeletionMark, FinalizerId, MetaData, Url, Volume, VolumeStatus};

    use super::{plan_changes, Action, State::*, TargetState};
    use crate::{
        error::UnexpectedState,
        event_handler::{Content, MEBI_SCALE},
    };

    fn pending_empty_volume() -> Volume {
        Volume {
            separation_context: "sc".try_into().unwrap(),
            url: None,
            size_mib: 1024,
            status: VolumeStatus::Pending,
            metadata: MetaData {
                name: "vol".try_into().unwrap(),
                deletion_mark: None,
                resource_version: 1.try_into().unwrap(),
            },
        }
    }

    #[test]
    fn plan_changes_pending_empty_volume_with_file() {
        let volume = pending_empty_volume();
        // FIXME: pending volume with a file present should be an error
        let action = plan_changes(&volume, &Present);
        assert_eq!(
            action,
            Action::Report(UnexpectedState::PendingVolumeWithFile)
        );
    }

    fn deletable_volume() -> Volume {
        Volume {
            separation_context: "sc".try_into().unwrap(),
            url: None,
            size_mib: 1024,
            status: VolumeStatus::Active,
            metadata: MetaData {
                name: "vol".try_into().unwrap(),
                deletion_mark: Some(DeletionMark {
                    finalizers: vec![FinalizerId::CleanUpVolumeState].into(),
                }),
                resource_version: 1.try_into().unwrap(),
            },
        }
    }

    #[test]
    fn plan_changes_delete_volume_without_file() {
        let volume = deletable_volume();
        let action = plan_changes(&volume, &Absent);
        assert_eq!(
            action,
            Action::Report(UnexpectedState::ActiveVolumeWithoutFile)
        );
    }

    #[test]
    fn plan_changes_delete_volume_with_file() {
        let volume = deletable_volume();
        let action = plan_changes(&volume, &Present);
        assert_eq!(action, Action::Delete);
    }

    #[test]
    fn plan_changes_pending_empty_volume_without_file() {
        let volume = pending_empty_volume();
        let action = plan_changes(&volume, &Absent);
        assert_eq!(
            action,
            Action::Create(Content::Empty {
                size_in_bytes: volume.size_mib * MEBI_SCALE
            })
        );
    }

    #[test]
    fn plan_changes_do_not_care_with_file() {
        let volume = Volume {
            separation_context: "sc".try_into().unwrap(),
            url: None,
            size_mib: 1024,
            status: VolumeStatus::Active,
            metadata: MetaData {
                name: "vol".try_into().unwrap(),
                deletion_mark: Some(DeletionMark {
                    finalizers: vec![].into(),
                }),
                resource_version: 1.try_into().unwrap(),
            },
        };

        let action = plan_changes(&volume, &Present);
        assert_eq!(action, Action::None);
    }

    #[test]
    fn plan_changes_do_not_care_without_file() {
        let volume = Volume {
            separation_context: "sc".try_into().unwrap(),
            url: None,
            size_mib: 1024,
            status: VolumeStatus::Active,
            metadata: MetaData {
                name: "vol".try_into().unwrap(),
                deletion_mark: Some(DeletionMark {
                    finalizers: vec![].into(),
                }),
                resource_version: 1.try_into().unwrap(),
            },
        };

        let action = plan_changes(&volume, &Absent);
        assert_eq!(
            action,
            Action::Report(UnexpectedState::ActiveVolumeWithoutFile)
        );
    }

    #[test]
    fn plan_changes_pending_copied_volume_without_file() {
        let url: Url = "http://seven.example/images/default.img"
            .try_into()
            .unwrap();

        let volume = Volume {
            separation_context: "sc".try_into().unwrap(),
            url: Some(url.clone()),
            size_mib: 1024,
            status: VolumeStatus::Pending,
            metadata: MetaData {
                name: "vol".try_into().unwrap(),
                deletion_mark: None,
                resource_version: 1.try_into().unwrap(),
            },
        };

        let action = plan_changes(&volume, &Absent);
        assert_eq!(
            action,
            Action::Create(Content::FromRemote {
                source: url,
                size_in_bytes: volume.size_mib * MEBI_SCALE,
            })
        );
    }

    fn failed_volume() -> Volume {
        Volume {
            separation_context: "sc".try_into().unwrap(),
            url: None,
            size_mib: 1024,
            status: VolumeStatus::Failed("oh no, something went wrong".into()),
            metadata: MetaData {
                name: "vol".try_into().unwrap(),
                deletion_mark: None,
                resource_version: 1.try_into().unwrap(),
            },
        }
    }

    #[test]
    /// Volumes with a [VolumeStatus::Failed] should not result in an action
    /// to prevent (possibly infinite) retry loops after a failed action.
    fn plan_changes_failed_volume_without_file() {
        let vol = failed_volume();
        let action = plan_changes(&vol, &Absent);
        assert_eq!(action, Action::None);
    }

    #[test]
    /// Volumes with a [VolumeStatus::Failed] should not result in an action
    /// to prevent (possibly infinite) retry loops after a failed action.
    fn plan_changes_failed_volume_with_file() {
        let vol = failed_volume();
        let action = plan_changes(&vol, &Present);
        assert_eq!(action, Action::None);
    }

    #[test]
    // TODO: `WaitForVMsToStop` reflects temporary behavior of the storage
    // controller and should be removed in the future. This was implemented
    // as a crutch to achieve processing of all volume finalizers and should
    // be implemented outside of the volume controller.
    // Remove this test once the intended behavior is implemented.
    fn plan_changes_handle_remove_vm_finalizer() {
        let vol = Volume {
            separation_context: "sc".try_into().unwrap(),
            url: None,
            size_mib: 1024,
            status: VolumeStatus::Active,
            metadata: MetaData {
                name: "vol".try_into().unwrap(),
                deletion_mark: Some(DeletionMark {
                    finalizers: vec![FinalizerId::ForceRemoveVMs].into(),
                }),
                resource_version: 1.try_into().unwrap(),
            },
        };

        let action = plan_changes(&vol, &Absent);
        assert_eq!(action, Action::WaitForVMsToStop);
    }

    /// Test if `plan_changes()` behaves correctly if the volume is "active" but there's no image file
    #[test]
    fn plan_changes_active_volume_without_image_file() {
        let vol = Volume {
            separation_context: "sc".try_into().unwrap(),
            url: None,
            size_mib: 1024,
            status: VolumeStatus::Active,
            metadata: MetaData {
                name: "vol".try_into().unwrap(),
                deletion_mark: None,
                resource_version: 1.try_into().unwrap(),
            },
        };

        let action = plan_changes(&vol, &Absent);
        assert_eq!(
            action,
            Action::Report(UnexpectedState::ActiveVolumeWithoutFile)
        );
    }

    #[test]
    /// Keep a volume that has no deletion mark.
    fn check_target_state_no_deletion_mark() {
        use super::check_target_state;
        let volume = pending_empty_volume();
        assert_eq!(check_target_state(&volume), TargetState::Present);
    }

    #[test]
    /// Do not care if a volume is marked for deletion, but has no finalizers
    fn check_target_state_empty_finalizers() {
        use super::check_target_state;

        let volume = Volume {
            separation_context: "sc".try_into().unwrap(),
            url: None,
            size_mib: 1024,
            status: VolumeStatus::Pending,
            metadata: MetaData {
                name: "vol".try_into().unwrap(),
                deletion_mark: Some(DeletionMark {
                    finalizers: vec![].into(),
                }),
                resource_version: 1.try_into().unwrap(),
            },
        };

        assert_eq!(check_target_state(&volume), TargetState::DoNotCare);
    }

    #[test]
    /// Remove a volume if [FinalizerId::CleanUpVolumeState] is the next finalizer.
    fn check_target_state_actionable_finalizer() {
        use super::check_target_state;
        let volume = deletable_volume();
        assert_eq!(check_target_state(&volume), TargetState::Absent);
    }

    #[test]
    /// Keep a volume if other finalizers precede [FinalizerId::CleanUpVolumeState].
    fn check_target_state_other_finalizers() {
        use super::check_target_state;

        let volume = Volume {
            separation_context: "sc".try_into().unwrap(),
            url: None,
            size_mib: 1024,
            status: VolumeStatus::Pending,
            metadata: MetaData {
                name: "vol".try_into().unwrap(),
                deletion_mark: Some(DeletionMark {
                    finalizers: vec![
                        FinalizerId::CleanUpNetworkInfrastructure,
                        FinalizerId::CleanUpVolumeState,
                    ]
                    .into(),
                }),
                resource_version: 1.try_into().unwrap(),
            },
        };

        assert_eq!(check_target_state(&volume), TargetState::DoNotCare);
    }

    mod fs {
        use std::{
            fs::{remove_file, File},
            io::Write,
            path::Path,
        };

        use crate::event_handler::allocate;

        #[test]
        /// Test allocate() behavior if the file already exists.
        fn allocate_existing_file() {
            let path = Path::new("/tmp/test-allocate-existing-file.txt");
            {
                let mut f = File::create(path).unwrap();
                f.write_all(b"this is a test").unwrap();
            }

            let result = allocate(path, 1024);
            assert!(result.is_ok());

            remove_file(path).unwrap();
        }

        #[test]
        /// Test allocate() behavior if the file does not exist.
        fn allocate_new_file() {
            // make sure the file does not exist
            let path = Path::new("/tmp/test-allocate-new-file.txt");
            if path.exists() {
                remove_file(path).unwrap();
            }

            let result = allocate(path, 1024);
            assert!(result.is_ok());
            assert!(path.exists());

            remove_file(path).unwrap();
        }
    }
}
