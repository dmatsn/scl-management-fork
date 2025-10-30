// SPDX-License-Identifier: GPL-2.0-only
use log::{error, info};

use node_lib::manager_utils::linux_networking::iptables::TcpOrUdp;
use node_lib::manager_utils::linux_networking::{
    derive_bridge_name, derive_net_ns_name, ip_address, ip_link, ip_netns, ip_route, iptables,
};
use node_lib::manager_utils::{run_command, CmdRunner, NodeManagerError};

use rand::distributions::Alphanumeric;
use rand::{thread_rng, Rng};

use scl_lib::api_objects::{
    AssignedDeviceNames, FinalizerId, Router, RouterStatus, SclObject, SeparationContext,
};
use scl_lib::client::{async_trait, SclClient, SclRequest};
use scl_lib::controller_utils::{remove_finalizer, ControllerBasicError, SclObjectController};
use scl_lib::LogError;

use std::cmp::Ordering;
use std::net::Ipv4Addr;

use crate::error::L3CtrlError;
use crate::Config;

/// Creates L3 infrastructure for the [`Router`] objects.
pub struct RouterHandler {
    /// Configured HTTP client that is used to interact with the SCL API.
    client: SclClient,

    /// Name of the gateway network namespace. If the value is `None`, the system's "default"
    /// network namespace will be used.
    gw_netns_name: Option<String>,

    /// Gateway device name.
    gw_device_name: String,

    /// IPv4 netmask of the gateway device.
    gw_netmask: Ipv4Addr,

    /// Name of the bridge network interface in the gateway network namespace that all
    /// `Router` objects will be connected to. The term "SCL bridge" refers to this device.
    scl_bridge_name: String,

    /// IPv4 address of the SCL bridge.
    scl_bridge_ip: Ipv4Addr,
}

impl RouterHandler {
    /// Creates a new RouterHandler.
    pub fn new(client: &SclClient, config: &Config) -> Self {
        Self {
            client: client.clone(),
            gw_netns_name: config.gateway_netns_name.clone(),
            gw_device_name: config.gateway_name.clone(),
            gw_netmask: config.scl_bridge_netmask,
            scl_bridge_name: config.scl_bridge_name.clone(),
            scl_bridge_ip: config.scl_bridge_ip,
        }
    }

    pub async fn process(
        &self,
        sc: SeparationContext,
        mut router: Router,
    ) -> Result<(), L3CtrlError> {
        let run = run_command;

        info!("Processing: {:?}", &router);

        // Derive the desired state.
        let desired_state = derive_desired_state(&router);
        info!("Derived desired state: {:?}", &desired_state);

        let observed_state = derive_observed_state(
            run,
            &router,
            &sc,
            &self.scl_bridge_name,
            &self.scl_bridge_ip,
        )
        .log_err()?;
        info!("Derived observed state: {:?}", &observed_state);

        let actions = derive_actions(&desired_state, &observed_state, &router.status).log_err()?;
        info!("Derived actions: {:?}", &actions);

        for action in actions {
            self.implement_action(run, &mut router, &sc, action)
                .await
                .log_err()?;
        }

        Ok(())
    }

