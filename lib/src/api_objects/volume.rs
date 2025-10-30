// SPDX-License-Identifier: GPL-2.0-only
use crate::api_objects::{
    Error, MetaData, Result, SclName, SclObject, SeparationContext, TransitionError, Url,
};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[cfg(feature = "openapi")]
use aide::OperationIo;
#[cfg(feature = "openapi")]
use schemars::JsonSchema;

#[derive(Clone, Debug, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[cfg_attr(feature = "openapi", derive(OperationIo, JsonSchema))]
#[cfg_attr(feature = "openapi", aide(output))]
#[serde(rename_all = "camelCase")]
pub struct Volume {
    #[serde(flatten)]
    pub metadata: MetaData,

    /// Separation context which the volume is belonging to.
    pub separation_context: SclName,

    /// Size in mebibyte reserved for the volume.
    #[cfg_attr(feature = "openapi", validate(range(min = 1)))]
    #[serde(rename = "sizeMiB")]
    pub size_mib: u64,

    /// Latest status of the volume. Does not need to be specified by the user when
    /// creating (POST), as it is initialized with the default values.
    #[serde(default)]
    pub status: VolumeStatus,

    /// Optional URL pointing to initial data that should be copied into the new volume.
    /// Make sure that the `size_mib` is at least as large as the required disk space.
    pub url: Option<Url>,
}

impl Volume {
    /// Returns the path where the volume file should be stored.
    ///
    /// Convenience wrapper around [derive_volume_file_path], see its documentation for more information.
    ///
    /// # Example
    ///
    /// ```
    /// use crate::scl_lib::api_objects::{MetaData, SclName, Volume, derive_volume_file_path};
    /// use std::path::Path;
    /// use scl_lib::api_objects::SclObject;
    ///
    /// let vol = Volume {
    ///     separation_context: SclName::try_from("sc01".to_string()).unwrap(),
    ///     metadata: MetaData::new(SclName::try_from("vol01".to_string()).unwrap()),
    ///     size_mib: 100,
    ///     status: Default::default(),
    ///     url: None,
    /// };
    /// let root = Path::new("/tmp/scl");
    /// assert_eq!(vol.file_path(&root).as_path(), Path::new("/tmp/scl/sc01/volumes/vol01"));
    /// assert_eq!(vol.file_path(&root), derive_volume_file_path(&root, &vol.separation_context, vol.name()))
    /// ```
    pub fn file_path(&self, root: &Path) -> PathBuf {
        derive_volume_file_path(root, &self.separation_context, self.name())
    }
}

/// Returns the path where a volume file should be stored.
///
/// Controllers interacting with the volume file must ensure a common understanding
/// about `root`.
///
/// ```
/// use crate::scl_lib::api_objects::{SclName, Volume, derive_volume_file_path};
/// use std::path::Path;
///
/// let root = Path::new("/tmp/scl");
/// let sc_name = SclName::try_from("sc01".to_string()).unwrap();
/// let vol_name =  SclName::try_from("vol01".to_string()).unwrap();
/// assert_eq!(derive_volume_file_path(&root, &sc_name, &vol_name), Path::new("/tmp/scl/sc01/volumes/vol01"));
/// ```
pub fn derive_volume_file_path(root: &Path, sc_name: &SclName, vol_name: &SclName) -> PathBuf {
    let mut path = PathBuf::from(root);
    path.push(format!("{}", sc_name));
    path.push("volumes");
    path.push(format!("{}", vol_name));
    path
}

#[derive(Clone, Debug, Default, Deserialize, Eq, Ord, PartialEq, PartialOrd, Serialize)]
#[cfg_attr(feature = "openapi", derive(OperationIo, JsonSchema))]
#[cfg_attr(feature = "openapi", aide(output))]
#[serde(rename_all = "camelCase")]
pub enum VolumeStatus {
    /// The volume needs to be initialized by the controller.
    #[default]
    Pending,

    /// The volume was successfully initialized and is ready to use / already in use.
    Active,

    /// An error occurred during or after initialization. Possible reasons are for example:
    ///
    /// - insufficient disk space,
    /// - the provided `url` could not be reached,
    /// - the size of the initial data (via `url`) exceeded the `size_mib`.
    Failed(String),
}

impl VolumeStatus {
    fn transition_is_valid(old: &Self, new: &Self) -> bool {
        use VolumeStatus::*;
        matches!(
            (old, new),
            (&Pending, &Active) | (&Pending, &Failed(_)) | (&Active, &Failed(_))
        )
    }
}

