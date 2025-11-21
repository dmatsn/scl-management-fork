// SPDX-License-Identifier: GPL-2.0-only
use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
};

pub(super) use deadpool::managed::BuildError as EtcdBuildError;
use deadpool::managed::PoolError;

use scl_lib::api_objects::Error as SclObjectError;

use std::{error, fmt};

pub type Result<T> = std::result::Result<T, Error>;
pub(super) type EtcdPoolError = PoolError<etcd_client::Error>;

#[derive(Debug)]
#[cfg_attr(feature = "openapi", derive(aide::OperationIo))]
pub enum Error {
    /// Aggregates DB pool and connection errors.
    Database(Box<EtcdPoolError>),

    /// DB write failed because a lost update condition was detected.
    /// Clients have to fetch the most recent object and try again.
    Concurrency,

    /// Wraps errors that occur when interacting with SCL objects.
    SclObject(SclObjectError),

    /// Wraps errors that occur when de-/serializing JSON objects
    SerdeJson(serde_json::Error),

    /// Internal application error that hints at logic bugs / misconfiguration.
    Application,

    /// Represents errors that can occur during state transitions.
    InvalidTransition(TransitionError),

    /// Specified or requested object was not found.
    NotFound,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use Error::*;
        match self {
            Database(e) => e.fmt(f),
            Concurrency => write!(f, "ConcurrencyError: Outdated ResourceVersion."),
            Application => write!(f, "ApplicationError: Internal application error."),
            InvalidTransition(e) => e.fmt(f),
            NotFound => write!(f, "NotFound: Resource not found."),
            SerdeJson(e) => e.fmt(f),
            SclObject(e) => e.fmt(f),
        }
    }
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        // Create a placeholder Axum response.
        let mut response = StatusCode::INTERNAL_SERVER_ERROR.into_response();

        // Insert the Error into the response.
        response.extensions_mut().insert(self);

        response
    }
}

impl error::Error for Error {
    fn source(&self) -> Option<&(dyn error::Error + 'static)> {
        use Error::*;
        match self {
            Database(e) => Some(e),
            SerdeJson(e) => Some(e),
            InvalidTransition(e) => Some(e),
            SclObject(e) => Some(e),
            _ => None,
        }
    }
}

impl From<EtcdPoolError> for Error {
    fn from(e: EtcdPoolError) -> Self {
        Self::Database(Box::new(e))
    }
}

impl From<etcd_client::Error> for Error {
    fn from(e: etcd_client::Error) -> Self {
        Self::Database(Box::new(EtcdPoolError::Backend(e)))
    }
}

impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Self::SerdeJson(e)
    }
}

impl From<SclObjectError> for Error {
    fn from(e: SclObjectError) -> Self {
        Self::SclObject(e)
    }
}

impl From<TransitionError> for Error {
    fn from(e: TransitionError) -> Self {
        Self::InvalidTransition(e)
    }
}

// TODO: Can potentially be moved to scl-lib if state transitions are checked there in the future.
#[derive(Debug)]
pub struct TransitionError(pub String);

impl fmt::Display for TransitionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "TransitionError: {}", self.0)
    }
}

impl error::Error for TransitionError {}
