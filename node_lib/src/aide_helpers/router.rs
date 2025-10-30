// SPDX-License-Identifier: GPL-2.0-only
//! Provides the type alias [`RouterType`] that compiles down to either
//! `axum::routing::Router`, or `aide::axum::ApiRouter` when the feature
//! flag `openapi` is enabled.

#[cfg(feature = "openapi")]
use aide::axum::ApiRouter;

#[cfg(not(feature = "openapi"))]
use axum::routing::Router;

/// Makes it possible to compose an axum `Router` in such a way that it supports
/// the OAS generation without divergence regarding the endpoint handlers that
/// are included, while at the same time making the OAS generation and inclusion
/// of `aide` in the TCB entirely (compile-time) optional.
#[cfg(feature = "openapi")]
pub type RouterType<T> = ApiRouter<T>;

/// Makes it possible to compose an axum `Router` in such a way that it supports
/// the OAS generation without divergence regarding the endpoint handlers that
/// are included, while at the same time making the OAS generation and inclusion
/// of `aide` in the TCB entirely (compile-time) optional.
#[cfg(not(feature = "openapi"))]
pub type RouterType<T> = Router<T>;
