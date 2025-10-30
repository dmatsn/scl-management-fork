// SPDX-License-Identifier: GPL-2.0-only
mod config;

use clap::{Parser, Subcommand};
use scl_lib::client::error::ClientError;

use std::net::Ipv4Addr;
use std::path::PathBuf;

use scl_lib::api_objects::{
    BootVolume, Controller, Endpoint, ForwardedPort, LocalStorage, MetaData, Node, Resources,
    Router, SclName, SclObject, SeparationContext, TargetVmStatus, Url, VirtualMachine, VlanTag,
    VmSpec, Volume,
};
use scl_lib::client::{reqwest_client, Error, SclClient, SclRequest};

use crate::config::{initialize_configuration, Config};

#[derive(Parser)]
#[clap(author, version, about, long_about = None)]
#[clap(propagate_version = true)]
struct Cli {
    #[clap(subcommand)]
    resource: Resource,
}

#[derive(Subcommand)]
enum Resource {
    /// Manage Node objects.
    #[clap(subcommand)]
    Node(NodeAction),

    /// Manage SeparationContext objects.
    #[clap(subcommand)]
    Sc(ScAction),

    /// Manage Router objects.
    #[clap(subcommand)]
    Router(RouterAction),

    /// Manage Volume objects.
    #[clap(subcommand)]
    Volume(VolumeAction),

    /// Manage VirtualMachine objects.
    #[clap(subcommand)]
    Vm(VmAction),

    /// Manage Controller objects.
    #[clap(subcommand)]
    Controller(ControllerAction),
}

#[derive(Debug, Subcommand)]
enum NodeAction {
    /// Register new Node objects.
    Create {
        /// Name of the new Node object.
        name: String,

        /// Total amount of vCPU that can be used by VMs.
        #[clap(long)]
        vcpu: u16,

        /// Total amount of RAM in MiB that can be used by VMs.
        #[clap(long)]
        ram: u32,

        /// URL to the SmartNIC API. Ignored in Single Node Setup deployments.
        #[clap(long)]
        nic_api: String,

        /// URL to the Node API. Ignored in Single Node Setup deployments.
        #[clap(long)]
        node_api: String,
    },
    /// Delete individual Node objects.
    Delete {
        /// Name of the Node object.
        name: String,
    },
    /// List all registered Node objects.
    List,
    /// Show details of individual Node objects.
    Show {
        /// Name of the Node object.
        name: String,
    },
}

#[derive(Debug, Subcommand)]
enum ScAction {
    /// Create new SeparationContext objects.
    Create {
        /// Name of the new SeparationContext object.
        name: String,
    },
    /// Delete individual SeparationContext objects.
    Delete {
        /// Name of the SeparationContext object.
        name: String,
    },
    /// List all registered SeparationContext objects.
    List,
    /// Show details of individual SeparationContext objects.
    Show {
        /// Name of the SeparationContext object.
        name: String,
    },
}

#[derive(Debug, Subcommand)]
enum RouterAction {
    /// Create new Router objects.
    Create {
        /// Name of the existing SC that the new Router should belong to.
        sc: String,

        /// Name of the new Router object.
        name: String,

        /// External IPv4 address that should be assigned.
        #[clap(long)]
        external_ip: Ipv4Addr,

        /// Internal IPv4 address that should be assigned.
        #[clap(long)]
        internal_ip: Ipv4Addr,

        /// Internal IPv4 netmask that should be assigned.
        #[clap(long)]
        internal_ip_netmask: Ipv4Addr,

        /// Add a TCP port forwarding rule in the form of
        /// `IN_PORT:FWD_TO_IP:FWD_TO_PORT`.
        ///
        /// For example, `1111:123.123.123.2:3333` adds a rule to
        /// forward traffic addressed to <external_ip>:1111 to the
        /// SC internal destination 123.123.123.2:3333.
        #[clap(long = "forward-tcp", value_name = "FORWARDING_RULE", value_parser = parse_port_forwarding_values)]
        forward_tcp_ports: Vec<ForwardedPort>,

        /// Add a UDP port forwarding rule via the same syntax as
        /// TCP port forwarding.
        #[clap(long = "forward-udp", value_name = "FORWARDING_RULE", value_parser = parse_port_forwarding_values)]
        forward_udp_ports: Vec<ForwardedPort>,
    },
    /// Delete individual Router objects.
    Delete {
        /// Name of the SC that the Router belongs to.
        sc: String,

        /// Name of the Router object.
        name: String,
    },
    /// List all registered Router objects.
    List {
        /// Name of the SC.
        sc: Option<String>,
    },
    /// Show details of individual Router objects.
    Show {
        /// Name of the SC that the Router belongs to.
        sc: String,

        /// Name of the Router object.
        name: String,
    },
}

