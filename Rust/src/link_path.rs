// SPDX-FileCopyrightText: 2026 Santhosh Shyamsundar and Santosh Prabhu Shenbagamoorthy
// SPDX-License-Identifier: AGPL-3.0-or-later
//! LINK-PATHS-COMPOSE-OVER-ANY-CARRIER:
//! Typed link morphisms over physical/tunnel carriers, operator-admitted networks,
//! associative path composition with identity, and deterministic total-order routing.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};
use std::fmt;

use serde::{Deserialize, Serialize};

/// One egress plane onto which every carrier maps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum EgressPlane {
    Lan,
    WireGuard,
}

/// Physical or overlay carrier for a link between two nodes.
///
/// Variant order defines the canonical carrier tie-break order:
/// `Thunderbolt < UsbNcm < LanEthernet < LanWifi < WireGuard`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum Carrier {
    Thunderbolt,
    UsbNcm,
    LanEthernet,
    LanWifi,
    WireGuard,
}

impl Carrier {
    /// The one egress table mapping every carrier to its egress plane.
    #[must_use]
    pub const fn egress_plane(self) -> EgressPlane {
        match self {
            Self::Thunderbolt | Self::UsbNcm | Self::LanEthernet | Self::LanWifi => {
                EgressPlane::Lan
            }
            Self::WireGuard => EgressPlane::WireGuard,
        }
    }
}

/// Identifier of the network a link sits on (read from the HAL path census).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct NetworkId(pub String);

/// A single directed link between two nodes over a carrier and network.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Link {
    pub from: String,
    pub to: String,
    pub carrier: Carrier,
    pub network: NetworkId,
    pub cost: u64,
}

/// A typed path between two nodes: either an identity path at one node or a contiguous chain of links.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Path {
    start: String,
    end: String,
    links: Vec<Link>,
}

impl Path {
    /// The identity morphism at `node`.
    #[must_use]
    pub fn identity(node: impl Into<String>) -> Self {
        let n = node.into();
        Self {
            start: n.clone(),
            end: n,
            links: Vec::new(),
        }
    }

    /// Construct a single-link path.
    #[must_use]
    pub fn single(link: Link) -> Self {
        Self {
            start: link.from.clone(),
            end: link.to.clone(),
            links: vec![link],
        }
    }

    /// Construct a path from a non-empty contiguous slice of links.
    ///
    /// # Errors
    /// Returns [`PathRefusal::EmptyChain`] if `links` is empty, or
    /// [`PathRefusal::Discontiguous`] if adjacent links do not meet.
    pub fn from_links(links: Vec<Link>) -> Result<Self, PathRefusal> {
        let Some(first) = links.first() else {
            return Err(PathRefusal::EmptyChain);
        };
        let start = first.from.clone();
        let mut cursor = first.to.clone();
        for link in links.iter().skip(1) {
            if link.from != cursor {
                return Err(PathRefusal::Discontiguous { at: cursor });
            }
            cursor = link.to.clone();
        }
        Ok(Self {
            start,
            end: cursor,
            links,
        })
    }

    #[must_use]
    pub fn start(&self) -> &str {
        &self.start
    }

    #[must_use]
    pub fn end(&self) -> &str {
        &self.end
    }

    #[must_use]
    pub fn links(&self) -> &[Link] {
        &self.links
    }

    #[must_use]
    pub fn is_identity(&self) -> bool {
        self.links.is_empty()
    }

    #[must_use]
    pub fn total_cost(&self) -> u64 {
        self.links
            .iter()
            .fold(0u64, |acc, l| acc.saturating_add(l.cost))
    }

    /// Canonical node sequence `[start, n1, ..., end]`.
    #[must_use]
    pub fn node_sequence(&self) -> Vec<String> {
        let mut nodes = Vec::with_capacity(self.links.len() + 1);
        nodes.push(self.start.clone());
        for link in &self.links {
            nodes.push(link.to.clone());
        }
        nodes
    }

