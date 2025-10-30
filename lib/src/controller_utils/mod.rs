// SPDX-License-Identifier: GPL-2.0-only
pub mod error;

use log::{debug, info, warn};

#[cfg(any(test, feature = "test-utils"))]
use std::process::Command;
use std::time::Duration;

use tokio::time;

#[cfg(any(test, feature = "test-utils"))]
use crate::api_objects::{MetaData, SeparationContext, VlanTag};

use crate::api_objects::{Controller, FinalizerId, SclEvent, SclObject};
use crate::client::{async_trait, SclClient, SclRequest, StatusCode};
pub use crate::controller_utils::error::ControllerBasicError;

/// Provides a single threaded [`SclObjectController::run`] that performs a full
/// synchronization of all `T` objects if any [`SclEvent`] occurs or a timeout
/// passes.
#[async_trait]
pub trait SclObjectController<T: SclObject + Send> {
    fn client(&self) -> &SclClient;

    /// Fetches all `T`s and processes them one by one according to the controller's logic.
    async fn synchronize_all(&self) -> Result<(), ControllerBasicError>;

    /// Performs full synchronization on all related `T` objects if any watch event is
    /// received or a periodic timer is triggered.
    async fn run(&self, watch_event_timeout_ms: u64) -> Result<(), ControllerBasicError> {
        let url = format!(
            "{}/watch{}",
            self.client().api_url,
            T::api_endpoint(None, None)
        );
        let client = self.client();
        let mut event_stream = client.get(url).send().await?.error_for_status()?;
        let timeout_duration = Duration::from_millis(watch_event_timeout_ms);

        loop {
            match tokio::time::timeout(
                timeout_duration,
                SclClient::recv_event::<T>(&mut event_stream),
            )
            .await
            {
                // An event was received within the timeout, perform event handling.
                Ok(event) => {
                    use SclEvent::*;
                    debug!("An event was received within the timeout, perform event handling.");
                    match event {
                        Ok(Created(_) | Deleted(_) | Updated(_)) => {
                            debug!("The event is of the type `Created`, `Deleted` or `Updated`, perform a full synchronisation.");
                            self.synchronize_all().await?
                        }
                        Ok(Info(msg)) => info!("SclEvent::Info {:?}", msg),
                        Err(e) => warn!("Failed to read an event from the stream: {}", e),
                    };
                }
                // No event was received within the timeout, perform a full synchronization.
                Err(_) => {
                    debug!(
                        "No event was received within the timeout, perform a full synchronization."
                    );
                    self.synchronize_all().await?
                }
            }
        }
    }
}

/// Updates the `ctrl` object periodically with a fresh timestamp. Creates the `ctrl` object if
/// necessary.
pub async fn heartbeat(client: &SclClient, ctrl: &Controller) -> Result<(), ControllerBasicError> {
    let get_req = SclRequest::<Controller>::new().obj_name(ctrl.metadata.name());
    loop {
        // Try to get controller object.
        match client.show(&get_req).await {
            // Controller was found. Update last_interaction field.
            Ok(mut ctrl) => {
                ctrl.update_last_interaction();
                client.update(&get_req.clone().body(&ctrl)).await?;
            }
            // Controller was not found. Create it.
            Err(err) if err.status() == Some(StatusCode::NOT_FOUND) => {
                let post_req = SclRequest::<Controller>::new().body(ctrl);
                client.create(&post_req).await?;
            }
            // Some other Error occurred.
            _ => (),
        };
        time::sleep(time::Duration::from_millis(5000)).await;
    }
}

/// Attempts to clear the provided finalizer via an update request to the SCL API.
pub async fn remove_finalizer<T: SclObject>(
    client: &SclClient,
    mut t: T,
    finalizer: FinalizerId,
) -> Result<(), ControllerBasicError> {
    let dm = match t.metadata_mut().deletion_mark.as_mut() {
        Some(dm) => dm,
        None => return Err(ControllerBasicError::Application), // Derived totally wrong action somewhere.
    };

    if let Some(f) = dm.finalizers.take_next_finalizer() {
        if f == finalizer {
            let mut req = SclRequest::new().obj_name(t.name().as_str()).body(&t);
            req.sc_name = t.separation_context().map(|s| s.to_string());
            return client
                .update(&req)
                .await
                .map_err(ControllerBasicError::SclClient);
        }
    }
    Err(ControllerBasicError::Application) // Derived totally wrong action somewhere.
}

/// Asserts that the complete [Command] string matches the `expected` string.
///
/// # Example
///
/// ```
/// use std::process::Command;
/// use scl_lib::controller_utils::expect_cmd_string;
///
/// let mut cmd = Command::new("echo");
/// cmd.arg("hello")
///    .arg("world");
///
/// expect_cmd_string(&cmd, "echo hello world");
/// ```
#[cfg(any(test, feature = "test-utils"))]
pub fn expect_cmd_string(cmd: &Command, expected: &str) {
    let cmd = format!("{:?}", &cmd).replace('\"', "");
    assert_eq!(&cmd, expected);
}

#[cfg(any(test, feature = "test-utils"))]
pub fn new_sc_with_vlan_tag(vlan_tag: u16) -> SeparationContext {
    use crate::api_objects::SclName;

    SeparationContext {
        vlan_tag: VlanTag::try_from(vlan_tag).unwrap(),
        metadata: MetaData::new(SclName::try_from("something-something").unwrap()),
    }
}

#[cfg(test)]
mod test {
    use super::*;

    use crate::api_objects::{DeletionMark, Finalizers};
    use crate::client::reqwest_client;

    #[tokio::test]
    async fn test_remove_finalizer() {
        use httpmock::prelude::{MockServer, PUT};
        let mut sc_input = new_sc_with_vlan_tag(1337);
        sc_input.metadata.deletion_mark = Some(DeletionMark {
            finalizers: Finalizers::from(vec![FinalizerId::CleanUpNetworkInfrastructure]),
        });

        let server = MockServer::start();
        let mut expected_sc_update = sc_input.clone();
        expected_sc_update.metadata.deletion_mark = Some(DeletionMark {
            finalizers: Finalizers::from(vec![]),
        });

        let mock_endpoint = server.mock(|when, then| {
            when.method(PUT)
                .path(sc_input.get_api_endpoint())
                .header("content-type", "application/json")
                .json_body_obj(&expected_sc_update);
            then.status(200)
                .header("content-type", "application/json")
                .body("Kek");
        });

        let client = SclClient::new(server.base_url(), reqwest_client(None, None).unwrap());

        assert!(
            remove_finalizer(&client, sc_input, FinalizerId::CleanUpNetworkInfrastructure)
                .await
                .is_ok()
        );
        mock_endpoint.assert();
    }
}
