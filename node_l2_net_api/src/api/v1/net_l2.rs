// SPDX-License-Identifier: GPL-2.0-only
#[cfg(feature = "openapi")]
use aide::transform::{TransformOperation, TransformPathItem};
use axum::{
    extract::{Path, State},
    Json,
};
use log::info;
#[cfg(feature = "openapi")]
use node_lib::aide_helpers::constants::status_code_mappings;
use node_lib::{
    aide_helpers::router::RouterType,
    api_objects::net_l2::{
        dto::{NetNamespaceState, TapDevice},
        request_params::{ParamsTapName, VlanTagParameter},
    },
    manager_utils::{
        linux_networking::{derive_bridge_name_from, derive_net_ns_name_from, ip_link, ip_netns},
        run_command,
    },
    register_documented_route,
};
use scl_lib::api_objects::VlanTag;
use scl_lib::LogError;
use std::sync::Arc;

use crate::api::response::ErrorResponse;
use crate::api::ServerState;
use crate::derive_vlan_subinterface_name;

/// Returns an axum [RouterType] with all routes related to L2 network manager.
pub fn routes() -> RouterType<Arc<ServerState>> {
    let mut router = RouterType::new();

    register_documented_route!(router, "/vlans", docs_vlan, [
        HttpMethod::Post => create_vlan, docs_create_vlan
    ]);
    register_documented_route!(router, "/vlans/:vlan_tag", docs_vlan, [
        HttpMethod::Get => get_net_namespace_state, docs_get_net_namespace_state
        HttpMethod::Delete => delete_vlan, docs_delete_vlan
    ]);
    register_documented_route!(router, "/vlans/:vlan_tag/dev", docs_tap_devices, [
        HttpMethod::Post => create_tap_device, docs_create_tap_device
    ]);
    register_documented_route!(router, "/vlans/:vlan_tag/dev/:tap_name", docs_tap_devices, [
        HttpMethod::Delete => delete_tap_device, docs_delete_tap_device
    ]);

    RouterType::new().nest("/net/l2/v1", router)
}

#[cfg(feature = "openapi")]
fn docs_vlan(op: TransformPathItem) -> TransformPathItem {
    op.tag("VLAN Management")
}

/// Testing with curl via CLI:
///
/// ```console
/// $ VLAN_TAG=123
/// $ curl -X POST -H 'Content-Type: application/json' http://127.0.0.1:9000/net/l2/v1/vlans -d ${VLAN_TAG}
/// ```
async fn create_vlan(
    State(state): State<Arc<ServerState>>,
    vlan_tag: Json<VlanTag>,
) -> Result<(), ErrorResponse> {
    info!(">> create_vlan(), vlan_tag={:?}", vlan_tag);
    let net_ns_name = derive_net_ns_name_from(&vlan_tag);
    let bridge_name = derive_bridge_name_from(&vlan_tag);

    let has_net_ns = ip_netns::get_net_ns_names(run_command)?
        .iter()
        .any(|ns_name| *ns_name == net_ns_name);

    if !has_net_ns {
        ip_netns::create_network_namespace_and_enable_lo(run_command, &net_ns_name)?;
        ip_link::create_bridge(run_command, &bridge_name, Some(&net_ns_name))?;
        ip_link::enable_network_device(run_command, &bridge_name, Some(&net_ns_name))?;

        // Configure actual VLAN for multi-node communication if VLAN gateway interface is configured.
        if let Some(gateway) = state.vlan_gateway() {
            // Create VLAN subinterface, move it to network namespace, and connect it to the bridge.
            let vlan_subinterface = derive_vlan_subinterface_name(gateway, &vlan_tag).log_err()?;
            ip_link::create_vlan_subinterface(run_command, gateway, &vlan_tag, &vlan_subinterface)?;
            ip_link::move_interface_to_netns(run_command, &vlan_subinterface, &net_ns_name)?;
            ip_link::link_device_with_bridge(
                run_command,
                Some(&net_ns_name),
                &bridge_name,
                &vlan_subinterface,
            )?;
            ip_link::enable_network_device(run_command, &vlan_subinterface, Some(&net_ns_name))?;
        }
    } else {
        let error_msg = format!(
            "The network namespace \"{net_ns_name}\" already exists for VLAN {}.",
            vlan_tag.0
        );
        return Err(ErrorResponse::conflict(&error_msg));
    }

    Ok(())
}

#[cfg(feature = "openapi")]
fn docs_create_vlan(op: TransformOperation) -> TransformOperation {
    op.summary("Create VLAN")
        .response::<{ status_code_mappings::OK.0 }, ()>()
}

/// Testing with curl via CLI:
///
/// ```console
/// $ VLAN_TAG=123
/// $ curl -X GET http://127.0.0.1:9000/net/l2/v1/vlans/${VLAN_TAG}
/// ```
async fn get_net_namespace_state(
    Path(vlan_tag): Path<VlanTagParameter>,
) -> Result<Json<NetNamespaceState>, ErrorResponse> {
    let vlan_tag = vlan_tag.vlan_tag;
    info!(">> get_net_namespace_state(), vlan_tag={:?}", &vlan_tag);
    let net_ns_name = derive_net_ns_name_from(&vlan_tag);

    let has_net_ns = ip_netns::netns_exists(run_command, &net_ns_name)?;

    if has_net_ns {
        let bridges = ip_link::get_bridge_names(run_command, &net_ns_name)?;

        // Note: Identify master device names for *multiple* tap device names at once
        // instead of calling get_master_device N times if performance is too bad.
        let taps = ip_link::get_tap_names(run_command, &net_ns_name)?
            .into_iter()
            .map(|tap| {
                Ok(TapDevice {
                    master: ip_link::get_master_device(run_command, &net_ns_name, &tap)?,
                    name: tap,
                })
            })
            .collect::<Result<Vec<TapDevice>, ErrorResponse>>()?;

        Ok(Json(NetNamespaceState {
            ns_name: net_ns_name,
            bridges,
            taps,
        }))
    } else {
        let error_msg =
            format!("The network namespace \"{net_ns_name}\" does not exist for VLAN {vlan_tag}.");
        Err(ErrorResponse::not_found(&error_msg))
    }
}

