use soroban_sdk::{contracttype, Address, Env, Vec};
use sororail_common::{math, Error};

/// Maximum number of corners a schedule may report.
///
/// The fixed start/cliff/end shape yields at most three checkpoints: `start`,
/// `cliff`, and `end`, with coincident points collapsed, so no grant created
/// today can reach the cap from the schedule itself. The constant is kept as a
/// deliberate capacity guard: capping the vector keeps `schedule` cheap to
/// decode and guarantees the contract's return value cannot grow with the
/// grant. A future schedule type that needs more corners (for example a
/// multi-tranche unlock list) must raise this cap deliberately and add the
/// matching boundary tests; until then [`Grant::try_push_checkpoint`] rejects
/// anything past it with [`Error::VestingTooManyCheckpoints`] rather than
/// silently growing the vector.
pub const MAX_CHECKPOINTS: u32 = 3;

/// One corner of the vesting schedule: the total vested at a moment.
///
/// Returned by `schedule`. The planned amount, so it is unaffected by
/// revocation.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Checkpoint {
    /// Ledger timestamp of this corner.
    pub at: u64,
    /// Total vested as of `at` on the schedule as created.
    pub vested: i128,
}

/// A vesting grant. One per deployed contract instance.
///
/// # The schedule
///
/// `cliff` and `duration` are both **spans in seconds measured from `start`**,
/// not absolute timestamps. Nothing vests before `start + cliff`; at that
/// moment the elapsed proportion vests in one step, and vesting then continues
/// linearly until fully vested at `start + duration`.
///
/// `cliff == duration` is legal and means a single all-or-nothing unlock.
/// `cliff == 0` means linear vesting from `start` with no cliff.
///
/// # Conservation
///
/// ```text
/// claimed + returned + remaining == total
/// ```
///
/// exactly, at every point, where `remaining` is what the contract still holds.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Grant {
    /// Funds the grant and reclaims the unvested part on revocation.
    pub grantor: Address,
    /// Receives the vested tokens.
    pub beneficiary: Address,
    /// The token being vested.
    pub token: Address,
    /// Total ever funded, in the token's smallest unit (e.g., stroops for XLM,
    /// or the base unit defined by the token's decimals).
    pub total: i128,
    /// Ledger timestamp at which the schedule begins, in seconds since the
    /// Unix epoch. The absolute cliff timestamp is `start + cliff`, and the
    /// absolute end timestamp is `start + duration`.
    pub start: u64,
    /// Seconds after `start` before anything vests. Nothing vests before the
    /// absolute timestamp `start + cliff`. At that moment, the proportion of
    /// `total` corresponding to elapsed time vests in one step. If `cliff ==
    /// 0`, vesting begins linearly from `start` with no cliff. If `cliff ==
    /// duration`, the entire grant vests at once at `start + duration`.
    pub cliff: u64,
    /// Seconds after `start` at which the grant is fully vested. The absolute
    /// end timestamp is `start + duration`. Vesting is linear between the
    /// cliff and the end.
    pub duration: u64,
    /// Whether the grantor may reclaim the unvested portion.
    pub revocable: bool,
    /// Total ever claimed by the beneficiary, in the token's smallest unit.
    pub claimed: i128,
    /// Total ever returned to the grantor on revocation, in the token's
    /// smallest unit.
    pub returned: i128,
    /// When the grant was revoked, if it was, in seconds since the Unix epoch.
    /// Vesting stops here.
    pub revoked_at: Option<u64>,
}

impl Grant {
    /// Total vested as of `at`, whether claimed or not.
    ///
    /// Pure: no storage, no environment, so it is testable in isolation.
    /// Revocation freezes the schedule, so vesting is evaluated at the earlier
    /// of `at` and the revocation timestamp.
    ///
    /// # Overflow ceiling
    ///
    /// This function computes `total * elapsed / duration` using [`math::mul_div`],
    /// which errors on overflow rather than wrapping. The overflow risk is on
    /// the intermediate product `total * elapsed`, not on `total` alone: at
    /// the midpoint of the schedule, `elapsed` is about half the duration, so
    /// the maximum safe `total` is approximately `i128::MAX / (duration / 2)`.
    ///
    /// For example, with a 10-year vesting duration (~315,576,000 seconds),
    /// `elapsed` reaches ~157,788,000 at the midpoint, so `total` can be as
    /// large as roughly `i128::MAX / 157,788,000` (~1.08e30) before
    /// `Overflow` -- many orders of magnitude above any realistic token
    /// supply, even at 18 decimal places.
    pub fn vested_amount(&self, at: u64) -> Result<i128, Error> {
        let effective = match self.revoked_at {
            Some(revoked) => at.min(revoked),
            None => at,
        };
        self.planned_vested(effective)
    }

