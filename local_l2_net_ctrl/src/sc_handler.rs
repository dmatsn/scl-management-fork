// SPDX-License-Identifier: GPL-2.0-only
use log::{error, info};

use node_lib::client::node_l2_net_api::NodeL2NetApi;
use node_lib::client::NodeClient;
use node_lib::manager_utils::linux_networking::{derive_bridge_name, derive_net_ns_name};

use scl_lib::api_objects::{FinalizerId, Node, SclObject, SeparationContext, VlanTag};
use scl_lib::client::{async_trait, SclClient, SclRequest};
use scl_lib::controller_utils::{remove_finalizer, ControllerBasicError, SclObjectController};

use crate::error::L2CtrlError;
use crate::node_state::RemoteNodeLocalState;

impl RemoteNodeLocalState {
    /// Checks whether the [RemoteNodeLocalState] contains a network namespace intended for
    /// the referential [SeparationContext].
    fn has_net_ns(&self) -> bool {
        let ref_ns_name = derive_net_ns_name(&self.sc);
        match &self.net_ns_state {
            Some(state) => state.ns_name == ref_ns_name,
            None => false,
        }
    }

    /// Checks whether the [RemoteNodeLocalState] contains a bridge within a certain network namespace
    /// intended for the referential [SeparationContext].
    ///
    /// Note: This is the most important check that typically needs to be performed.
    fn has_bridge(&self) -> bool {
        let ref_br_name = derive_bridge_name(&self.sc);
        match &self.net_ns_state {
            Some(state) => state.bridges.iter().any(|br_name| br_name == &ref_br_name),
            None => false,
        }
    }
}

#[derive(Debug, PartialEq)]
enum DesiredState {
    /// This implies that the namespace should exist as well.
    BridgeExists,

    /// Implies finalizer reduction.
    NothingExists,

    /// Do not change anything.
    AsIs,
}

/// Action that was derived from a [SeparationContext]'s [DesiredState] and its
/// relevant [RemoteNodeLocalState].
#[derive(Debug, PartialEq)]
enum Action {
    /// Create VLAN.
    CreateVlan { vlan_tag: VlanTag },

    /// Remove VLAN.
    RemoveVlan { vlan_tag: VlanTag },

    /// Remove the [FinalizerId::CleanUpNetworkInfrastructure].
    RemoveFinalizer { sc: SeparationContext },
}

/// Creates Linux network namespaces and bridge devices for each SC and clears them when they
/// should be cleaned up.
pub struct ScHandler {
    scl_client: SclClient,
    node_client: NodeClient<NodeL2NetApi>,
}

impl ScHandler {
    pub fn new(scl_client: &SclClient, node_client: &NodeClient<NodeL2NetApi>) -> Self {
        Self {
            scl_client: scl_client.clone(),
            node_client: node_client.clone(),
        }
    }

    async fn process(&self, sc: SeparationContext, nodes: Vec<Node>) {
        info!("Processing SC {:?}", &sc);

        let node_count = nodes.len();
        let mut error_counter = 0;
        let mut log_and_bump_error_counter = |e: L2CtrlError| {
            error!("ERROR: {}", e);
            error_counter += 1;
        };

        for ref node in nodes {
            let target_url = &node.nic_api.url;
            info!(">> Target node: {:?}", &target_url);

            match Self::derive_and_implement_actions(&sc, node, &self.scl_client, &self.node_client)
                .await
            {
                Ok(_) => info!(
                    ">> Successfully processed action on node: {:?}",
                    &target_url
                ),
                Err(e) => log_and_bump_error_counter(e),
            }
        }
        info!(
            "Finished processing SC {:?} for {} nodes with {} errors",
            &sc, node_count, error_counter
        );
    }

    async fn derive_and_implement_actions(
        sc: &SeparationContext,
        node: &Node,
        scl_client: &SclClient,
        node_client: &NodeClient<NodeL2NetApi>,
    ) -> Result<(), L2CtrlError> {
        let node_url = node.nic_api.url.as_ref();

        let local_state = RemoteNodeLocalState::current(node_client, node_url, sc).await?;
        info!(">> Collected local state: {:#?}", &local_state);

        let desired = Self::derive_desired_state(sc);
        info!(">> Derived desired state: {:?}", &desired);

        let actions = Self::derive_actions(sc, &desired, &local_state);
        info!(">> Derived actions: {:?}", &actions);

        Self::implement_actions(scl_client, node_client, node_url, actions).await?;
        Ok(())
    }

    /// Implements core logic of the controller: looks at any provided object regardless of its origin
    /// (watch event, periodic sync) and checks which action needs to be taken.
    fn derive_desired_state(sc: &SeparationContext) -> DesiredState {
        let m = sc.metadata();

        if let Some(dm) = &m.deletion_mark {
            // Object is undergoing deletion.
            return if matches!(
                dm.finalizers.next_finalizer(),
                Some(FinalizerId::CleanUpNetworkInfrastructure)
            ) {
                DesiredState::NothingExists
            } else {
                DesiredState::AsIs
            };
        }

        DesiredState::BridgeExists
    }

    fn derive_actions(
        sc: &SeparationContext,
        desired_state: &DesiredState,
        local_state: &RemoteNodeLocalState,
    ) -> Vec<Action> {
        use Action::*;
        use DesiredState::*;

        match desired_state {
            AsIs => vec![],
            BridgeExists if local_state.has_bridge() => vec![],
            BridgeExists => vec![CreateVlan {
                vlan_tag: sc.vlan_tag.clone(),
            }],
            NothingExists if local_state.has_net_ns() => {
                vec![
                    RemoveVlan {
                        vlan_tag: sc.vlan_tag.clone(),
                    },
                    RemoveFinalizer { sc: sc.clone() },
                ]
            }
            NothingExists => vec![RemoveFinalizer { sc: sc.clone() }],
        }
    }

