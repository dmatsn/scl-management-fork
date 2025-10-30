// SPDX-License-Identifier: GPL-2.0-only
use std::{fmt, fs, path::PathBuf, str::FromStr, sync::Arc};

use clap::Parser;
use scl_api_lib::api::api_extractor::get_openapi;
use scl_api_lib::api::ServerState;
use scl_api_lib::db::MockEtcdBackend;

#[derive(Parser, Debug)]
#[command(author, version, about, long_about = None)]
struct CliArgs {
    /// path to file where the OpenApi specification is written to
    #[arg(short, long)]
    out_file: String,
}

#[derive(Debug)]
struct OpenApiGeneratorError;

impl fmt::Display for OpenApiGeneratorError {
    fn fmt(&self, fmt: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt.write_str("Could not generate the OpenApi specification")
    }
}

/// Creates the OpenAPI specification of the SCL API.
fn main() -> Result<(), OpenApiGeneratorError> {
    let args: CliArgs = CliArgs::parse();

    let server_state = ServerState::default_with(MockEtcdBackend::new().into());

    let json = serde_json::to_value(get_openapi(Arc::new(server_state)))
        .map_err(|_| OpenApiGeneratorError)?;

    let json_str = serde_json::to_string_pretty(&json).map_err(|_| OpenApiGeneratorError)?;

    let path = PathBuf::from_str(&args.out_file).map_err(|_| OpenApiGeneratorError)?;

    fs::write(path, json_str).map_err(|_| OpenApiGeneratorError)
}