    async fn implement_action(
        &self,
        run: CmdRunner,
        router: &mut Router,
        sc: &SeparationContext,
        action: Action,
    ) -> Result<(), L3CtrlError> {
        use Action::*;

        let sc_netns = derive_net_ns_name(sc);
        let sc_bridge = derive_bridge_name(sc);

        // Matching the status safes us from extracting the device names or throwing application errors
        // on many occasions.
        match (action, &router.status) {
            (DontDoAnything, _) => Ok(()),
            (RemoveVethPair, RouterStatus::Assigned(device_names)) => ip_link::delete_device(
                run,
                &device_names.veth_name_in_gateway_netns,
                self.gw_netns_name.as_deref(),
            )
            .map_err(|e| e.into()),
            (UndoIptablesConfiguration, RouterStatus::Assigned(_)) => {
                // TODO: Only remove our own rules. There might be multiple Routers.
                iptables::flush_nat_table(run, Some(&sc_netns))?;
                iptables::flush_filter_table(run, Some(&sc_netns)).map_err(|e| e.into())
            }
            (RemoveFinalizer, RouterStatus::Assigned(_)) => remove_finalizer(
                &self.client,
                router.clone(),
                FinalizerId::CleanUpNetworkInfrastructure,
            )
            .await
            .map_err(|e| e.into()),
            (RegisterRandomDeviceNames, RouterStatus::Pending) => {
                self.register_random_device_names(run, router, &sc_netns)
                    .await
            }
            (CreateVethPair, RouterStatus::Assigned(device_names)) => ip_link::create_veth_pair(
                run,
                &device_names.veth_name_in_sc_netns,
                &sc_netns,
                &device_names.veth_name_in_gateway_netns,
                self.gw_netns_name.as_deref(),
            )
            .map_err(|e| e.into()),
            (AssignIpAddressToScBridge, RouterStatus::Assigned(_)) => {
                ip_address::assign_ip_addr_to_device(
                    run,
                    Some(&sc_netns),
                    &sc_bridge,
                    &router.internal_ip,
                    &router.internal_ip_netmask,
                )
                .map_err(|e| e.into())
            }
            (AssignIpAddressToScVethHalf, RouterStatus::Assigned(device_names)) => {
                ip_address::assign_ip_addr_to_device(
                    run,
                    Some(&sc_netns),
                    &device_names.veth_name_in_sc_netns,
                    &router.external_ip,
                    &self.gw_netmask,
                )
                .map_err(|e| e.into())
            }
            (LinkGwVethHalfWithSclBridge, RouterStatus::Assigned(device_names)) => {
                ip_link::link_device_with_bridge(
                    run,
                    self.gw_netns_name.as_deref(),
                    &self.scl_bridge_name,
                    &device_names.veth_name_in_gateway_netns,
                )
                .map_err(|e| e.into())
            }
            (EnableVethPair, RouterStatus::Assigned(device_names)) => {
                ip_link::enable_network_device(
                    run,
                    &device_names.veth_name_in_sc_netns,
                    Some(&sc_netns),
                )?;
                ip_link::enable_network_device(
                    run,
                    &device_names.veth_name_in_gateway_netns,
                    self.gw_netns_name.as_deref(),
                )
                .map_err(|e| e.into())
            }
            (AddDefaultRouteInScNetns, RouterStatus::Assigned(device_names)) => {
                ip_route::add_default_route(
                    run,
                    &sc_netns,
                    &self.scl_bridge_ip,
                    &device_names.veth_name_in_sc_netns,
                )
                .map_err(|e| e.into())
            }
            (SetupNatInScNetns, RouterStatus::Assigned(device_names)) => {
                Self::setup_src_natting(
                    run,
                    &sc_bridge,
                    &device_names.veth_name_in_sc_netns, // TODO switch arguments because of `restrict`?
                    Some(&sc_netns),
                )
                .map_err(|e| e.into())
            }
            // TODO XXX: operator is resp. for configuration.
            (SetupNatInGwNetns, RouterStatus::Assigned(_)) => Self::setup_src_natting(
                run,
                &self.scl_bridge_name,
                &self.gw_device_name,
                self.gw_netns_name.as_deref(),
            )
            .map_err(|e| e.into()),
            (SetupTcpPortForwarding, RouterStatus::Assigned(_)) => {
                for fwd in &router.forwarded_tcp_ports {
                    iptables::add_port_forwarding_rule(
                        run,
                        TcpOrUdp::Tcp,
                        &router.external_ip, // IP of veth device associated with SCL bridge.
                        fwd.src_port,
                        &fwd.dst_ip,
                        fwd.dst_port,
                        Some(&sc_netns),
                    )?;
                }

                Ok(())
            }
            (SetupUdpPortForwarding, RouterStatus::Assigned(_)) => {
                for fwd in &router.forwarded_udp_ports {
                    iptables::add_port_forwarding_rule(
                        run,
                        TcpOrUdp::Udp,
                        &router.external_ip, // IP of veth device associated with SCL bridge.
                        fwd.src_port,
                        &fwd.dst_ip,
                        fwd.dst_port,
                        Some(&sc_netns),
                    )?;
                }

                Ok(())
            }
            (action, status) => {
                error!(
                    "Cannot implement action: {:?} with status {:?}",
                    action, status
                );
                Err(ControllerBasicError::Application.into())
            }
        }
    }

