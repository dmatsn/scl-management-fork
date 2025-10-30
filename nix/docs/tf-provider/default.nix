# SPDX-License-Identifier: GPL-2.0-only
{ bash, callPackage, hostPlatform, runCommand, scl-tf-provider, terraform }:
let
  platform =
    if hostPlatform.isx86_64 then
      "linux_amd64"
    else if hostPlatform.isAarch64 then
      "linux_arm64"
    else abort "Platform '${hostPlatform}' is not supported";

  tfplugindocs = callPackage ./terraform-plugin-docs { };

in
runCommand "scl-tf-provider-docs"
{
  nativeBuildInputs = [
    bash
    terraform
    tfplugindocs
  ];
} ''
  # Prepare TF plugin structure.
  SCL_PLUGIN_DIR=$TMPDIR/tftmp/plugins/registry.terraform.io/hashicorp/seven/${scl-tf-provider.version}/${platform}
  echo "Creating $SCL_PLUGIN_DIR"
  mkdir -p $SCL_PLUGIN_DIR
  cp ${scl-tf-provider}/bin/terraform-provider-seven $SCL_PLUGIN_DIR/terraform-provider-seven

  # Tell tfplugindocs where the plugins are.
  export TF_PLUGIN_DIR=$TMPDIR/tftmp/plugins

  # Copy examples to include them into the documentation.
  cp -r ${../../../tf_provider/examples} examples

  ${tfplugindocs}/bin/tfplugindocs generate --help
  # Generate docs.
  ${tfplugindocs}/bin/tfplugindocs generate \
    -provider-name=seven \
    -rendered-provider-name="SCL" \
    -examples-dir=examples \
    -rendered-website-dir=docs \

  mkdir -p $out
  mv docs/index.md $out/
  mv docs/resources/* $out
''
