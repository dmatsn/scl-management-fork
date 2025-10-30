// SPDX-License-Identifier: GPL-2.0-only
use axum::{
    extract::rejection::JsonRejection,
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use log::error;
use node_lib::api_objects::NodeInfo;

/// A general error response that maps all possible HTTP errors.
#[derive(Debug)]
#[cfg_attr(feature = "openapi", derive(aide::OperationIo))]
pub enum ErrorResponse {
    BadRequest(Json<NodeInfo>),          // StatusCode::BAD_REQUEST
    NotFound(Json<NodeInfo>),            // StatusCode::NOT_FOUND
    Conflict(Json<NodeInfo>),            // StatusCode::CONFLICT
    InternalServerError(Json<NodeInfo>), // StatusCode::INTERNAL_SERVER_ERROR
}

impl ErrorResponse {
    /// Constructs an [ErrorResponse::BadRequest] from a [&str] slice.
    pub fn bad_request(msg: &str) -> Self {
        Self::BadRequest(Json(NodeInfo::new(msg)))
    }

    /// Constructs an [ErrorResponse::NotFound] from a [&str] slice.
    pub fn not_found(msg: &str) -> Self {
        Self::NotFound(Json(NodeInfo::new(msg)))
    }

    /// Constructs an [ErrorResponse::Conflict] from a [&str] slice.
    pub fn conflict(msg: &str) -> Self {
        Self::Conflict(Json(NodeInfo::new(msg)))
    }

    /// Constructs an [ErrorResponse::InternalServerError] from a [&str] slice.
    pub fn internal_server_error(msg: &str) -> Self {
        Self::InternalServerError(Json(NodeInfo::new(msg)))
    }
}

impl From<node_lib::manager_utils::NodeManagerError> for ErrorResponse {
    fn from(error: node_lib::manager_utils::NodeManagerError) -> Self {
        use node_lib::manager_utils::NodeManagerError::*;
        match error {
            System(msg) => Self::internal_server_error(&msg),
            Configuration(msg) => Self::internal_server_error(&msg),
        }
    }
}

/// Converts all error types that may occur when de-/serialize JSON data into a ErrorResponse.
impl From<JsonRejection> for ErrorResponse {
    fn from(err: JsonRejection) -> Self {
        match err {
            // An I/O error occurred while reading the incoming request data.
            JsonRejection::BytesRejection(_) => Self::internal_server_error(&format!(
                "I/O error while reading request data: {}",
                err.body_text()
            )),
            // The client's data was received successfully but without
            // a JSON content type.
            JsonRejection::MissingJsonContentType(_) => {
                Self::bad_request("JSON content type is missing.")
            }
            // The client's data was received successfully but failed to parse as valid
            // JSON or as the requested type.
            JsonRejection::JsonDataError(_) | JsonRejection::JsonSyntaxError(_) => {
                Self::bad_request(&format!(
                    "Failed to parse JSON body into target type: {}",
                    err.body_text()
                ))
            }
            rejection => {
                error!("An unknown JSON rejection has occurred: {}", rejection);
                Self::internal_server_error("Unknown error.")
            }
        }
    }
}

impl IntoResponse for ErrorResponse {
    fn into_response(self) -> Response {
        let (status, error_message) = match self {
            ErrorResponse::BadRequest(message) => (StatusCode::BAD_REQUEST, message),
            ErrorResponse::NotFound(message) => (StatusCode::NOT_FOUND, message),
            ErrorResponse::Conflict(message) => (StatusCode::CONFLICT, message),
            ErrorResponse::InternalServerError(message) => {
                (StatusCode::INTERNAL_SERVER_ERROR, message)
            }
        };

        (status, error_message).into_response()
    }
}
