// SPDX-License-Identifier: GPL-2.0-only
use aide::transform::TransformOperation;
use aide::OperationOutput;

use crate::aide_helpers::constants::{status_code_mappings, HttpMethod};

/// This is a helper function for Aide to simplify writing of OpenAPI documentation
/// handlers. It allows to include the information about supported error responses
/// into the final OpenAPI specification.
///
/// # Arguments
///
/// * `method` - [HttpMethod] supported by the endpoint, used to create the information
/// about error responses.
/// * `op` - Aide documentation [TransformOperation] to attach documentation.
pub fn add_error_responses_documentation_to_route<R: OperationOutput>(
    method: HttpMethod,
    mut op: TransformOperation,
) -> TransformOperation {
    use status_code_mappings::*;

    op = match method {
        HttpMethod::Post => op
            .response_with::<{ BAD_REQUEST.0 }, R, _>(|op| op.description(BAD_REQUEST.1))
            .response_with::<{ CONFLICT.0 }, R, _>(|op| op.description(CONFLICT.1))
            .response_with::<{ INTERNAL_SERVER_ERROR.0 }, R, _>(|op| {
                op.description(INTERNAL_SERVER_ERROR.1)
            }),
        HttpMethod::Put => op
            .response_with::<{ BAD_REQUEST.0 }, R, _>(|op| op.description(BAD_REQUEST.1))
            .response_with::<{ NOT_FOUND.0 }, R, _>(|op| op.description(NOT_FOUND.1))
            .response_with::<{ CONFLICT.0 }, R, _>(|op| op.description(CONFLICT.1))
            .response_with::<{ INTERNAL_SERVER_ERROR.0 }, R, _>(|op| {
                op.description(INTERNAL_SERVER_ERROR.1)
            }),
        HttpMethod::Get | HttpMethod::Delete => op
            .response_with::<{ BAD_REQUEST.0 }, R, _>(|op| op.description(BAD_REQUEST.1))
            .response_with::<{ NOT_FOUND.0 }, R, _>(|op| op.description(NOT_FOUND.1))
            .response_with::<{ INTERNAL_SERVER_ERROR.0 }, R, _>(|op| {
                op.description(INTERNAL_SERVER_ERROR.1)
            }),
    };

    op
}