    /// Permits traffic between `nat_src_device` and `nat_dst_device`. Traffic from the latter to the
    /// former is restricted and allows only those (response) flows that are related or established.
    fn setup_src_natting(
        run: CmdRunner,
        nat_src_device: &str,
        nat_dst_device: &str,
        netns: Option<&str>,
    ) -> Result<(), NodeManagerError> {
        iptables::allow_traffic_forwarding(run, netns, nat_src_device, nat_dst_device, false)?;
        iptables::allow_traffic_forwarding(run, netns, nat_dst_device, nat_src_device, true)?;
        iptables::enable_nat(run, netns, nat_dst_device)
    }

    /// Generates random device names for the veth devices, creates them, and registers them
    /// with the SCL API.
    ///
    /// The veth device names cannot be derived in a deterministic and conflict-free
    /// manner, which is why we use random names for the shared contexts (there
    /// might be multiple Routers in an SC netns and there can be arbitrary devices
    /// in the gateway netns).
    async fn register_random_device_names(
        &self,
        run: CmdRunner,
        router: &mut Router,
        sc_netns: &str,
    ) -> Result<(), L3CtrlError> {
        let names =
            create_veth_devices_with_random_names(run, self.gw_netns_name.as_deref(), sc_netns)?;

        // Update the Router and inform about the selected names.
        router.status = RouterStatus::Assigned(names);
        let req = SclRequest::new()
            .sc(router.separation_context.as_str())
            .obj_name(router.name().as_str())
            .body(router);
        self.client
            .update(&req)
            .await
            .map_err(ControllerBasicError::SclClient)?;
        info!(
            "Successfully registered device names for {}/{}",
            sc_netns,
            &router.name()
        );

        Ok(())
    }
}

/// Attempts to create veth devices in the network namespaces with randomly generated
/// names. Retries several times if necessary.
fn create_veth_devices_with_random_names(
    run: CmdRunner,
    gw_netns: Option<&str>,
    sc_netns: &str,
) -> Result<AssignedDeviceNames, NodeManagerError> {
    use ip_link::{create_veth_pair, device_exists};

    let mut attempts_left = 5;
    let mut veth_name: String;
    loop {
        // We try to use the same name for both veth halfs.
        veth_name = generate_device_name();
        if let Err(e) = create_veth_pair(run, &veth_name, sc_netns, &veth_name, gw_netns) {
            // Check if names are already in use and retry with if we have some attempts left.
            if attempts_left > 0
                && (device_exists(run, &veth_name, Some(sc_netns))?
                    || device_exists(run, &veth_name, gw_netns)?)
            {
                attempts_left -= 1;
                continue;
            } else {
                info!("Failed to generate available device names after 5 attempts.");
                return Err(e);
            }
        }
        break;
    }

    Ok(AssignedDeviceNames {
        veth_name_in_sc_netns: veth_name.clone(),
        veth_name_in_gateway_netns: veth_name,
    })
}

/// Generates a random network device name consisting of 15 alphanumeric characters.
///
/// A Linux network device has a length of 16 bytes, including a terminating 0 byte,
/// which is why the String returned by this function has 15 characters.
fn generate_device_name() -> String {
    thread_rng()
        .sample_iter(&Alphanumeric)
        .take(15)
        .map(char::from)
        .collect::<String>()
}

/// Sort routers with [`RouterStatus::Assigned`] before any other routers.
fn sort_assigned_routers_first(a: &Router, b: &Router) -> Ordering {
    use RouterStatus::*;

    match (&a.status, &b.status) {
        (Assigned(_), Pending) => Ordering::Less,
        (Pending, Assigned(_)) => Ordering::Greater,
        _ => Ordering::Equal,
    }
}