#[cfg(feature = "openapi")]
fn docs_get_net_namespace_state(op: TransformOperation) -> TransformOperation {
    op.summary("Show detailed VLAN / network state of the node")
        .response::<{ status_code_mappings::OK.0 }, Json<NetNamespaceState>>()
}

/// Testing with curl via CLI:
///
/// ```console
/// $ VLAN_TAG=123
/// $ curl -X DELETE http://127.0.0.1:9000/net/l2/v1/vlans/${VLAN_TAG}
/// ```
async fn delete_vlan(Path(vlan_tag): Path<VlanTagParameter>) -> Result<(), ErrorResponse> {
    info!(">> delete_vlan(), vlan_tag={:?}", &vlan_tag.vlan_tag);
    let net_ns_name = derive_net_ns_name_from(&vlan_tag.vlan_tag);
    ip_netns::remove_network_namespace(run_command, &net_ns_name)?;

    // Note: VLAN subinterface gets deleted with the network namespace, so no need for action.

    Ok(())
}

#[cfg(feature = "openapi")]
fn docs_delete_vlan(op: TransformOperation) -> TransformOperation {
    op.summary("Delete VLAN")
        .response::<{ status_code_mappings::NO_CONTENT.0 }, ()>()
}

#[cfg(feature = "openapi")]
fn docs_tap_devices(op: TransformPathItem) -> TransformPathItem {
    op.tag("Tap Device Management")
}

/// Testing with curl via CLI:
///
/// ```console
/// $ VLAN_TAG=123
/// $ TAP_NAME=XXX
/// $ curl -X POST -H 'Content-Type: application/json' http://127.0.0.1:9000/net/l2/v1/vlans/${VLAN_TAG}/dev -d '{ "tap_name": "'${TAP_NAME}'" }'
/// ```
async fn create_tap_device(
    Path(vlan_tag): Path<VlanTagParameter>,
    params: Json<ParamsTapName>,
) -> Result<(), ErrorResponse> {
    let vlan_tag = vlan_tag.vlan_tag;
    info!(
        ">> create_tap_device(), vlan_tag={:?}, dto={:?}",
        vlan_tag, params
    );

    let net_ns_name = derive_net_ns_name_from(&vlan_tag);
    let bridge_name = derive_bridge_name_from(&vlan_tag);

    let has_tap = ip_link::get_tap_names(run_command, &net_ns_name)?
        .iter()
        .any(|tap_name| *tap_name == params.tap_name);

    if !has_tap {
        ip_link::create_tap_device(run_command, &net_ns_name, &params.tap_name)?;
    } else {
        let error_msg = format!(
            "The tap device \"{}\" already exists for VLAN {}.",
            params.tap_name, &vlan_tag
        );
        return Err(ErrorResponse::conflict(&error_msg));
    }

    let has_default_bridge = ip_link::get_bridge_names(run_command, &net_ns_name)?
        .iter()
        .any(|br_name| *br_name == bridge_name);

    if has_default_bridge {
        ip_link::link_device_with_bridge(
            run_command,
            Some(&net_ns_name),
            &bridge_name,
            &params.tap_name,
        )?;
    } else {
        let error_msg = format!(
            "Default bridge {net_ns_name}/{bridge_name} does not exist for VLAN {vlan_tag}"
        );
        return Err(ErrorResponse::not_found(&error_msg));
    }

    Ok(())
}

#[cfg(feature = "openapi")]
fn docs_create_tap_device(op: TransformOperation) -> TransformOperation {
    op.summary("Create tap device")
        .response::<{ status_code_mappings::NO_CONTENT.0 }, ()>()
}

/// Testing with curl via CLI:
///
/// ```console
/// $ VLAN_TAG=123
/// $ TAP_NAME=XXX
/// $ curl -X DELETE http://127.0.0.1:9000/net/l2/v1/vlans/${VLAN_TAG}/dev/${TAP_NAME}
/// ```
async fn delete_tap_device(
    Path(vlan_tag): Path<VlanTagParameter>,
    Path(tap_name): Path<ParamsTapName>,
) -> Result<(), ErrorResponse> {
    info!(
        ">> delete_tap_device(), vlan_tag={}, tap_name={}",
        &vlan_tag.vlan_tag, &tap_name.tap_name
    );
    let net_ns_name = derive_net_ns_name_from(&vlan_tag.vlan_tag);
    ip_link::delete_tap_device(run_command, &net_ns_name, &tap_name.tap_name)?;
    Ok(())
}

#[cfg(feature = "openapi")]
fn docs_delete_tap_device(op: TransformOperation) -> TransformOperation {
    op.summary("Delete tap device")
        .response::<{ status_code_mappings::NO_CONTENT.0 }, ()>()
}
