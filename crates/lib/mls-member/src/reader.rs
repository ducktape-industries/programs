//! What a device lends to have a group's posts opened: the group as its members see it and the message
//! secrets of its current epoch, named row by row. What openmls loads besides is a group of nobody's, so
//! a reader derives no other epoch and signs nothing.
use std::fmt::Debug;

use openmls::prelude::GroupId;
use openmls_rust_crypto::OpenMlsRustCrypto;
use openmls_traits::OpenMlsProvider;
use openmls_traits::storage::{CURRENT_VERSION, Entity, StorageProvider, traits};
use serde::{Deserialize, Serialize};
use serde_json::value::RawValue;

use crate::{Refused, Rows, no_group, refused};

/// A row of the storage, carried as it was written.
#[derive(Serialize, Deserialize)]
#[serde(transparent)]
struct Row(Box<RawValue>);

impl Entity<CURRENT_VERSION> for Row {}
impl traits::TreeSync<CURRENT_VERSION> for Row {}
impl traits::GroupContext<CURRENT_VERSION> for Row {}
impl traits::InterimTranscriptHash<CURRENT_VERSION> for Row {}
impl traits::ConfirmationTag<CURRENT_VERSION> for Row {}
impl traits::LeafNodeIndex<CURRENT_VERSION> for Row {}
impl traits::MlsGroupJoinConfig<CURRENT_VERSION> for Row {}
impl traits::MessageSecrets<CURRENT_VERSION> for Row {}
impl traits::GroupEpochSecrets<CURRENT_VERSION> for Row {}
impl traits::ResumptionPskStore<CURRENT_VERSION> for Row {}
impl traits::GroupState<CURRENT_VERSION> for Row {}

fn carried<E: Debug>(
    row: Result<Option<Row>, E>,
    write: impl FnOnce(&Row) -> Result<(), E>,
) -> Result<(), Refused> {
    let row = row.map_err(refused("reader"))?.ok_or_else(no_group)?;
    write(&row).map_err(refused("reader"))
}

pub(crate) fn rows(
    member: &OpenMlsRustCrypto,
    nobody: &OpenMlsRustCrypto,
    group: &GroupId,
) -> Result<Rows, Refused> {
    let provider = OpenMlsRustCrypto::default();
    let (held, blank, lent) = (member.storage(), nobody.storage(), provider.storage());
    carried(held.tree(group), |row| lent.write_tree(group, row))?;
    carried(held.group_context(group), |row| {
        lent.write_context(group, row)
    })?;
    carried(held.interim_transcript_hash(group), |row| {
        lent.write_interim_transcript_hash(group, row)
    })?;
    carried(held.confirmation_tag(group), |row| {
        lent.write_confirmation_tag(group, row)
    })?;
    carried(held.own_leaf_index(group), |row| {
        lent.write_own_leaf_index(group, row)
    })?;
    carried(held.mls_group_join_config(group), |row| {
        lent.write_mls_join_config(group, row)
    })?;
    carried(held.message_secrets(group), |row| {
        lent.write_message_secrets(group, row)
    })?;
    carried(blank.group_epoch_secrets(group), |row| {
        lent.write_group_epoch_secrets(group, row)
    })?;
    carried(blank.resumption_psk_store(group), |row| {
        lent.write_resumption_psk_store(group, row)
    })?;
    carried(blank.group_state(group), |row| {
        lent.write_group_state(group, row)
    })?;
    let mut rows: Rows = (lent.values.write())
        .map_err(|_| Refused("MLS storage is poisoned".to_owned()))?
        .drain()
        .collect();
    rows.sort();
    Ok(rows)
}
