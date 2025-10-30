# SPDX-License-Identifier: GPL-2.0-only
terraform {
  required_providers {
    seven = {
      source = "terraform.scl.example/seven/infrastructure"
    }
  }
}

provider "seven" {
  # example configuration here
}

# To continue successfully, the separation context must already exist and be valid.
# Otherwise, contact the operator to create and provide one.
variable "sc_name" {
  type = string
  description = "The name of a separation context allocated to a tenant of SCL resources (must exist and be known)."
  default = "b"
}

resource "seven_virtual_machine" "my_vm" {
  name = "b-vm-01"
  # use data dependency to make sure the context is created before the VM
  separation_context  = var.sc_name
  spec_vcpus               = 3
  spec_ram_mib             = 3096
  spec_boot_volume         = "b-vol-01"
  spec_target_state        = "paused"
  spec_network_device_name = "tap-123"
  spec_cloud_init_config   = null
}

resource "seven_virtual_machine" "my_local_volume_vm" {
  name                     = "b-vm-02"
  separation_context       = var.sc_name
  spec_local_boot_volume   {
    size_mib = 256
    image    = "http://127.0.0.1:9999/cirros-0.5.2-x86_64-disk.raw"
  }
  spec_vcpus               = 2
  spec_ram_mib             = 256
  spec_network_device_name = "tap-321"
  spec_cloud_init_config   = null
}

output "example_context" {
  value = var.sc_name
}

output "example_vm" {
  value = resource.seven_virtual_machine.my_vm
}

output "example_local_volume_vm" {
  value = resource.seven_virtual_machine.my_local_volume_vm
}
