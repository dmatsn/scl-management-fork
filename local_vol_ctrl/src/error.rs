// SPDX-License-Identifier: GPL-2.0-only
use std::convert::From;
use std::error::Error as StdError;
use std::fmt;
use std::process::ExitStatus;

pub type Result<T> = std::result::Result<T, Error>;

/// Represents an unexpected state from which the storage controller cannot or
/// should not automatically recover
#[derive(Debug, PartialEq, Eq)]
pub enum UnexpectedState {
    // The volume is marked as "active", but there is no volume file.
    ActiveVolumeWithoutFile,
    // The volume is marked as "pending", but there is already a volume file.
    PendingVolumeWithFile,
}

/// An error that can occur in this crate.
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    /// The error occured during an I/O operation with the filesystem.
    Io(std::io::Error),
    /// The error occured during HTTP request processing, transmission or response processing.
    Http(reqwest::Error),
    /// The error is the result of an remote image providing no size information.
    UncertainRemoteImageSize,
    /// The error is caused by an remote image that is too large for a specified volume size.
    RemoteImageExceedsVolumeSize,
    /// The volume is marked as "active", but there is no corresponding volume file in the filesystem
    UnexpectedState(UnexpectedState),
    /// The error occured while allocating space for a volume file
    AllocationFailed(std::io::Error),
    /// The error occured while resizing a volume file
    ResizeFailed { status: ExitStatus },
}

impl StdError for Error {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        match self {
            Self::Io(ref inner) => Some(inner),
            Self::Http(ref inner) => Some(inner),
            Self::AllocationFailed(ref inner) => Some(inner),
            Self::UncertainRemoteImageSize
            | Self::RemoteImageExceedsVolumeSize
            | Self::UnexpectedState(_)
            | Self::ResizeFailed { .. } => None,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Io(_) => "I/O operation failed".fmt(f),
            Self::Http(_) => "HTTP transmission failed".fmt(f),
            Self::UncertainRemoteImageSize => "remote image size could not be obtained".fmt(f),
            Self::RemoteImageExceedsVolumeSize => {
                "remote image is too large for the volume size".fmt(f)
            }
            Self::UnexpectedState(ref state) => match state {
                self::UnexpectedState::ActiveVolumeWithoutFile => {
                    "volume is marked as active, but there is no corresponding volume file".fmt(f)
                }
                self::UnexpectedState::PendingVolumeWithFile => {
                    "volume is marked as pending, but a volume file already exists".fmt(f)
                }
            },
            Self::AllocationFailed(_) => "allocating space for volume image file failed".fmt(f),
            Self::ResizeFailed { ref status, .. } => {
                write!(f, "resizing volume image file failed: status {}", status)
            }
        }
    }
}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

impl From<reqwest::Error> for Error {
    fn from(e: reqwest::Error) -> Self {
        Self::Http(e)
    }
}

impl From<UnexpectedState> for Error {
    fn from(state: UnexpectedState) -> Self {
        Self::UnexpectedState(state)
    }
}
