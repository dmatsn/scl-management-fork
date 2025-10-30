// SPDX-License-Identifier: GPL-2.0-only
use std::{error, fmt};

pub type Result<T> = std::result::Result<T, Error>;

/// The error type for interaction with the api_objects module of the scl-lib.
#[derive(Debug, Eq, PartialEq)]
pub enum Error {
    /// An internal logic bug occurred that should be fixed.
    Application,

    /// Parsing failed (e.g., invalid chars, value is out of bounds etc.).
    ParsingFailed(String),

    /// Parsing succeeded but some field (typically resource version or status) has a
    /// semantically illegal initial state.
    IllegalInitialValue(String),

    /// Parsing succeeded but an update is semantically illegal.
    IllegalTransition(TransitionError),

    ValueSpaceExhausted(ValueSpaceExhaustedError),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use Error::*;
        match self {
            Application => write!(f, "ApplicationError: Internal application error."),
            ParsingFailed(e) => write!(f, "ParsingError: {}", e),
            IllegalInitialValue(e) => write!(f, "IllegalInitialValue: {}", e),
            IllegalTransition(e) => e.fmt(f),
            ValueSpaceExhausted(e) => e.fmt(f),
        }
    }
}

impl error::Error for Error {}

#[derive(Debug, Eq, PartialEq)]
pub enum TransitionError {
    Concurrency,
    Other(String),
}

impl fmt::Display for TransitionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use TransitionError::*;
        write!(
            f,
            "TransitionError: {}",
            match self {
                Concurrency => "Resource version is out of date.",
                Other(e) => e,
            }
        )
    }
}

impl error::Error for TransitionError {}

impl From<TransitionError> for Error {
    fn from(e: TransitionError) -> Self {
        Self::IllegalTransition(e)
    }
}

#[derive(Debug, Eq, PartialEq)]
pub enum ValueSpaceExhaustedError {
    NoFreeVlanTagLeft,
    CannotIncreaseResourceVersion,
}

impl fmt::Display for ValueSpaceExhaustedError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use ValueSpaceExhaustedError::*;
        write!(
            f,
            "ValueSpaceExhaustedError: {}",
            match self {
                NoFreeVlanTagLeft => "No free VLAN tag is left",
                CannotIncreaseResourceVersion => "Cannot increase resource version any higher.",
            }
        )
    }
}

impl error::Error for ValueSpaceExhaustedError {}

impl From<ValueSpaceExhaustedError> for Error {
    fn from(e: ValueSpaceExhaustedError) -> Self {
        Self::ValueSpaceExhausted(e)
    }
}
