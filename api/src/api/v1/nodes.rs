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
use scl_lib::api_objects::{Node, SclObject};

use crate::api::v1::response::{AcceptedResponse, CreatedResponse, NoContentResponse, OkResponse};
use crate::api::v1::{
    response, validate_url_name_or_sc_parameters, watch_db_resource, SclEventStream,
};
use crate::api::ServerState;
use crate::db::SynchronizedAccess;

use crate::register_scl_route;

use super::request_params::nodes::ParamsNodeName;

/// Returns an axum Router with all routes related to Nodes.
pub fn routes() -> RouterType<Arc<ServerState>> {
    let mut router = RouterType::new();

    register_scl_route!(router, "/nodes", docs_nodes_api, [
        HttpMethod::Get => get_all_nodes, docs_get_all_nodes
        HttpMethod::Post => create_node, docs_create_node
    ]);

    register_scl_route!(router, "/nodes/{name}", docs_nodes_api, [
        HttpMethod::Get => get_node, docs_get_node
        HttpMethod::Delete => delete_node, docs_delete_node
        HttpMethod::Put => update_node, docs_update_node
    ]);

    register_scl_route!(router, "/watch/nodes", docs_nodes_api, [
        HttpMethod::Get => watch_nodes, docs_watch_nodes
    ]);

    router
}

#[cfg(feature = "openapi")]
fn docs_nodes_api(op: TransformPathItem) -> TransformPathItem {
    op.tag("Nodes")
}

async fn get_all_nodes(State(state): State<Arc<ServerState>>) -> OkResponse<Vec<Node>> {
    response::ok(Node::fetch_all_from_db_synced(&state.db).await?)
}

#[cfg(feature = "openapi")]
fn docs_get_all_nodes(op: TransformOperation) -> TransformOperation {
    op.summary("List all nodes")
        .response::<{ OK.0 }, Json<Vec<Node>>>()
}

async fn get_node(
    State(state): State<Arc<ServerState>>,
    Path(params): Path<ParamsNodeName>,
) -> OkResponse<Node> {
    let node =
        Node::fetch_one_from_db_synced(Node::db_key(None, params.name.as_str()), &state.db).await?;
    response::ok(node)
}

#[cfg(feature = "openapi")]
fn docs_get_node(op: TransformOperation) -> TransformOperation {
    op.summary("Show a single node")
        .response::<{ OK.0 }, Json<Node>>()
}

async fn delete_node(
    State(state): State<Arc<ServerState>>,
    Path(params): Path<ParamsNodeName>,
) -> AcceptedResponse<()> {
    let key = Node::db_key(None, params.name.as_str());
    Node::dispatch_delete_synced(key, &state.db).await?;
    response::accepted()
}

#[cfg(feature = "openapi")]
fn docs_delete_node(op: TransformOperation) -> TransformOperation {
    op.summary("Mark node for deletion")
        .response_with::<{ ACCEPTED.0 }, (), _>(|res| res.description(ACCEPTED.1))
}

async fn create_node(
    State(state): State<Arc<ServerState>>,
    node: Result<Json<Node>, JsonRejection>,
) -> CreatedResponse<Node> {
    let Json(node) = node?;
    let node = Node::store_new_and_then_get_synced(node, &state.db).await?;
    response::created(&node.get_api_endpoint(), node)
}

#[cfg(feature = "openapi")]
fn docs_create_node(op: TransformOperation) -> TransformOperation {
    op.summary("Register compute node with the SCL instance")
        .response::<{ CREATED.0 }, Json<Node>>()
}

async fn update_node(
    State(state): State<Arc<ServerState>>,
    Path(params): Path<ParamsNodeName>,
    node: Result<Json<Node>, JsonRejection>,
) -> NoContentResponse<()> {
    let Json(node) = node?;
    validate_url_name_or_sc_parameters(&node, Some(&params.name), None)?;
    Node::dispatch_update_synced(node, &state.db).await?;
    response::no_content()
}

#[cfg(feature = "openapi")]
fn docs_update_node(op: TransformOperation) -> TransformOperation {
    op.summary("Update node")
        .response_with::<{ NO_CONTENT.0 }, (), _>(|res| res.description(NO_CONTENT.1))
}

async fn watch_nodes(State(state): State<Arc<ServerState>>) -> SclEventStream {
    watch_db_resource::<Node>(state).await
}

#[cfg(feature = "openapi")]
fn docs_watch_nodes(op: TransformOperation) -> TransformOperation {
    op.summary("Receive a stream of node changes")
        .response::<{ OK.0 }, Json<scl_lib::api_objects::SclEvent<Node>>>()
}

#[cfg(test)]
mod unit_tests {
    use crate::api::local_utils::testing::{
        unit_test_check_endpoint_against_all_data, unit_test_check_endpoint_against_data,
    };

    use super::*;

    #[tokio::test]
    async fn test_get_all_nodes() {
        unit_test_check_endpoint_against_all_data(
            "../test/json_examples/nodes/",
            |server_state| async { get_all_nodes(State(server_state)).await },
        )
        .await;
    }

    #[tokio::test]
    async fn test_get_node() {
        unit_test_check_endpoint_against_data(
            "../test/json_examples/nodes/node-01.json",
            |server_state| async {
                get_node(
                    State(server_state),
                    Path(ParamsNodeName {
                        name: "node-01".into(),
                    }),
                )
                .await
            },
        )
        .await;
    }
}
