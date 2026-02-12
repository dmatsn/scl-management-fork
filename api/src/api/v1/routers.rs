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
use scl_lib::api_objects::{Router, SclObject};

use crate::api::v1::request_params::routers::ParamsScAndRouterNames;
use crate::api::v1::request_params::separation_contexts::ParamsScName;
use crate::api::v1::response::{AcceptedResponse, CreatedResponse, NoContentResponse, OkResponse};
use crate::api::v1::separation_contexts::get_sc_by_name;
use crate::api::v1::{
    response, validate_url_name_or_sc_parameters, watch_db_resource, SclEventStream,
};
use crate::api::ServerState;
use crate::db::SynchronizedAccess;
use crate::register_scl_route;

/// Returns an axum Router with all routes related to SCL Routers.
pub fn routes() -> RouterType<Arc<ServerState>> {
    let mut router = RouterType::new();

    register_scl_route!(router, "/routers", docs_routers_api, [
        HttpMethod::Get => get_all_routers, docs_get_all_routers
    ]);

    register_scl_route!(router, "/scs/{sc_name}/routers", docs_routers_api, [
        HttpMethod::Get => get_all_routers_by_sc, docs_get_all_routers_by_sc
        HttpMethod::Post => create_router_by_sc, docs_create_router_by_sc
    ]);

    register_scl_route!(router, "/scs/{sc_name}/routers/{name}", docs_routers_api, [
        HttpMethod::Get => get_router_by_sc, docs_get_router_by_sc
        HttpMethod::Delete => delete_router_by_sc, docs_delete_router_by_sc
        HttpMethod::Put => update_router_by_sc, docs_update_router_by_sc
    ]);

    register_scl_route!(router, "/watch/routers", docs_routers_api, [
        HttpMethod::Get => watch_routers, docs_watch_routers
    ]);

    router
}

#[cfg(feature = "openapi")]
fn docs_routers_api(op: TransformPathItem) -> TransformPathItem {
    op.tag("Routers")
}

async fn get_all_routers(State(state): State<Arc<ServerState>>) -> OkResponse<Vec<Router>> {
    response::ok(Router::fetch_all_from_db_synced(&state.db).await?)
}

#[cfg(feature = "openapi")]
fn docs_get_all_routers(op: TransformOperation) -> TransformOperation {
    op.summary("List all routers of all SCs")
        .response::<{ OK.0 }, Json<Vec<Router>>>()
}

async fn get_all_routers_by_sc(
    State(state): State<Arc<ServerState>>,
    Path(params): Path<ParamsScName>,
) -> OkResponse<Vec<Router>> {
    get_sc_by_name(params.sc_name.as_str(), &state.db).await?;

    let key = Router::db_key(params.sc_name.as_str(), None);
    let options = GetOptions::new().with_prefix();
    let router = Router::fetch_from_db_synced(key, Some(options), &state.db).await?;
    response::ok(router)
}

#[cfg(feature = "openapi")]
fn docs_get_all_routers_by_sc(op: TransformOperation) -> TransformOperation {
    op.summary("List all routers of the specified SC")
        .response::<{ OK.0 }, Json<Vec<Router>>>()
}

async fn get_router_by_sc(
    State(state): State<Arc<ServerState>>,
    Path(params): Path<ParamsScAndRouterNames>,
) -> OkResponse<Router> {
    let key = Router::db_key(params.sc_name.as_str(), params.name.as_str());
    let router = Router::fetch_one_from_db_synced(key, &state.db).await?;
    response::ok(router)
}

#[cfg(feature = "openapi")]
fn docs_get_router_by_sc(op: TransformOperation) -> TransformOperation {
    op.summary("Show a single router")
        .response::<{ OK.0 }, Json<Router>>()
}

async fn delete_router_by_sc(
    State(state): State<Arc<ServerState>>,
    Path(params): Path<ParamsScAndRouterNames>,
) -> AcceptedResponse<()> {
    let key = Router::db_key(params.sc_name.as_str(), params.name.as_str());
    Router::dispatch_delete_synced(key, &state.db).await?;
    response::accepted()
}

#[cfg(feature = "openapi")]
fn docs_delete_router_by_sc(op: TransformOperation) -> TransformOperation {
    op.summary("Mark router for deletion")
        .response_with::<{ ACCEPTED.0 }, (), _>(|res| res.description(ACCEPTED.1))
}

async fn create_router_by_sc(
    State(state): State<Arc<ServerState>>,
    Path(params): Path<ParamsScName>,
    router: Result<Json<Router>, JsonRejection>,
) -> CreatedResponse<Router> {
    let Json(router) = router?;
    validate_url_name_or_sc_parameters(&router, None, Some(&params.sc_name))?;
    let router = Router::store_new_and_then_get_synced(router, &state.db).await?;
    response::created(&router.get_api_endpoint(), router)
}

#[cfg(feature = "openapi")]
fn docs_create_router_by_sc(op: TransformOperation) -> TransformOperation {
    op.summary("Create router")
        .response::<{ CREATED.0 }, Json<Router>>()
}

async fn update_router_by_sc(
    State(state): State<Arc<ServerState>>,
    Path(params): Path<ParamsScAndRouterNames>,
    router: Result<Json<Router>, JsonRejection>,
) -> NoContentResponse<()> {
    let Json(router) = router?;
    validate_url_name_or_sc_parameters(&router, Some(&params.name), Some(&params.sc_name))?;
    Router::dispatch_update_synced(router, &state.db).await?;
    response::no_content()
}

#[cfg(feature = "openapi")]
fn docs_update_router_by_sc(op: TransformOperation) -> TransformOperation {
    op.summary("Update router")
        .response_with::<{ NO_CONTENT.0 }, (), _>(|res| res.description(NO_CONTENT.1))
}

async fn watch_routers(State(state): State<Arc<ServerState>>) -> SclEventStream {
    watch_db_resource::<Router>(state).await
}

#[cfg(feature = "openapi")]
fn docs_watch_routers(op: TransformOperation) -> TransformOperation {
    op.summary("Receive a stream of router changes")
        .response::<{ OK.0 }, Json<scl_lib::api_objects::SclEvent<Router>>>()
}

#[cfg(test)]
mod unit_tests {
    use crate::api::local_utils::testing::{
        unit_test_check_endpoint_against_all_data, unit_test_check_endpoint_against_data,
    };

    use super::*;

    #[tokio::test]
    async fn test_get_all_routers() {
        unit_test_check_endpoint_against_all_data(
            "../test/json_examples/routers/",
            |server_state| async { get_all_routers(State(server_state)).await },
        )
        .await;
    }

    #[tokio::test]
    async fn test_get_router_by_sc() {
        unit_test_check_endpoint_against_data(
            "../test/json_examples/routers/sc-01/router-01.json",
            |server_state| async {
                get_router_by_sc(
                    State(server_state),
                    Path(ParamsScAndRouterNames {
                        sc_name: "sc-01".into(),
                        name: "router-01".into(),
                    }),
                )
                .await
            },
        )
        .await;
    }
}
