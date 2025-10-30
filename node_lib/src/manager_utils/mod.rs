// SPDX-License-Identifier: GPL-2.0-only
pub mod error;
pub mod linux_networking;

use std::process::Command;

pub use crate::manager_utils::error::NodeManagerError;

pub type CmdRunner = fn(Command) -> Result<String, NodeManagerError>;

/// Runs the command and returns the stdout of the command output if no errors occurred.
pub fn run_command(mut cmd: Command) -> Result<String, NodeManagerError> {
    let cmd_str = format!("{:?}", &cmd); // For error message.
    let output = cmd.output().map_err(|e| {
        let msg = format!("Failed to start command \"{}\": {}", cmd_str, e);
        NodeManagerError::Configuration(msg)
    })?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(output.stdout.as_slice()).to_string())
    } else {
        let msg = format!(
            "Command \"{}\" exited with {}: {}.",
            cmd_str,
            output.status,
            String::from_utf8_lossy(output.stderr.as_slice())
        );
        Err(NodeManagerError::System(msg))
    }
}
