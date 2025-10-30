// SPDX-License-Identifier: GPL-2.0-only
use node_lib::{
    api_objects::net_l2::dto::NetNamespaceState,
    client::{node_l2_net_api::NodeL2NetApi, NodeClient},
};
use scl_lib::api_objects::SeparationContext;

use crate::error::L2CtrlError;

/// Represents the current local state of a remote node for a particular
/// [SeparationContext], i.e. includes information about Linux bridges and
/// tap devices inside Linux network namespaces.
#[derive(Clone, Debug, PartialEq)]
pub struct RemoteNodeLocalState {
    /// The referential [SeparationContext] used to obtain information about
    /// the local state of a remote node.
    pub sc: SeparationContext,
    /// Contains information about the local state of a remote node.
    pub net_ns_state: Option<NetNamespaceState>,
}

impl RemoteNodeLocalState {
    /// Obtains the current local state of a remote node via Node API.
    pub async fn current(
        node_client: &NodeClient<NodeL2NetApi>,
        node_url: &str,
        referential_sc: &SeparationContext,
    ) -> Result<Self, L2CtrlError> {
        let result = node_client
            .api
            .get_net_namespace_state(node_url, &referential_sc.vlan_tag)
            .await?;
        Ok(RemoteNodeLocalState {
            sc: referential_sc.clone(),
            net_ns_state: result,
        })
    }
}
