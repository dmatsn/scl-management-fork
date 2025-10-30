// SPDX-License-Identifier: GPL-2.0-only
use crate::api_objects::{Error, MetaData, Result, SclName, SclObject, TransitionError, Url};
use serde::{Deserialize, Serialize};

#[cfg(feature = "openapi")]
use aide::OperationIo;
#[cfg(feature = "openapi")]
use schemars::JsonSchema;

#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[cfg_attr(feature = "openapi", derive(OperationIo, JsonSchema))]
#[cfg_attr(feature = "openapi", aide(output))]
#[serde(rename_all = "camelCase")]
pub struct Node {
    #[serde(flatten)]
    pub metadata: MetaData,
    /// Total amount of computational resources offered by the Node
    pub resources: Resources,
    /// Endpoint of the Node API
    pub node_api: Endpoint,
    /// Endpoint of the SmartNIC API
    pub nic_api: Endpoint,
    /// Latest status of the node. Does not need to be specified by the user when
    /// creating (POST), as it is initialized with the default values.
    #[serde(default)]
    pub status: NodeStatus,
}

impl SclObject for Node {
    /// Prefix for all [Node]s (`"/nodes"`).
    const PREFIX: &'static str = "/nodes";

    fn name(&self) -> &SclName {
        &self.metadata.name
    }

    /// Overrides the default implementation of the [SclObject] trait to ignore the `sc` argument
    /// when constructing API endpoints.
    ///
    /// # Examples
    ///
    /// ```
    /// use scl_lib::api_objects::{Node, SclObject};
    ///
    /// assert_eq!(Node::api_endpoint(None, "node-01"), "/nodes/node-01");
    /// assert_eq!(Node::api_endpoint(None, "node-01"), Node::api_endpoint("node-01", "node-01"));
    /// assert_eq!(Node::api_endpoint("node-01", None), Node::api_endpoint(None, None));
    /// assert_eq!(Node::api_endpoint(None, None), Node::PREFIX);
    /// ```
    fn api_endpoint<'a>(
        _sc: impl Into<Option<&'a str>>,
        name: impl Into<Option<&'a str>>,
    ) -> String {
        if let Some(name) = name.into() {
            format!("{}/{}", Self::PREFIX, name)
        } else {
            Self::PREFIX.into()
        }
    }

    /// Overrides the default implementation of the [SclObject] trait to use either the `sc` or the
    /// `name` argument for DB key construction.
    ///
    /// # Examples
    ///
    /// ```
    /// use scl_lib::api_objects::{Node, SclObject};
    ///
    /// assert_eq!(Node::db_key(None, "node-01"), "/nodes/node-01");
    /// assert_eq!(Node::db_key(None, "node-01"), Node::db_key("node-01", "node-01"));
    /// assert_eq!(Node::db_key("node-01", None), Node::db_key(None, None));
    /// assert_eq!(Node::db_key(None, None), Node::PREFIX);
    /// ```
    fn db_key<'a>(_sc: impl Into<Option<&'a str>>, name: impl Into<Option<&'a str>>) -> String {
        if let Some(name) = name.into() {
            format!("{}/{}", Self::PREFIX, name)
        } else {
            Self::PREFIX.into()
        }
    }

    fn metadata(&self) -> &MetaData {
        &self.metadata
    }

    fn metadata_mut(&mut self) -> &mut MetaData {
        &mut self.metadata
    }

    fn referenced_db_keys(&self) -> Vec<String> {
        vec![]
    }

    fn validate_fields_before_create(&self) -> Result<()> {
        self.metadata.validate_fields_before_create()?;

        if !self.resources.all_resources_are_greater_than_zero() {
            return Err(Error::IllegalInitialValue(
                "All resources must be greater than 0!".to_string(),
            ));
        }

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

        if current_db_state.nic_api != proposed_new_state.nic_api
            || current_db_state.node_api != proposed_new_state.node_api
            || current_db_state.resources != proposed_new_state.resources
        {
            Err(TransitionError::Other("Only status field may be updated!".to_string()).into())
        } else {
            Ok(())
        }
    }
}