    /// Vested as of `at` on the schedule as created, ignoring revocation.
    ///
    /// Shared by [`Self::vested_amount`] (which clamps `at` first) and
    /// [`Self::checkpoints`] (which must report the planned schedule even for
    /// a revoked grant).
    fn planned_vested(&self, at: u64) -> Result<i128, Error> {
        // Nothing before the cliff.
        // Saturation cannot trigger: construction rejects schedules where
        // `start + duration` overflows, and `cliff <= duration`.
        let cliff_at = self.start.saturating_add(self.cliff);
        if at < cliff_at {
            return Ok(0);
        }
        // Everything at the end.
        let end = self.end_at();
        if at >= end {
            return Ok(self.total);
        }

        // Linear in between. `duration` is non-zero because `end > at
        // >= cliff_at >= start` implies `end > start`. `create` rejects
        // `duration == 0`, so this holds for every stored grant.
        debug_assert!(
            self.duration > 0,
            "linear vesting branch requires non-zero duration"
        );
        // `at - self.start` cannot underflow: `at >= cliff_at >= start`
        // always holds (the branches above return before this point
        // whenever `at < cliff_at`), so `math::sub` here is defense-in-depth
        // rather than a path that can actually return `Underflow`. The
        // `saturating_add` calls above are what make `cliff_at`/`end`
        // well-defined rather than panicking on an unvalidated `Grant`, but
        // `VestingContract::create` additionally rejects any `start +
        // duration` that would need that saturation, so for a grant created
        // through the contract, `end` is always the true, non-saturated sum.
        let elapsed = math::sub(i128::from(at), i128::from(self.start))?;
        math::mul_div(self.total, elapsed, i128::from(self.duration))
    }

    /// The schedule as its corner points, in ascending time order.
    ///
    /// Vesting is zero up to the cliff, steps to the proportion vested at the
    /// cliff, then rises linearly to `total` at `end_at`. Those corners are the
    /// only points needed: a client draws a straight line between consecutive
    /// checkpoints and gets the exact schedule. Reports the planned schedule
    /// as created, so a revoked grant still shows its full curve.
    ///
    /// Points that coincide are emitted once: `cliff == 0` drops the cliff
    /// point, and `cliff == duration` drops the duplicate end point. At most
    /// [`MAX_CHECKPOINTS`] are returned; a schedule that would need more is
    /// rejected with [`Error::VestingTooManyCheckpoints`].
    pub fn checkpoints(&self, env: &Env) -> Result<Vec<Checkpoint>, Error> {
        let cliff_at = self.cliff_at();
        let end = self.end_at();

        let mut points = Vec::new(env);
        self.try_push_checkpoint(&mut points, self.start)?;
        if cliff_at > self.start {
            self.try_push_checkpoint(&mut points, cliff_at)?;
        }
        if end > cliff_at {
            self.try_push_checkpoint(&mut points, end)?;
        }
        Ok(points)
    }

    /// How many corners the planned schedule has.
    ///
    /// Measurement helper for the fixed start/cliff/end shape: 1 to 3, never
    /// more. `create` does not need to gate on this -- that shape cannot
    /// exceed [`MAX_CHECKPOINTS`] -- so the value exists for callers and
    /// tests that want to assert the reported corner count.
    pub(crate) fn checkpoint_count(&self) -> u32 {
        let cliff_at = self.cliff_at();
        let end = self.end_at();

        let mut count = 1u32; // `start`
        if cliff_at > self.start {
            count = count.saturating_add(1);
        }
        if end > cliff_at {
            count = count.saturating_add(1);
        }
        count
    }

    /// Appends one corner, enforcing [`MAX_CHECKPOINTS`].
    ///
    /// The cap is not reachable from the start/cliff/end shape; this guard
    /// exists so a future schedule type that pushes more corners fails loudly
    /// instead of growing the returned vector without bound.
    pub(crate) fn try_push_checkpoint(
        &self,
        points: &mut Vec<Checkpoint>,
        at: u64,
    ) -> Result<(), Error> {
        if points.len() >= MAX_CHECKPOINTS {
            return Err(Error::VestingTooManyCheckpoints);
        }
        points.push_back(self.checkpoint(at)?);
        Ok(())
    }

    fn checkpoint(&self, at: u64) -> Result<Checkpoint, Error> {
        Ok(Checkpoint {
            at,
            vested: self.planned_vested(at)?,
        })
    }

