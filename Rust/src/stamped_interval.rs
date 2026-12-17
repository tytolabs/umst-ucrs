// SPDX-FileCopyrightText: 2026 Santosh Prabhu Shenbagamoorthy and Santhosh Shyamsundar
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Stamped time intervals (`STAMPED-INTERVAL`):
//! pairs a monotone `(start, end)` [`UcrsObservedAt`] observation window with an exact-rational
//! elapsed duration `Δt` and phase-uncertainty [`Enclosure`] for edge conversion into
//! `umst_model_core::StampedDt`.

use umst_math::exact::{Enclosure, Rational};

use crate::observation::{StampTier, UcrsObservedAt};

/// Refusal when constructing a [`StampedInterval`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StampedIntervalRefusal {
    /// Either endpoint is not `StampTier::UcrsTier2` or lacks `ucrs_seq` / `wall_ms`.
    UnstampedEndpoint(&'static str),
    /// Endpoints are not strictly monotone in both `ucrs_seq` and `wall_ms`.
    NonMonotoneStamps {
        /// Start UCRS sequence.
        start_seq: u64,
        /// End UCRS sequence.
        end_seq: u64,
        /// Start wall-clock milliseconds.
        start_ms: u64,
        /// End wall-clock milliseconds.
        end_ms: u64,
    },
    /// Uncertainty must be non-negative and strictly less than nominal `Δt`.
    NonPositiveInterval,
    /// Exact rational arithmetic overflow.
    ArithmeticOverflow,
}

/// Monotone UCRS-stamped time interval with exact-rational `Δt` and phase-uncertainty enclosure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StampedInterval {
    start: UcrsObservedAt,
    end: UcrsObservedAt,
    dt_s: Rational,
    enclosure: Enclosure,
}

impl StampedInterval {
    /// Construct a [`StampedInterval`] from monotone `UcrsTier2` start and end stamps and a
    /// non-negative phase-uncertainty half-width `uncertainty_s` (in seconds).
    ///
    /// # Errors
    /// - [`StampedIntervalRefusal::UnstampedEndpoint`] if either stamp lacks `UcrsTier2` / `ucrs_seq` / `wall_ms`.
    /// - [`StampedIntervalRefusal::NonMonotoneStamps`] if `end.ucrs_seq <= start.ucrs_seq` or `end.wall_ms <= start.wall_ms`.
    /// - [`StampedIntervalRefusal::NonPositiveInterval`] if `uncertainty_s < 0` or `dt_s - uncertainty_s <= 0`.
    pub fn new(
        start: UcrsObservedAt,
        end: UcrsObservedAt,
        uncertainty_s: Rational,
    ) -> Result<Self, StampedIntervalRefusal> {
        if start.stamp_tier != StampTier::UcrsTier2 {
            return Err(StampedIntervalRefusal::UnstampedEndpoint("start"));
        }
        if end.stamp_tier != StampTier::UcrsTier2 {
            return Err(StampedIntervalRefusal::UnstampedEndpoint("end"));
        }
        let start_seq = start
            .ucrs_seq
            .ok_or(StampedIntervalRefusal::UnstampedEndpoint("start.ucrs_seq"))?;
        let end_seq = end
            .ucrs_seq
            .ok_or(StampedIntervalRefusal::UnstampedEndpoint("end.ucrs_seq"))?;
        let start_ms = start
            .wall_ms
            .ok_or(StampedIntervalRefusal::UnstampedEndpoint("start.wall_ms"))?;
        let end_ms = end
            .wall_ms
            .ok_or(StampedIntervalRefusal::UnstampedEndpoint("end.wall_ms"))?;

        if end_seq <= start_seq || end_ms <= start_ms {
            return Err(StampedIntervalRefusal::NonMonotoneStamps {
                start_seq,
                end_seq,
                start_ms,
                end_ms,
            });
        }
        if uncertainty_s < Rational::ZERO {
            return Err(StampedIntervalRefusal::NonPositiveInterval);
        }

        let delta_ms = i128::from(end_ms - start_ms);
        let dt_s = Rational::new(delta_ms, 1_000)
            .map_err(|_| StampedIntervalRefusal::ArithmeticOverflow)?;
        let lo = dt_s
            .checked_sub(uncertainty_s)
            .map_err(|_| StampedIntervalRefusal::ArithmeticOverflow)?;
        let hi = dt_s
            .checked_add(uncertainty_s)
            .map_err(|_| StampedIntervalRefusal::ArithmeticOverflow)?;
        if lo <= Rational::ZERO {
            return Err(StampedIntervalRefusal::NonPositiveInterval);
        }
        let enclosure =
            Enclosure::new(lo, hi).map_err(|_| StampedIntervalRefusal::NonPositiveInterval)?;

        Ok(Self {
            start,
            end,
            dt_s,
            enclosure,
        })
    }

    /// Start observation stamp.
    #[must_use]
    pub const fn start(&self) -> &UcrsObservedAt {
        &self.start
    }

    /// End observation stamp.
    #[must_use]
    pub const fn end(&self) -> &UcrsObservedAt {
        &self.end
    }

    /// Nominal exact-rational duration `Δt` in seconds.
    #[must_use]
    pub const fn dt_s(&self) -> Rational {
        self.dt_s
    }

    /// Exact-rational phase-uncertainty [`Enclosure`] `[dt_lo, dt_hi]` in seconds, suitable for
    /// constructing `umst_model_core::StampedDt` at the edge.
    #[must_use]
    pub const fn enclosure(&self) -> &Enclosure {
        &self.enclosure
    }

    /// Exact `(lo, hi)` rational bounds in seconds for `umst_model_core::Interval` / `StampedDt`.
    #[must_use]
    pub fn dt_bounds(&self) -> (Rational, Rational) {
        (self.enclosure.lo(), self.enclosure.hi())
    }
}