impl SclObject for Volume {
    /// Prefix for all [Volume]s (`"/volumes"`).
    const PREFIX: &'static str = "/volumes";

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

        if self.status != VolumeStatus::default() {
            return Err(Error::IllegalInitialValue(
                "Invalid initial volume status!".to_string(),
            ));
        }

        if self.size_mib < 1 {
            return Err(Error::IllegalInitialValue(
                "Volume size must be greater than 0 MB!".to_string(),
            ));
        }

        // No need to check the url field as the reachability or content size
        // could change and need to be checked by the controller anyways.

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

        if current_db_state.separation_context != proposed_new_state.separation_context {
            return Err(TransitionError::Other(
                "Field separation_context may not be changed!".to_string(),
            )
            .into());
        }

        if current_db_state.size_mib != proposed_new_state.size_mib {
            return Err(
                TransitionError::Other("Field size may not be changed!".to_string()).into(),
            );
        }

        if current_db_state.url != proposed_new_state.url {
            return Err(TransitionError::Other("Field url may not be changed!".to_string()).into());
        }

        if !VolumeStatus::transition_is_valid(&current_db_state.status, &proposed_new_state.status)
        {
            return Err(TransitionError::Other(format!(
                "Invalid status transition: Old({:?}) / New({:?})",
                &current_db_state.status, &proposed_new_state.status
            ))
            .into());
        }

        Ok(())
    }
}

#[cfg(test)]
mod test {
    use crate::api_objects::test::{
        detect_invalid_metadata_create_mutations, detect_invalid_metadata_update_mutations,
        detect_invalid_update_mutations, parse_json_dir,
    };
    use crate::api_objects::{MetaData, SclName, SclObject, Url, Volume, VolumeStatus};
    use std::path::Path;

    #[test]
    fn parse_sample_json() {
        parse_json_dir::<Volume>(Path::new("../test/sample_json/volumes"));
    }

    fn volume_status_transition_test_data() -> Vec<(VolumeStatus, VolumeStatus, bool)> {
        use VolumeStatus::*;
        vec![
            (Pending, Pending, false),
            (Pending, Active, true),
            (Pending, Failed("foo".into()), true),
            (Active, Pending, false),
            (Active, Active, false),
            (Active, Failed("foo".into()), true),
            (Failed("foo".into()), Pending, false),
            (Failed("foo".into()), Active, false),
            (Failed("foo".into()), Failed("foo".into()), false),
        ]
    }

    #[test]
    fn test_volume_status_transition() {
        for (old, new, expected_result) in volume_status_transition_test_data() {
            assert_eq!(
                VolumeStatus::transition_is_valid(&old, &new),
                expected_result
            );
        }
    }

    fn example_volume() -> Volume {
        Volume {
            metadata: MetaData::new(SclName::try_from("example".to_string()).unwrap()),
            separation_context: SclName::try_from("example".to_string()).unwrap(),
            size_mib: 1,
            status: Default::default(),
            url: None,
        }
    }

    #[test]
    fn validate_fields_before_create() {
        let mut vol = example_volume();
        assert!(vol.validate_fields_before_create().is_ok());

        vol.status = VolumeStatus::Active;
        assert!(vol.validate_fields_before_create().is_err()); // Invalid initial state.

        let mut vol = example_volume();
        vol.size_mib = 0;
        assert!(vol.validate_fields_before_create().is_err()); // Size must be greater than 0.
    }

    #[test]
    fn validate_fields_before_update() {
        let mut current = example_volume();
        let mut proposed = example_volume();
        proposed.status = VolumeStatus::Active;
        assert!(Volume::validate_fields_before_update(&current, &proposed).is_ok());

        #[allow(clippy::type_complexity)]
        let invalid_mutations: Vec<Box<dyn Fn(&mut Volume)>> = vec![
            Box::new(|t| t.separation_context = SclName::try_from("different").unwrap()),
            Box::new(|t| t.size_mib = 9999),
            Box::new(|t| t.url = Some(Url::try_from("http://d3tn.com").unwrap())),
        ];

        detect_invalid_update_mutations(&current, &proposed, invalid_mutations);

        // Check that status transition validation is checked.
        for (old, new, expected_result) in volume_status_transition_test_data() {
            current.status = old;
            proposed.status = new;
            assert_eq!(
                Volume::validate_fields_before_update(&current, &proposed).is_ok(),
                expected_result
            );
        }
    }

    #[test]
    fn detect_invalid_metadata_mutations() {
        let t = example_volume();
        detect_invalid_metadata_create_mutations(&t);
        detect_invalid_metadata_update_mutations(&t);
    }
}
