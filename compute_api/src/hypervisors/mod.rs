// SPDX-License-Identifier: EUPL-1.2
mod cloud_hypervisor;
mod error;

use async_trait::async_trait;

use node_lib::manager_utils::{linux_networking::ip_netns, run_command};

use std::fs::{create_dir_all, File};
use std::process::{Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use uuid::Uuid;

use tokio::sync::OwnedMutexGuard;

use crate::dto::{Vm, VmConfig};

pub use self::cloud_hypervisor::{CloudHypervisor, CloudHypervisorConfig};
pub use self::error::HypervisorError;

type Result<T> = std::result::Result<T, HypervisorError>;

/// Trait to wrap Hypervisor I/O operations.
#[async_trait]
pub trait Hypervisor: Send + Sync {
    /// Wraps all I/O operations required to list all [Vm] UUIDs.
    async fn vm_list(&self) -> Result<Vec<Uuid>>;

    /// Wraps all I/O operations required to create or update a [Vm] based on the UUID.
    async fn vm_put(&self, uuid: &Uuid, vm_config: &VmConfig) -> Result<()>;

    /// Wraps all I/O operations required to delete a [Vm].
    async fn vm_delete(&self, uuid: &Uuid) -> Result<()>;

    /// Wraps all I/O operations required to start/run a [Vm]  based on the UUID.
    async fn vm_start(&self, uuid: &Uuid) -> Result<()>;

    /// Wraps all I/O operations required to obtain the current [Vm] based on the UUID.
    async fn vm_status(&self, uuid: &Uuid) -> Result<Vm>;

    /// Wraps all I/O operations required to stop a [Vm] based on the UUID.
    async fn vm_stop(&self, uuid: &Uuid) -> Result<()>;

    /// Wraps all I/O operations required to stop a [Vm] gracefully based on the UUID.
    async fn vm_graceful_shutdown(&self, uuid: &Uuid) -> Result<()>;

    /// Acquires a write lock that should guard all operations that create, change, or delete a VM.
    async fn write_lock(&self, uuid: &Uuid) -> OwnedMutexGuard<()>;
}

/// Spawns a detached process within a network namespace and returns the child.
pub fn spawn_detached_process(
    cmd: &str,
    args: &[&str],
    netns: Option<&str>,
    log_dir: &str,
) -> Result<std::process::Child> {
    // Check whether the network namespace exists, if not return.
    if let Some(netns) = netns {
        if !ip_netns::netns_exists(run_command, netns)
            .map_err(|e| HypervisorError::Io(e.to_string()))?
        {
            return Err(HypervisorError::Application(format!(
                "Can't spawn process: netns {netns} does not exist."
            )));
        }
    }

    // Constructs the command depending on whether netns is specified or not.
    let mut command = match netns {
        Some(netns) => {
            let mut cmd_ = Command::new("ip");
            cmd_.args(["netns", "exec", netns]).arg(cmd).args(args);
            cmd_
        }
        None => {
            let mut cmd_ = Command::new(cmd);
            cmd_.args(args);
            cmd_
        }
    };

    // Creating the directory for the log files.
    create_dir_all(log_dir)
        .map_err(|e| HypervisorError::Io(format!("Failed to create log directory: {}", e)))?;

    // Creating the files where stdout and stderr are written.
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_else(|e| e.duration());
    let stdout_file = File::create(format!("{}/stdout_{}.log", &log_dir, &now.as_millis()))
        .map_err(|e| HypervisorError::Io(format!("Failed to create stdout log file: {}", e)))?;
    let stderr_file = File::create(format!("{}/stderr_{}.log", &log_dir, &now.as_millis()))
        .map_err(|e| HypervisorError::Io(format!("Failed to create stderr log file: {}", e)))?;

    // Redirect I/O to write the output of the command to log files.
    command
        .stdin(Stdio::null())
        .stdout(Stdio::from(stdout_file))
        .stderr(Stdio::from(stderr_file));

    // Spawn the child process.
    unsafe {
        use std::io::{Error, ErrorKind};
        use std::os::unix::process::CommandExt;
        command
            // Call `setsid()` to decouple the VMM process from the parent.
            .pre_exec(|| {
                if libc::setsid() != -1 {
                    Ok(())
                } else {
                    log::error!("Failed to create a session and set the process group ID.");
                    Err(Error::from(ErrorKind::Other))
                }
            })
    } // End unsafe.
    .spawn()
    .map_err(|e| HypervisorError::Io(format!("Failed to execute particle_vmm: {}", e)))
}

/// Attempts to kill the process with the specified PID by sending SIGTERM via the external `kill`
/// command. If the process is not terminated after the specified timeout, a SIGKILL signal is
/// sent. Finally, `waitpid()` is called to read the return value of the process and prevent zombie
/// processes.
pub fn kill_with_timeout(pid: i32, timeout_s: i64) -> Result<()> {
    // Send SIGTERM to `pid`.
    let mut sigterm_child = Command::new("kill")
        .args(["-15", &pid.to_string()])
        .spawn()
        .map_err(|e| HypervisorError::Io(format!("Failed to execute `kill -15 $PID`: {}", e)))?;

    // Try to wait for the SIGTERM child.
    let mut retry_cnt = timeout_s;
    while retry_cnt > 0 {
        match sigterm_child.try_wait() {
            Ok(Some(status)) => {
                log::debug!("child.try_wait() status: {}", status);
                break;
            }
            Ok(None) => {
                sleep(Duration::from_millis(1000));
                retry_cnt -= 1;
            }
            Err(e) => {
                log::debug!("Failed to call child.try_wait(): {}", e);
                retry_cnt = -1;
            }
        }
    }

    // If the SIGTERM child does not terminate within the timeout, send SIGKILL to $PID.
    if retry_cnt <= 0 {
        Command::new("kill")
            .args(["-9", &pid.to_string()])
            .spawn()
            .map_err(|e| HypervisorError::Io(format!("Failed to execute `kill -9 $PID`: {}", e)))?;
    }

    // Someone needs to call `waitpid` on the child process to prevent zombie processes.
    unsafe {
        libc::waitpid(pid, std::ptr::null_mut::<libc::c_int>(), 0);
    }
    Ok(())
}

#[cfg(test)]
mod test {

    use super::*;

    #[test]
    fn test_kill_with_timeout() {
        use std::io::Error;

        let mut sleep_child = Command::new("sleep").arg("infinity").spawn().unwrap();

        // kill_with_timeout returns Ok(())
        assert_eq!(Ok(()), kill_with_timeout(sleep_child.id() as i32, 3));

        // Since the child has already terminated and been waited on, child.wait() should return
        // `Err(Os { code: 10, kind: Uncategorized, message: "No child processes" })`
        let wait_sleep_child_err = sleep_child.wait().unwrap_err();
        let os_err = Error::from_raw_os_error(10);
        assert_eq!(os_err.kind(), wait_sleep_child_err.kind());
    }
}
