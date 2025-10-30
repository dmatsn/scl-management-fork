// SPDX-License-Identifier: GPL-2.0-only
mod config;
mod error;
mod node_state;
mod sc_handler;
mod vm_handler;

use log::error;

use node_lib::client::node_l2_net_api::NodeL2NetApi;
use node_lib::client::NodeClient;
use scl_lib::api_objects::{Controller, ControllerKind, SclName};
use scl_lib::client::error::ClientError;
use scl_lib::client::{reqwest_client, SclClient};
use scl_lib::controller_utils::{heartbeat, ControllerBasicError, SclObjectController};

use simple_logger::SimpleLogger;

use tokio::time;

use crate::config::{initialize_configuration, Config};
use crate::sc_handler::ScHandler;
use crate::vm_handler::VmHandler;

#[tokio::main]
async fn main() -> Result<(), ClientError> {
    let config: Config = initialize_configuration();
    SimpleLogger::new()
        .with_level(config.log_level)
        .init()
        .unwrap();

    let tls_config = config
        .tls
        .map(|c| c.read_files().expect("Failed to read TLS configuration."));

    let scl_client = {
        let reqwest_client = reqwest_client(None, tls_config.as_ref())
            .map_err(|e| ClientError::Custom(e.to_string()))?;
        SclClient::new(config.api_url.clone(), reqwest_client)
    };

    let node_client: NodeClient<NodeL2NetApi> = {
        let reqwest_client = reqwest_client(None, tls_config.as_ref())
            .map_err(|e| ClientError::Custom(e.to_string()))?;
        NodeClient::new(reqwest_client)
    };

    let ctrl = Controller::new(
        SclName::try_from(config.name).unwrap(),
        ControllerKind::NetworkController,
    );

    // Main loop: run regular SC handler, SC finalizer handler, VM handler, and send heartbeat.
    loop {
        let sc_handler = ScHandler::new(&scl_client, &node_client);
        let vm_handler = VmHandler::new(&scl_client, &node_client);
        let sc_finalizer_handler = remove_me::ScFinalizerHandler::new(&scl_client);

        if let Err(e) = tokio::try_join!(
            sc_handler.run(config.watch_event_timeout_ms),
            vm_handler.run(config.watch_event_timeout_ms),
            sc_finalizer_handler.run(config.watch_event_timeout_ms),
            heartbeat(&scl_client, &ctrl),
        ) {
            error!("ERROR: MainLoop > {:?}", e);
            if let ControllerBasicError::Configuration(_) = e {
                error!("Aborting because of configuration error, fix environment ASAP!");
                std::process::exit(1);
            }

            time::sleep(time::Duration::from_secs(1)).await;
        }
    }
}

/// Provides a stop-gap solution for a proper SC garbage collector, see #121.
mod remove_me {
    use log::info;

    use scl_lib::api_objects::{
        FinalizerId, Router, SclObject, SeparationContext, VirtualMachine, Volume,
    };
    use scl_lib::client::{async_trait, SclClient, SclRequest};
    use scl_lib::controller_utils::{remove_finalizer, ControllerBasicError, SclObjectController};
    use scl_lib::LogError;

    pub struct ScFinalizerHandler {
        client: SclClient,
    }

    impl ScFinalizerHandler {
        pub fn new(client: &SclClient) -> Self {
            Self {
                client: client.clone(),
            }
        }

        /// Attempts to clear the next finalizer.
        async fn process(&self, sc: SeparationContext) -> Result<(), ControllerBasicError> {
            use FinalizerId::*;

            let finalizer = match sc
                .metadata()
                .deletion_mark
                .as_ref()
                .and_then(|dm| dm.finalizers.next_finalizer())
                .cloned()
            {
                Some(f) => f,
                None => return Ok(()),
            };

            let count = match finalizer {
                ForceRemoveRouters => {
                    let req = SclRequest::<Router>::new().sc(sc.name());
                    self.client.list(&req).await.map(|x| x.len())
                }
                ForceRemoveVMs => {
                    let req = SclRequest::<VirtualMachine>::new().sc(sc.name());
                    self.client.list(&req).await.map(|x| x.len())
                }
                ForceRemoveVolumes => {
                    let req = SclRequest::<Volume>::new().sc(sc.name());
                    self.client.list(&req).await.map(|x| x.len())
                }
                CleanUpNetworkInfrastructure | CleanUpVolumeState | RemoveVm => return Ok(()),
            }
            .log_err()?;

            if count == 0 {
                info!("Attempt to remove SC finalizer {:?}", finalizer);
                remove_finalizer(&self.client, sc, finalizer).await?;
            }

            Ok(())
        }
    }

    #[async_trait]
    impl SclObjectController<SeparationContext> for ScFinalizerHandler {
        fn client(&self) -> &SclClient {
            &self.client
        }

        async fn synchronize_all(&self) -> Result<(), ControllerBasicError> {
            let scs = self.client.list(&SclRequest::new()).await?;
            for sc in scs {
                self.process(sc).await?;
            }

            Ok(())
        }
    }
}
