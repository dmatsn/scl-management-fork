// SPDX-License-Identifier: GPL-2.0-only
use crate::api_objects::{
    Error, MetaData, Result, SclName, SclObject, SeparationContext, TransitionError,
};
use serde::{Deserialize, Serialize};
use std::net::Ipv4Addr;

#[cfg(feature = "openapi")]
use aide::OperationIo;
#[cfg(feature = "openapi")]
use schemars::JsonSchema;

// TODO encapsulate IPv4 gateway fields into Kind variant or something similar.
#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[cfg_attr(feature = "openapi", derive(OperationIo, JsonSchema))]
#[cfg_attr(feature = "openapi", aide(output))]
#[serde(rename_all = "camelCase")]
pub struct Router {
    #[serde(flatten)]
    pub metadata: MetaData,

    /// Parent SC of the Router.
    pub separation_context: SclName,

    /// IPv4 netmask of the `internal_ip`.
    ///
    /// Cannot be updated.
    pub internal_ip_netmask: Ipv4Addr,

    /// User specified IP address that will be assigned to the router specific gateway of the SC network namespace.
    /// Use this value as a gateway address inside SC VMs.
    ///
    /// Cannot be updated.
    pub internal_ip: Ipv4Addr,

    /// IP address that will be assigned by the SCL API.
    ///
    /// Cannot be updated.
    pub external_ip: Ipv4Addr,

    /// Latest status of the router.
    ///
    /// Does not need to be specified by the user when creating (POST),
    /// as it is initialized with the default values.
    #[serde(default)]
    pub status: RouterStatus,

    /// Specifies which TCP ports of the `external_ip` should be forwarded
    /// to which IP and port combination of the internal network.
    ///
    /// Cannot be updated.
    #[serde(default)]
    pub forwarded_tcp_ports: Vec<ForwardedPort>,

    /// Specifies which UDP ports of the `external_ip` should be forwarded
    /// to which IP and port combination of the internal network.
    ///
    /// Cannot be updated.
    #[serde(default)]
    pub forwarded_udp_ports: Vec<ForwardedPort>,
}

#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[cfg_attr(feature = "openapi", derive(OperationIo, JsonSchema))]
#[cfg_attr(feature = "openapi", aide(output))]
#[serde(rename_all = "camelCase")]
pub struct ForwardedPort {
    pub src_port: u16,
    pub dst_ip: Ipv4Addr,
    pub dst_port: u16,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[cfg_attr(feature = "openapi", derive(OperationIo, JsonSchema))]
#[cfg_attr(feature = "openapi", aide(output))]
#[serde(rename_all = "camelCase")]
pub enum RouterStatus {
    /// Nothing has been done.
    #[default]
    Pending,

    /// Network device names have been assigned.
    ///
    /// Network device names can be vulnerable to name collisions, which must be
    /// prevented. As all Router related side-effects take place on a single node,
    /// the L3 network controller is responsible to find and reserve free network
    /// device names.
    ///
    /// Note: Another option would be to limit the length of router names so
    /// that we can directly derive device names (with some SC specific prefix).
    ///
    /// TODO Can we use this with the multi-node setup? Do we need any changes?
    /// - maybe just leave the strings empty if we dont need them.
    Assigned(AssignedDeviceNames),
}

#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[cfg_attr(feature = "openapi", derive(OperationIo, JsonSchema))]
#[cfg_attr(feature = "openapi", aide(output))]
#[serde(rename_all = "camelCase")]
pub struct AssignedDeviceNames {
    /// Network device name of the veth device in the SC specific netns.
    pub veth_name_in_sc_netns: String,

    /// Network device name of the veth device in the gateway netns.
    pub veth_name_in_gateway_netns: String,
}

impl SclObject for Router {
    /// Prefix for all [Router]s (`"/routers"`).
    const PREFIX: &'static str = "/routers";

    fn name(&self) -> &SclName {
        &self.metadata.name
    }

    fn separation_context(&self) -> Option<&SclName> {
        Some(&self.separation_context)
    }

    fn metadata(&self) -> &MetaData {
        &self.metadata
    }

    fn metadata_mut(&mut self) -> &mut MetaData {
        &mut self.metadata
    }

    fn referenced_db_keys(&self) -> Vec<String> {
        vec![SeparationContext::db_key(
            self.separation_context.as_str(),
            None,
        )]
    }

    fn validate_fields_before_create(&self) -> Result<()> {
        self.metadata.validate_fields_before_create()?;

        if self.status != RouterStatus::default() {
            return Err(Error::IllegalInitialValue(
                "Illegal initial router status!".to_string(),
            ));
        }

        // TODO deny certain IP addresses?

        Ok(())
    }

