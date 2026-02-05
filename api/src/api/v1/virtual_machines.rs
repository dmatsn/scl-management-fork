// SPDX-License-Identifier: EUPL-1.2
use std::sync::Arc;

#[cfg(feature = "openapi")]
use aide::transform::{TransformOperation, TransformPathItem};

use axum::extract::rejection::JsonRejection;
use axum::extract::{Path, Query, State};
use axum::response::Result;
use axum::Json;
use etcd_client::GetOptions;
#[cfg(feature = "openapi")]
use node_lib::aide_helpers::constants::status_code_mappings::{ACCEPTED, CREATED, NO_CONTENT, OK};
use node_lib::aide_helpers::router::RouterType;
use node_lib::register_documented_route;
use scl_lib::api_objects::{SclName, SclObject, VirtualMachine};

use crate::api::v1::request_params::separation_contexts::ParamsScName;
use crate::api::v1::request_params::virtual_machines::{NodeQueryFilter, ParamsScAndVmNames};
use crate::api::v1::response::{AcceptedResponse, CreatedResponse, NoContentResponse, OkResponse};
use crate::api::v1::separation_contexts::get_sc_by_name;
use crate::api::v1::{
    response, validate_url_name_or_sc_parameters, watch_db_resource, SclEventStream,
};
use crate::api::ServerState;
use crate::db::SynchronizedAccess;
use crate::register_scl_route;

/// Returns an axum Router with all routes related to VMs.
pub fn routes() -> RouterType<Arc<ServerState>> {
    let mut router = RouterType::new();

    register_scl_route!(router, "/vms", docs_vms_api, [
        HttpMethod::Get => get_all_vms, docs_get_all_vms
    ]);

    register_scl_route!(router, "/scs/{sc_name}/vms", docs_vms_api, [
        HttpMethod::Get => get_all_vms_by_sc, docs_get_all_vms_by_sc
        HttpMethod::Post => create_vm_by_sc, docs_create_vm_by_sc
    ]);

    register_scl_route!(router, "/scs/{sc_name}/vms/{name}", docs_vms_api, [
        HttpMethod::Get => get_vm_by_sc, docs_get_vm_by_sc
        HttpMethod::Delete => delete_vm_by_sc, docs_delete_vm_by_sc
        HttpMethod::Put => update_vm_by_sc, docs_update_vm_by_sc
    ]);

    register_scl_route!(router, "/watch/vms", docs_vms_api, [
        HttpMethod::Get => watch_vms, docs_watch_vms
    ]);

    router
}

#[cfg(feature = "openapi")]
fn docs_vms_api(op: TransformPathItem) -> TransformPathItem {
    op.tag("Virtual Machines (VMs)")
}

async fn get_all_vms(
    State(state): State<Arc<ServerState>>,
    Query(node): Query<NodeQueryFilter>,
) -> OkResponse<Vec<VirtualMachine>> {
    let vms = VirtualMachine::fetch_all_from_db_synced(&state.db).await?;
    match node.node {
        None => response::ok(vms),
        Some(node) => {
            let node = SclName::try_from(node)?;
            let vms: Vec<_> = vms
                .into_iter()
                .filter(|vm| match vm.status.condition() {
                    Some(condition) => condition.assigned_node == node,
                    None => false,
                })
                .collect();
            response::ok(vms)
        }
    }
}

#[cfg(feature = "openapi")]
fn docs_get_all_vms(op: TransformOperation) -> TransformOperation {
    op.summary("List all VMs of all SCs")
        .response::<{ OK.0 }, Json<Vec<VirtualMachine>>>()
}

async fn get_all_vms_by_sc(
    State(state): State<Arc<ServerState>>,
    Path(params): Path<ParamsScName>,
) -> OkResponse<Vec<VirtualMachine>> {
    get_sc_by_name(params.sc_name.as_str(), &state.db).await?;

    let key = VirtualMachine::db_key(params.sc_name.as_str(), None);
    let options = GetOptions::new().with_prefix();
    let vms = VirtualMachine::fetch_from_db_synced(key, Some(options), &state.db).await?;
    response::ok(vms)
}

#[cfg(feature = "openapi")]
fn docs_get_all_vms_by_sc(op: TransformOperation) -> TransformOperation {
    op.summary("List all VMs of the specified SC")
        .response::<{ OK.0 }, Json<Vec<VirtualMachine>>>()
}