    async fn implement_actions(
        scl_client: &SclClient,
        node_client: &NodeClient<NodeL2NetApi>,
        node_url: &str,
        actions: Vec<Action>,
    ) -> Result<(), L2CtrlError> {
        for action in actions {
            use Action::*;
            match action {
                CreateVlan { vlan_tag } => {
                    node_client.api.create_vlan(node_url, &vlan_tag).await?;
                }
                RemoveVlan { vlan_tag } => node_client.api.delete_vlan(node_url, &vlan_tag).await?,
                RemoveFinalizer { sc } => {
                    remove_finalizer(scl_client, sc, FinalizerId::CleanUpNetworkInfrastructure)
                        .await?
                }
            }
        }

        Ok(())
    }
}

#[async_trait]
impl SclObjectController<SeparationContext> for ScHandler {
    fn client(&self) -> &SclClient {
        &self.scl_client
    }

    async fn synchronize_all(&self) -> Result<(), ControllerBasicError> {
        for sc in self.scl_client.list(&SclRequest::new()).await? {
            let nodes: Vec<Node> = self.client().list(&SclRequest::new()).await?;
            self.process(sc, nodes).await
        }

        Ok(())
    }
}

#[cfg(test)]
mod test {
    use super::*;

    use node_lib::api_objects::net_l2::dto::NetNamespaceState;
    use scl_lib::api_objects::{DeletionMark, Finalizers};
    use scl_lib::controller_utils::new_sc_with_vlan_tag;

    #[test]
    fn test_derive_desired_state() {
        use DesiredState::*;

        let mut sc = new_sc_with_vlan_tag(123);
        assert_eq!(ScHandler::derive_desired_state(&sc), BridgeExists);

        sc.metadata.deletion_mark = Some(DeletionMark {
            finalizers: Finalizers::from(vec![
                FinalizerId::ForceRemoveVMs,
                FinalizerId::CleanUpNetworkInfrastructure,
            ]),
        });
        assert_eq!(ScHandler::derive_desired_state(&sc), AsIs);

        sc.metadata.deletion_mark = Some(DeletionMark {
            finalizers: Finalizers::from(vec![FinalizerId::CleanUpNetworkInfrastructure]),
        });
        assert_eq!(ScHandler::derive_desired_state(&sc), NothingExists);
    }

    #[test]
    fn test_derive_actions() {
        use Action::*;
        use DesiredState::*;

        let sc = new_sc_with_vlan_tag(765);
        let net_ns_name = derive_net_ns_name(&sc);
        let br_name = derive_bridge_name(&sc);

        let state_without_ns = RemoteNodeLocalState {
            sc: sc.clone(),
            net_ns_state: None,
        };

        let mut state_with_ns = state_without_ns.clone();
        state_with_ns.net_ns_state = Some(NetNamespaceState {
            ns_name: net_ns_name.clone(),
            bridges: vec![],
            taps: vec![],
        });

        let mut state_with_ns_and_br = state_without_ns.clone();
        state_with_ns_and_br.net_ns_state = Some(NetNamespaceState {
            ns_name: net_ns_name,
            bridges: vec![br_name],
            taps: vec![],
        });

        let f = ScHandler::derive_actions;

        assert_eq!(
            f(&sc, &BridgeExists, &state_without_ns),
            vec![CreateVlan {
                vlan_tag: sc.vlan_tag.clone()
            },]
        );
        assert_eq!(
            f(&sc, &BridgeExists, &state_with_ns),
            vec![CreateVlan {
                vlan_tag: sc.vlan_tag.clone()
            },]
        );
        assert_eq!(f(&sc, &BridgeExists, &state_with_ns_and_br), vec![]);

        assert_eq!(f(&sc, &AsIs, &state_without_ns), vec![]);
        assert_eq!(f(&sc, &AsIs, &state_with_ns), vec![]);
        assert_eq!(f(&sc, &AsIs, &state_with_ns_and_br), vec![]);

        assert_eq!(
            f(&sc, &NothingExists, &state_without_ns),
            vec![RemoveFinalizer { sc: sc.clone() }]
        );
        assert_eq!(
            f(&sc, &NothingExists, &state_with_ns),
            vec![
                RemoveVlan {
                    vlan_tag: sc.vlan_tag.clone()
                },
                RemoveFinalizer { sc: sc.clone() }
            ]
        );
        assert_eq!(
            f(&sc, &NothingExists, &state_with_ns_and_br),
            vec![
                RemoveVlan {
                    vlan_tag: sc.vlan_tag.clone()
                },
                RemoveFinalizer { sc: sc.clone() }
            ]
        );
    }

    #[test]
    fn test_local_state_funcs() {
        let sc = new_sc_with_vlan_tag(777);
        let net_ns_name = derive_net_ns_name(&sc);
        let br_name = derive_bridge_name(&sc);

        let state_without_ns = RemoteNodeLocalState {
            sc,
            net_ns_state: None,
        };

        assert!(!state_without_ns.has_net_ns());
        assert!(!state_without_ns.has_bridge());

        let mut state_with_ns_and_br = state_without_ns;
        state_with_ns_and_br.net_ns_state = Some(NetNamespaceState {
            ns_name: net_ns_name,
            bridges: vec![br_name],
            taps: vec![],
        });

        assert!(state_with_ns_and_br.has_net_ns());
        assert!(state_with_ns_and_br.has_bridge());
    }
}