    fn validate_fields_before_update(
        current_db_state: &Self,
        proposed_new_state: &Self,
    ) -> Result<()> {
        MetaData::validate_fields_before_regular_update(
            &current_db_state.metadata,
            &proposed_new_state.metadata,
        )?;

        validate_status_transition(&current_db_state.status, &proposed_new_state.status)?;

        // Any additional field must not change.
        if current_db_state.external_ip != proposed_new_state.external_ip
            || current_db_state.internal_ip != proposed_new_state.internal_ip
            || current_db_state.internal_ip_netmask != proposed_new_state.internal_ip_netmask
            || current_db_state.forwarded_tcp_ports != proposed_new_state.forwarded_tcp_ports
            || current_db_state.forwarded_udp_ports != proposed_new_state.forwarded_udp_ports
            || current_db_state.separation_context != proposed_new_state.separation_context
        {
            Err(TransitionError::Other("Only status field may be changed!".to_string()).into())
        } else {
            Ok(())
        }
    }
}

/// Validates `RouterStatus` transitions including nested state.
fn validate_status_transition(old_state: &RouterStatus, new_state: &RouterStatus) -> Result<()> {
    // To enable proper cleanup, an Assigned status must not be changed.
    use RouterStatus::*;
    let err = Err(TransitionError::Other("Invalid status transition!".to_string()).into());
    match (old_state, new_state) {
        (Assigned(a), Assigned(b)) if a != b => return err,
        (Assigned(_), Pending) => return err,
        _ => (),
    };

    // Deny empty device names.
    if let Assigned(names) = new_state {
        if names.veth_name_in_sc_netns.is_empty() || names.veth_name_in_gateway_netns.is_empty() {
            return Err(TransitionError::Other(
                "Assigned device names must not be empty".to_string(),
            )
            .into());
        }
    }

    Ok(())
}

#[cfg(test)]
mod test {
    use crate::api_objects::router::{validate_status_transition, AssignedDeviceNames};
    use crate::api_objects::test::{
        detect_invalid_metadata_create_mutations, detect_invalid_metadata_update_mutations,
        detect_invalid_update_mutations, parse_json_dir,
    };
    use crate::api_objects::{ForwardedPort, MetaData, Router, RouterStatus, SclName, SclObject};
    use std::net::Ipv4Addr;
    use std::path::Path;

    #[test]
    fn parse_sample_json() {
        parse_json_dir::<Router>(Path::new("../test/sample_json/routers"));
    }

    fn example_router() -> Router {
        Router {
            external_ip: "127.0.0.1".parse().unwrap(),
            internal_ip: "127.0.0.1".parse().unwrap(),
            internal_ip_netmask: "255.255.255.0".parse().unwrap(),
            metadata: MetaData::new(SclName::try_from("example").unwrap()),
            separation_context: SclName::try_from("example").unwrap(),
            status: Default::default(),
            forwarded_tcp_ports: Vec::new(),
            forwarded_udp_ports: Vec::new(),
        }
    }

    #[test]
    fn validate_fields_before_create() {
        let mut router = example_router();
        assert!(router.validate_fields_before_create().is_ok());
        router.status = RouterStatus::Assigned(AssignedDeviceNames {
            veth_name_in_sc_netns: "sc-veth".into(),
            veth_name_in_gateway_netns: "gateway-veth".into(),
        });
        assert!(router.validate_fields_before_create().is_err());
    }

    #[test]
    fn test_validate_status_transition() {
        use RouterStatus::*;

        let assigned_status = |a: &str, b: &str| {
            Assigned(AssignedDeviceNames {
                veth_name_in_sc_netns: a.to_string(),
                veth_name_in_gateway_netns: b.to_string(),
            })
        };

        let bad_transitions = vec![
            (Pending, assigned_status("", "")),
            (assigned_status("a", "a"), Pending),
            (assigned_status("a", "a"), assigned_status("a", "b")),
            (assigned_status("a", "a"), assigned_status("b", "a")),
        ];

        for (old_state, new_state) in bad_transitions {
            assert!(validate_status_transition(&old_state, &new_state).is_err());
        }

        let good_transitions = vec![
            (Pending, Pending),
            (Pending, assigned_status("a", "a")),
            (assigned_status("a", "a"), assigned_status("a", "a")),
        ];

        for (old_state, new_state) in good_transitions {
            assert!(validate_status_transition(&old_state, &new_state).is_ok());
        }
    }

    #[test]
    fn validate_fields_before_update() {
        let mut current = example_router();
        let proposed = example_router();
        assert!(Router::validate_fields_before_update(&current, &proposed).is_ok());

        current.status = RouterStatus::Assigned(AssignedDeviceNames {
            veth_name_in_sc_netns: "sc-veth".into(),
            veth_name_in_gateway_netns: "gateway-veth".into(),
        });

        #[allow(clippy::type_complexity)]
        let invalid_mutations: Vec<Box<dyn Fn(&mut Router)>> = vec![
            Box::new(|t| t.separation_context = SclName::try_from("different").unwrap()),
            Box::new(|t| t.internal_ip = "127.0.0.2".parse().unwrap()),
            Box::new(|t| t.external_ip = "127.0.0.2".parse().unwrap()),
            Box::new(|t| t.internal_ip_netmask = "127.0.0.2".parse().unwrap()),
            Box::new(|t| t.status = RouterStatus::Pending),
            Box::new(|t| {
                t.forwarded_tcp_ports = vec![ForwardedPort {
                    src_port: 8008,
                    dst_ip: Ipv4Addr::new(192, 168, 30, 10),
                    dst_port: 22,
                }]
            }),
            Box::new(|t| {
                t.forwarded_udp_ports = vec![ForwardedPort {
                    src_port: 7000,
                    dst_ip: Ipv4Addr::new(192, 168, 30, 10),
                    dst_port: 22,
                }]
            }),
        ];

        detect_invalid_update_mutations(&current, &proposed, invalid_mutations);
    }

    #[test]
    fn detect_invalid_metadata_mutations() {
        let t = example_router();
        detect_invalid_metadata_create_mutations(&t);
        detect_invalid_metadata_update_mutations(&t);
    }
}