async fn get_vm_by_sc(
    State(state): State<Arc<ServerState>>,
    Path(params): Path<ParamsScAndVmNames>,
) -> OkResponse<VirtualMachine> {
    let key = VirtualMachine::db_key(params.sc_name.as_str(), params.name.as_str());
    let vm = VirtualMachine::fetch_one_from_db_synced(key, &state.db).await?;
    response::ok(vm)
}

#[cfg(feature = "openapi")]
fn docs_get_vm_by_sc(op: TransformOperation) -> TransformOperation {
    op.summary("Show a single VM")
        .response::<{ OK.0 }, Json<VirtualMachine>>()
}

async fn delete_vm_by_sc(
    State(state): State<Arc<ServerState>>,
    Path(params): Path<ParamsScAndVmNames>,
) -> AcceptedResponse<()> {
    let key = VirtualMachine::db_key(params.sc_name.as_str(), params.name.as_str());
    VirtualMachine::dispatch_delete_synced(key, &state.db).await?;
    response::accepted()
}

#[cfg(feature = "openapi")]
fn docs_delete_vm_by_sc(op: TransformOperation) -> TransformOperation {
    op.summary("Mark VM for deletion")
        .response_with::<{ ACCEPTED.0 }, (), _>(|res| res.description(ACCEPTED.1))
}

async fn create_vm_by_sc(
    State(state): State<Arc<ServerState>>,
    Path(params): Path<ParamsScName>,
    vm: Result<Json<VirtualMachine>, JsonRejection>,
) -> CreatedResponse<VirtualMachine> {
    let Json(vm) = vm?;
    validate_url_name_or_sc_parameters(&vm, None, Some(&params.sc_name))?;
    let vm = VirtualMachine::store_new_and_then_get_synced(vm, &state.db).await?;
    response::created(&vm.get_api_endpoint(), vm)
}

#[cfg(feature = "openapi")]
fn docs_create_vm_by_sc(op: TransformOperation) -> TransformOperation {
    op.summary("Create VM")
        .response::<{ CREATED.0 }, Json<VirtualMachine>>()
}

async fn update_vm_by_sc(
    State(state): State<Arc<ServerState>>,
    Path(params): Path<ParamsScAndVmNames>,
    vm: Result<Json<VirtualMachine>, JsonRejection>,
) -> NoContentResponse<()> {
    let Json(vm) = vm?;
    validate_url_name_or_sc_parameters(&vm, Some(&params.name), Some(&params.sc_name))?;
    VirtualMachine::dispatch_update_synced(vm, &state.db).await?;
    response::no_content()
}

#[cfg(feature = "openapi")]
fn docs_update_vm_by_sc(op: TransformOperation) -> TransformOperation {
    op.summary("Update VM")
        .response_with::<{ NO_CONTENT.0 }, (), _>(|res| res.description(NO_CONTENT.1))
}

async fn watch_vms(State(state): State<Arc<ServerState>>) -> SclEventStream {
    watch_db_resource::<VirtualMachine>(state).await
}

#[cfg(feature = "openapi")]
fn docs_watch_vms(op: TransformOperation) -> TransformOperation {
    op.summary("Receive a stream of VM changes")
        .response::<{ OK.0 }, Json<scl_lib::api_objects::SclEvent<VirtualMachine>>>()
}

#[cfg(test)]
mod unit_tests {
    use crate::api::local_utils::testing::{
        unit_test_check_endpoint_against_all_data, unit_test_check_endpoint_against_data,
    };

    use super::*;

    #[tokio::test]
    async fn test_get_all_vms() {
        unit_test_check_endpoint_against_all_data(
            "../test/json_examples/vms/sc-01/",
            |server_state| async {
                get_all_vms(State(server_state), Query(NodeQueryFilter { node: None })).await
            },
        )
        .await;
    }

    #[tokio::test]
    async fn test_get_vm_by_sc() {
        unit_test_check_endpoint_against_data(
            "../test/json_examples/vms/sc-01/vm-01.json",
            |server_state| async {
                get_vm_by_sc(
                    State(server_state),
                    Path(ParamsScAndVmNames {
                        sc_name: "sc-01".into(),
                        name: "vm-01".into(),
                    }),
                )
                .await
            },
        )
        .await;
    }
}
