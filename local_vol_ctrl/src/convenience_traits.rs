// SPDX-License-Identifier: GPL-2.0-only
//! Extend `Volume` Objects with convenience methods for implementing the storage controller.
use scl_lib::api_objects::{FinalizerId, Volume};

/// Convenience methods to access the deletion mark / finalizer metadata of API objects.
pub trait ConvenientFinalizers {
    /// Return the top of the finalizer list.
    ///
    /// Return `Some(FinalizerId)` if a deletion mark with a non-empty
    /// finalizer list exists. If there is no deletion mark or the finalizer
    /// list is empty, return `None`.
    ///
    /// Controllers can use this to quickly check if it's "their turn" to
    /// participate in a deletion process.
    fn peek_finalizer(&self) -> Option<FinalizerId>;

    /// Remove the topmost finalizer from the finalizer list.
    fn pop_finalizer(&mut self) -> Option<FinalizerId>;

    fn is_marked_for_deletion(&self) -> bool;
}

impl ConvenientFinalizers for Volume {
    fn peek_finalizer(&self) -> Option<FinalizerId> {
        self.metadata
            .deletion_mark
            .as_ref()?
            .finalizers
            .next_finalizer()
            .cloned()
    }

    fn pop_finalizer(&mut self) -> Option<FinalizerId> {
        let mark = self.metadata.deletion_mark.as_mut()?;
        mark.finalizers.take_next_finalizer()
    }

    fn is_marked_for_deletion(&self) -> bool {
        self.metadata.deletion_mark.is_some()
    }
}
