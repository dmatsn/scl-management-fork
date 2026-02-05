// SPDX-License-Identifier: EUPL-1.2
#[cfg(feature = "openapi")]
use aide::{axum::IntoApiResponse, openapi::OpenApi, transform::TransformOpenApi};
#[cfg(feature = "openapi")]
use axum::{response::IntoResponse, routing::get, Extension, Json};

use axum::Router;
use node_lib::aide_helpers::router::RouterType;
use std::sync::Arc;

use crate::{
    api::{v1, ServerState},
    constants::URL_ROOT_PREFIX,
};

/// Returns [Router] with configured APIs that can be used by the Axum server
/// to expose these interfaces to its clients.
#[cfg(not(feature = "openapi"))]
pub fn get_router(srv_state: Arc<ServerState>) -> Router {
    prepare_router(srv_state)
}

/// Returns [Router] with configured APIs that can be used by the Axum server
/// to expose these interfaces to its clients.
#[cfg(feature = "openapi")]
pub fn get_router(srv_state: Arc<ServerState>) -> Router {
    prepare_router_and_openapi(srv_state).0
}

/// Returns [OpenApi] instance containing API information about documented routes.
#[cfg(feature = "openapi")]
pub fn get_openapi(srv_state: Arc<ServerState>) -> OpenApi {
    prepare_router_and_openapi(srv_state).1
}

fn prepare_router(srv_state: Arc<ServerState>) -> RouterType<()> {
    RouterType::<()>::new().nest(
        URL_ROOT_PREFIX,
        RouterType::<Arc<ServerState>>::new()
            .merge(v1::controllers::routes())
            .merge(v1::nodes::routes())
            .merge(v1::routers::routes())
            .merge(v1::separation_contexts::routes())
            .merge(v1::virtual_machines::routes())
            .merge(v1::volumes::routes())
            .with_state(srv_state),
    )
}

#[cfg(feature = "openapi")]
fn prepare_router_and_openapi(srv_state: Arc<ServerState>) -> (Router, OpenApi) {
    aide::generate::extract_schemas(true);
    let mut api = OpenApi::default();
    let router = prepare_router(srv_state)
        .route("/openapi.json", get(serve_api))
        .layer(Extension(Arc::new(api.clone())))
        .finish_api_with(&mut api, transform_openapi);

    (router, api)
}

/// A handler function attached to a route to provide the generated OpenAPI
/// documentation in JSON format.
#[cfg(feature = "openapi")]
async fn serve_api(Extension(api): Extension<Arc<OpenApi>>) -> impl IntoApiResponse {
    Json(api.as_ref()).into_response()
}

/// Modifies the title and the version of the generated OASs with values
/// obtained from `CARGO_PKG_NAME` and `CARGO_PKG_VERSION`.
///
/// # Panics
///
/// This functions panics when any of the environment variables are not defined.
/// Since the code gets only executed for OpenAPI generation, this should not
/// cause any issues.
#[cfg(feature = "openapi")]
fn transform_openapi(api: TransformOpenApi) -> TransformOpenApi {
    let title = option_env!("CARGO_PKG_NAME").expect("CARGO_PKG_NAME must be defined!");
    let api = api.title(title);
    let version = option_env!("CARGO_PKG_VERSION").expect("CARGO_PKG_VERSION must be defined!");
    api.version(version)
}
