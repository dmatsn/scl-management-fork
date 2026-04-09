// SPDX-License-Identifier: EUPL-1.2
#[cfg(feature = "openapi")]
use aide::transform::{TransformOperation, TransformPathItem};
use axum::{
    extract::{Path, Query, State},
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

use crate::dto::{UuidParameter, UuidQuery, Volume, VolumeConfig};
use crate::volumes::{VolumeManager, VolumeManagerError};

type Result<T> = std::result::Result<T, VolumeManagerError>;

impl IntoResponse for VolumeManagerError {
    fn into_response(self) -> Response {
        use VolumeManagerError::*;

        match &self {
            VolumeDoesNotExist => (StatusCode::NOT_FOUND, self.to_string()).into_response(),
            ChecksumMissmatch(_, _)
            | CloudInit(_)
            | Http(_)
            | UncertainRemoteImageSize
            | RemoteImageExceedsVolumeSize
            | VolumeIsBusy => (StatusCode::BAD_REQUEST, self.to_string()).into_response(),
            UpdateDenied => (StatusCode::FORBIDDEN, self.to_string()).into_response(),
            Unsupported => (StatusCode::NOT_IMPLEMENTED, self.to_string()).into_response(),
            _ => (StatusCode::INTERNAL_SERVER_ERROR, self.to_string()).into_response(),
        }
    }
}

/// Returns a [`RouterType`] object containing all `/volumes` endpoints.
pub fn router() -> RouterType<super::service::AppState> {
    let mut router = RouterType::new();

    register_documented_route!(router, "/volumes", docs_volumes, [
        HttpMethod::Get => get_volumes, docs_get_volumes
        HttpMethod::Post => post_volume, docs_post_volume
    ]);

    register_documented_route!(router, "/volumes/{uuid}", docs_volumes, [
        HttpMethod::Get => get_volume, docs_get_volume
        HttpMethod::Delete => delete_volume, docs_delete_volume
    ]);

    router
}

#[cfg(feature = "openapi")]
fn docs_volumes(op: TransformPathItem) -> TransformPathItem {
    op.tag("Volume Management")
}

/// Returns a JSON list of all [`Volume`] identifiers.
async fn get_volumes(State(vm): State<VolumeManager>) -> Result<Json<Vec<Uuid>>> {
    debug!("GET /volumes");
    vm.get_volumes_uuid().await.map(Json)
}

#[cfg(feature = "openapi")]
fn docs_get_volumes(op: TransformOperation) -> TransformOperation {
    op.summary("List all Volumes")
        .response::<{ status_code_mappings::OK.0 }, Json<Vec<String>>>()
}

/// Returns the [`Volume`] as a JSON object identified by the specified [`Uuid`].
async fn get_volume(
    State(vm): State<VolumeManager>,
    Path(UuidParameter { uuid }): Path<UuidParameter>,
) -> Result<Json<Volume>> {
    debug!("GET /volumes/{}", &uuid);
    let v = vm.get_volume(&uuid).await?;
    Ok(Json(v))
}

#[cfg(feature = "openapi")]
fn docs_get_volume(op: TransformOperation) -> TransformOperation {
    op.summary("Show Volume")
        .response::<{ status_code_mappings::OK.0 }, Json<Volume>>()
}

/// Creates a [`Volume`] with an ID provided via the optional [`Uuid`] parameter or a
/// randomly generated one. Returns the uuid. Creating multiple volumes with
/// the same UUID will be denied.
async fn post_volume(
    State(vm): State<VolumeManager>,
    Query(uuid): Query<UuidQuery>,
    Json(vol_config): Json<VolumeConfig>,
) -> Result<Json<Uuid>> {
    let uuid = match uuid.uuid {
        None => {
            let u = Uuid::new_v4();
            debug!("POST /volumes: {:?}, assigned {}", vol_config, &u);
            u
        }
        Some(u) => {
            debug!("POST /volumes/{}: {:?}", &u, vol_config);
            u
        }
    };

    vm.create_volume(&uuid, &vol_config).await?;
    Ok(Json(uuid))
}

#[cfg(feature = "openapi")]
fn docs_post_volume(op: TransformOperation) -> TransformOperation {
    let op = op.summary("Create Volume");
    op.response::<{ status_code_mappings::OK.0 }, Json<Uuid>>()
}

/// Deletes the [`Volume`] with the specified [`Uuid`].
///
/// Returns an error if no [`Volume`] exists for the specified [`Uuid`].
async fn delete_volume(
    State(vm): State<VolumeManager>,
    Path(UuidParameter { uuid }): Path<UuidParameter>,
) -> Result<Json<Uuid>> {
    debug!("DELETE /volumes/{}", &uuid);
    vm.delete_volume(&uuid).await?;
    Ok(Json(uuid))
}

#[cfg(feature = "openapi")]
fn docs_delete_volume(op: TransformOperation) -> TransformOperation {
    op.summary("Delete Volume")
        .response::<{ status_code_mappings::OK.0 }, Json<Uuid>>()
}
