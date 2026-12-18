// SPDX-FileCopyrightText: 2026 Santosh Prabhu Shenbagamoorthy and Santhosh Shyamsundar
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Hybrid Logical Clock sidecar (`HLC-SIDECAR-MONOTONE-BESIDE-UCRS-SEQ`).
//!
//! [`Hlc`] carries `(wall_ms, logical)` ordered lexicographically and rides beside `ucrs_seq`
//! without ever replacing or deriving it (no conversion from `Hlc` to a `ucrs_seq` exists).
//! [`tick`] and [`receive`] are pure functions taking the local wall reading `wall_now_ms` as an
//! argument. A remote wall reading ahead of `wall_now_ms` by more than [`HlcSkewBound`] returns
//! [`HlcRefusal::ClockSkewBeyondBound`].

use std::collections::BTreeMap;

use thiserror::Error;

/// Hybrid logical clock timestamp ordered lexicographically by `(wall_ms, logical)`.
///
/// Rides beside `ucrs_seq` as a sidecar; deliberately implements no conversion into a UCRS sequence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Hlc {
    /// Physical wall component in milliseconds since Unix epoch.
    pub wall_ms: i64,
    /// Logical tie-breaker counter at the same wall millisecond.
    pub logical: u32,
}

impl Hlc {
    /// Construct an HLC timestamp from `(wall_ms, logical)`.
    #[must_use]
    pub const fn new(wall_ms: i64, logical: u32) -> Self {
        Self { wall_ms, logical }
    }
}

/// Policy skew bound limiting how far a remote wall clock may run ahead of the local wall clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HlcSkewBound {
    /// Maximum admitted forward offset `remote.wall_ms - local_wall_ms` in milliseconds.
    pub max_skew_ms: u64,
}

/// Typed refusals of [`tick`] and [`receive`].
#[derive(Debug, Error, Clone, Copy, PartialEq, Eq)]
pub enum HlcRefusal {
    /// Remote wall clock ran ahead of local wall clock by more than the policy skew bound.
    #[error(
        "remote HLC wall {remote_wall_ms} ms exceeds local {local_wall_ms} ms by more than bound {bound_ms} ms"
    )]
    ClockSkewBeyondBound {
        /// Remote wall reading in milliseconds.
        remote_wall_ms: i64,
        /// Local wall reading in milliseconds.
        local_wall_ms: i64,
        /// Configured skew bound in milliseconds.
        bound_ms: u64,
    },
    /// Logical counter overflowed `u32::MAX` at the same wall millisecond.
    #[error("HLC logical counter overflowed at wall_ms={wall_ms}")]
    LogicalOverflow {
        /// Wall millisecond at which the counter saturated.
        wall_ms: i64,
    },
}

/// Advance the local HLC on a local event, strictly increasing (`result > last`).
///
/// # Errors
/// Returns [`HlcRefusal::LogicalOverflow`] if `wall_now_ms <= last.wall_ms` and `last.logical == u32::MAX`.
pub fn tick(last: Hlc, wall_now_ms: i64) -> Result<Hlc, HlcRefusal> {
    if wall_now_ms > last.wall_ms {
        Ok(Hlc {
            wall_ms: wall_now_ms,
            logical: 0,
        })
    } else {
        let logical = last
            .logical
            .checked_add(1)
            .ok_or(HlcRefusal::LogicalOverflow {
                wall_ms: last.wall_ms,
            })?;
        Ok(Hlc {
            wall_ms: last.wall_ms,
            logical,
        })
    }
}

/// Advance the local HLC upon receiving `remote` at local wall reading `wall_now_ms` under `bound`.
///
/// Strictly dominates both `last` and `remote` (`result > last && result > remote`).
///
/// # Errors
/// Returns [`HlcRefusal::ClockSkewBeyondBound`] when `remote.wall_ms - wall_now_ms > bound.max_skew_ms`,
/// or [`HlcRefusal::LogicalOverflow`] if the logical counter overflows `u32::MAX`.
pub fn receive(
    last: Hlc,
    remote: Hlc,
    wall_now_ms: i64,
    bound: HlcSkewBound,
) -> Result<Hlc, HlcRefusal> {
    let ahead_i128 = i128::from(remote.wall_ms) - i128::from(wall_now_ms);
    if ahead_i128 > i128::from(bound.max_skew_ms) {
        return Err(HlcRefusal::ClockSkewBeyondBound {
            remote_wall_ms: remote.wall_ms,
            local_wall_ms: wall_now_ms,
            bound_ms: bound.max_skew_ms,
        });
    }

    let mut max_wall = last.wall_ms;
    if remote.wall_ms > max_wall {
        max_wall = remote.wall_ms;
    }
    if wall_now_ms > max_wall {
        max_wall = wall_now_ms;
    }

    let logical = if max_wall == last.wall_ms && max_wall == remote.wall_ms {
        let base_logical = if last.logical >= remote.logical {
            last.logical
        } else {
            remote.logical
        };
        base_logical
            .checked_add(1)
            .ok_or(HlcRefusal::LogicalOverflow { wall_ms: max_wall })?
    } else if max_wall == last.wall_ms {
        last.logical
            .checked_add(1)
            .ok_or(HlcRefusal::LogicalOverflow { wall_ms: max_wall })?
    } else if max_wall == remote.wall_ms {
        remote
            .logical
            .checked_add(1)
            .ok_or(HlcRefusal::LogicalOverflow { wall_ms: max_wall })?
    } else {
        0
    };

    Ok(Hlc {
        wall_ms: max_wall,
        logical,
    })
}

/// Measured clock offset posture per remote peer (`remote_wall_ms - local_wall_ms`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NodeClockPosture {
    offsets_ms: BTreeMap<String, i64>,
}

impl NodeClockPosture {
    /// An empty clock offset posture table.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            offsets_ms: BTreeMap::new(),
        }
    }

    /// Record the measured offset `remote_wall_ms - local_wall_ms` for `node_id`.
    pub fn record_offset(&mut self, node_id: &str, remote_wall_ms: i64, local_wall_ms: i64) {
        let offset = remote_wall_ms.saturating_sub(local_wall_ms);
        self.offsets_ms.insert(node_id.to_owned(), offset);
    }

    /// Look up the last measured clock offset in milliseconds for `node_id`.
    #[must_use]
    pub fn offset_ms(&self, node_id: &str) -> Option<i64> {
        self.offsets_ms.get(node_id).copied()
    }

    /// Number of nodes with a recorded clock offset.
    #[must_use]
    pub fn len(&self) -> usize {
        self.offsets_ms.len()
    }

    /// Whether no node offsets have been recorded yet.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.offsets_ms.is_empty()
    }
}
