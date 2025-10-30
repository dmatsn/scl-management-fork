# SPDX-License-Identifier: GPL-2.0-only
{
  compute-api = import ./compute-api.nix;
  node-l2-net-api = import ./node-l2-net-api.nix;
  sclctl = import ./sclctl.nix;
  scl-api = import ./scl-api.nix;
  scl-vm-ctrl = import ./scl-vm-ctrl.nix;
  scl-local-l2-net-ctrl = import ./scl-local-l2-net-ctrl.nix;
  scl-local-l3-net-ctrl = import ./scl-local-l3-net-ctrl.nix;
  scl-local-vol-ctrl = import ./scl-local-vol-ctrl.nix;
  scl-scheduler-ctrl = import ./scl-scheduler-ctrl.nix;
  scl-singlenode = import ./scl-singlenode.nix;
  vm-image-registry = import ./registry.nix;
}

