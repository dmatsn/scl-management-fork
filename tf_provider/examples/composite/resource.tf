# SPDX-License-Identifier: GPL-2.0-only
terraform {
  required_providers {
    seven = {
      source = "terraform.scl.example/seven/infrastructure"
    }
  }
}

provider "seven" {
  # Example configuration:
  api_url = "https://127.0.0.1:8008"
}

# To continue successfully, the separation context must already exist and be valid.
# Otherwise, contact the operator to create and provide one.
variable "sc_name" {
  type = string
  description = "The name of a separation context allocated to a tenant of SCL resources (must exist and be known)."
  default = "b"
}

resource "seven_router" "my_router" {
  name                = "b-router-01"
  # use data dependency to make sure the context is created before the VM
  separation_context  = var.sc_name
  external_ip         = "192.168.168.2"
  internal_ip         = "192.168.10.1"
  internal_ip_netmask = "255.255.255.0"
  forward_tcp_port {
    src_port = 2222
    dst_ip = "192.168.10.2"
    dst_port = 22
  }
  forward_tcp_port {
      src_port = 3333
      dst_ip = "192.168.10.2"
      dst_port = 4444
  }
}

resource "seven_virtual_machine" "my_vm" {
  name                     = "b-vm-01"
  separation_context       = var.sc_name
  spec_boot_volume         = seven_volume.my_volume.name
  spec_vcpus               = 2
  spec_ram_mib             = 1024
  spec_network_device_name = "tap-123"
  spec_cloud_init_config   = null
}

resource "seven_volume" "my_volume" {
  name = "b-vol-01"
  # use data dependency to make sure the context is created before the VM
  separation_context = var.sc_name
  size_mib           = 10000
}

resource "seven_volume" "my_volume_2" {
  name = "b-vol-02"
  # use data dependency to make sure the context is created before the VM
  separation_context = var.sc_name
  size_mib           = 10000
  url                = "https://seven.example/images/default.img"
}

output "example_router" {
  value = resource.seven_router.my_router
}

output "example_context" {
  value = var.sc_name
}

output "example_vm" {
  value = resource.seven_virtual_machine.my_vm
}

output "example_volume" {
  value = resource.seven_volume.my_volume
}
