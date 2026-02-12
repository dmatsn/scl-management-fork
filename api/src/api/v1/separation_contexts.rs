// SPDX-License-Identifier: EUPL-1.2
use std::sync::Arc;

#[cfg(feature = "openapi")]
use aide::transform::{TransformOperation, TransformPathItem};

use axum::extract::rejection::JsonRejection;
use axum::extract::{Path, State};
use axum::response::Result;
use axum::Json;
#[cfg(feature = "openapi")]
use node_lib::aide_helpers::constants::status_code_mappings::{ACCEPTED, CREATED, NO_CONTENT, OK};
use node_lib::aide_helpers::router::RouterType;
use node_lib::register_documented_route;
use scl_lib::api_objects::{SclObject, SeparationContext};

use crate::api::v1::request_params::separation_contexts::ParamsScName;
use crate::api::v1::response::{
    AcceptedResponse, CreatedResponse, ErrorResponse, NoContentResponse, OkResponse,
};
use crate::api::v1::{
    response, validate_url_name_or_sc_parameters, watch_db_resource, SclEventStream,
};
use crate::api::ServerState;
use crate::db::{Database, SynchronizedAccess};
use crate::register_scl_route;

/// Returns an axum Router with all routes related to SCs.
pub fn routes() -> RouterType<Arc<ServerState>> {
    let mut router = RouterType::new();

    register_scl_route!(router, "/scs", docs_sc_api, [
        HttpMethod::Get => get_all_scs, docs_get_all_scs
        HttpMethod::Post => create_sc, docs_create_sc
    ]);

    register_scl_route!(router, "/scs/{sc_name}", docs_sc_api, [
        HttpMethod::Get => get_sc, docs_get_sc
        HttpMethod::Delete => delete_sc, docs_delete_sc
        HttpMethod::Put => update_sc, docs_update_sc
    ]);

    register_scl_route!(router, "/watch/scs", docs_sc_api, [
        HttpMethod::Get => watch_scs, docs_watch_scs
    ]);

    router
}

#[cfg(feature = "openapi")]
fn docs_sc_api(op: TransformPathItem) -> TransformPathItem {
    op.tag("Separation Contexts (SCs)")
}

async fn get_all_scs(State(state): State<Arc<ServerState>>) -> OkResponse<Vec<SeparationContext>> {
    let scs = SeparationContext::fetch_all_from_db_synced(&state.db).await?;
    response::ok(scs)
}

#[cfg(feature = "openapi")]
fn docs_get_all_scs(op: TransformOperation) -> TransformOperation {
    op.summary("List all SCs")
        .response::<{ OK.0 }, Json<Vec<SeparationContext>>>()
}

pub async fn get_sc_by_name(name: &str, db: &Database) -> Result<SeparationContext, ErrorResponse> {
    let key = SeparationContext::db_key(None, name);
    let sc = SeparationContext::fetch_one_from_db_synced(key, db).await?;
    Ok(sc)
}

async fn get_sc(
    State(state): State<Arc<ServerState>>,
    Path(params): Path<ParamsScName>,
) -> OkResponse<SeparationContext> {
    get_sc_by_name(params.sc_name.as_str(), &state.db)
        .await
        .and_then(response::ok)
}

#[cfg(feature = "openapi")]
fn docs_get_sc(op: TransformOperation) -> TransformOperation {
    op.summary("Show a single SC")
        .response::<{ OK.0 }, Json<SeparationContext>>()
}

async fn delete_sc(
    State(state): State<Arc<ServerState>>,
    Path(params): Path<ParamsScName>,
) -> AcceptedResponse<()> {
    let key = SeparationContext::db_key(params.sc_name.as_str(), params.sc_name.as_str());
    SeparationContext::dispatch_delete_synced(key, &state.db).await?;
    response::accepted()
}

#[cfg(feature = "openapi")]
fn docs_delete_sc(op: TransformOperation) -> TransformOperation {
    op.summary("Mark SC for deletion")
        .response_with::<{ ACCEPTED.0 }, (), _>(|res| res.description(ACCEPTED.1))
}

async fn create_sc(
    State(state): State<Arc<ServerState>>,
    sc: Result<Json<SeparationContext>, JsonRejection>,
) -> CreatedResponse<SeparationContext> {
    let Json(sc) = sc?;
    let sc = SeparationContext::store_new_and_then_get_synced(sc, &state.db).await?;
    response::created(&sc.get_api_endpoint(), sc)
}

#[cfg(feature = "openapi")]
fn docs_create_sc(op: TransformOperation) -> TransformOperation {
    op.summary("Create SC")
        .response::<{ CREATED.0 }, Json<SeparationContext>>()
}

async fn update_sc(
    State(state): State<Arc<ServerState>>,
    Path(params): Path<ParamsScName>,
    sc: Result<Json<SeparationContext>, JsonRejection>,
) -> NoContentResponse<()> {
    let Json(sc) = sc?;
    validate_url_name_or_sc_parameters(&sc, Some(&params.sc_name), None)?;

    // Deny all updates except those related to finalizers.
    if sc.metadata.deletion_mark.is_none() {
        return Err(ErrorResponse::bad_request("Regular updates are forbidden!"));
    }

    SeparationContext::dispatch_update_synced(sc, &state.db).await?;
    response::no_content()
}

#[cfg(feature = "openapi")]
fn docs_update_sc(op: TransformOperation) -> TransformOperation {
    op.summary("Update SC")
        .response_with::<{ NO_CONTENT.0 }, (), _>(|res| res.description(NO_CONTENT.1))
}

async fn watch_scs(State(state): State<Arc<ServerState>>) -> SclEventStream {
    watch_db_resource::<SeparationContext>(state).await
}

#[cfg(feature = "openapi")]
fn docs_watch_scs(op: TransformOperation) -> TransformOperation {
    op.summary("Receive a stream of separation context changes")
        .response::<{ OK.0 }, Json<scl_lib::api_objects::SclEvent<SeparationContext>>>()
}

#[cfg(test)]
mod unit_tests {
    use crate::api::local_utils::testing::{
        unit_test_check_endpoint_against_all_data, unit_test_check_endpoint_against_data,
    };

    use super::*;

    #[tokio::test]
    async fn test_get_all_scs() {
        unit_test_check_endpoint_against_all_data(
            "../test/json_examples/scs/",
            |server_state| async { get_all_scs(State(server_state)).await },
        )
        .await;
    }

    #[tokio::test]
    async fn test_get_sc() {
        unit_test_check_endpoint_against_data(
            "../test/json_examples/scs/sc-01.json",
            |server_state| async {
                get_sc(
                    State(server_state),
                    Path(ParamsScName {
                        sc_name: "sc-01".into(),
                    }),
                )
                .await
            },
        )
        .await;
    }
}
