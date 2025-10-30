# SPDX-License-Identifier: GPL-2.0-only
terraform {
  required_providers {
    seven = {
      source = "terraform.scl.example/seven/infrastructure"
    }
  }
}

provider "seven" { }

# To continue successfully, the separation context must already exist and be valid.
# Otherwise, contact the operator to create and provide one.
variable "sc_name" {
  type = string
  description = "The name of a separation context allocated to a tenant of SCL resources (must exist and be known)."
  default = "sc01"
}

resource "seven_router" "my_router" {
  name                = "router01"
  separation_context  = var.sc_name
  external_ip         = "192.168.168.2"
  internal_ip         = "192.168.10.1"
  internal_ip_netmask = "255.255.255.0"
  forward_tcp_port {
    src_port = 2222
    dst_ip = "192.168.10.42"
    dst_port = 22
  }
  forward_tcp_port {
    src_port = 2223
    dst_ip = "192.168.10.43"
    dst_port = 22
  }
  forward_udp_port {
    src_port = 1234
    dst_ip = "192.168.10.42"
    dst_port = 1234
  }
}

resource "seven_virtual_machine" "vm01" {
  name                     = "vm01"
  separation_context       = var.sc_name
  spec_local_boot_volume   {
    size_mib = 4096
    image    = "http://sclApiNode:9999/ubuntu-22.04-server-cloudimg-amd64.raw"
  }
  spec_vcpus               = 2
  spec_ram_mib             = 1024
  spec_network_device_name = "tapvm01"
  spec_cloud_init_config = <<-EOF
  {
    "user-data": {
      "system_info": { "default_user": { "name": "seven" } },
      "password": "seven",
      "chpasswd": { "expire": false },
      "ssh_pwauth": true
    },
    "network": {
      "version": 2,
      "ethernets": {
        "id0": {
          "match": { "name": "enp*" },
          "addresses": [ "192.168.10.42/24" ],
          "gateway4": "192.168.10.1"
        }
      }
    }
  }
  EOF
}

resource "seven_virtual_machine" "vm02" {
  name                     = "vm02"
  separation_context       = var.sc_name
  spec_local_boot_volume   {
    size_mib = 4096
    image    = "http://sclApiNode:9999/ubuntu-22.04-server-cloudimg-amd64.raw"
  }
  spec_vcpus               = 1
  spec_ram_mib             = 1024
  spec_network_device_name = "tapvm02"
  spec_cloud_init_config = <<-EOF
  {
    "user-data": {
      "system_info": { "default_user": { "name": "seven" } },
      "password": "seven",
      "chpasswd": { "expire": false },
      "ssh_pwauth": true
    },
    "network": {
      "version": 2,
      "ethernets": {
        "id0": {
          "match": { "name": "enp*" },
          "addresses": [ "192.168.10.43/24" ],
          "gateway4": "192.168.10.1"
        }
      }
    }
  }
  EOF
}
