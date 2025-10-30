// SPDX-License-Identifier: GPL-2.0-only
use crate::api_objects::{
    Error, MetaData, Result, SclName, SclObject, TransitionError, ValueSpaceExhaustedError,
};
use serde::{Deserialize, Serialize};
use std::fmt::{Display, Formatter};

#[cfg(feature = "openapi")]
use aide::OperationIo;
#[cfg(feature = "openapi")]
use schemars::JsonSchema;

#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[cfg_attr(feature = "openapi", derive(OperationIo, JsonSchema))]
#[cfg_attr(feature = "openapi", aide(output))]
#[serde(rename_all = "camelCase")]
pub struct SeparationContext {
    #[serde(flatten)]
    pub metadata: MetaData,

    /// Values provided by the client will be ignored as vlan tags will
    /// be assigned by the server and may not change afterwards.
    #[serde(default = "VlanTag::deserialization_default")]
    pub vlan_tag: VlanTag,
}

impl SclObject for SeparationContext {
    /// Prefix for all [SeparationContext]s (`"/scs"`).
    const PREFIX: &'static str = "/scs";

    fn name(&self) -> &SclName {
        &self.metadata.name
    }

    /// Returns the [SclName] of the [SeparationContext], as each separation context is associated
    /// with itself.
    ///
    /// # Examples
    ///
    /// ```
    /// use scl_lib::api_objects::{MetaData, SclName, SclObject, SeparationContext, VlanTag};
    ///
    /// let sc = SeparationContext {
    ///   vlan_tag: VlanTag::try_from(1).unwrap(),
    ///   metadata: MetaData::new(SclName::try_from("sc-01").unwrap()),
    /// };
    /// assert_eq!(sc.separation_context(), Some(sc.name()));
    /// ```
    fn separation_context(&self) -> Option<&SclName> {
        Some(&self.metadata.name)
    }

