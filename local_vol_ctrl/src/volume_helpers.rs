// SPDX-License-Identifier: GPL-2.0-only
//! Convenience functions for volume objects.
//!
//! Helper functions to query and manipulate volume objects that are specific
//! to the storage controller's functionality and do not fit into the general
//! scope of the SCL API.

use scl_lib::api_objects::Volume;

/// Produce a string identifier of the volume for human-readable text output.
///
/// The identifier is of the form `"<separation context id>/<volume id>"` to
/// emphasize hierarchy and make it easy to visually distinguish both IDs.
///
/// See also: [Volume::file_path], which generates a similar string, but designed
/// to produce unambiguous file names by not using slashes as a separator.
pub fn id(volume: &Volume) -> String {
    volume.separation_context.to_string() + "/" + volume.metadata.name.as_str()
}

#[cfg(test)]
mod test {
    use super::*;
    use scl_lib::api_objects::{MetaData, Volume, VolumeStatus};

    #[test]
    fn test_id() {
        let volume = Volume {
            metadata: MetaData {
                name: "some-volume-name".try_into().unwrap(),
                deletion_mark: None,
                resource_version: 1.try_into().unwrap(),
            },
            separation_context: "some-context-name".try_into().unwrap(),
            size_mib: 0,
            status: VolumeStatus::Pending,
            url: None,
        };

        assert_eq!(id(&volume), "some-context-name/some-volume-name");
    }
}