#[derive(Debug, Subcommand)]
enum VolumeAction {
    /// Create new Volume objects.
    Create {
        /// Name of the existing SC that the new Volume should belong to.
        sc: String,

        /// Name of the new Volume object.
        name: String,

        /// Size in MiB that should be allocated for the Volume.
        #[clap(long)]
        size: u64,

        /// Optional URL pointing to initial data (RAW format).
        #[clap(long)]
        url: Option<String>,
    },
    /// Delete individual Volume objects.
    Delete {
        /// Name of the SC that the Volume belongs to.
        sc: String,

        /// Name of the Volume object.
        name: String,
    },
    /// List all registered Volume objects.
    List {
        /// Name of the SC.
        sc: Option<String>,
    },
    /// Show details of individual Volume objects.
    Show {
        /// Name of the SC that the Volume belongs to.
        sc: String,

        /// Name of the Volume object.
        name: String,
    },
}

#[derive(Debug, Subcommand)]
enum VmAction {
    /// Create new VirtualMachine objects.
    Create {
        /// Name of the existing SC that the new VM should belong to.
        sc: String,

        /// Name of the new VM object.
        name: String,

        /// Desired state of the VM, defaults to `running`. Other valid values are `paused` and `stopped`.
        #[clap(long)]
        target_state: Option<TargetVmStatus>,

        /// Name of a registered Volume or size and image URL to create a LocalStorage volume.
        #[clap(long = "boot-volume", value_name = "name=<NAME> | size=<SIZE_MIB>,image=<URL>", value_parser = parse_boot_volume_values)]
        boot_volume: BootVolume,

        /// Name of the network device that should be attached.
        #[clap(long)]
        network_device_name: String,

        /// Path to a cloud-init user-data YAML configuration file.
        #[clap(long, value_name = "PATH")]
        cloud_init_user_data: Option<PathBuf>,

        /// Path to a cloud-init network YAML configuration file.
        #[clap(long, value_name = "PATH")]
        cloud_init_network_config: Option<PathBuf>,

        /// Amount of vCPU that should be reserved for the VM.
        #[clap(long)]
        vcpu: u16,

        /// Amount of RAM in MiB that should be reserved for the VM.
        #[clap(long)]
        ram: u32,
    },
    /// Delete individual VirtualMachine objects.
    Delete {
        /// Name of the SC that the VM belongs to.
        sc: String,

        /// Name of the VM object.
        name: String,
    },
    /// List all registered VirtualMachine objects.
    List {
        /// Name of the SC.
        sc: Option<String>,
    },
    /// Show details of individual VirtualMachine objects.
    Show {
        /// Name of the SC that the VM belongs to.
        sc: String,

        /// Name of the VM object.
        name: String,
    },
    /// Update individual VirtualMachine objects.
    Update {
        /// Name of the SC that the VM belongs to.
        sc: String,

        /// Name of the VM object.
        name: String,

        /// Desired state of the VM. Valid values are: `running`, `paused`, `stopped`.
        target_state: TargetVmStatus,
    },
}