    /// Canonical carrier sequence.
    #[must_use]
    pub fn carrier_sequence(&self) -> Vec<Carrier> {
        self.links.iter().map(|l| l.carrier).collect()
    }
}

/// Home networks named by the fabric roster.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetworkRoster {
    pub home_networks: BTreeSet<NetworkId>,
}

/// Operator admission signed over `(link, network)` via `umst_operator admit`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OperatorAdmission {
    pub link_from: String,
    pub link_to: String,
    pub carrier: Carrier,
    pub network: NetworkId,
    pub signed_by_operator: bool,
}

impl OperatorAdmission {
    /// Whether this admission covers `link` and carries a valid operator signature.
    #[must_use]
    pub fn admits(&self, link: &Link) -> bool {
        self.signed_by_operator
            && self.link_from == link.from
            && self.link_to == link.to
            && self.carrier == link.carrier
            && self.network == link.network
    }
}

/// Typed refusals for path composition, admission, and routing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PathRefusal {
    EmptyChain,
    Discontiguous {
        at: String,
    },
    LinkNotAdmitted {
        link: Link,
        network: NetworkId,
    },
    NoAdmissiblePath {
        from: String,
        to: String,
        tried: Vec<(Link, Box<PathRefusal>)>,
    },
}

impl fmt::Display for PathRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyChain => write!(f, "EmptyChain"),
            Self::Discontiguous { at } => write!(f, "Discontiguous {{ at: {at} }}"),
            Self::LinkNotAdmitted { link, network } => {
                write!(
                    f,
                    "LinkNotAdmitted {{ from: {}, to: {}, network: {} }}",
                    link.from, link.to, network.0
                )
            }
            Self::NoAdmissiblePath { from, to, tried } => {
                write!(
                    f,
                    "NoAdmissiblePath {{ from: {from}, to: {to}, tried: {} }}",
                    tried.len()
                )
            }
        }
    }
}

/// Compose two paths `lhs` (`a -> b`) and `rhs` (`b -> c`) into `a -> c`.
///
/// Associative with [`Path::identity`] as left and right unit.
///
/// # Errors
/// Returns [`PathRefusal::Discontiguous`] if `lhs.end() != rhs.start()`.
pub fn compose(lhs: &Path, rhs: &Path) -> Result<Path, PathRefusal> {
    if lhs.end != rhs.start {
        return Err(PathRefusal::Discontiguous {
            at: lhs.end.clone(),
        });
    }
    let mut links = Vec::with_capacity(lhs.links.len() + rhs.links.len());
    links.extend(lhs.links.iter().cloned());
    links.extend(rhs.links.iter().cloned());
    Ok(Path {
        start: lhs.start.clone(),
        end: rhs.end.clone(),
        links,
    })
}

/// Check whether a single link is admissible under `roster` or `admissions`.
///
/// # Errors
/// Returns [`PathRefusal::LinkNotAdmitted`] if the link's network is neither a home network
/// nor covered by a signed operator admission.
pub fn link_admissible(
    link: &Link,
    roster: &NetworkRoster,
    admissions: &[OperatorAdmission],
) -> Result<(), PathRefusal> {
    if roster.home_networks.contains(&link.network) || admissions.iter().any(|adm| adm.admits(link))
    {
        Ok(())
    } else {
        Err(PathRefusal::LinkNotAdmitted {
            link: link.clone(),
            network: link.network.clone(),
        })
    }
}

/// Check whether every link in `path` is admissible under `roster` or `admissions`.
///
/// # Errors
/// Returns [`PathRefusal::LinkNotAdmitted`] for the first unadmitted link.
pub fn admissible(
    path: &Path,
    roster: &NetworkRoster,
    admissions: &[OperatorAdmission],
) -> Result<(), PathRefusal> {
    for link in &path.links {
        link_admissible(link, roster, admissions)?;
    }
    Ok(())
}

