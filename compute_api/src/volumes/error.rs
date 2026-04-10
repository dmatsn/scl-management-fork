// SPDX-License-Identifier: EUPL-1.2
#[cfg(feature = "openapi")]
use aide::OperationIo;

pub type Result<T> = std::result::Result<T, VolumeManagerError>;

#[derive(Debug)]
#[cfg_attr(feature = "openapi", derive(OperationIo))]
#[cfg_attr(feature = "openapi", aide(output))]
pub enum VolumeManagerError {
    // Issues while interacting with the FS.
    Io(std::io::Error),

    /// Issues parsing UUIDs.
    Uuid(uuid::Error),

    /// Issues parsing cloud init configs.
    CloudInit(String),

    /// Issues while obtaining the remote image.
    Http(reqwest::Error),

    // Can't figure out how much space the remote image needs.
    UncertainRemoteImageSize,

    /// The remote image is larger than its destination.
    RemoteImageExceedsVolumeSize,

    /// The images has a different checksum that expected.
    ChecksumMissmatch(String, String),

    /// SCL-style volumes are currently not supported.
    Unsupported,

    /// The volumes does not exist.
    VolumeDoesNotExist,

    /// The volumes is already used by another VM.
    VolumeIsBusy,

    /// Volumes objects can't be updated / overwritten by the API.
    UpdateDenied,

    /// A condition that should not occur.
    ApplicationError,

    /// Parsing of the persisted volume config failed.
    Parsing(String),
}

impl std::error::Error for VolumeManagerError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        use VolumeManagerError::*;
        match self {
            Http(e) => Some(e),
            Io(e) => Some(e),
            // Uuid(e) => Some(e), the trait `StdError` is not implemented for `uuid::Error`
            _ => None,
        }
    }
}

impl std::fmt::Display for VolumeManagerError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        use VolumeManagerError::*;
        match self {
            CloudInit(e) => write!(f, "CloudInit Error: {}", e),
            Http(e) => write!(f, "Failed to obtain the remote image: {}", e),
            Io(e) => e.fmt(f),
            Uuid(e) => e.fmt(f),
            UncertainRemoteImageSize => write!(f, "UncertainRemoteImageSize"),
            RemoteImageExceedsVolumeSize => write!(f, "RemoteImageExceedsVolumeSize"),
            ChecksumMissmatch(specified, got) => write!(
                f,
                "Image checksum does not match, expected {} but got {}",
                specified, got
            ),
            Unsupported => write!(f, "Request is not supported (e.g. SCL volumes"),
            VolumeDoesNotExist => write!(f, "Volume does not exist"),
            VolumeIsBusy => write!(f, "Can't delete volume: volume is busy"),
            ApplicationError => write!(f, "Application error"),
            UpdateDenied => write!(f, "Can't overwrite an existing volume"),
            Parsing(e) => write!(f, "Failed to parse persisted volume config file: {}", e),
        }
    }
}

impl From<std::io::Error> for VolumeManagerError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err)
    }
}

impl From<reqwest::Error> for VolumeManagerError {
    fn from(err: reqwest::Error) -> Self {
        Self::Http(err)
    }
}

impl From<uuid::Error> for VolumeManagerError {
    fn from(err: uuid::Error) -> Self {
        Self::Uuid(err)
    }
}

impl From<VolumeManagerError> for String {
    fn from(e: VolumeManagerError) -> Self {
        e.to_string()
    }
}
