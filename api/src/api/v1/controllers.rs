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
use scl_lib::api_objects::{Controller, SclObject};

use crate::api::v1::request_params::controllers::ParamsControllerName;
use crate::api::v1::response::{AcceptedResponse, CreatedResponse, NoContentResponse, OkResponse};
use crate::api::v1::{
    response, validate_url_name_or_sc_parameters, watch_db_resource, SclEventStream,
};
use crate::api::ServerState;
use crate::db::SynchronizedAccess;
use crate::register_scl_route;

/// Returns an axum Router with all routes related to Controllers.
pub fn routes() -> RouterType<Arc<ServerState>> {
    let mut router = RouterType::new();

    register_scl_route!(router, "/controllers", docs_controllers_api, [
        HttpMethod::Get => get_all_controllers, docs_get_all_controllers
        HttpMethod::Post => create_controller, docs_create_controller
    ]);

    register_scl_route!(router, "/controllers/{name}", docs_controllers_api, [
        HttpMethod::Get => get_controller, docs_get_controller
        HttpMethod::Delete => delete_controller, docs_delete_controller
        HttpMethod::Put => update_controller, docs_update_controller
    ]);

    register_scl_route!(router, "/watch/controllers", docs_controllers_api, [
        HttpMethod::Get => watch_controllers, docs_watch_controllers
    ]);

    router
}

#[cfg(feature = "openapi")]
fn docs_controllers_api(op: TransformPathItem) -> TransformPathItem {
    op.tag("Controllers")
}

async fn get_all_controllers(State(state): State<Arc<ServerState>>) -> OkResponse<Vec<Controller>> {
    response::ok(Controller::fetch_all_from_db_synced(&state.db).await?)
}

#[cfg(feature = "openapi")]
fn docs_get_all_controllers(op: TransformOperation) -> TransformOperation {
    op.summary("List all controllers")
        .response::<{ OK.0 }, Json<Vec<Controller>>>()
}

async fn get_controller(
    State(state): State<Arc<ServerState>>,
    Path(params): Path<ParamsControllerName>,
) -> OkResponse<Controller> {
    let key = Controller::db_key(None, params.name.as_ref());
    let ctrl = Controller::fetch_one_from_db_synced(key, &state.db).await?;
    response::ok(ctrl)
}

#[cfg(feature = "openapi")]
fn docs_get_controller(op: TransformOperation) -> TransformOperation {
    op.summary("Show a single controller")
        .response::<{ OK.0 }, Json<Controller>>()
}

async fn delete_controller(
    State(state): State<Arc<ServerState>>,
    Path(params): Path<ParamsControllerName>,
) -> AcceptedResponse<()> {
    let key = Controller::db_key(None, params.name.as_str());
    Controller::dispatch_delete_synced(key, &state.db).await?;
    response::accepted()
}

#[cfg(feature = "openapi")]
fn docs_delete_controller(op: TransformOperation) -> TransformOperation {
    op.summary("Delete controller")
        .response_with::<{ ACCEPTED.0 }, (), _>(|res| res.description(ACCEPTED.1))
}

async fn create_controller(
    State(state): State<Arc<ServerState>>,
    controller: Result<Json<Controller>, JsonRejection>,
) -> CreatedResponse<Controller> {
    let Json(controller) = controller?;
    let ctrl = Controller::store_new_and_then_get_synced(controller, &state.db).await?;
    response::created(&ctrl.get_api_endpoint(), ctrl)
}

#[cfg(feature = "openapi")]
fn docs_create_controller(op: TransformOperation) -> TransformOperation {
    op.summary("Register a controller with the SCL instance")
        .response::<{ CREATED.0 }, Json<Controller>>()
}

async fn update_controller(
    State(state): State<Arc<ServerState>>,
    Path(params): Path<ParamsControllerName>,
    controller: Result<Json<Controller>, JsonRejection>,
) -> NoContentResponse<()> {
    let Json(ctrl) = controller?;
    validate_url_name_or_sc_parameters(&ctrl, Some(&params.name), None)?;
    Controller::dispatch_update_synced(ctrl, &state.db).await?;
    response::no_content()
}

#[cfg(feature = "openapi")]
fn docs_update_controller(op: TransformOperation) -> TransformOperation {
    op.summary("Update controller")
        .response_with::<{ NO_CONTENT.0 }, (), _>(|res| res.description(NO_CONTENT.1))
}

async fn watch_controllers(State(state): State<Arc<ServerState>>) -> SclEventStream {
    watch_db_resource::<Controller>(state).await
}

#[cfg(feature = "openapi")]
fn docs_watch_controllers(op: TransformOperation) -> TransformOperation {
    op.summary("Receive a stream of controller changes")
        .response::<{ OK.0 }, Json<scl_lib::api_objects::SclEvent<Controller>>>()
}

#[cfg(test)]
mod unit_tests {
    use crate::api::local_utils::testing::{
        unit_test_check_endpoint_against_all_data, unit_test_check_endpoint_against_data,
    };

    use super::*;

    #[tokio::test]
    async fn test_get_all_controllers() {
        unit_test_check_endpoint_against_all_data(
            "../test/json_examples/controllers/",
            |server_state| async { get_all_controllers(State(server_state)).await },
        )
        .await;
    }

    #[tokio::test]
    async fn test_get_controller() {
        unit_test_check_endpoint_against_data(
            "../test/json_examples/controllers/controller-01.json",
            |server_state| async {
                get_controller(
                    State(server_state),
                    Path(ParamsControllerName {
                        name: "controller-01".into(),
                    }),
                )
                .await
            },
        )
        .await;
    }
}
