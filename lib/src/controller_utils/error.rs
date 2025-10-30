// SPDX-License-Identifier: GPL-2.0-only
use crate::client;

/// General error type for any controller's errors related **only** to
/// the SCL API and controller's behavior itself.
#[derive(Debug)]
pub enum ControllerBasicError {
    /// Indicates that an error occurred during SCL API interaction.
    SclClient(client::Error),

    /// Indicates that an error occurred while running a child process
    /// on the local system.
    System(String),

    /// Indicates logic problems that should to be fixed.
    Application,

    /// Indicates that the controller cannot properly work because the
    /// execution environment is lacking (e.g., cannot find required
    /// programs).
    Configuration(String),
}

impl From<client::Error> for ControllerBasicError {
    fn from(e: client::Error) -> Self {
        Self::SclClient(e)
    }
}

impl std::fmt::Display for ControllerBasicError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ControllerBasicError::SclClient(e) => write!(f, "API error: {}", e),
            ControllerBasicError::Application => write!(f, "Application error"),
            ControllerBasicError::System(s) => write!(f, "System error: {}", s),
            ControllerBasicError::Configuration(s) => write!(f, "Configuration error: {}", s),
        }
    }
}

impl std::error::Error for ControllerBasicError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ControllerBasicError::SclClient(e) => Some(e),
            _ => None,
        }
    }
}
