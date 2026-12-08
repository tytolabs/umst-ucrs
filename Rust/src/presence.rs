// SPDX-FileCopyrightText: 2026 Santhosh Shyamsundar and Santosh Prabhu Shenbagamoorthy
// SPDX-License-Identifier: AGPL-3.0-or-later
//! PRESENCE-IS-A-JOIN-OF-SIGNED-HEARTBEATS:
//! Join-semilattice of signed node heartbeats with equivocation top, boot-id reboot tracking,
//! total peer status evaluation, and ucrs-stamped `NODE_PRESENCE.json` document generation.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::link_path::Carrier;

/// Default relative path for the ucrs-stamped node presence document.
pub const NODE_PRESENCE_DOC_REL: &str = "outputs/urge/NODE_PRESENCE.json";

/// Logical UCRS stamp `(node, ucrs_seq)` attached to each heartbeat.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct HeartbeatStamp {
    pub node: String,
    pub ucrs_seq: u64,
}

/// Signed heartbeat emitted by a node over LAN announcement or op-shard row.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Heartbeat {
    pub node_did: String,
    pub carriers: Vec<Carrier>,
    pub stamp: HeartbeatStamp,
    /// HLC wall-clock sidecar in seconds since epoch.
    pub hlc_wall_secs: u64,
    /// Boot identifier (`/proc/sys/kernel/random/boot_id` read at the edge).
    pub boot_id: String,
    pub signature: Vec<u8>,
}

/// Policy thresholds (in seconds) governing `Live`, `Rebooted`, `Stale`, and `Offline` transitions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PresencePolicy {
    pub reboot_hold_secs: u64,
    pub stale_after_secs: u64,
    pub offline_after_secs: u64,
}

impl Default for PresencePolicy {
    fn default() -> Self {
        Self {
            reboot_hold_secs: 120,
            stale_after_secs: 300,
            offline_after_secs: 900,
        }
    }
}

/// Total peer state derived from the presence join-semilattice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PeerState {
    Live {
        carriers: Vec<Carrier>,
        age_secs: u64,
    },
    Rebooted {
        since: u64,
        previous_boot: String,
    },
    Stale {
        age_secs: u64,
    },
    Offline {
        last_seen: u64,
    },
    Never,
    Equivocating,
}

/// Typed refusals when admitting or writing node presence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PresenceRefusal {
    HeartbeatUnsigned { node: String, seq: u64 },
    SignerUnknown { node: String, did: String },
    Io { reason: String },
}

impl fmt::Display for PresenceRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::HeartbeatUnsigned { node, seq } => {
                write!(f, "HeartbeatUnsigned {{ node: {node}, seq: {seq} }}")
            }
            Self::SignerUnknown { node, did } => {
                write!(f, "SignerUnknown {{ node: {node}, did: {did} }}")
            }
            Self::Io { reason } => write!(f, "Io {{ reason: {reason} }}"),
        }
    }
}

/// Per-node join-semilattice state: pointwise map from `ucrs_seq` to the set of admitted heartbeats.
///
/// Any `ucrs_seq` with `>= 2` distinct heartbeats witnesses an equivocation (top `PeerState::Equivocating`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodePresenceEntry {
    pub by_seq: BTreeMap<u64, BTreeSet<Heartbeat>>,
}

impl NodePresenceEntry {
    /// Highest `(ucrs_seq, (hb1, hb2))` where two distinct heartbeats share the same `ucrs_seq`.
    #[must_use]
    pub fn equivocation(&self) -> Option<(u64, (Heartbeat, Heartbeat))> {
        for (seq, hbs) in self.by_seq.iter().rev() {
            if hbs.len() >= 2 {
                let mut iter = hbs.iter();
                if let (Some(a), Some(b)) = (iter.next(), iter.next()) {
                    return Some((*seq, (a.clone(), b.clone())));
                }
            }
        }
        None
    }
}

fn join_entries(lhs: &NodePresenceEntry, rhs: &NodePresenceEntry) -> NodePresenceEntry {
    let mut merged = lhs.by_seq.clone();
    for (seq, hbs) in &rhs.by_seq {
        merged
            .entry(*seq)
            .and_modify(|existing| existing.extend(hbs.iter().cloned()))
            .or_insert_with(|| hbs.clone());
    }
    NodePresenceEntry { by_seq: merged }
}

/// Join-semilattice mapping each node id to its latest admitted heartbeat or `Equivocation`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Presence {
    pub nodes: BTreeMap<String, NodePresenceEntry>,
}

impl Presence {
    /// Empty presence (bottom element).
    #[must_use]
    pub fn empty() -> Self {
        Self {
            nodes: BTreeMap::new(),
        }
    }

    /// Commutative, associative, idempotent join of two presence states.
    #[must_use]
    pub fn join(&self, other: &Self) -> Self {
        let mut merged = self.nodes.clone();
        for (node, entry) in &other.nodes {
            merged
                .entry(node.clone())
                .and_modify(|existing| *existing = join_entries(existing, entry))
                .or_insert_with(|| entry.clone());
        }
        Self { nodes: merged }
    }
}