#[async_trait]
impl SclObjectController<Router> for RouterHandler {
    fn client(&self) -> &SclClient {
        &self.client
    }

    async fn synchronize_all(&self) -> Result<(), ControllerBasicError> {
        let mut routers = self.client.list::<Router>(&SclRequest::new()).await?;

        // Routers with assigned device names must be processed first to prevent
        // name collisions after power outages.
        //
        // The controller assigns network names used within shared environments (e.g., gateway
        // network namespace) solely by looking at the existing devices visible on the system.
        routers.sort_by(sort_assigned_routers_first);

        for router in routers {
            let req = SclRequest::new().sc(router.separation_context.as_str());
            let sc = self
                .client
                .show::<SeparationContext>(&req)
                .await
                .map_err(ControllerBasicError::SclClient)?;
            self.process(sc, router).await.map_err(|e| {
                // TODO: In the future when the partitioning of L3 controller for Node API is completed,
                // the `self.process(..)` will not return any errors. Instead, this function catches and
                // handles any errors internally to allow the L3 controller to continue operating normally
                // (see implementation of `scl-local-l2-net-ctrl`).
                ControllerBasicError::System(format!("Processing failed due to {}", e))
            })?
        }

        Ok(())
    }
}

/// Desired system state that is solely derived from a [`Router`] object.
#[derive(Debug)]
enum DesiredState {
    /// The object is undergoing deletion but it is not our turn to act. Thus we don't do anything.
    AsIs,

    /// The object is undergoing deletion and it is our turn to clean up the L3 infrastructure.
    NothingExists,

    /// If the [`RouterStatus`] is not `Assigned`, network device names (that can be subject to name
    /// collisions) need to be assigned.
    DevicesNamesAssigned,

    /// If the [`RouterStatus`] is `Assigned`, the SC should be connected to the gateway with all
    /// related configuration.Y
    GatewayConnected,
}

#[derive(Debug, Clone)]
struct ObservedSystemState {
    sc_netns_exists: bool,
    sc_bridge_exists: bool,
    sc_netns_has_default_route: bool,
    veth_pair_exists: bool,
    sc_veth_half_has_ip: bool,
    sc_bridge_has_ip: bool,
    nat_in_sc_netns_is_configured: bool,
    nat_in_gateway_netns_is_configured: bool, // TODO XXX: operator is resp. for configuration.
    tcp_port_forwarding_is_configured: bool,
    udp_port_forwarding_is_configured: bool,
}

fn derive_observed_state(
    run: CmdRunner,
    router: &Router,
    sc: &SeparationContext,
    _scl_bridge: &str,
    scl_bridge_ip: &Ipv4Addr,
) -> Result<ObservedSystemState, NodeManagerError> {
    let sc_netns = derive_net_ns_name(sc);
    let sc_bridge = derive_bridge_name(sc);

    // We cannot simply assign all values correctly here since there are some
    // dependencies (system state, router status) we need to consider first.
    let mut state = ObservedSystemState {
        sc_netns_exists: ip_netns::netns_exists(run, &sc_netns)?,
        sc_bridge_exists: false,
        sc_netns_has_default_route: false,
        veth_pair_exists: false,
        sc_veth_half_has_ip: false,
        sc_bridge_has_ip: false,
        nat_in_sc_netns_is_configured: false,
        nat_in_gateway_netns_is_configured: false,
        tcp_port_forwarding_is_configured: false,
        udp_port_forwarding_is_configured: false,
    };

    // Some commands will fail if the SC network namespace does not exist.
    if state.sc_netns_exists {
        if ip_link::device_exists(run, &sc_bridge, Some(&sc_netns))? {
            state.sc_bridge_exists = true;
            state.sc_bridge_has_ip =
                ip_address::device_has_ipv4_address(run, &sc_bridge, Some(&sc_netns))?;
        }

        // Properly set the status dependent fields.
        if let RouterStatus::Assigned(dev_names) = &router.status {
            state.sc_netns_has_default_route = ip_route::has_default_route(
                run,
                &sc_netns,
                scl_bridge_ip,
                &dev_names.veth_name_in_sc_netns,
            )?;

            if ip_link::device_exists(run, &dev_names.veth_name_in_sc_netns, Some(&sc_netns))? {
                state.veth_pair_exists = true;
                state.sc_veth_half_has_ip = ip_address::device_has_ipv4_address(
                    run,
                    &dev_names.veth_name_in_sc_netns,
                    Some(&sc_netns),
                )?;
            }

            // TODO set the following values on demand to avoid polluting the tables.
            // state.nat_in_sc_netns_is_configured
            // state.tcp_port_forwarding_is_configured
            // state.udp_port_forwarding_is_configured
        }
    }
    Ok(state)
}

