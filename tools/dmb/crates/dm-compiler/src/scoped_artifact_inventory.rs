//! Bounded current accelerator ownership; this directory never licenses semantic reuse.
use dm_store::{
    Commit, PackedRecords, ProducerStage, ReadWitness, RootPin, ScopedRootPublisher, Store,
};
use dm_work::retained_memory::{AllocationAccount, AllocationReservation};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, io, sync::Arc};
const LIMIT: usize = 64 * 1024 * 1024;
const ROWS: usize = 262144;
#[derive(Serialize, Deserialize)]
struct Page {
    version: u8,
    rows: Vec<ReadWitness>,
}
#[derive(Serialize, Deserialize)]
struct Head {
    version: u8,
    pages: Vec<String>,
    count: usize,
}
pub(crate) struct ScopeArtifactInventory {
    store: Store,
    records: PackedRecords,
    publisher: ScopedRootPublisher,
    pin: Option<RootPin>,
    rows: BTreeMap<dm_store::Key, ReadWitness>,
    bytes: usize,
    incomplete: bool,
    account: Arc<AllocationAccount>,
    leases: Vec<AllocationReservation>,
}
impl ScopeArtifactInventory {
    pub fn open(store: Store, namespace: &str, scope: &str) -> io::Result<Self> {
        let records = PackedRecords::new(store.clone(), format!("{namespace}-pages"))?;
        let publisher =
            ScopedRootPublisher::new(store.clone(), format!("{namespace}-scope"), scope)?;
        let pin = publisher.pin_current(None)?;
        Ok(Self {
            store,
            records,
            publisher,
            pin,
            rows: BTreeMap::new(),
            bytes: 0,
            incomplete: false,
            account: Arc::new(AllocationAccount::default()),
            leases: Vec::new(),
        })
    }
    pub fn begin(&mut self) {
        self.rows.clear();
        self.leases.clear();
        self.bytes = 0;
        self.incomplete = false;
    }
    pub fn remember(&mut self, row: ReadWitness) {
        if self.incomplete || row.value_digest.is_none() {
            return;
        }
        if let Some(old) = self.rows.get(&row.key) {
            if old != &row {
                self.incomplete = true;
            }
            return;
        }
        let charge = row.key.namespace.capacity()
            + row.key.name.capacity()
            + row.value_digest.as_ref().map_or(0, String::capacity)
            + 256;
        if self.rows.len() >= ROWS || self.bytes.saturating_add(charge) > LIMIT {
            self.incomplete = true;
            return;
        }
        let Some(lease) = self.account.try_reserve(charge, LIMIT) else {
            self.incomplete = true;
            return;
        };
        self.leases.push(lease);
        self.bytes += charge;
        self.rows.insert(row.key.clone(), row);
    }
    pub fn retained_bytes(&self) -> usize {
        std::mem::size_of::<Self>()
            + self.account.live_bytes()
            + self.publisher.retained_bytes()
            + self.pin.as_ref().map_or(0, RootPin::retained_bytes)
            + self.records.retained_index_bytes()
    }
    pub fn publish(&mut self, stage: &ProducerStage) -> io::Result<bool> {
        if self.incomplete {
            return Ok(false);
        }
        let Some(_scratch) = self.account.try_reserve(
            self.bytes.saturating_mul(2).saturating_add(4 * 1024 * 1024),
            4 * LIMIT,
        ) else {
            return Ok(false);
        };
        let rows = self.rows.values().cloned().collect::<Vec<_>>();
        let mut pages = Vec::new();
        for group in rows.chunks(128) {
            // Each bounded leaf stage owns its actual sources. The outer stage carries
            // only leaf roots, so program size cannot exhaust one source-key frontier.
            let leaf_stage = self.store.begin_producer_stage(None)?;
            if leaf_stage.retain_named(group, None)? != Commit::Applied {
                return Err(io::Error::new(
                    io::ErrorKind::WouldBlock,
                    "artifact inventory source changed",
                ));
            }
            let bytes = rmp_serde::to_vec_named(&Page {
                version: 1,
                rows: group.to_vec(),
            })
            .map_err(io::Error::other)?;
            if bytes.len() > 1024 * 1024 {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "artifact inventory page bound",
                ));
            }
            let name = format!("{:x}", Sha256::digest(&bytes));
            let key = self.records.locator_key(&name);
            let edges = BTreeMap::from([(
                key.clone(),
                group.iter().map(|row| row.key.clone()).collect(),
            )]);
            if self
                .records
                .write_many_owned(&[(name.clone(), bytes)], &edges, &leaf_stage, None)?
                != Commit::Applied
            {
                return Err(io::Error::new(
                    io::ErrorKind::WouldBlock,
                    "artifact inventory page conflict",
                ));
            }
            let witness = self
                .store
                .witness_many(&[key], 1024 * 1024, None)?
                .pop()
                .ok_or_else(|| io::Error::other("artifact inventory page witness"))?;
            if stage.retain_named(&[witness], None)? != Commit::Applied {
                return Err(io::Error::new(
                    io::ErrorKind::WouldBlock,
                    "artifact inventory page handoff conflict",
                ));
            }
            leaf_stage.mark_complete_packed_members(None)?;
            pages.push(name);
        }
        let bytes = rmp_serde::to_vec_named(&Head {
            version: 1,
            count: rows.len(),
            pages: pages.clone(),
        })
        .map_err(io::Error::other)?;
        let name = format!("{:x}", Sha256::digest(&bytes));
        let key = self.records.locator_key(&name);
        let edges = BTreeMap::from([(
            key.clone(),
            pages
                .iter()
                .map(|name| self.records.locator_key(name))
                .collect(),
        )]);
        if self
            .records
            .write_many_owned(&[(name, bytes)], &edges, stage, None)?
            != Commit::Applied
        {
            return Err(io::Error::new(
                io::ErrorKind::WouldBlock,
                "artifact inventory head conflict",
            ));
        }
        let root = self
            .store
            .witness_many(&[key], 1024 * 1024, None)?
            .pop()
            .ok_or_else(|| io::Error::other("artifact inventory root witness"))?;
        self.pin = Some(self.publisher.publish(&root, None)?);
        // Only after the complete scoped head is Applied may selector protection retire.
        for group in rows.chunks(128) {
            if self.store.mark_retirable_roots(group, None)? != Commit::Applied {
                return Err(io::Error::new(
                    io::ErrorKind::WouldBlock,
                    "artifact inventory retirement conflict",
                ));
            }
        }
        stage.mark_complete_packed_members(None)?;
        Ok(true)
    }
}
