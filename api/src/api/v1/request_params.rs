// SPDX-License-Identifier: EUPL-1.2
use serde::Deserialize;

pub mod controllers {
    #[derive(super::Deserialize)]
    #[cfg_attr(feature = "openapi", derive(schemars::JsonSchema))]
    pub struct ParamsControllerName {
        /// The controller identifier.
        pub name: String,
    }
}

pub mod nodes {
    #[derive(super::Deserialize)]
    #[cfg_attr(feature = "openapi", derive(schemars::JsonSchema))]
    pub struct ParamsNodeName {
        /// The node identifier.
        pub name: String,
    }
}

pub mod routers {
    #[derive(super::Deserialize)]
    #[cfg_attr(feature = "openapi", derive(schemars::JsonSchema))]
    pub struct ParamsScAndRouterNames {
        /// The separation context identifier.
        pub sc_name: String,
        /// The router identifier.
        pub name: String,
    }
}

pub mod separation_contexts {
    #[derive(super::Deserialize)]
    #[cfg_attr(feature = "openapi", derive(schemars::JsonSchema))]
    pub struct ParamsScName {
        /// The separation context identifier.
        pub sc_name: String,
    }
}

pub mod virtual_machines {
    #[derive(super::Deserialize)]
    #[cfg_attr(feature = "openapi", derive(schemars::JsonSchema))]
    pub struct ParamsScAndVmNames {
        /// The separation context identifier.
        pub sc_name: String,
        /// The virtual machine identifier.
        pub name: String,
    }

    #[derive(super::Deserialize)]
    #[cfg_attr(feature = "openapi", derive(schemars::JsonSchema))]
    pub struct NodeQueryFilter {
        /// The name of assigned node.
        pub node: Option<String>,
    }
}

pub mod volumes {
    #[derive(super::Deserialize)]
    #[cfg_attr(feature = "openapi", derive(schemars::JsonSchema))]
    pub struct ParamsScAndVolumeNames {
        /// The separation context identifier.
        pub sc_name: String,
        /// The volume identifier.
        pub name: String,
    }
}
