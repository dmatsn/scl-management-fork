// SPDX-License-Identifier: GPL-2.0-only
//! Exports the OAS of the service.

use clap::Parser;
use compute_api::api::ComputeApiServer;
use std::{fs, path::PathBuf};

#[derive(Parser, Debug)]
#[command(author, version, about, long_about = None)]
struct CliArgs {
    /// Where the generated OpenAPI specification should be written to, defaults to `openapi.json`.
    #[arg(short, long, default_value = "openapi.json")]
    out_file: PathBuf,
}

fn main() {
    let args: CliArgs = CliArgs::parse();
    let json_str = ComputeApiServer::derive_openapi().expect("failed to generate OAS file!");
    fs::write(args.out_file, json_str).expect("failed to write OAS file!");
}
