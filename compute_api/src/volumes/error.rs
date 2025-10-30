// SPDX-License-Identifier: GPL-2.0-only
#![allow(dead_code)]

pub type Result<T> = std::result::Result<T, VolumeManagerError>;

#[derive(Debug)]
pub enum VolumeManagerError {
    CloudInit(String),
    Http(reqwest::Error),
    Io(std::io::Error),
    UncertainRemoteImageSize,
    Uuid(uuid::Error),
    RemoteImageExceedsVolumeSize,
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
            Http(e) => e.fmt(f),
            Io(e) => e.fmt(f),
            Uuid(e) => e.fmt(f),
            UncertainRemoteImageSize => write!(f, "UncertainRemoteImageSize"),
            RemoteImageExceedsVolumeSize => write!(f, "RemoteImageExceedsVolumeSize"),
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
