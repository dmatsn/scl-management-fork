// SPDX-License-Identifier: EUPL-1.2
use std::sync::Arc;

#[cfg(feature = "openapi")]
use aide::transform::{TransformOperation, TransformPathItem};

use axum::extract::rejection::JsonRejection;
use axum::extract::{Path, State};
use axum::response::Result;
use axum::Json;
use etcd_client::GetOptions;
#[cfg(feature = "openapi")]
use node_lib::aide_helpers::constants::status_code_mappings::{ACCEPTED, CREATED, NO_CONTENT, OK};
use node_lib::aide_helpers::router::RouterType;
use node_lib::register_documented_route;
use scl_lib::api_objects::{SclObject, Volume};

use crate::api::v1::request_params::separation_contexts::ParamsScName;
use crate::api::v1::request_params::volumes::ParamsScAndVolumeNames;
use crate::api::v1::response::{AcceptedResponse, CreatedResponse, NoContentResponse, OkResponse};
use crate::api::v1::separation_contexts::get_sc_by_name;
use crate::api::v1::{
    response, validate_url_name_or_sc_parameters, watch_db_resource, SclEventStream,
};
use crate::api::ServerState;
use crate::db::SynchronizedAccess;
use crate::register_scl_route;

/// Returns an axum Router with all routes related to Volumes.
pub fn routes() -> RouterType<Arc<ServerState>> {
    let mut router = RouterType::new();

    register_scl_route!(router, "/volumes", docs_volumes_api, [
        HttpMethod::Get => get_all_volumes, docs_get_all_volumes
    ]);

    register_scl_route!(router, "/scs/{sc_name}/volumes", docs_volumes_api, [
        HttpMethod::Get => get_all_volumes_by_sc, docs_get_all_volumes_by_sc
        HttpMethod::Post => create_volume_by_sc, docs_create_volume_by_sc
    ]);

    register_scl_route!(router, "/scs/{sc_name}/volumes/{name}", docs_volumes_api, [
        HttpMethod::Get => get_volume_by_sc, docs_get_volume_by_sc
        HttpMethod::Delete => delete_volume_by_sc, docs_delete_volume_by_sc
        HttpMethod::Put => update_volume_by_sc, docs_update_volume_by_sc
    ]);

    register_scl_route!(router, "/watch/volumes", docs_volumes_api, [
        HttpMethod::Get => watch_volumes, docs_watch_volumes
    ]);

    router
}

#[cfg(feature = "openapi")]
fn docs_volumes_api(op: TransformPathItem) -> TransformPathItem {
    op.tag("Volumes")
}

async fn get_all_volumes(State(state): State<Arc<ServerState>>) -> OkResponse<Vec<Volume>> {
    response::ok(Volume::fetch_all_from_db_synced(&state.db).await?)
}

#[cfg(feature = "openapi")]
fn docs_get_all_volumes(op: TransformOperation) -> TransformOperation {
    op.summary("List all volumes of all SCs")
        .response::<{ OK.0 }, Json<Vec<Volume>>>()
}

async fn get_all_volumes_by_sc(
    State(state): State<Arc<ServerState>>,
    Path(params): Path<ParamsScName>,
) -> OkResponse<Vec<Volume>> {
    get_sc_by_name(params.sc_name.as_str(), &state.db).await?;

    let key = Volume::db_key(params.sc_name.as_str(), None);
    let options = GetOptions::new().with_prefix();
    response::ok(Volume::fetch_from_db_synced(key, Some(options), &state.db).await?)
}

#[cfg(feature = "openapi")]
fn docs_get_all_volumes_by_sc(op: TransformOperation) -> TransformOperation {
    op.summary("List all volumes of the specified SC")
        .response::<{ OK.0 }, Json<Vec<Volume>>>()
}