fn derive_desired_state(router: &Router) -> DesiredState {
    let m = router.metadata();

    if let Some(dm) = &m.deletion_mark {
        // Object is undergoing deletion.
        return if matches!(
            dm.finalizers.next_finalizer(),
            Some(FinalizerId::CleanUpNetworkInfrastructure)
        ) {
            DesiredState::NothingExists
        } else {
            DesiredState::AsIs
        };
    }

    if matches!(router.status, RouterStatus::Assigned(_)) {
        DesiredState::GatewayConnected
    } else {
        DesiredState::DevicesNamesAssigned
    }
}

/// Represents a decision reached by evaluating the desired state from the [`Router`] and
/// the observed state from the system.
#[derive(Debug)]
enum Action {
    /// There is nothing left to do or it is not our time to act.
    DontDoAnything,

    // Cleanup actions:
    RemoveVethPair,
    UndoIptablesConfiguration,
    RemoveFinalizer,

    /// Generate and register veth device names.
    RegisterRandomDeviceNames,

    // Actions relevant after device names have been assigned:
    CreateVethPair,
    AssignIpAddressToScBridge,
    AssignIpAddressToScVethHalf,
    LinkGwVethHalfWithSclBridge,
    EnableVethPair,
    AddDefaultRouteInScNetns,
    SetupNatInScNetns,
    SetupNatInGwNetns, // TODO XXX: operator is resp. for configuration.
    SetupTcpPortForwarding,
    SetupUdpPortForwarding,
}

fn derive_actions(
    desired_state: &DesiredState,
    system_state: &ObservedSystemState,
    status: &RouterStatus,
) -> Result<Vec<Action>, ControllerBasicError> {
    use Action::*;

    Ok(match desired_state {
        DesiredState::AsIs => vec![DontDoAnything],
        DesiredState::NothingExists => match status {
            RouterStatus::Pending => vec![RemoveFinalizer],
            RouterStatus::Assigned(_) => {
                if system_state.veth_pair_exists {
                    vec![RemoveVethPair, UndoIptablesConfiguration, RemoveFinalizer]
                } else if system_state.sc_netns_exists {
                    vec![UndoIptablesConfiguration, RemoveFinalizer]
                } else {
                    vec![RemoveFinalizer]
                }
            }
        },
        DesiredState::DevicesNamesAssigned => {
            if !system_state.sc_netns_exists {
                // L2 network controller needs to create SC specific netns first.
                info!("SC netns does not exist, yet. Not our turn to act",);
                vec![DontDoAnything]
            } else {
                vec![RegisterRandomDeviceNames]
            }
        }
        DesiredState::GatewayConnected => {
            if !system_state.sc_netns_exists || !system_state.sc_bridge_exists {
                vec![DontDoAnything]
            } else {
                #[rustfmt::skip]
                let conditional_actions = vec![
                    (!system_state.veth_pair_exists, CreateVethPair),
                    (!system_state.sc_bridge_has_ip, AssignIpAddressToScBridge),
                    (!system_state.sc_veth_half_has_ip, AssignIpAddressToScVethHalf),
                    (true, LinkGwVethHalfWithSclBridge),
                    (true, EnableVethPair),
                    (!system_state.sc_netns_has_default_route, AddDefaultRouteInScNetns),
                    (!system_state.nat_in_sc_netns_is_configured, SetupNatInScNetns),
                    (!system_state.nat_in_gateway_netns_is_configured, SetupNatInGwNetns),
                    (!system_state.tcp_port_forwarding_is_configured, SetupTcpPortForwarding),
                    (!system_state.udp_port_forwarding_is_configured, SetupUdpPortForwarding),
                ];

                conditional_actions
                    .into_iter()
                    .filter(|(c, _)| *c)
                    .map(|(_, action)| action)
                    .collect()
            }
        }
    })
}