#[derive(Debug, Subcommand)]
enum ControllerAction {
    /// List all registered Controller objects.
    List,
    /// Show details of individual Controller object.
    Show {
        /// Name of the Controller object.
        name: String,
    },
}

/// If the result is success, print its JSON representation.
fn print_result_and_exit<T: serde::Serialize>(res: Result<T, Error>) -> ! {
    match res {
        Ok(t) => {
            let s = serde_json::to_string_pretty(&t).unwrap();
            println!("{}", s);
            std::process::exit(0);
        }
        Err(e) => {
            eprintln!("Error: {}", e);
            std::process::exit(1);
        }
    }
}

async fn create<T: SclObject + std::fmt::Debug>(
    scl_client: &SclClient,
    sc_name: Option<&str>,
    t: &T,
) {
    let mut req = SclRequest::<T>::new().body(t);
    req.sc_name = sc_name.map(|s| s.to_string());
    let resp = scl_client.create(&req).await;
    print_result_and_exit(resp);
}

async fn delete<T: SclObject + std::fmt::Debug>(
    scl_client: &SclClient,
    obj_name: &str,
    sc_name: Option<&str>,
) {
    let mut req = SclRequest::<T>::new().obj_name(obj_name);
    req.sc_name = sc_name.map(|s| s.to_string());
    let resp = scl_client.delete(&req).await;
    print_result_and_exit(resp);
}

async fn list<T: SclObject + std::fmt::Debug>(scl_client: &SclClient, sc_name: Option<&str>) {
    let mut req = SclRequest::<T>::new();
    req.sc_name = sc_name.map(|s| s.to_string());
    let resp = scl_client.list(&req).await;
    print_result_and_exit(resp);
}

async fn show<T: SclObject + std::fmt::Debug>(
    scl_client: &SclClient,
    obj_name: &str,
    sc_name: Option<&str>,
) {
    let mut req = SclRequest::<T>::new().obj_name(obj_name);
    req.sc_name = sc_name.map(|s| s.to_string());
    let resp = scl_client.show(&req).await;
    print_result_and_exit(resp);
}

/// Parses custom syntax with the form `<name=<SclName> | size=<SIZE_MIB>,image=<URL>>` into
/// [BootVolume].
pub fn parse_boot_volume_values(
    s: &str,
) -> Result<BootVolume, Box<dyn std::error::Error + Send + Sync + 'static>> {
    let args: std::collections::HashMap<&str, &str> = s
        .split(',')
        .map(|x: &str| x.split_once('=').unwrap_or(("", "")))
        .collect();
    match (args.get("name"), args.get("size"), args.get("image")) {
        (Some(name), None, None) => Ok(BootVolume::Volume(SclName::try_from(*name)?)),
        (None, Some(size), Some(image)) => Ok(BootVolume::Local(LocalStorage {
            size_mib: size.parse()?,
            image: Url::try_from(*image)?,
        })),
        _ => Err("Invalid Value.".into()),
    }
}

/// Parses custom syntax with the form `<IN_PORT>:<FWD_TO_IP>:<FWD_TO_PORT>` into [`ForwardedPort`].
pub fn parse_port_forwarding_values(
    s: &str,
) -> Result<ForwardedPort, Box<dyn std::error::Error + Send + Sync + 'static>> {
    let error_msg = format!(
        "invalid -f <IN_PORT>:<FWD_TO_IP>:<FWD_TO_PORT> argument: `{}`",
        s
    );
    let splits = s.split(':').collect::<Vec<&str>>();

    #[allow(clippy::get_first)]
    let src_port = splits.get(0).ok_or_else(|| error_msg.clone())?;
    let dst_ip = splits.get(1).ok_or_else(|| error_msg.clone())?;
    let dst_port = splits.get(2).ok_or(error_msg)?;

    Ok(ForwardedPort {
        src_port: src_port.parse()?,
        dst_ip: dst_ip.parse()?,
        dst_port: dst_port.parse()?,
    })
}

