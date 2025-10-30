# SPDX-License-Identifier: GPL-2.0-only
# Produces an OpenAPI specification file that describes the interface
# of the Infrastructure Management API (realized by configuring an OpenAPI
# Proxy instance with this file). The document is produced by filtering
# the "internal" OpenAPI spec as served by the SCL API.

{ openapi, pkgs }:

pkgs.stdenv.mkDerivation rec {
  name = "ima-openapi.json";
  nativeBuildInputs = with (pkgs); [
    jq
  ];

  src = openapi;
  dontUnpack = true;

  buildPhase = ''
     cp $src ./openapi.json

     # Remove unrelevant or unsecured endpoints with related structures,
     # as well as general security schemes.
     jq 'del(
       # Endpoints
       .paths."/api/v1/controllers",
       .paths."/api/v1/controllers/{name}",
       .paths."/api/v1/nodes",
       .paths."/api/v1/nodes/{name}",
       .paths."/api/v1/routers",
       .paths."/api/v1/scs",
       .paths."/api/v1/scs/{sc_name}".delete,
       .paths."/api/v1/scs/{sc_name}".put,
       .paths."/api/v1/vms",
       .paths."/api/v1/volumes"

       # Schemas
       .components.schemas.Controller,
       .components.schemas.ControllerKind,
       .components.schemas.ControllerStatus,
       .components.schemas.Endpoint,
       .components.schemas.Node,
       .components.schemas.NodeQueryFilter,
       .components.schemas.NodeStatus,
       .components.schemas.ParamsControllerName,
       .components.schemas.ParamsNodeName
    )

    # Overwrite title.
    | .info.tile = "im-api"' openapi.json > tmp.json

    # Add OAP authorization rules.
    jq -s '.[0] * .[1]' tmp.json ${./x-request-rules.json} > ima.json
  '';

  doCheck = true;
  checkPhase = ''
    echo "Comparing generated IMA OpenAPI against expected output ..."
    diff ima.json ${./expected-ima-openapi.json}
  '';

  installPhase = ''
    cp ima.json $out
  '';
}
