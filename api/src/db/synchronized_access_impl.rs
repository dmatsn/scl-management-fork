// SPDX-License-Identifier: GPL-2.0-only
use async_trait::async_trait;
use etcd_client::{Compare, CompareOp, GetOptions, TxnOp};
use serde_json::json as to_json;

use scl_lib::api_objects::{
    AvailableVlanTags, BootVolume, Controller, ControllerKind, FinalizerId, Finalizers, Node,
    Router, SclObject, SeparationContext, VirtualMachine, VmStatus, Volume,
};

use super::synchronized_access::SynchronizedAccess;
use super::{error::TransitionError, Database, Error, Result};

#[async_trait]
impl<'db, 't: 'db> SynchronizedAccess<'db, 't, Controller> for Controller {
    fn initial_finalizers() -> Finalizers {
        Finalizers::from(vec![])
    }

    async fn finalizer_condition_by_key(
        _t: &Controller,
        _finalizer: &FinalizerId,
        _db: &'db Database,
    ) -> Result<(ControllerKind, Vec<Compare>)> {
        Err(Error::Application)
    }
}

#[async_trait]
impl<'db, 't: 'db> SynchronizedAccess<'db, 't, Node> for Node {
    fn initial_finalizers() -> Finalizers {
        Finalizers::from(vec![FinalizerId::ForceRemoveVMs])
    }

    // TODO write test.
    async fn finalizer_condition_by_key(
        node: &Node,
        finalizer: &FinalizerId,
        db: &'db Database,
    ) -> Result<(ControllerKind, Vec<Compare>)> {
        if !matches!(finalizer, FinalizerId::ForceRemoveVMs) {
            return Err(Error::Application);
        }

        // Get all VMs of the relevant SC.
        let db_key = VirtualMachine::db_key(None, None);
        let options = Some(GetOptions::new().with_prefix());
        let mut vms = VirtualMachine::fetch_from_db_synced(db_key, options, db).await?;

        // Filter VMs by this node name.
        let node_filter = |vm: &VirtualMachine| {
            use VmStatus::*;
            matches!(&vm.status,
                Scheduled(cond) |
                Running(cond) |
                Paused(cond) |
                Stopped(cond) if cond.assigned_node == node.metadata.name
            )
        };
        vms.retain(node_filter);

        if !vms.is_empty() {
            // TODO better error. Maybe include list of VMs and / or use dedicated error variant for finalizers.
            return Err(TransitionError(
                "Cannot remove finalizer: Node is still used by VMs".to_string(),
            )
            .into());
        }

        // No need for any conditions; this is as good as we can do within this function.
        // We need to rely on the safe creation in order to avoid problems here.
        Ok((ControllerKind::VmController, vec![])) // TODO is the ControllerKind correct?
    }
}

#[async_trait]
impl<'db, 't: 'db> SynchronizedAccess<'db, 't, Router> for Router {
    fn initial_finalizers() -> Finalizers {
        Finalizers::from(vec![FinalizerId::CleanUpNetworkInfrastructure])
    }

    async fn finalizer_condition_by_key(
        _router: &Router,
        finalizer: &FinalizerId,
        _db: &'db Database,
    ) -> Result<(ControllerKind, Vec<Compare>)> {
        if matches!(finalizer, FinalizerId::CleanUpNetworkInfrastructure) {
            Ok((ControllerKind::NetworkController, vec![])) // TODO is this the correct ControllerKind?
        } else {
            Err(Error::Application)
        }
    }
}

const AVAILABLE_VLAN_TAGS_DELETION_DENIED: &str =
    "AvailableVlanTags do not support deletion by design.";

const AVAILABLE_VLAN_TAGS_UPDATE_DENIED: &str =
    "AvailableVlanTags do not support regular updates by design.";

