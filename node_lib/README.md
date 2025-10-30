This crate provides functional interfaces and data structures used by the Node API services 
as well as a customized HTTP client to interact with them.

## Feature flags

- `node-manager-utils`: exposes common logic and interfaces used by node management services.
- `openapi`: exposes utilities for writing axum in such a way that OpenAPI Specifications can
  be derived optionally via `aide`.
