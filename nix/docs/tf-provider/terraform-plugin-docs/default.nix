# SPDX-License-Identifier: GPL-2.0-only
{ pkgs, fetchFromGitHub }:

pkgs.buildGoModule rec {
  pname = "terraform-plugin-docs";
  version = "0.13.0";

  src = fetchFromGitHub {
    owner = "hashicorp";
    repo = "terraform-plugin-docs";
    rev = "v${version}";
    sha256 = "sha256-0FpzUJDFGKLe88QW+7UI6QPwFMUfqPindOHtGRpOLo8=";
  };

  vendorHash = "sha256-gKRgFfyUahWI+c97uYSCAGNoFy2RPgAw0uYGauEOLt8=";

  # Prevent unnecessary recompilation and interness access durin run-time.
  # Pass TF plugin path via TF_PLUGIN_DIR.
  patches = [
    ./0001-Skip-compilation.patch
    ./0002-Use-static-tmp-working-dir.patch
    ./0003-Pass-TF-plugin-dir-via-env-variable-TF_PLUGIN_DIR.patch
  ];

  meta = with pkgs.lib; {
    description = "Generate and validate Terraform plugin/provider documentation.";
    homepage = "https://github.com/hashicorp/terraform-plugin-docs/";
    license = licenses.mpl20;
  };
}

