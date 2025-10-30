// SPDX-License-Identifier: GPL-2.0-only
use crate::api_objects::{Error, MetaData, SclName, SclObject, TransitionError};
use serde::{Deserialize, Serialize};

#[cfg(feature = "openapi")]
use aide::OperationIo;
#[cfg(feature = "openapi")]
use schemars::JsonSchema;

#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[cfg_attr(feature = "openapi", derive(OperationIo, JsonSchema))]
#[cfg_attr(feature = "openapi", aide(output))]
#[serde(rename_all = "camelCase")]
pub struct Controller {
    #[serde(flatten)]
    pub metadata: MetaData,
    pub kind: ControllerKind,
    /// Latest status of the controller. Does not need to be specified by the user when
    /// creating (POST), as it is initialized with the default values.
    #[serde(default)]
    pub status: ControllerStatus,
}

impl Controller {
    pub fn new(name: SclName, kind: ControllerKind) -> Self {
        Controller {
            metadata: MetaData::new(name),
            kind,
            status: ControllerStatus::default(),
        }
    }

    pub fn update_last_interaction(&mut self) {
        self.status.last_interaction = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs()
            .to_string();
    }
}

impl SclObject for Controller {
    /// Prefix for all [Controller]s (`"/controllers"`).
    const PREFIX: &'static str = "/controllers";

    fn name(&self) -> &SclName {
        &self.metadata.name
    }

    /// Overrides the default implementation of the [SclObject] trait to ignore the `sc` argument
    /// when constructing API endpoints.
    ///
    /// # Examples
    ///
    /// ```
    /// use scl_lib::api_objects::{Controller, SclObject};
    ///
    /// assert_eq!(Controller::api_endpoint(None, "ctrl-01"), "/controllers/ctrl-01");
    /// assert_eq!(Controller::api_endpoint(None, "ctrl-01"), Controller::api_endpoint("ctrl-01", "ctrl-01"));
    /// assert_eq!(Controller::api_endpoint("ctrl-01", None), Controller::api_endpoint(None, None));
    /// assert_eq!(Controller::api_endpoint(None, None), Controller::PREFIX);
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
    /// use scl_lib::api_objects::{Controller, SclObject};
    ///
    /// assert_eq!(Controller::db_key(None, "ctrl-01"), "/controllers/ctrl-01");
    /// assert_eq!(Controller::db_key(None, "ctrl-01"), Controller::db_key("ctrl-01", "ctrl-01"));
    /// assert_eq!(Controller::db_key("ctrl-01", None), Controller::db_key(None, None));
    /// assert_eq!(Controller::db_key(None, None), Controller::PREFIX);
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

    fn validate_fields_before_create(&self) -> Result<(), Error> {
        self.metadata.validate_fields_before_create()
    }

    fn validate_fields_before_update(
        current_db_state: &Self,
        proposed_new_state: &Self,
    ) -> Result<(), Error> {
        MetaData::validate_fields_before_regular_update(
            &current_db_state.metadata,
            &proposed_new_state.metadata,
        )?;

        if current_db_state.kind != proposed_new_state.kind {
            Err(TransitionError::Other("Field kind may not be changed!".to_string()).into())
        } else {
            Ok(())
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[cfg_attr(feature = "openapi", derive(OperationIo, JsonSchema))]
#[cfg_attr(feature = "openapi", aide(output))]
#[serde(rename_all = "camelCase")]
pub enum ControllerKind {
    SchedulerController,
    StorageController,
    NetworkController,
    VmController,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[cfg_attr(feature = "openapi", derive(OperationIo, JsonSchema))]
#[cfg_attr(feature = "openapi", aide(output))]
#[serde(rename_all = "camelCase")]
pub struct ControllerStatus {
    pub last_interaction: String, // TODO u64? Also Adjust transition validation if this makes sense.
    alive: bool,
}

#[cfg(test)]
mod test {
    use super::Controller;
    use crate::api_objects::test::{
        detect_invalid_metadata_create_mutations, detect_invalid_metadata_update_mutations,
        parse_json_dir,
    };
    use crate::api_objects::{ControllerKind, ControllerStatus, MetaData, SclName, SclObject};
    use std::path::Path;

    #[test]
    fn parse_sample_json() {
        parse_json_dir::<Controller>(Path::new("../test/sample_json/controllers"));
    }

    fn example_controller() -> Controller {
        Controller {
            metadata: MetaData::new(SclName::try_from("example").unwrap()),
            kind: ControllerKind::SchedulerController,
            status: ControllerStatus {
                last_interaction: "Never".to_string(),
                alive: false,
            },
        }
    }

    #[test]
    fn validate_fields_before_update() {
        let current = example_controller();
        let mut proposed = current.clone();
        assert!(Controller::validate_fields_before_update(&current, &proposed).is_ok());
        proposed.kind = ControllerKind::NetworkController;
        assert!(Controller::validate_fields_before_update(&current, &proposed).is_err());
    }

    #[test]
    fn detect_invalid_metadata_mutations() {
        let t = example_controller();
        detect_invalid_metadata_create_mutations(&t);
        detect_invalid_metadata_update_mutations(&t);
    }
}