pub fn setup_scl_bridge_if_required(
    run_cmd: CmdRunner,
    netns: Option<&str>,
    br_name: &str,
    ip: &Ipv4Addr,
    netmask: &Ipv4Addr,
) -> Result<(), NodeManagerError> {
    if !ip_link::device_exists(run_cmd, br_name, netns)? {
        ip_link::create_bridge(run_cmd, br_name, netns)?;
    }

    ip_link::enable_network_device(run_cmd, br_name, netns)?;

    if !ip_address::device_has_ipv4_address(run_cmd, br_name, netns)? {
        ip_address::assign_ip_addr_to_device(run_cmd, netns, br_name, ip, netmask)?;
    }

    Ok(())
}

#[cfg(test)]
mod test {
    use super::*;
    use scl_lib::api_objects::{MetaData, SclName};

    fn example_router_assigned(name: &str) -> Router {
        Router {
            metadata: MetaData::new(SclName::try_from(name).unwrap()),
            separation_context: SclName::try_from("sc-1").unwrap(),
            internal_ip_netmask: Ipv4Addr::new(255, 255, 255, 0),
            internal_ip: Ipv4Addr::new(192, 168, 10, 1),
            external_ip: Ipv4Addr::new(10, 10, 10, 10),
            status: RouterStatus::Assigned(AssignedDeviceNames {
                veth_name_in_sc_netns: "sc-veth".to_string(),
                veth_name_in_gateway_netns: "gw-veth".to_string(),
            }),
            forwarded_tcp_ports: Vec::new(),
            forwarded_udp_ports: Vec::new(),
        }
    }

    fn example_router_pending(name: &str) -> Router {
        Router {
            metadata: MetaData::new(SclName::try_from(name).unwrap()),
            separation_context: SclName::try_from("sc-1").unwrap(),
            internal_ip_netmask: Ipv4Addr::new(255, 255, 255, 0),
            internal_ip: Ipv4Addr::new(192, 168, 10, 1),
            external_ip: Ipv4Addr::new(10, 10, 10, 10),
            status: RouterStatus::Pending,
            forwarded_tcp_ports: Vec::new(),
            forwarded_udp_ports: Vec::new(),
        }
    }

    #[test]
    fn test_derive_desired_state() {
        assert!(matches!(
            derive_desired_state(&example_router_pending("a")),
            DesiredState::DevicesNamesAssigned
        ));
        assert!(matches!(
            derive_desired_state(&example_router_assigned("a")),
            DesiredState::GatewayConnected
        ));
    }

    #[test]
    fn test_assigned_routers_are_sorted_first() {
        let mut routers = vec![
            example_router_assigned("x"),
            example_router_pending("a"),
            example_router_pending("c"),
            example_router_pending("foo"),
            example_router_pending("bar"),
            example_router_pending("baz"),
            example_router_assigned("b"),
        ];

        routers.sort_by(sort_assigned_routers_first);
        assert_eq!(
            routers,
            vec![
                example_router_assigned("x"),
                example_router_assigned("b"),
                example_router_pending("a"),
                example_router_pending("c"),
                example_router_pending("foo"),
                example_router_pending("bar"),
                example_router_pending("baz")
            ]
        );
    }

    #[test]
    fn random_device_name_length_equals_15() {
        let name = generate_device_name();
        assert_eq!(15, name.as_bytes().len());
    }
}
