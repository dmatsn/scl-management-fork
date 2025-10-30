// SPDX-License-Identifier: GPL-2.0-only
/// General error type for the L3 network controller only.
#[derive(Debug)]
pub enum L3CtrlError {
    /// Indicates that an error occurred in a controller itself.
    Controller(scl_lib::controller_utils::error::ControllerBasicError),

    /// Indicates that an error occurred during the Node API interaction.
    NodeClient(node_lib::manager_utils::error::NodeManagerError),
}

impl From<scl_lib::controller_utils::error::ControllerBasicError> for L3CtrlError {
    fn from(e: scl_lib::controller_utils::error::ControllerBasicError) -> Self {
        Self::Controller(e)
    }
}

impl From<node_lib::manager_utils::error::NodeManagerError> for L3CtrlError {
    fn from(e: node_lib::manager_utils::error::NodeManagerError) -> Self {
        Self::NodeClient(e)
    }
}

impl std::fmt::Display for L3CtrlError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Self::Controller(e) => e.fmt(f),
            Self::NodeClient(e) => e.fmt(f),
        }
    }
}
