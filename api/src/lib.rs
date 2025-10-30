// SPDX-License-Identifier: GPL-2.0-only
pub mod api;
pub mod config;
pub mod db;

pub mod constants {
    /// The leading part of each endpoint URL used in the SCL API
    pub const URL_ROOT_PREFIX: &str = "/api/v1";
}
