// SPDX-License-Identifier: EUPL-1.2
#[cfg(feature = "openapi")]
use aide::transform::{TransformOperation, TransformPathItem};
use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
#[cfg(feature = "openapi")]
use node_lib::aide_helpers::constants::status_code_mappings;
use node_lib::aide_helpers::router::RouterType;
use node_lib::register_documented_route;
use tracing::log::debug;
use uuid::Uuid;

use crate::dto::{UuidParameter, Vm, VmConfig};
use crate::hypervisors::{Hypervisor, HypervisorError};

pub type HypervisorState = std::sync::Arc<dyn Hypervisor>;

type Result<T> = std::result::Result<T, HypervisorError>;

impl IntoResponse for HypervisorError {
    fn into_response(self) -> Response {
        use HypervisorError::*;
        match self {
            BadInputs(_) => (StatusCode::BAD_REQUEST, self.to_string()).into_response(),
            VmNotFound => (StatusCode::NOT_FOUND, self.to_string()).into_response(),
            Application(_)
            | Parsing(_)
            | Vmm(_)
            | Io(_)
            | LiveUpdateFailedWithDrift(_)
            | LiveUpdateFailedWithoutDrift(_) => {
                (StatusCode::INTERNAL_SERVER_ERROR, self.to_string()).into_response()
            }
            InsufficientResources(_) => {
                (StatusCode::SERVICE_UNAVAILABLE, self.to_string()).into_response()
            }
        }
    }
}

/// Returns a [RouterType] object containing all `/vms` endpoints.
pub fn router() -> RouterType<super::service::AppState> {
    let mut router = RouterType::new();

    register_documented_route!(router, "/vms", docs_vm, [
        HttpMethod::Get => get_vms, docs_get_vms
    ]);

    register_documented_route!(router, "/vms/{uuid}", docs_vm, [
        HttpMethod::Get => get_vm, docs_get_vm
        HttpMethod::Put => put_vm, docs_put_vm
        HttpMethod::Delete => delete_vm, docs_delete_vm
    ]);

    register_documented_route!(router, "/vms/{uuid}/start", docs_vm, [
        HttpMethod::Put => put_vm_start, docs_put_vm_start
    ]);

    register_documented_route!(router, "/vms/{uuid}/stop", docs_vm, [
        HttpMethod::Put => put_vm_stop, docs_put_vm_stop
    ]);

    register_documented_route!(router, "/vms/{uuid}/shutdown", docs_vm, [
        HttpMethod::Put => put_vm_shutdown, docs_put_vm_shutdown
    ]);

    router
}

#[cfg(feature = "openapi")]
fn docs_vm(op: TransformPathItem) -> TransformPathItem {
    op.tag("VM Management")
}

/// Returns a JSON list of all created [Vm]s.
async fn get_vms(State(hv): State<HypervisorState>) -> Result<Json<Vec<Uuid>>> {
    debug!("GET /vms");
    hv.vm_list().await.map(Json)
}

#[cfg(feature = "openapi")]
fn docs_get_vms(op: TransformOperation) -> TransformOperation {
    op.summary("List all VMs")
        .response::<{ status_code_mappings::OK.0 }, Json<Vec<String>>>()
}

/// Returns a [Vm] as a JSON object identified by the specified [Uuid].
///
/// Returns an error if no [Vm] exists for the specified [Uuid].
async fn get_vm(
    State(hv): State<HypervisorState>,
    Path(UuidParameter { uuid }): Path<UuidParameter>,
) -> Result<Json<Vm>> {
    debug!("GET /vms/{}", &uuid);
    Ok(Json(hv.vm_status(&uuid).await?))
}

#[cfg(feature = "openapi")]
fn docs_get_vm(op: TransformOperation) -> TransformOperation {
    op.summary("Show VM")
        .response::<{ status_code_mappings::OK.0 }, Json<Vm>>()
}