    /// Vested but not yet claimed, as of `at`.
    ///
    /// Saturates at zero. A past `at` can show `claimed` above what had
    /// vested then -- claims are taken from the vested amount at claim time,
    /// so looking further back sees the later claim against the smaller
    /// earlier figure -- and the honest forecast for that instant is "nothing
    /// further was claimable", not a negative amount and not `Underflow`.
    /// Callers forecasting the past should read the zero; `claim` itself is
    /// unaffected because it evaluates at the current ledger time, where
    /// `claimed` cannot exceed `vested`.
    pub fn claimable_at(&self, at: u64) -> Result<i128, Error> {
        let vested = self.vested_amount(at)?;
        if self.claimed >= vested {
            return Ok(0);
        }
        // `claimed < vested` here, so the subtraction cannot underflow.
        math::sub(vested, self.claimed)
    }

    /// What the contract still holds for this grant.
    pub fn remaining(&self) -> Result<i128, Error> {
        math::sub(math::sub(self.total, self.claimed)?, self.returned)
    }

    /// Whether the grant has been revoked.
    ///
    /// The lifecycle is binary and one-way, so it is modelled by the
    /// `revoked_at` timestamp (which vesting math needs anyway) rather than a
    /// `State` enum like escrow's. See "Lifecycle modeling" in SPEC.md.
    pub fn is_revoked(&self) -> bool {
        self.revoked_at.is_some()
    }

    /// The absolute timestamp at which the cliff falls.
    pub fn cliff_at(&self) -> u64 {
        self.start.saturating_add(self.cliff)
    }

    /// The absolute timestamp at which the grant is fully vested.
    pub fn end_at(&self) -> u64 {
        self.start.saturating_add(self.duration)
    }

    /// Total not yet vested as of `at`, whether claimed or not.
    pub fn unvested(&self, at: u64) -> Result<i128, Error> {
        math::sub(self.total, self.vested_amount(at)?)
    }

    /// Percentage of total vested as of `at`, in basis points (0-10000).
    /// Rounds down using `math::mul_div`.
    ///
    /// Reports against the grant's original `total`, which is frozen at
    /// creation and never adjusted -- including after revocation. Revocation
    /// freezes the numerator ([`Self::vested_amount`] stops at `revoked_at`)
    /// but the unvested remainder went back to the grantor, so the percentage
    /// freezes below 10_000 and never reaches it unless the grant was fully
    /// vested at the revocation.
    pub fn percent_vested_bps(&self, at: u64) -> Result<i128, Error> {
        let vested = self.vested_amount(at)?;
        math::mul_div(vested, 10_000, self.total)
    }

    /// Next unlock timestamp after `at`, or `None` if nothing more will ever
    /// unlock.
    ///
    /// The next unlock is the first timestamp strictly after `at` at which
    /// [`Self::vested_amount`] increases. For a small total over a long
    /// duration many consecutive seconds vest the same integer amount, so
    /// `at + 1` is usually *not* an unlock; this returns the real step.
    ///
    /// Before the cliff the next unlock is the cliff timestamp. At or after
    /// [`Self::end_at`] the grant is fully vested, so there is none.
    ///
    /// A revoked grant has no future unlocks: vesting froze at `revoked_at`,
    /// so this returns `None` for every `at`, including timestamps before the
    /// revocation. [`Self::vested_amount`] still reports the frozen figure.
    pub fn next_unlock_at(&self, at: u64) -> Result<Option<u64>, Error> {
        if self.is_revoked() {
            return Ok(None);
        }
        let end = self.end_at();
        if at >= end {
            return Ok(None);
        }

        let cliff_at = self.cliff_at();
        if at < cliff_at {
            return Ok(Some(cliff_at));
        }

        // Linear between cliff and end: the first timestamp where the
        // integer vested amount steps up. `vested_amount < total` for
        // `at < end`, so a step exists and lands at or before `end`.
        let vested = self.vested_amount(at)?;
        let target = math::add(vested, 1)?;
        let duration = i128::from(self.duration);
        // Smallest elapsed with `total * elapsed / duration >= target`, i.e.
        // `elapsed >= target * duration / total` rounded up. `mul_div` floors,
        // so bump by one second when that lands short of `target`.
        let mut next_elapsed = math::mul_div(target, duration, self.total)?;
        if math::mul_div(self.total, next_elapsed, duration)? < target {
            next_elapsed = math::add(next_elapsed, 1)?;
        }
        let offset = u64::try_from(next_elapsed).map_err(|_| Error::Overflow)?;
        Ok(Some(self.start.saturating_add(offset)))
    }
}
