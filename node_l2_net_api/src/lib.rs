// SPDX-License-Identifier: GPL-2.0-only
use node_lib::manager_utils::NodeManagerError;
use scl_lib::api_objects::VlanTag;

pub mod api;
pub mod config;

/// Computes a name for a vlan subinterface by appending `.<VLAN_TAG>` to the value
/// of `vlan_gateway`.
///
/// Returns an error if the resulting length is bigger than 15, since Linux network
/// interface names are limited to 16 bytes (including terminating `0` byte).
pub fn derive_vlan_subinterface_name(
    vlan_gateway: &str,
    vlan_tag: &VlanTag,
) -> Result<String, NodeManagerError> {
    let name = format!("{vlan_gateway}.{vlan_tag}");
    if name.len() <= 15 {
        Ok(name)
    } else {
        let msg = format!("Derived vlan subinterface name \"{name}\" is too long.");
        Err(NodeManagerError::Configuration(msg))
    }
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn test_derive_vlan_subinterface_name() {
        let vlan_tag = VlanTag::try_from(4044).unwrap();
        let name = derive_vlan_subinterface_name("1234567890", &vlan_tag);
        assert!(name.is_ok());
        assert_eq!(name.unwrap(), "1234567890.4044");

        assert!(derive_vlan_subinterface_name("12345678901", &vlan_tag).is_err());
    }
}