#[derive(Clone, Default, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[cfg_attr(feature = "openapi", derive(OperationIo, JsonSchema))]
#[cfg_attr(feature = "openapi", aide(output))]
#[serde(rename_all = "camelCase")]
pub struct Resources {
    /// Number of vCPUs.
    #[cfg_attr(feature = "openapi", validate(range(min = 1)))]
    pub vcpu: u16,
    /// Amount of RAM in mebibyte.
    #[cfg_attr(feature = "openapi", validate(range(min = 1)))]
    #[serde(rename = "ramMiB")]
    pub ram_mib: u32,
}

impl Resources {
    pub fn all_resources_are_greater_than_zero(&self) -> bool {
        self.vcpu > 0 && self.ram_mib > 0
    }
}

#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[cfg_attr(feature = "openapi", derive(OperationIo, JsonSchema))]
#[cfg_attr(feature = "openapi", aide(output))]
#[serde(rename_all = "camelCase")]
pub struct Endpoint {
    /// Address of the endpoint.
    pub url: Url,

    /// API version supported by the endpoint
    pub version: u8, // TODO use enum instead. Or Vec of enums?
}

#[derive(Clone, Debug, Default, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[cfg_attr(feature = "openapi", derive(OperationIo, JsonSchema))]
#[cfg_attr(feature = "openapi", aide(output))]
#[serde(rename_all = "camelCase")]
pub struct NodeStatus {
    pub last_heartbeat: String, // TODO u64?
    pub healthy: bool,
}

#[cfg(test)]
mod test {
    use super::Node;
    use crate::api_objects::test::{
        detect_invalid_metadata_create_mutations, detect_invalid_metadata_update_mutations,
        detect_invalid_update_mutations, parse_json_dir,
    };
    use crate::api_objects::{Endpoint, MetaData, Resources, SclName, SclObject, Url};
    use std::path::Path;

    #[test]
    fn parse_sample_json() {
        parse_json_dir::<Node>(Path::new("../test/sample_json/nodes"));
    }

    fn example_node() -> Node {
        let endpoint = Endpoint {
            url: Url::try_from("ftp://example.com").unwrap(),
            version: 1,
        };

        Node {
            metadata: MetaData::new(SclName::try_from("example").unwrap()),
            resources: Resources {
                vcpu: 1,
                ram_mib: 1,
            },
            node_api: endpoint.clone(),
            nic_api: endpoint,
            status: Default::default(),
        }
    }

    #[test]
    fn validate_fields_before_create() {
        let mut node = example_node();
        assert!(node.validate_fields_before_create().is_ok());
        node.resources.vcpu = 0;
        assert!(node.validate_fields_before_create().is_err());
        node.resources.vcpu = 1;
        node.resources.ram_mib = 0;
        assert!(node.validate_fields_before_create().is_err());
    }

    #[test]
    fn validate_fields_before_update() {
        let current = example_node();
        assert!(Node::validate_fields_before_update(&current, &current).is_ok());

        #[allow(clippy::type_complexity)]
        let invalid_mutations: Vec<Box<dyn Fn(&mut Node)>> = vec![
            Box::new(|t| t.resources.ram_mib = 999),
            Box::new(|t| t.resources.vcpu = 999),
            Box::new(|t| t.nic_api.url = Url::try_from("ftp://other.com").unwrap()),
            Box::new(|t| t.nic_api.version = 123),
            Box::new(|t| t.node_api.url = Url::try_from("ftp://other.com").unwrap()),
            Box::new(|t| t.node_api.version = 123),
        ];

        detect_invalid_update_mutations(&current, &current, invalid_mutations);
    }

    #[test]
    fn detect_invalid_metadata_mutations() {
        let t = example_node();
        detect_invalid_metadata_create_mutations(&t);
        detect_invalid_metadata_update_mutations(&t);
    }

    #[test]
    fn test_all_resources_are_greater_than_zero() {
        let mut r = Resources {
            vcpu: 0,
            ram_mib: 0,
        };
        assert!(!r.all_resources_are_greater_than_zero());
        r.vcpu = 1;
        assert!(!r.all_resources_are_greater_than_zero());
        r.ram_mib = 1;
        assert!(r.all_resources_are_greater_than_zero());
        r.vcpu = 0;
        assert!(!r.all_resources_are_greater_than_zero());
    }
}
