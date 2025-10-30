// SPDX-License-Identifier: GPL-2.0-only
#[derive(Debug)]
pub enum NodeManagerError {
    /// Indicates that an error occurred while running a child process
    /// on the local system.
    System(String),

    /// Indicates that the controller cannot properly work because the
    /// execution environment is lacking (e.g., cannot find required
    /// programs).
    Configuration(String),
}

impl std::fmt::Display for NodeManagerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NodeManagerError::System(s) => write!(f, "System error: {}", s),
            NodeManagerError::Configuration(s) => write!(f, "Configuration error: {}", s),
        }
    }
}