    /// Overrides the default implementation of the [SclObject] trait to use either the `sc` or the
    /// `name` argument for API endpoint construction.
    ///
    /// # Examples
    ///
    /// ```
    /// use scl_lib::api_objects::{SeparationContext, SclObject};
    ///
    /// assert_eq!(SeparationContext::api_endpoint("sc-01", None), SeparationContext::api_endpoint(None, "sc-01"));
    /// assert_eq!(SeparationContext::api_endpoint("sc-01", "sc-01"), SeparationContext::api_endpoint("sc-01", None));
    /// assert_eq!(SeparationContext::api_endpoint(None, None), SeparationContext::PREFIX);
    /// ```
    fn api_endpoint<'a>(
        sc: impl Into<Option<&'a str>>,
        name: impl Into<Option<&'a str>>,
    ) -> String {
        if let Some(value) = sc.into().or_else(|| name.into()) {
            format!("{}/{}", Self::PREFIX, value)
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
    /// use scl_lib::api_objects::{SeparationContext, SclObject};
    ///
    /// assert_eq!(SeparationContext::db_key("sc-01", None), SeparationContext::db_key(None, "sc-01"));
    /// assert_eq!(SeparationContext::db_key("sc-01", "sc-01"), SeparationContext::db_key("sc-01", None));
    /// assert_eq!(SeparationContext::db_key(None, None), SeparationContext::PREFIX);
    /// ```
    fn db_key<'a>(sc: impl Into<Option<&'a str>>, name: impl Into<Option<&'a str>>) -> String {
        if let Some(value) = sc.into().or_else(|| name.into()) {
            format!("{}/{}", Self::PREFIX, value)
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
        self.metadata.validate_fields_before_create()
    }

    fn validate_fields_before_update(
        _current_db_state: &Self,
        _proposed_new_state: &Self,
    ) -> Result<()> {
        Err(TransitionError::Other("Regular updates are not supported!".to_string()).into())
    }
}

#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[cfg_attr(feature = "openapi", derive(OperationIo, JsonSchema))]
#[cfg_attr(feature = "openapi", aide(output))]
#[serde(try_from = "u16")]
pub struct VlanTag(#[cfg_attr(feature = "openapi", validate(range(min = 1, max = 4094)))] u16);

impl VlanTag {
    pub fn value(&self) -> u16 {
        self.0
    }

    /// Can be used as default VlanTag value if a client request (e.g., create new SC)
    /// does not specify it. Note that the value needs to be properly initialized by
    /// the SCL API in any case.
    fn deserialization_default() -> Self {
        Self::try_from(1).unwrap()
    }
}

impl TryFrom<u16> for VlanTag {
    type Error = Error;

    fn try_from(value: u16) -> Result<Self> {
        if value > 0 && value < 4095 {
            Ok(Self(value))
        } else {
            Err(Error::ParsingFailed(
                "Out of range [0 < VlanTag < 4095]".to_string(),
            ))
        }
    }
}

impl Display for VlanTag {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Provides a list of unused tags that may be used by new separation contexts.
/// Internal management data that will not be exposed to users.
#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[cfg_attr(feature = "openapi", derive(OperationIo, JsonSchema))]
#[cfg_attr(feature = "openapi", aide(output))]
pub struct AvailableVlanTags {
    tags: Vec<VlanTag>,

    // Only included for concurrency control.
    pub metadata: MetaData,
}

impl AvailableVlanTags {
    pub fn take(&mut self) -> Result<VlanTag> {
        self.tags
            .pop()
            .ok_or_else(|| ValueSpaceExhaustedError::NoFreeVlanTagLeft.into())
    }

    pub fn free(&mut self, vlan_tag: VlanTag) {
        assert!(!self.tags.contains(&vlan_tag)); // TODO avoid `assert`.
        self.tags.push(vlan_tag);
    }
}

impl Default for AvailableVlanTags {
    fn default() -> Self {
        Self {
            tags: (1..=4094).map(|n| VlanTag::try_from(n).unwrap()).collect(),
            metadata: MetaData::new(SclName::try_from("vlan-tags").unwrap()),
        }
    }
}

impl SclObject for AvailableVlanTags {
    /// Prefix for all [AvailableVlanTags] (`"/vars/vlan-tags"`).
    const PREFIX: &'static str = "/vars/vlan-tags";

    fn name(&self) -> &SclName {
        &self.metadata.name
    }

    /// Overrides the default implementation of the [SclObject] trait to ignore [SeparationContext]
    /// and [SclName] and return the `PREFIX`.
    ///
    /// # Examples
    ///
    /// ```
    /// use scl_lib::api_objects::{AvailableVlanTags, SclObject};
    ///
    /// assert_eq!(AvailableVlanTags::api_endpoint(None, None), AvailableVlanTags::PREFIX.to_string());
    /// assert_eq!(AvailableVlanTags::api_endpoint("sc-01", "vlan"), AvailableVlanTags::PREFIX.to_string());
    /// ```
    fn api_endpoint<'a>(
        _sc: impl Into<Option<&'a str>>,
        _name: impl Into<Option<&'a str>>,
    ) -> String {
        Self::PREFIX.into()
    }

    /// Overrides the default implementation of the [SclObject] trait to ignore [SeparationContext]
    /// and [SclName] and return the `PREFIX`.
    ///
    /// # Examples
    ///
    /// ```
    /// use scl_lib::api_objects::{AvailableVlanTags, SclObject};
    ///
    /// assert_eq!(AvailableVlanTags::db_key(None, None), AvailableVlanTags::PREFIX.to_string());
    /// assert_eq!(AvailableVlanTags::db_key("sc-01", "vlan"), AvailableVlanTags::PREFIX.to_string());
    /// ```
    fn db_key<'a>(_sc: impl Into<Option<&'a str>>, _name: impl Into<Option<&'a str>>) -> String {
        Self::PREFIX.into()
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
        if *self != Self::default() {
            Err(Error::IllegalInitialValue(
                "VLAN tags have been initialized in a wrong way!".to_string(),
            ))
        } else {
            Ok(())
        }
    }

    fn validate_fields_before_update(
        _current_db_state: &Self,
        _proposed_new_state: &Self,
    ) -> Result<()> {
        // Only via side effects during SC deletion.
        Err(TransitionError::Other("VLAN tags may not be updated directly!".to_string()).into())
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use crate::api_objects::test::{
        detect_invalid_metadata_create_mutations, detect_invalid_metadata_update_mutations,
        detect_invalid_update_mutations, parse_json_dir,
    };
    use std::path::Path;

    #[test]
    fn parse_sample_json() {
        parse_json_dir::<SeparationContext>(Path::new("../test/sample_json/scs"));
    }

    #[test]
    fn vlan_tag_try_from() {
        assert!(VlanTag::try_from(0).is_err());
        assert!(VlanTag::try_from(1).is_ok());
        assert!(VlanTag::try_from(2).is_ok());
        assert!(VlanTag::try_from(4093).is_ok());
        assert!(VlanTag::try_from(4094).is_ok());
        assert!(VlanTag::try_from(4095).is_err());
    }

    #[test]
    fn vlan_tag_deserialization_default() {
        let _ = VlanTag::deserialization_default(); // Should not panic.
    }

    fn example_sc() -> SeparationContext {
        SeparationContext {
            metadata: MetaData {
                name: SclName::try_from("example").unwrap(),
                resource_version: Default::default(),
                deletion_mark: None,
            },
            vlan_tag: VlanTag::try_from(42).unwrap(),
        }
    }

    #[test]
    fn validate_sc_fields_before_create() {
        let sc = example_sc();
        assert!(sc.validate_fields_before_create().is_ok());
    }

    #[test]
    fn validate_sc_fields_before_update() {
        let current = example_sc();

        #[allow(clippy::type_complexity)]
        let invalid_mutations: Vec<Box<dyn Fn(&mut SeparationContext)>> = vec![
            Box::new(|t| t.vlan_tag = VlanTag::try_from(999).unwrap()),
            Box::new(|_| ()),
        ];

        detect_invalid_update_mutations(&current, &current, invalid_mutations);
    }

    #[test]
    fn detect_invalid_metadata_mutations() {
        let t = example_sc();
        detect_invalid_metadata_create_mutations(&t);
        detect_invalid_metadata_update_mutations(&t);
    }

    #[test]
    fn validate_avt_fields_before_create() {
        let mut tags = AvailableVlanTags::default();
        assert!(tags.validate_fields_before_create().is_ok());
        let _ = tags.take().unwrap();
        assert!(tags.validate_fields_before_create().is_err());
    }

    #[test]
    fn validate_avt_fields_before_update() {
        let mut current = AvailableVlanTags::default();
        let _ = current.take().unwrap();

        #[allow(clippy::type_complexity)]
        let invalid_mutations: Vec<Box<dyn Fn(&mut AvailableVlanTags)>> = vec![
            Box::new(|t| {
                let _ = t.take().unwrap();
            }),
            Box::new(|t| t.free(VlanTag::try_from(4094).unwrap())),
            Box::new(|_| ()),
        ];

        detect_invalid_update_mutations(&current, &current, invalid_mutations);
    }
}
