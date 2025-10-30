// SPDX-License-Identifier: GPL-2.0-only
/// Registers endpoints and their corresponding OpenAPI documentation
/// handlers on a given route of a given router.
///
/// Parameters:
/// * `router: RouterType<T>` - Router to register the route/endpoints on.
/// * `path: &str` - Path to route where the endpoints should be registered
/// * `transform: impl FnOnce(TransformPathItem) -> TransformPathItem` -
///     Additional documentation transform that gets executed on all endpoints
/// * `endpoints: ["method => endpoint_handler, docs_handler"...]` -
///     Registers endpoint handlers
///     * `method: HttpMethod` - HTTP method the handler should cover
///     * `endpoint_handler: Handler<_, _, _> + OperationHandler<_, _>` -
///         Axum handler
///     * `docs_handler: FnOnce(TransformOperation) -> TransformOperation` -
///         Aide documentation transform to attach documentation
///
/// Usage:
/// ```
///     #[cfg(feature = "openapi")]
///     use aide::transform::{TransformOperation, TransformPathItem};
///
///     use axum::Json;
///     use node_lib::aide_helpers::router::RouterType;
///
///     let mut router = RouterType::<()>::new();
///
///     async fn get_test() -> Json<&'static str> {
///         Json("\"test\"")
///     }
///
///     #[cfg(feature = "openapi")]
///     fn docs_get_test(op: TransformOperation) -> TransformOperation {
///         op.description("Returns test string.")
///     }
///
///     #[cfg(feature = "openapi")]
///     fn docs_test_api(op: TransformPathItem) -> TransformPathItem {
///         op.tag("Test")
///     }
///
///     node_lib::register_documented_route!(router, "/test", docs_test_api, [
///         HttpMethod::Get => get_test, docs_get_test
///     ]);
/// ```
#[macro_export]
macro_rules! register_documented_route {
    (
        $router:ident, $path:expr, $transform:ident,
        [$($method:expr => $route_handler:expr, $docs_handler:expr)+]
    ) => {{
        use $crate::aide_helpers::constants::HttpMethod;

        #[cfg(feature = "openapi")]
        {
            use aide::axum::routing::{ApiMethodRouter, delete_with, get_with, post_with, put_with};

            let mut api_method_router: Option<ApiMethodRouter<_>> = None;

            $(
                let new_api_method_router = match $method {
                    HttpMethod::Get => {
                        get_with($route_handler, $docs_handler)
                    },
                    HttpMethod::Post => {
                        post_with($route_handler, $docs_handler)
                    },
                    HttpMethod::Put => {
                        put_with($route_handler, $docs_handler)
                    },
                    HttpMethod::Delete => {
                        delete_with($route_handler, $docs_handler)
                    }
                };

                api_method_router = match api_method_router {
                    Some(router) => Some(router.merge(new_api_method_router)),
                    None => Some(new_api_method_router)
                };
            )+

            $router = $router.api_route_with($path, api_method_router.expect("No routes."), $transform);
        }

        #[cfg(not(feature = "openapi"))]
        {
            use axum::routing::{MethodRouter, delete, get, post, put};

            let mut method_router: Option<MethodRouter<_>> = None;

            $(
                let new_method_router = match $method {
                    HttpMethod::Get => {
                        get($route_handler)
                    },
                    HttpMethod::Post => {
                        post($route_handler)
                    },
                    HttpMethod::Put => {
                        put($route_handler)
                    },
                    HttpMethod::Delete => {
                        delete($route_handler)
                    }
                };

                method_router = match method_router {
                    Some(router) => Some(router.merge(new_method_router)),
                    None => Some(new_method_router)
                };
            )+

            $router = $router.route($path, method_router.expect("No routes."));
        }}
    };
}