/// Total tie-break key for deterministic path selection:
/// `(total_cost, hop_count, carrier_sequence, node_sequence)`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct PathKey {
    cost: u64,
    hops: usize,
    carriers: Vec<Carrier>,
    nodes: Vec<String>,
}

impl Ord for PathKey {
    fn cmp(&self, other: &Self) -> Ordering {
        self.cost
            .cmp(&other.cost)
            .then_with(|| self.hops.cmp(&other.hops))
            .then_with(|| self.carriers.cmp(&other.carriers))
            .then_with(|| self.nodes.cmp(&other.nodes))
    }
}

impl PartialOrd for PathKey {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Debug, Clone, Eq, PartialEq)]
struct HeapEntry {
    key: PathKey,
    path: Path,
}

impl Ord for HeapEntry {
    fn cmp(&self, other: &Self) -> Ordering {
        // Reverse ordering for min-heap via BinaryHeap.
        other.key.cmp(&self.key)
    }
}

impl PartialOrd for HeapEntry {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Route from `from` to `to` over `live_links` using only admissible links.
///
/// Selects the unique minimum path under the total order:
/// 1. `cost` (lowest total cost)
/// 2. `hops` (fewest links)
/// 3. `carrier_sequence` (canonical carrier order)
/// 4. `node_sequence` (lexicographic node id sequence)
///
/// # Errors
/// Returns [`PathRefusal::NoAdmissiblePath`] with all tried/refused links when no admissible path exists.
pub fn route(
    from: &str,
    to: &str,
    live_links: &[Link],
    roster: &NetworkRoster,
    admissions: &[OperatorAdmission],
) -> Result<Path, PathRefusal> {
    if from == to {
        return Ok(Path::identity(from));
    }

    let mut adj: BTreeMap<String, Vec<Link>> = BTreeMap::new();
    let mut tried: Vec<(Link, Box<PathRefusal>)> = Vec::new();
    for link in live_links {
        match link_admissible(link, roster, admissions) {
            Ok(()) => {
                adj.entry(link.from.clone()).or_default().push(link.clone());
            }
            Err(refusal) => {
                tried.push((link.clone(), Box::new(refusal)));
            }
        }
    }
    for links in adj.values_mut() {
        links.sort();
    }

    let start_path = Path::identity(from);
    let start_key = PathKey {
        cost: 0,
        hops: 0,
        carriers: Vec::new(),
        nodes: vec![from.to_string()],
    };

    let mut heap = BinaryHeap::new();
    let mut best: BTreeMap<String, PathKey> = BTreeMap::new();
    best.insert(from.to_string(), start_key.clone());
    heap.push(HeapEntry {
        key: start_key,
        path: start_path,
    });

    while let Some(HeapEntry { key, path }) = heap.pop() {
        if path.end == to {
            return Ok(path);
        }
        if let Some(known) = best.get(&path.end) {
            if &key > known {
                continue;
            }
        }
        let Some(edges) = adj.get(&path.end) else {
            continue;
        };
        for edge in edges {
            // Avoid cycles in simple path search.
            if path.node_sequence().iter().any(|n| n == &edge.to) {
                continue;
            }
            let next_path = compose(&path, &Path::single(edge.clone())).map_err(|err| {
                PathRefusal::NoAdmissiblePath {
                    from: from.to_string(),
                    to: to.to_string(),
                    tried: vec![(edge.clone(), Box::new(err))],
                }
            })?;
            let next_key = PathKey {
                cost: next_path.total_cost(),
                hops: next_path.links.len(),
                carriers: next_path.carrier_sequence(),
                nodes: next_path.node_sequence(),
            };
            let dominated = best.get(&edge.to).is_some_and(|known| &next_key >= known);
            if !dominated {
                best.insert(edge.to.clone(), next_key.clone());
                heap.push(HeapEntry {
                    key: next_key,
                    path: next_path,
                });
            }
        }
    }

    Err(PathRefusal::NoAdmissiblePath {
        from: from.to_string(),
        to: to.to_string(),
        tried,
    })
}
