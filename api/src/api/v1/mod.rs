// SPDX-License-Identifier: EUPL-1.2
use std::sync::Arc;

use axum::body::Body;
use axum::response::{IntoResponse, Response};
use serde_json::json;
use tokio::sync::mpsc;
use tokio_stream::wrappers::ReceiverStream;
use tracing::error;

use scl_lib::api_objects::SclObject;

use crate::api::ServerState;
use crate::db::synchronized_access::watch_events;
use crate::db::SynchronizedAccess;

use self::response::ErrorResponse;

pub mod controllers;
pub mod nodes;
mod request_params;
pub mod routers;
pub mod separation_contexts;
pub mod virtual_machines;
pub mod volumes;

pub mod response {
    use axum::extract::rejection::JsonRejection;
    use axum::http::header::InvalidHeaderValue;
    use axum::http::StatusCode;
    use axum::response::{IntoResponse, Response};
    use axum::Json;
    use headers::{Header, HeaderMap, HeaderValue, Location};
    use scl_lib::api_objects::{
        self, Error as SclObjectError, SclInfo, ValueSpaceExhaustedError as VSEE,
    };
    use tracing::error;

    use crate::db;

    pub trait ResponseValueTypeWithHeader<T> {
        fn with_header<K: Header>(self, value: HeaderValue) -> Self;
    }

    pub trait ResponseValueTypeValue<T> {
        fn value(&self) -> &T;
    }

    /// Creates a response type that can be used by endpoints` handlers as
    /// a uniform return type to wrap the server data or errors.
    ///
    /// # Arguments
    ///
    /// * `response_type` - Identifier of a uniform return type of a unique server response,
    ///   which may contain data or errors.
    /// * `response_value_type` - Identifier of a struct used as a container to keep the data
    ///   returned by the server response, i.e. "response_type".
    /// * `status_code` - HTTP [StatusCode] of the server response.
    macro_rules! create_response_type {
        ($response_type:ident, $response_value_type:ident, $status_code:expr) => {
            pub type $response_type<T> = Result<$response_value_type<Json<T>>, ErrorResponse>;

            #[cfg_attr(feature = "openapi", derive(aide::OperationIo))]
            pub struct $response_value_type<T> {
                value: T,
                header_map: HeaderMap,
            }

            impl<T> ResponseValueTypeWithHeader<T> for $response_value_type<T> {
                fn with_header<K: Header>(mut self, value: HeaderValue) -> Self {
                    self.header_map.insert(K::name(), value);
                    self
                }
            }

            impl<T> ResponseValueTypeValue<T> for $response_value_type<T> {
                fn value(&self) -> &T {
                    &self.value
                }
            }

            impl<T> IntoResponse for $response_value_type<Json<T>>
            where
                (StatusCode, HeaderMap, Json<T>): IntoResponse,
            {
                fn into_response(self) -> Response {
                    ($status_code, self.header_map, self.value).into_response()
                }
            }
        };
    }

    create_response_type!(OkResponse, OkResponseValue, StatusCode::OK);
    create_response_type!(CreatedResponse, CreatedResponseValue, StatusCode::CREATED);
    create_response_type!(
        NoContentResponse,
        NoContentResponseValue,
        StatusCode::NO_CONTENT
    );
    create_response_type!(
        AcceptedResponse,
        AcceptedResponseValue,
        StatusCode::ACCEPTED
    );

    /// Returns the given value wrapped around the OK response.
    pub fn ok<T>(value: T) -> OkResponse<T> {
        Ok(OkResponseValue {
            value: Json(value),
            header_map: HeaderMap::new(),
        })
    }

    /// Returns the given params wrapped around the CREATED response.
    pub fn created<T>(location: &str, value: T) -> CreatedResponse<T> {
        let mut header_map = HeaderMap::new();
        header_map.insert(
            Location::name(),
            location.parse().map_err(|e: InvalidHeaderValue| {
                ErrorResponse::internal_server_error(&e.to_string())
            })?,
        );

        Ok(CreatedResponseValue {
            value: Json(value),
            header_map,
        })
    }

    /// Returns the NO_CONTENT response.
    pub fn no_content() -> NoContentResponse<()> {
        Ok(NoContentResponseValue {
            value: Json(()),
            header_map: HeaderMap::new(),
        })
    }

    /// Returns the ACCEPTED response.
    pub fn accepted() -> AcceptedResponse<()> {
        Ok(AcceptedResponseValue {
            value: Json(()),
            header_map: HeaderMap::new(),
        })
    }

    /// A general error response that maps all possible HTTP errors.
    #[derive(Debug)]
    #[cfg_attr(feature = "openapi", derive(aide::OperationIo))]
    pub enum ErrorResponse {
        BadRequest(Json<SclInfo>),          // StatusCode::BAD_REQUEST
        NotFound(Json<SclInfo>),            // StatusCode::NOT_FOUND
        Conflict(Json<SclInfo>),            // StatusCode::CONFLICT
        InternalServerError(Json<SclInfo>), // StatusCode::INTERNAL_SERVER_ERROR
    }

    impl ErrorResponse {
        /// Constructs an [ErrorResponse::BadRequest] from a [&str] slice.
        pub fn bad_request(msg: &str) -> Self {
            Self::BadRequest(Json(SclInfo::new(msg)))
        }

        /// Constructs an [ErrorResponse::NotFound] from a [&str] slice.
        pub fn not_found(msg: &str) -> Self {
            Self::NotFound(Json(SclInfo::new(msg)))
        }

        /// Constructs an [ErrorResponse::InternalServerError] from a [&str] slice.
        pub fn internal_server_error(msg: &str) -> Self {
            Self::InternalServerError(Json(SclInfo::new(msg)))
        }

