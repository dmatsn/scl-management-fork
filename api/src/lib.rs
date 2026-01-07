// SPDX-License-Identifier: EUPL-1.2
pub mod api;
pub mod config;
pub mod db;

pub mod constants {
    /// The leading part of each endpoint URL used in the SCL API
    pub const URL_ROOT_PREFIX: &str = "/api/v1";
}