#[tokio::main]
async fn main() -> Result<(), ClientError> {
    let config: Config = initialize_configuration();
    let tls_config = config
        .tls
        .map(|c| c.read_files().expect("Failed to read TLS configuration."));

    let scl_client = {
        let reqwest_client = reqwest_client(None, tls_config.as_ref())
            .map_err(|e| ClientError::Custom(e.to_string()))?;
        SclClient::new(config.api_url.clone(), reqwest_client)
    };
    let cli = Cli::parse();

    match cli.resource {
        Resource::Node(action) => match action {
            NodeAction::Create {
                name,
                vcpu,
                ram,
                nic_api,
                node_api,
            } => {
                let node = Node {
                    metadata: MetaData::new(SclName::try_from(name.as_str()).unwrap()),
                    resources: Resources { vcpu, ram_mib: ram },
                    nic_api: Endpoint {
                        url: Url::try_from(nic_api.as_str()).unwrap(),
                        version: 1,
                    },
                    node_api: Endpoint {
                        url: Url::try_from(node_api.as_str()).unwrap(),
                        version: 1,
                    },
                    status: Default::default(),
                };
                create::<Node>(&scl_client, None, &node).await
            }
            NodeAction::Delete { name } => delete::<Node>(&scl_client, name.as_str(), None).await,
            NodeAction::List => list::<Node>(&scl_client, None).await,
            NodeAction::Show { name } => show::<Node>(&scl_client, name.as_str(), None).await,
        },
        Resource::Sc(action) => match action {
            ScAction::Create { name } => {
                let sc = SeparationContext {
                    metadata: MetaData::new(SclName::try_from(name.as_str()).unwrap()),
                    vlan_tag: VlanTag::try_from(1).unwrap(),
                };
                create::<SeparationContext>(&scl_client, None, &sc).await;
            }
            ScAction::Delete { name } => {
                delete::<SeparationContext>(&scl_client, name.as_str(), None).await;
            }
            ScAction::List => list::<SeparationContext>(&scl_client, None).await,
            ScAction::Show { name } => {
                show::<SeparationContext>(&scl_client, name.as_str(), None).await;
            }
        },
        Resource::Router(action) => match action {
            RouterAction::Create {
                name,
                sc,
                external_ip,
                internal_ip,
                internal_ip_netmask,
                forward_tcp_ports,
                forward_udp_ports,
            } => {
                let router = Router {
                    metadata: MetaData::new(SclName::try_from(name.as_str()).unwrap()),
                    separation_context: SclName::try_from(sc.as_str()).unwrap(),
                    external_ip,
                    internal_ip,
                    internal_ip_netmask,
                    status: Default::default(),
                    forwarded_tcp_ports: forward_tcp_ports,
                    forwarded_udp_ports: forward_udp_ports,
                };
                create::<Router>(&scl_client, Some(sc.as_str()), &router).await;
            }
            RouterAction::Delete { name, sc } => {
                delete::<Router>(&scl_client, name.as_str(), Some(sc.as_str())).await;
            }
            RouterAction::List { sc } => list::<Router>(&scl_client, sc.as_deref()).await,
            RouterAction::Show { name, sc } => {
                show::<Router>(&scl_client, name.as_str(), Some(sc.as_str())).await;
            }
        },
        Resource::Volume(action) => match action {
            VolumeAction::Create {
                name,
                sc,
                size,
                url,
            } => {
                let volume = Volume {
                    metadata: MetaData::new(SclName::try_from(name.as_str()).unwrap()),
                    separation_context: SclName::try_from(sc.as_str()).unwrap(),
                    size_mib: size,
                    status: Default::default(),
                    url: url.map(|url| Url::try_from(url.as_str()).unwrap()),
                };
                create::<Volume>(&scl_client, Some(sc.as_str()), &volume).await;
            }
            VolumeAction::Delete { name, sc } => {
                delete::<Volume>(&scl_client, name.as_str(), Some(sc.as_str())).await;
            }
            VolumeAction::List { sc } => list::<Volume>(&scl_client, sc.as_deref()).await,
            VolumeAction::Show { name, sc } => {
                show::<Volume>(&scl_client, name.as_str(), Some(sc.as_str())).await;
            }
        },
        Resource::Vm(action) => match action {
            VmAction::Create {
                name,
                sc,
                target_state,
                boot_volume,
                network_device_name,
                cloud_init_user_data,
                cloud_init_network_config,
                vcpu,
                ram,
            } => {
                let cloud_init_config = {
                    fn read_cloud_init_file(path: PathBuf) -> serde_json::Value {
                        let user_data_file = std::fs::File::open(path).unwrap();
                        serde_yaml::from_reader(user_data_file).unwrap()
                    }

                    let mut ci_config = serde_json::Map::new();

                    cloud_init_user_data
                        .map(read_cloud_init_file)
                        .map(|user_data| ci_config.insert("user-data".to_string(), user_data));

                    cloud_init_network_config
                        .map(read_cloud_init_file)
                        .map(|network_config| {
                            ci_config.insert("network".to_string(), network_config)
                        });

                    if ci_config.is_empty() {
                        None
                    } else {
                        Some(ci_config.into())
                    }
                };

                let vm = VirtualMachine {
                    metadata: MetaData::new(SclName::try_from(name.as_str()).unwrap()),
                    separation_context: SclName::try_from(sc.as_str()).unwrap(),
                    spec: VmSpec {
                        resources: Resources { vcpu, ram_mib: ram },
                        target_state: target_state.unwrap_or_default(),
                        boot_volume,
                        network_device_name,
                        cloud_init_config,
                    },
                    status: Default::default(),
                };
                create::<VirtualMachine>(&scl_client, Some(sc.as_str()), &vm).await;
            }
            VmAction::Delete { name, sc } => {
                delete::<VirtualMachine>(&scl_client, name.as_str(), Some(sc.as_str())).await;
            }
            VmAction::List { sc } => list::<VirtualMachine>(&scl_client, sc.as_deref()).await,
            VmAction::Show { name, sc } => {
                show::<VirtualMachine>(&scl_client, name.as_str(), Some(sc.as_str())).await;
            }
            VmAction::Update {
                name,
                sc,
                target_state,
            } => {
                let mut req = SclRequest::<VirtualMachine>::new().sc(&sc).obj_name(&name);
                let mut vm = scl_client.show(&req).await.unwrap();
                vm.spec.target_state = target_state;
                req.body = Some(&vm);
                let resp = scl_client.update(&req).await;
                println!("{:#?}", resp);
            }
        },
        Resource::Controller(action) => match action {
            ControllerAction::List => list::<Controller>(&scl_client, None).await,
            ControllerAction::Show { name } => {
                show::<Controller>(&scl_client, name.as_str(), None).await
            }
        },
    }

    Ok(())
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn test_parse_boot_volume_values() {
        let vol_name = "test-volume";
        let input = format!("name={vol_name}");
        let boot_volume = parse_boot_volume_values(&input).unwrap();
        assert_eq!(
            boot_volume,
            BootVolume::Volume(SclName::try_from("test-volume").unwrap())
        );

        let size = 1024;
        let image = "http://cloud.example/image";
        let input = format!("size={size},image={image}");
        let boot_volume = parse_boot_volume_values(&input).unwrap();
        assert_eq!(
            boot_volume,
            BootVolume::Local(LocalStorage {
                size_mib: size,
                image: Url::try_from(image).unwrap(),
            })
        );
    }

    #[test]
    fn test_parse_port_forwarding_values() {
        let input = "1111:123.123.123.2:3333";
        let parsed = parse_port_forwarding_values(input).unwrap();
        assert_eq!(
            parsed,
            ForwardedPort {
                src_port: 1111,
                dst_ip: Ipv4Addr::new(123, 123, 123, 2),
                dst_port: 3333,
            }
        );
    }
}
