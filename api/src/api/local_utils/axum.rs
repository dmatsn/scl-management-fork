// SPDX-License-Identifier: GPL-2.0-only
//! Defines [`crate::register_scl_route`] which should be used to register
//! axum handlers and aide documentation.

#[cfg(feature = "openapi")]
use aide::transform::TransformOperation;
#[cfg(feature = "openapi")]
use axum::Json;
#[cfg(feature = "openapi")]
use node_lib::aide_helpers::{
    constants::HttpMethod, error_description::add_error_responses_documentation_to_route,
};
#[cfg(feature = "openapi")]
use scl_lib::api_objects::SclInfo;

/// Wrapper that adds error responses via [`add_error_responses_about_route`] with a
/// common error HTTP body `Json<SclInfo>` to aide `TransformOperation` "builders".
#[cfg(feature = "openapi")]
pub fn with_errors(
    method: HttpMethod,
    docs: fn(TransformOperation) -> TransformOperation,
) -> impl FnOnce(TransformOperation) -> TransformOperation {
    move |op| add_error_responses_documentation_to_route::<Json<SclInfo>>(method, docs(op))
}

/// Extends [`node_lib::register_documented_route`] by wrapping the `docs_handler` with
/// common documentation about error responses.
#[macro_export]
macro_rules! register_scl_route {
    (
        $router:ident, $path:expr, $transform:ident,
        [$($method:expr => $route_handler:expr, $docs_handler:expr)+]
    ) => {
        #[cfg(feature = "openapi")]
        {
            use $crate::api::local_utils::axum::with_errors;

            register_documented_route!($router, $path, $transform,
            [
                $(
                  $method => $route_handler, with_errors($method, $docs_handler)
                )+
            ]);
        }

        #[cfg(not(feature = "openapi"))]
        {
            register_documented_route!($router, $path, $transform,
            [
                $(
                  $method => $route_handler, $docs_handler
                )+
            ]);
        }
    }
}