/// We do not have endpoints for AvailableVlanTags, but use create and read operations
/// via SynchronizedAccess within the SC handlers. Update and delete methods are overwritten
/// to avoid accidents.
#[async_trait]
impl<'db, 't: 'db> SynchronizedAccess<'db, 't, AvailableVlanTags> for AvailableVlanTags {
    fn initial_finalizers() -> Finalizers {
        unimplemented!("{}", AVAILABLE_VLAN_TAGS_DELETION_DENIED)
    }

    async fn finalizer_condition_by_key(
        _t: &AvailableVlanTags,
        _finalizer: &FinalizerId,
        _db: &'db Database,
    ) -> Result<(ControllerKind, Vec<Compare>)> {
        unimplemented!("{}", AVAILABLE_VLAN_TAGS_DELETION_DENIED)
    }

    async fn dispatch_delete_synced(_key: String, _db: &'db Database) -> Result<()> {
        unimplemented!("{}", AVAILABLE_VLAN_TAGS_DELETION_DENIED)
    }

    async fn mark_for_deletion_synced(_t: AvailableVlanTags, _db: &'db Database) -> Result<()> {
        unimplemented!("{}", AVAILABLE_VLAN_TAGS_DELETION_DENIED)
    }

    async fn attempt_actual_delete_synced(_t: AvailableVlanTags, _db: &'db Database) -> Result<()> {
        unimplemented!("{}", AVAILABLE_VLAN_TAGS_DELETION_DENIED)
    }

    async fn dispatch_update_synced(
        _proposed_t: AvailableVlanTags,
        _db: &'db Database,
    ) -> Result<()> {
        unimplemented!("{}", AVAILABLE_VLAN_TAGS_UPDATE_DENIED)
    }

    async fn store_regular_update_synced(
        _current_t: &AvailableVlanTags,
        _proposed_t: AvailableVlanTags,
        _db: &'db Database,
    ) -> Result<()> {
        unimplemented!("{}", AVAILABLE_VLAN_TAGS_UPDATE_DENIED)
    }

    async fn store_finalizer_update_synced(
        _current_t: &AvailableVlanTags,
        _proposed_t: AvailableVlanTags,
        _db: &'db Database,
    ) -> Result<()> {
        unimplemented!("{}", AVAILABLE_VLAN_TAGS_DELETION_DENIED)
    }
}

#[async_trait]
impl<'db, 't: 'db> SynchronizedAccess<'db, 't, SeparationContext> for SeparationContext {
    /// Initializes [AvailableVlanTags] lazily and acquires a vlan tag for the SC during creation.
    async fn create_hook(
        mut sc: SeparationContext,
        db: &'db Database,
    ) -> Result<(SeparationContext, Vec<Compare>, Vec<TxnOp>)> {
        // Assign vlan tag to SC.
        let mut tags = fetch_or_initialize_vlan_tags(db).await?;
        sc.vlan_tag = tags.take()?;

        let tags_version = tags.metadata.resource_version.value();
        tags.metadata.resource_version.inc()?;
        let tags_db_key = tags.get_db_key();

        // Update vlan tags. Abort transaction if vlan tags have changed meanwhile.
        let txn_condition = vec![Compare::version(
            tags_db_key.as_str(),
            CompareOp::Equal,
            tags_version,
        )];
        let txn_op = vec![TxnOp::put(
            tags_db_key.as_str(),
            to_json!(&tags).to_string(),
            None,
        )];

        Ok((sc, txn_condition, txn_op))
    }

    fn initial_finalizers() -> Finalizers {
        use FinalizerId::*;
        // VMs depend on Volumes, so VMs are deleted first.
        Finalizers::from(vec![
            ForceRemoveVMs,
            ForceRemoveVolumes,
            ForceRemoveRouters,
            CleanUpNetworkInfrastructure,
        ])
    }

    async fn finalizer_condition_by_key(
        t: &SeparationContext,
        finalizer: &FinalizerId,
        _db: &'db Database,
    ) -> Result<(ControllerKind, Vec<Compare>)> {
        use ControllerKind::*;
        use FinalizerId::*;
        let (db_key, ctrl) = match finalizer {
            ForceRemoveVolumes => (Volume::db_key(t.name().as_str(), None), StorageController),
            ForceRemoveRouters => (Router::db_key(t.name().as_str(), None), NetworkController),
            ForceRemoveVMs => (
                VirtualMachine::db_key(t.name().as_str(), None),
                VmController,
            ),
            CleanUpNetworkInfrastructure => {
                (Router::db_key(t.name().as_str(), None), NetworkController)
            }
            _ => return Err(Error::Application),
        };

        // No matching key may exist.
        let condition = Compare::version(
            db_key.as_str(),
            CompareOp::Equal,
            0, // Magic number for nonexistent or deleted keys.
        )
        .with_prefix();

        Ok((ctrl, vec![condition]))
    }

    /// Frees the acquired vlan tag during deletion.
    async fn delete_hook(
        sc: SeparationContext,
        db: &'db Database,
    ) -> Result<(Vec<Compare>, Vec<TxnOp>)> {
        // Fetch and locally update vlan tags.
        let mut vlan_tags = fetch_or_initialize_vlan_tags(db).await?;
        let tags_db_key = vlan_tags.get_db_key();
        let vlan_tags_version = vlan_tags.metadata.resource_version.value();
        vlan_tags.metadata.resource_version.inc()?;
        vlan_tags.free(sc.vlan_tag.clone());

        let txn_conditions = vec![
            // Abort if SC has been updated.
            Compare::version(
                sc.get_db_key(),
                CompareOp::Equal,
                sc.metadata.resource_version.value(),
            ),
            // Abort if list of free vlan tags has been updated.
            Compare::version(tags_db_key.as_str(), CompareOp::Equal, vlan_tags_version),
        ];
        let txn_ops = vec![TxnOp::put(
            tags_db_key.as_str(),
            to_json!(vlan_tags).to_string(),
            None,
        )];

        Ok((txn_conditions, txn_ops))
    }
}

