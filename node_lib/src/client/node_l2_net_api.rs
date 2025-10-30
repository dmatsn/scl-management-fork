// SPDX-License-Identifier: GPL-2.0-only
use reqwest::{Client, StatusCode};

use scl_lib::{api_objects::VlanTag, LogError};

use crate::api_objects::net_l2::{dto::NetNamespaceState, request_params::ParamsTapName};

use super::{error::ClientError, NodeApi};

/// The common URL prefix used by all endpoints to access the Node's L2 network manager API.
const URL_PREFIX_NODE_API_L2_VLANS: &str = "/net/l2/v1/vlans";

/// The representation of the HTTP client for interacting with the open endpoints of
/// the Node's L2 network manager API service.
#[derive(Clone)]
pub struct NodeL2NetApi {
    client: Client,
}

impl NodeApi for NodeL2NetApi {
    fn new(client: &Client) -> Self {
        Self {
            client: client.clone(),
        }
    }
}

impl NodeL2NetApi {
    /// Returns the current state of the network namespace for a specific VLAN.
    pub async fn get_net_namespace_state(
        &self,
        node_url: &str,
        vlan_tag: &VlanTag,
    ) -> Result<Option<NetNamespaceState>, ClientError> {
        let url = format!("{node_url}{URL_PREFIX_NODE_API_L2_VLANS}/{vlan_tag}");

        let response = self.client.get(url).send().await.log_err()?;

        if response.status() == StatusCode::NOT_FOUND {
            Ok(None)
        } else {
            let net_ns_info = response
                .error_for_status()
                .log_err()?
                .json::<NetNamespaceState>()
                .await?;
            Ok(Some(net_ns_info))
        }
    }

    /// Creates a new VLAN.
    pub async fn create_vlan(&self, node_url: &str, vlan_tag: &VlanTag) -> Result<(), ClientError> {
        let url = format!("{node_url}{URL_PREFIX_NODE_API_L2_VLANS}");
        self.client
            .post(url)
            .json(vlan_tag)
            .send()
            .await
            .log_err()?
            .error_for_status()
            .log_err()?;
        Ok(())
    }

    /// Deletes the VLAN.
    pub async fn delete_vlan(&self, node_url: &str, vlan_tag: &VlanTag) -> Result<(), ClientError> {
        let url = format!("{node_url}{URL_PREFIX_NODE_API_L2_VLANS}/{vlan_tag}");
        self.client
            .delete(url)
            .send()
            .await
            .log_err()?
            .error_for_status()
            .log_err()?;
        Ok(())
    }

    /// Creates a new VM connector, aka tap device.
    pub async fn create_tap_device(
        &self,
        node_url: &str,
        vlan_tag: &VlanTag,
        tap_name: &str,
    ) -> Result<(), ClientError> {
        let url = format!("{node_url}{URL_PREFIX_NODE_API_L2_VLANS}/{vlan_tag}/dev");
        self.client
            .post(url)
            .json(&ParamsTapName {
                tap_name: tap_name.to_owned(),
            })
            .send()
            .await
            .log_err()?
            .error_for_status()
            .log_err()?;
        Ok(())
    }

    /// Deletes the VM connector, aka tap device.
    pub async fn delete_tap_device(
        &self,
        node_url: &str,
        vlan_tag: &VlanTag,
        tap_name: &str,
    ) -> Result<(), ClientError> {
        let url = format!("{node_url}{URL_PREFIX_NODE_API_L2_VLANS}/{vlan_tag}/dev/{tap_name}");
        self.client
            .delete(url)
            .send()
            .await
            .log_err()?
            .error_for_status()
            .log_err()?;
        Ok(())
    }
}