async fn get_volume_by_sc(
    State(state): State<Arc<ServerState>>,
    Path(params): Path<ParamsScAndVolumeNames>,
) -> OkResponse<Volume> {
    let key = Volume::db_key(params.sc_name.as_str(), params.name.as_str());
    let vol = Volume::fetch_one_from_db_synced(key, &state.db).await?;
    response::ok(vol)
}

#[cfg(feature = "openapi")]
fn docs_get_volume_by_sc(op: TransformOperation) -> TransformOperation {
    op.summary("Show a single volume")
        .response::<{ OK.0 }, Json<Volume>>()
}

async fn delete_volume_by_sc(
    State(state): State<Arc<ServerState>>,
    Path(params): Path<ParamsScAndVolumeNames>,
) -> AcceptedResponse<()> {
    let key = Volume::db_key(params.sc_name.as_str(), params.name.as_str());
    Volume::dispatch_delete_synced(key, &state.db).await?;
    response::accepted()
}

#[cfg(feature = "openapi")]
fn docs_delete_volume_by_sc(op: TransformOperation) -> TransformOperation {
    op.summary("Mark volume for deletion")
        .response_with::<{ ACCEPTED.0 }, (), _>(|res| res.description(ACCEPTED.1))
}

async fn create_volume_by_sc(
    State(state): State<Arc<ServerState>>,
    Path(params): Path<ParamsScName>,
    vol: Result<Json<Volume>, JsonRejection>,
) -> CreatedResponse<Volume> {
    let Json(vol) = vol?;
    validate_url_name_or_sc_parameters(&vol, None, Some(&params.sc_name))?;
    let vol = Volume::store_new_and_then_get_synced(vol, &state.db).await?;
    response::created(&vol.get_api_endpoint(), vol)
}

#[cfg(feature = "openapi")]
fn docs_create_volume_by_sc(op: TransformOperation) -> TransformOperation {
    op.summary("Create volume")
        .response::<{ CREATED.0 }, Json<Volume>>()
}

async fn update_volume_by_sc(
    State(state): State<Arc<ServerState>>,
    Path(params): Path<ParamsScAndVolumeNames>,
    vol: Result<Json<Volume>, JsonRejection>,
) -> NoContentResponse<()> {
    let Json(vol) = vol?;
    validate_url_name_or_sc_parameters(&vol, Some(&params.name), Some(&params.sc_name))?;
    Volume::dispatch_update_synced(vol, &state.db).await?;
    response::no_content()
}

#[cfg(feature = "openapi")]
fn docs_update_volume_by_sc(op: TransformOperation) -> TransformOperation {
    op.summary("Update volume")
        .response_with::<{ NO_CONTENT.0 }, (), _>(|res| res.description(NO_CONTENT.1))
}

async fn watch_volumes(State(state): State<Arc<ServerState>>) -> SclEventStream {
    watch_db_resource::<Volume>(state).await
}

#[cfg(feature = "openapi")]
fn docs_watch_volumes(op: TransformOperation) -> TransformOperation {
    op.summary("Receive a stream of volume changes")
        .response::<{ OK.0 }, Json<scl_lib::api_objects::SclEvent<Volume>>>()
}

#[cfg(test)]
mod unit_tests {
    use crate::api::local_utils::testing::{
        unit_test_check_endpoint_against_all_data, unit_test_check_endpoint_against_data,
    };

    use super::*;

    #[tokio::test]
    async fn test_get_all_volumes() {
        unit_test_check_endpoint_against_all_data(
            "../test/json_examples/volumes/",
            |server_state| async { get_all_volumes(State(server_state)).await },
        )
        .await;
    }

    #[tokio::test]
    async fn test_get_volume_by_sc() {
        unit_test_check_endpoint_against_data(
            "../test/json_examples/volumes/sc-01/vol-01.json",
            |server_state| async {
                get_volume_by_sc(
                    State(server_state),
                    Path(ParamsScAndVolumeNames {
                        sc_name: "sc-01".into(),
                        name: "volume-01".into(),
                    }),
                )
                .await
            },
        )
        .await;
    }
}