async fn fetch_or_initialize_vlan_tags(db: &Database) -> Result<AvailableVlanTags> {
    match AvailableVlanTags::fetch_one_from_db_synced(AvailableVlanTags::db_key(None, None), db)
        .await
    {
        Ok(tags) => Ok(tags),
        Err(Error::NotFound) => Ok(AvailableVlanTags::store_new_and_then_get_synced(
            AvailableVlanTags::default(),
            db,
        )
        .await?),
        Err(e) => Err(e),
    }
}

#[async_trait]
impl<'db, 't: 'db> SynchronizedAccess<'db, 't, VirtualMachine> for VirtualMachine {
    fn initial_finalizers() -> Finalizers {
        Finalizers::from(vec![
            FinalizerId::RemoveVm,
            FinalizerId::CleanUpNetworkInfrastructure,
        ])
    }

    async fn finalizer_condition_by_key(
        _vm: &VirtualMachine,
        finalizer: &FinalizerId,
        _db: &'db Database,
    ) -> Result<(ControllerKind, Vec<Compare>)> {
        match finalizer {
            FinalizerId::RemoveVm => Ok((ControllerKind::VmController, vec![])),
            FinalizerId::CleanUpNetworkInfrastructure => {
                Ok((ControllerKind::NetworkController, vec![]))
            }
            _ => Err(Error::Application),
        }
    }
}

#[async_trait]
impl<'db, 't: 'db> SynchronizedAccess<'db, 't, Volume> for Volume {
    fn initial_finalizers() -> Finalizers {
        Finalizers::from(vec![
            FinalizerId::ForceRemoveVMs,
            FinalizerId::CleanUpVolumeState,
        ])
    }

    // TODO write test.
    async fn finalizer_condition_by_key(
        vol: &Volume,
        finalizer: &FinalizerId,
        db: &'db Database,
    ) -> Result<(ControllerKind, Vec<Compare>)> {
        use FinalizerId::*;

        match finalizer {
            ForceRemoveVMs => (), // We will check this case below.
            CleanUpVolumeState => return Ok((ControllerKind::StorageController, vec![])),
            _ => return Err(Error::Application),
        };

        // Get all VMs of the relevant SC.
        let db_key = VirtualMachine::db_key(vol.separation_context.as_str(), None);
        let options = Some(GetOptions::new().with_prefix());
        let mut vms = VirtualMachine::fetch_from_db_synced(db_key, options, db).await?;

        // Filter VMs by this volume name.
        vms.retain(|vm| {
            matches!(
                &vm.spec.boot_volume,
                BootVolume::Volume(name) if *name == vol.metadata.name
            )
        });

        if !vms.is_empty() {
            // TODO better error. Maybe include list of VMs and / or use dedicated error variant for finalizers.
            return Err(TransitionError(
                "Cannot remove finalizer: Volume is still used by VMs".to_string(),
            )
            .into());
        }

        // No need for any conditions; this is as good as we can do within this function.
        // We need to rely on the safe creation in order to avoid problems here.
        Ok((ControllerKind::VmController, vec![])) // TODO is the ControllerKind correct?
    }
}
