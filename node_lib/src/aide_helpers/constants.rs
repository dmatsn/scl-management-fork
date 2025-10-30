// SPDX-License-Identifier: GPL-2.0-only
/// Represents the available HTTP methods supported by the endpoint.
#[derive(Debug, Clone)]
pub enum HttpMethod {
    /// HTTP `POST` method.
    Post,

    /// HTTP `GET` method.
    Get,

    /// HTTP `PUT` method.
    Put,

    /// HTTP `DELETE` method.
    Delete,
}

#[cfg(feature = "openapi")]
/// Provides mappings from HTTP status codes to OpenAPI response descriptions.
pub mod status_code_mappings {
    /// HTTP response status code used to describe the `Ok` response.
    pub const OK: (u16, &str) = (200, "Ok");

    /// HTTP response status code used to describe the `Created` response.
    pub const CREATED: (u16, &str) = (201, "Created");

    /// HTTP response status code used to describe the `Accepted` response.
    pub const ACCEPTED: (u16, &str) = (202, "Accepted");

    /// HTTP response status code used to describe the `No Content` response.
    pub const NO_CONTENT: (u16, &str) = (204, "No Content");

    /// HTTP response status code used to describe the `Bad Request` response.
    pub const BAD_REQUEST: (u16, &str) = (400, "Bad Request");

    /// HTTP response status code used to describe the `Not Found` response.
    pub const NOT_FOUND: (u16, &str) = (404, "Not Found");

    /// HTTP response status code used to describe the `Conflict` response.
    pub const CONFLICT: (u16, &str) = (409, "Conflict");

    /// HTTP response status code used to describe the `Internal Server Error` response.
    pub const INTERNAL_SERVER_ERROR: (u16, &str) = (500, "Internal Server Error");
}