        /// Constructs an [ErrorResponse::Conflict] from a [&str] slice.
        pub fn conflict(msg: &str) -> Self {
            Self::Conflict(Json(SclInfo::new(msg)))
        }
    }

    /// Converts all error types that may occur when interacting with the database into an
    /// ErrorResponse.
    impl From<db::Error> for ErrorResponse {
        fn from(error: db::Error) -> Self {
            use db::Error::*;
            match error {
                Application => Self::internal_server_error("Internal Server Error"),
                Concurrency => Self::conflict("Outdated resource_version."),
                Database(e) => Self::internal_server_error(&e.to_string()),
                InvalidTransition(e) => Self::bad_request(&e.to_string()),
                NotFound => Self::not_found("Resource not found."),
                SerdeJson(e) => Self::internal_server_error(&e.to_string()),
                SclObject(SclObjectError::Application) => {
                    Self::internal_server_error("Internal Server Error")
                }
                SclObject(SclObjectError::IllegalTransition(
                    api_objects::TransitionError::Concurrency,
                )) => Self::conflict("Outdated resource_version."),
                SclObject(SclObjectError::ValueSpaceExhausted(VSEE::NoFreeVlanTagLeft)) => {
                    Self::internal_server_error(
                        "Separation context cannot be created: No free VLAN Tag left.",
                    )
                }
                SclObject(SclObjectError::ValueSpaceExhausted(
                    VSEE::CannotIncreaseResourceVersion,
                )) => Self::internal_server_error(
                    "Object cannot be updated anymore. Please contact support.",
                ),
                SclObject(e) => Self::bad_request(&e.to_string()),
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

    /// Converts all error types that may occur when de-/serialize JSON data into a ErrorResponse.
    impl From<JsonRejection> for ErrorResponse {
        fn from(err: JsonRejection) -> Self {
            match err {
                JsonRejection::BytesRejection(_) => Self::internal_server_error(&format!(
                    "I/O error while reading request data: {}",
                    err.body_text()
                )),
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

    /// Converts all error types that may occur when de-/serialize JSON data into a ErrorResponse.
    impl From<SclObjectError> for ErrorResponse {
        fn from(err: SclObjectError) -> Self {
            Self::internal_server_error(&format!("API Object Error: {err:?}"))
        }
    }
}

fn validate_url_name_or_sc_parameters<'a, T: SclObject>(
    t: &T,
    url_name: Option<&'a str>,
    url_sc_name: Option<&'a str>,
) -> Result<(), ErrorResponse> {
    match url_name {
        Some(url_name) if url_name != t.name().as_str() => {
            return Err(ErrorResponse::bad_request(
                "Field name is not matching URL parameter!",
            ));
        }
        _ => (),
    };

    match (url_sc_name, t.separation_context()) {
        (Some(_), None) => Err(ErrorResponse::internal_server_error("")),
        (Some(url_sc_name), Some(obj_sc_name)) if url_sc_name != obj_sc_name.as_str() => Err(
            ErrorResponse::bad_request("Field separation_context is not matching URL parameter!"),
        ),
        (Some(_), Some(_)) | (None, _) => Ok(()),
    }
}

#[cfg_attr(feature = "openapi", derive(aide::OperationIo))]
pub struct SclEventStream(Body);

impl IntoResponse for SclEventStream {
    fn into_response(self) -> Response {
        self.0.into_response()
    }
}

pub async fn watch_db_resource<'db, 't: 'db, T>(state: Arc<ServerState>) -> SclEventStream
where
    T: SynchronizedAccess<'db, 't, T> + SclObject + Send + Sync + 'static,
{
    let (tx, rx) = mpsc::channel::<Result<String, String>>(1);

    tokio::spawn(async move {
        let shutdown_hook = state.shutdown_hook.clone();

        if let Err(e) = watch_events::<T>(&state.db, shutdown_hook, tx.clone()).await {
            error!("An error has occurred while watching for DB events: {e}");

            let send_result = tx
                .send(Err(
                    json!({ "message": "An error has occurred while watching." }).to_string(),
                ))
                .await;

            if let Err(e) = send_result {
                error!("Could not send DB event watch error message: {e}");
            }
        }
    });

    let body = Body::from_stream(ReceiverStream::new(rx));
    SclEventStream(body)
}

#[cfg(test)]
mod test {
    use scl_lib::api_objects::{MetaData, SclName, Volume};

    use crate::api::v1::validate_url_name_or_sc_parameters;

    #[test]
    fn test_validate_url_name_and_sc_parameters() {
        let v = Volume {
            metadata: MetaData::new(SclName::try_from("vol").unwrap()),
            separation_context: SclName::try_from("sc").unwrap(),
            size_mib: 1,
            status: Default::default(),
            url: None,
        };

        assert!(validate_url_name_or_sc_parameters(&v, None, None).is_ok());
        assert!(validate_url_name_or_sc_parameters(&v, None, Some("sc")).is_ok());
        assert!(validate_url_name_or_sc_parameters(&v, None, Some("fun")).is_err());
        assert!(validate_url_name_or_sc_parameters(&v, Some("vol"), None).is_ok());
        assert!(validate_url_name_or_sc_parameters(&v, Some("vol"), Some("sc")).is_ok());
        assert!(validate_url_name_or_sc_parameters(&v, Some("vol"), Some("fun")).is_err());
        assert!(validate_url_name_or_sc_parameters(&v, Some("fun"), None).is_err());
        assert!(validate_url_name_or_sc_parameters(&v, Some("fun"), Some("fun")).is_err());
    }
}
