# SPDX-License-Identifier: EUPL-1.2
{ callPackage, lib }:

{
  shellcheck = callPackage ./shellcheck.nix {
    sclSrc = lib.sourceFilesBySuffices ../.. [ ".sh" ];
  };

  gofmt = callPackage ./gofmt.nix {
    sclSrc = lib.sourceFilesBySuffices ../.. [ ".go" ];
  };

  nixpkgs-fmt = callPackage ./nixpkgs-fmt.nix {
    sclSrc = lib.sourceFilesBySuffices ../.. [ ".nix" ];
  };

  docs = {
    documentation-image-format = callPackage ./deny-image-formats-other-than-svg-in-docs {
      sclSrc = lib.sourceFilesBySuffices ../.. [ ".md" ];
    };
    drawio-source = callPackage ./drawio-svgs-have-source-embedded.nix {
      sclSrc = lib.sourceFilesBySuffices ../.. [ ".drawio.svg" ];
    };
  };
}
