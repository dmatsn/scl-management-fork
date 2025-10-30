// SPDX-License-Identifier: GPL-2.0-only
/// General error type for the HTTP client of Node API services.
#[derive(Debug)]
pub enum ClientError {
    /// Represents errors that can occur during while interacting with Node API services.
    Http(reqwest::Error),

    /// Represents errors that can occur during the process of HTTP client initialization.
    Initialization(String),
}

impl From<reqwest::Error> for ClientError {
    fn from(e: reqwest::Error) -> Self {
        Self::Http(e)
    }
}

impl std::fmt::Display for ClientError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        use ClientError::*;
        match self {
            Http(e) => e.fmt(f),
            Initialization(msg) => write!(f, "InitializationError: {msg}"),
        }
    }
}
