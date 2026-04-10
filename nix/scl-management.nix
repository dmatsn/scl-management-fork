# SPDX-License-Identifier: EUPL-1.2
{ callPackage
, cloud-utils
, crane
, lib
, openssl
, pkg-config
, protobuf
, rust-bin
, yq-go
}:

let
  rustToolChain = rust-bin.fromRustupToolchainFile ../rust-toolchain.toml;
  craneLib = crane.overrideToolchain rustToolChain;

  commonArgs = {
    pname = "scl-management";
    src = lib.cleanSourceWith {
      src = ../.;
      filter = path: type:
        # Tests need access to JSON sample files
        (lib.hasInfix "test/json_examples/" path) ||
        # Default filter from crane (allow .rs files)
        (craneLib.filterCargoSources path type)
      ;
    };
    buildInputs = [ ];
    nativeBuildInputs = [ protobuf ];
    doCheck = false;
  };

  testNativeBuildInputs = commonArgs.nativeBuildInputs ++ [ openssl pkg-config cloud-utils ];

  cargoArtifacts = craneLib.buildDepsOnly commonArgs;

in

{
  packages = {
    # Contains all packages of the workspace
    scl-management = craneLib.buildPackage (commonArgs // { inherit cargoArtifacts; });

    scl-management-debug = craneLib.buildPackage (commonArgs // {
      inherit cargoArtifacts;
      cargoExtraArgs = "--features=disable-tls,openapi";
    });

    # Individual packages of the workspace
    sclctl = craneLib.buildPackage (commonArgs // {
      inherit cargoArtifacts;
      inherit (craneLib.crateNameFromCargoToml { cargoToml = ../cli/Cargo.toml; }) pname;
      cargoExtraArgs = "-p sclctl";
    });

    api = craneLib.buildPackage (commonArgs // {
      inherit cargoArtifacts;
      inherit (craneLib.crateNameFromCargoToml { cargoToml = ../api/Cargo.toml; }) pname;
      cargoExtraArgs = "-p scl-api";
    });

    local-l2-net-ctrl = craneLib.buildPackage (commonArgs // {
      inherit cargoArtifacts;
      inherit (craneLib.crateNameFromCargoToml { cargoToml = ../local_l2_net_ctrl/Cargo.toml; }) pname;
      cargoExtraArgs = "-p scl-local-l2-net-ctrl";
    });

    local-l3-net-ctrl = craneLib.buildPackage (commonArgs // {
      inherit cargoArtifacts;
      inherit (craneLib.crateNameFromCargoToml { cargoToml = ../local_l3_net_ctrl/Cargo.toml; }) pname;
      cargoExtraArgs = "-p scl-local-l3-net-ctrl";
    });

    local-vol-ctrl = craneLib.buildPackage (commonArgs // {
      inherit cargoArtifacts;
      inherit (craneLib.crateNameFromCargoToml { cargoToml = ../local_vol_ctrl/Cargo.toml; }) pname;
      cargoExtraArgs = "-p scl-local-vol-ctrl";
    });

    scheduler-ctrl = craneLib.buildPackage (commonArgs // {
      inherit cargoArtifacts;
      inherit (craneLib.crateNameFromCargoToml { cargoToml = ../scheduler_ctrl/Cargo.toml; }) pname;
      cargoExtraArgs = "-p scl-scheduler-ctrl";
    });

    vm-ctrl = craneLib.buildPackage (commonArgs // {
      inherit cargoArtifacts;
      inherit (craneLib.crateNameFromCargoToml { cargoToml = ../vm_ctrl/Cargo.toml; }) pname;
      cargoExtraArgs = "-p scl-vm-ctrl";
    });

    compute-api = craneLib.buildPackage (commonArgs // {
      inherit cargoArtifacts;
      inherit (craneLib.crateNameFromCargoToml { cargoToml = ../compute_api/Cargo.toml; }) pname;
      cargoExtraArgs = "-p compute-api --features=server";
    });

    compute-api-client = craneLib.buildPackage (commonArgs // {
      inherit cargoArtifacts;
      inherit (craneLib.crateNameFromCargoToml { cargoToml = ../compute_api/Cargo.toml; }) pname;
      cargoExtraArgs = "-p compute-api --features=client";
    });

    compute-api-json-schema = craneLib.buildPackage (commonArgs // {
      inherit cargoArtifacts;
      inherit (craneLib.crateNameFromCargoToml { cargoToml = ../compute_api/Cargo.toml; }) pname;
      cargoExtraArgs = "-p compute-api --features=json-schema";
    });

    node-l2-net-api = craneLib.buildPackage (commonArgs // {
      inherit cargoArtifacts;
      inherit (craneLib.crateNameFromCargoToml { cargoToml = ../node_l2_net_api/Cargo.toml; }) pname;
      cargoExtraArgs = "-p node-l2-net-api";
    });
  };

  test = craneLib.cargoTest (commonArgs // {
    inherit cargoArtifacts;
    nativeBuildInputs = testNativeBuildInputs;
    doCheck = true;
    cargoExtraArgs = "--features=server";
  });

  docs = craneLib.cargoDoc (commonArgs // {
    inherit cargoArtifacts;
    RUSTDOCFLAGS = "-D warnings";
    cargoDocExtraArgs = "--document-private-items --no-deps --workspace --features json-schema";
  });

  fmt = craneLib.cargoFmt { inherit (commonArgs) pname src; };

  clippy = craneLib.cargoClippy (commonArgs // {
    inherit cargoArtifacts;
    nativeBuildInputs = testNativeBuildInputs;
    cargoClippyExtraArgs = "--workspace --all-targets --no-deps -- -D clippy::all -D warnings -D nonstandard-style";
  });

  coverage = craneLib.cargoTarpaulin (commonArgs // {
    inherit cargoArtifacts;
    nativeBuildInputs = testNativeBuildInputs;
    cargoExtraArgs = "--features=server";
    cargoTarpaulinExtraArgs = "--skip-clean --out xml --out html --output-dir $out";
    postInstall = ''
      ${yq-go}/bin/yq -p=xml '.coverage.+@line-rate' $out/cobertura.xml | awk '{printf("Coverage %.2f% \n",($1 * 100) )}' > $out/coverage_percent.txt
    '';
  });
}
