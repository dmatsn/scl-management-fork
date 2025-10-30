// SPDX-License-Identifier: GPL-2.0-only
pub mod dto {
    use serde::{Deserialize, Serialize};

    #[cfg(feature = "openapi")]
    use aide::OperationIo;
    #[cfg(feature = "openapi")]
    use schemars::JsonSchema;

    /// The representation of a network namespace state from the POV of the Node's L2 network manager.
    #[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
    #[cfg_attr(feature = "openapi", derive(OperationIo, JsonSchema))]
    #[cfg_attr(feature = "openapi", aide(output))]
    #[serde(rename_all = "camelCase")]
    pub struct NetNamespaceState {
        /// Name of the Linux network namespace.
        pub ns_name: String,

        /// Bridge devices within the network namespace.
        pub bridges: Vec<String>,

        /// Tap devices within the network namespace.
        pub taps: Vec<TapDevice>,
    }

    /// The representation of a tap device from the POV of the Node's L2 network manager.
    #[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
    #[cfg_attr(feature = "openapi", derive(OperationIo, JsonSchema))]
    #[cfg_attr(feature = "openapi", aide(output))]
    #[serde(rename_all = "camelCase")]
    pub struct TapDevice {
        /// Name of the tap device.
        pub name: String,

        /// Device that is connected with the tap device.
        pub master: Option<String>,
    }
}

pub mod request_params {
    use serde::{Deserialize, Serialize};

    #[cfg(feature = "openapi")]
    use aide::OperationIo;
    #[cfg(feature = "openapi")]
    use schemars::JsonSchema;
    use scl_lib::api_objects::VlanTag;

    /// The representation of HTTP request's parameter to describe the name of a tap device
    /// required for the server to process this request.
    #[derive(Deserialize, Serialize, Debug)]
    #[cfg_attr(feature = "openapi", derive(OperationIo, JsonSchema))]
    #[cfg_attr(feature = "openapi", aide(output))]
    pub struct ParamsTapName {
        /// Name of the tap device.
        pub tap_name: String,
    }

    #[derive(Deserialize, Serialize, Debug)]
    #[cfg_attr(feature = "openapi", derive(OperationIo, JsonSchema))]
    #[cfg_attr(feature = "openapi", aide(output))]
    pub struct VlanTagParameter {
        /// IEEE 802.1Q VLAN tag.
        pub vlan_tag: VlanTag,
    }
}