/// Admit a single signed heartbeat into a singleton [`Presence`], verifying signature via `verify`.
///
/// # Errors
/// Returns [`PresenceRefusal::HeartbeatUnsigned`] when signature bytes are empty, or
/// [`PresenceRefusal::SignerUnknown`] when `verify` rejects the heartbeat.
pub fn admit<F>(heartbeat: Heartbeat, verify: F) -> Result<Presence, PresenceRefusal>
where
    F: Fn(&Heartbeat) -> bool,
{
    if heartbeat.signature.is_empty() {
        return Err(PresenceRefusal::HeartbeatUnsigned {
            node: heartbeat.stamp.node.clone(),
            seq: heartbeat.stamp.ucrs_seq,
        });
    }
    if !verify(&heartbeat) {
        return Err(PresenceRefusal::SignerUnknown {
            node: heartbeat.stamp.node.clone(),
            did: heartbeat.node_did.clone(),
        });
    }
    let mut nodes = BTreeMap::new();
    let node_id = heartbeat.stamp.node.clone();
    let mut by_seq = BTreeMap::new();
    let mut set = BTreeSet::new();
    let seq = heartbeat.stamp.ucrs_seq;
    set.insert(heartbeat);
    by_seq.insert(seq, set);
    nodes.insert(node_id, NodePresenceEntry { by_seq });
    Ok(Presence { nodes })
}

/// Total status function for `node` at `now_secs` under `policy`.
#[must_use]
pub fn status(
    presence: &Presence,
    node: &str,
    now_secs: u64,
    policy: &PresencePolicy,
) -> PeerState {
    let Some(entry) = presence.nodes.get(node) else {
        return PeerState::Never;
    };
    if entry.equivocation().is_some() {
        return PeerState::Equivocating;
    }
    let mut iter = entry.by_seq.values().rev().filter_map(|s| s.iter().next());
    let Some(heartbeat) = iter.next() else {
        return PeerState::Never;
    };
    let prior_boot = iter.next();
    let age_secs = now_secs.saturating_sub(heartbeat.hlc_wall_secs);
    if age_secs > policy.offline_after_secs {
        return PeerState::Offline {
            last_seen: heartbeat.hlc_wall_secs,
        };
    }
    if age_secs > policy.stale_after_secs {
        return PeerState::Stale { age_secs };
    }
    if let Some(prev) = prior_boot {
        if prev.boot_id != heartbeat.boot_id && age_secs <= policy.reboot_hold_secs {
            return PeerState::Rebooted {
                since: heartbeat.hlc_wall_secs,
                previous_boot: prev.boot_id.clone(),
            };
        }
    }
    PeerState::Live {
        carriers: heartbeat.carriers.clone(),
        age_secs,
    }
}

/// One node's entry in the ucrs-stamped `NODE_PRESENCE.json` document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodePresenceDocRow {
    pub node: String,
    pub state: PeerState,
}

/// UCRS-stamped `outputs/urge/NODE_PRESENCE.json` document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodePresenceDoc {
    pub schema: String,
    pub observed_at_wall: String,
    pub ucrs_seq: u64,
    pub nodes: Vec<NodePresenceDocRow>,
}

/// Build the `NODE_PRESENCE.json` document listing every roster node with its [`PeerState`].
#[must_use]
pub fn build_node_presence_doc(
    presence: &Presence,
    roster_nodes: &[String],
    now_secs: u64,
    observed_at_wall: &str,
    ucrs_seq: u64,
    policy: &PresencePolicy,
) -> NodePresenceDoc {
    let nodes = roster_nodes
        .iter()
        .map(|node| NodePresenceDocRow {
            node: node.clone(),
            state: status(presence, node, now_secs, policy),
        })
        .collect();
    NodePresenceDoc {
        schema: "umst_node_presence_v1".to_string(),
        observed_at_wall: observed_at_wall.to_string(),
        ucrs_seq,
        nodes,
    }
}

/// Write the ucrs-stamped `NODE_PRESENCE.json` document to `path`.
///
/// # Errors
/// Returns [`PresenceRefusal::Io`] if directory creation, serialization, or file write fails.
pub fn write_node_presence_doc(
    path: &Path,
    presence: &Presence,
    roster_nodes: &[String],
    now_secs: u64,
    observed_at_wall: &str,
    ucrs_seq: u64,
    policy: &PresencePolicy,
) -> Result<NodePresenceDoc, PresenceRefusal> {
    let doc = build_node_presence_doc(
        presence,
        roster_nodes,
        now_secs,
        observed_at_wall,
        ucrs_seq,
        policy,
    );
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| PresenceRefusal::Io {
            reason: e.to_string(),
        })?;
    }
    let json = serde_json::to_string_pretty(&doc).map_err(|e| PresenceRefusal::Io {
        reason: e.to_string(),
    })?;
    fs::write(path, json).map_err(|e| PresenceRefusal::Io {
        reason: e.to_string(),
    })?;
    Ok(doc)
}
