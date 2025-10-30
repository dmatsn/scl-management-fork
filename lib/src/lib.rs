// SPDX-License-Identifier: GPL-2.0-only
pub mod api_objects;
pub mod client;
pub mod tls_config;

#[cfg(feature = "single-node-utils")]
pub mod controller_utils;

pub trait LogError {
    fn log_err(self) -> Self;
}

/// Implementation of [LogError] for `Result<T, E>` to simplify the logging of errors for calculations
/// that can fail.
///
/// # Examples
///
/// ```
/// use scl_lib::LogError;
///
/// fn error_fn() -> Result<(), String> {
///     Err("Error Message!".to_string())
/// }
///
/// fn success_fn() -> Result<(), String> {
///     Ok(())
/// }
///
/// // Writes the error message to the log output
/// let _ = error_fn().log_err();
/// // Writes nothing for Ok(()) results
/// let _ = success_fn().log_err();
/// ```
impl<T, E: std::fmt::Display> LogError for Result<T, E> {
    fn log_err(self) -> Self {
        if let Err(e) = &self {
            log::error!("Error: {}", e);
        }
        self
    }
}
