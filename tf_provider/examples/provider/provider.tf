# SPDX-License-Identifier: EUPL-1.2
terraform {
  required_providers {
    seven = {
      version = "~> 0.1"
      source  = "terraform.scl.example/seven/infrastructure"
    }
  }
}

provider "seven" {
  # Example configuration:
  api_url = "https://127.0.0.1:8008"
}
