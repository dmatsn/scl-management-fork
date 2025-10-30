// SPDX-License-Identifier: GPL-2.0-only
use reqwest::Client;

pub mod error;
pub mod node_l2_net_api;

/// Declares an initialization function that should be implemented by each client of
/// a particular Node API service to access its data through open endpoints.
pub trait NodeApi {
    fn new(client: &Client) -> Self;
}

/// A wrapper object for an instance of the [NodeApi] trait to provide a convenient function
/// for the [Client] initialization to interact with a particular Node API service.
#[derive(Clone)]
pub struct NodeClient<T>
where
    T: NodeApi,
{
    pub api: T,
}

impl<T: NodeApi> NodeClient<T> {
    pub fn new(client: Client) -> Self {
        Self {
            api: T::new(&client),
        }
    }
}
