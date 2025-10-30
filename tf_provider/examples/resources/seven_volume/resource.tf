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

resource "seven_volume" "my_volume" {
  name = "b-vol-01"
  # use data dependency to make sure the context is created before the VM
  separation_context  = var.sc_name
  size_mib           = 10000
}


output "example_context" {
  value = var.sc_name
}

output "example_volume" {
  value = resource.seven_volume.my_volume
}