/// Creates a [Vm] with the specified [Uuid] based on the provided [VmConfig] and returns the
/// resulting [Vm] as a JSON object.
///
/// Updates are not allowed, so an error is returned if a [Vm] already exists for the specified
/// [Uuid].
async fn put_vm(
    State(hv): State<HypervisorState>,
    Path(UuidParameter { uuid }): Path<UuidParameter>,
    Json(vm_config): Json<VmConfig>,
) -> Result<Json<Vm>> {
    debug!("PUT /vms/{}: {:?}", &uuid, vm_config);
    let _lock = hv.write_lock(&uuid).await;
    hv.vm_put(&uuid, &vm_config).await?;
    Ok(Json(hv.vm_status(&uuid).await?))
}

#[cfg(feature = "openapi")]
fn docs_put_vm(op: TransformOperation) -> TransformOperation {
    let op = op.summary("Create VM");
    op.description("Updates are not permitted.")
        .response::<{ status_code_mappings::OK.0 }, Json<Vm>>()
}

/// Starts the [Vm] with the specified [Uuid].
///
/// Returns an error if no [Vm] exists for the specified [Uuid].
/// Does nothing if the [Vm] is already running.
async fn put_vm_start(
    State(hv): State<HypervisorState>,
    Path(UuidParameter { uuid }): Path<UuidParameter>,
) -> Result<Json<Vm>> {
    debug!("PUT /vms/{}/start", &uuid);
    let _lock = hv.write_lock(&uuid).await;
    hv.vm_start(&uuid).await?;
    Ok(Json(hv.vm_status(&uuid).await?))
}

#[cfg(feature = "openapi")]
fn docs_put_vm_start(op: TransformOperation) -> TransformOperation {
    op.summary("Start VM")
        .response::<{ status_code_mappings::OK.0 }, Json<Vm>>()
}

/// Stops the [Vm] with the specified [Uuid].
///
/// Returns an error if no [Vm] exists for the specified [Uuid].
/// Does nothing if the [Vm] is already stopped.
async fn put_vm_stop(
    State(hv): State<HypervisorState>,
    Path(UuidParameter { uuid }): Path<UuidParameter>,
) -> Result<Json<Vm>> {
    debug!("PUT /vms/{}/stop", uuid);
    let _lock = hv.write_lock(&uuid).await;
    hv.vm_stop(&uuid).await?;
    Ok(Json(hv.vm_status(&uuid).await?))
}

#[cfg(feature = "openapi")]
fn docs_put_vm_stop(op: TransformOperation) -> TransformOperation {
    op.summary("Stop VM")
        .response::<{ status_code_mappings::OK.0 }, Json<Vm>>()
}

/// Gracefully stops the [Vm] with the specified [Uuid].
///
/// Returns an error if no [Vm] exists for the specified [Uuid].
/// Does nothing if the [Vm] is already stopped.
async fn put_vm_shutdown(
    State(hv): State<HypervisorState>,
    Path(UuidParameter { uuid }): Path<UuidParameter>,
) -> Result<Json<Vm>> {
    debug!("PUT /vms/{}/shutdown", uuid);
    let _lock = hv.write_lock(&uuid).await;
    hv.vm_graceful_shutdown(&uuid).await?;
    Ok(Json(hv.vm_status(&uuid).await?))
}

#[cfg(feature = "openapi")]
fn docs_put_vm_shutdown(op: TransformOperation) -> TransformOperation {
    op.summary("Gracefully stop VM")
        .response::<{ status_code_mappings::OK.0 }, Json<Vm>>()
}

/// Deletes the [Vm] with the specified [Uuid].
///
/// Returns an error if no [Vm] exists for the specified [Uuid].
async fn delete_vm(
    State(hv): State<HypervisorState>,
    Path(UuidParameter { uuid }): Path<UuidParameter>,
) -> Result<()> {
    debug!("DELETE /vms/{}", &uuid);
    let _lock = hv.write_lock(&uuid).await; // Not strictly necessary since we remove all VM state.
    hv.vm_delete(&uuid).await
}

#[cfg(feature = "openapi")]
fn docs_delete_vm(op: TransformOperation) -> TransformOperation {
    op.summary("Delete VM")
        .response::<{ status_code_mappings::OK.0 }, Json<Vm>>()
}
