//! Fuzz target for `Grant::vested_amount` (#608).
//!
//! Vesting arithmetic had no fuzz coverage. This target drives
//! `Grant::vested_amount` with arbitrary inputs and asserts:
//!
//! - **No panic**: every input returns `Ok` or a documented `Error`.
//! - **Monotonicity**: `vested_amount(t2) >= vested_amount(t1)` whenever
//!   `t2 >= t1` (vesting never decreases over time).
//! - **Ceiling**: a successful result never exceeds `total`.
#![no_main]

use libfuzzer_sys::fuzz_target;
use sororail_common::{math, Error};

/// Minimal stand-in for `Grant` — mirrors the fields `vested_amount` reads.
/// We reproduce the logic here rather than depending on the vesting crate
/// (which pulls in `soroban_sdk` and cannot build in a no-std fuzz target).
struct Grant {
    total: i128,
    start: u64,
    cliff: u64,
    duration: u64,
    revoked_at: Option<u64>,
}

impl Grant {
    fn vested_amount(&self, at: u64) -> Result<i128, Error> {
        let effective = match self.revoked_at {
            Some(revoked) => at.min(revoked),
            None => at,
        };
        self.planned_vested(effective)
    }

    fn planned_vested(&self, at: u64) -> Result<i128, Error> {
        let cliff_at = self.start.saturating_add(self.cliff);
        if at < cliff_at {
            return Ok(0);
        }
        let end = self.start.saturating_add(self.duration);
        if at >= end {
            return Ok(self.total);
        }
        // duration > 0 is guaranteed by the branch above (at < end <= start +
        // duration, and at >= cliff_at >= start, so end > start, meaning
        // duration > 0).
        let elapsed = math::sub(i128::from(at), i128::from(self.start))?;
        math::mul_div(self.total, elapsed, i128::from(self.duration))
    }
}

fuzz_target!(|data: (i128, u64, u64, u64, bool, u64, u64)| {
    let (total, start, cliff, duration, revocable, revoked_raw, t1) = data;

    // Build a grant. `duration == 0` is intentionally left in: planned_vested
    // returns `total` via the `at >= end` branch when duration is 0 (since
    // `start.saturating_add(0) == start <= cliff_at`), so it is a valid input.
    let revoked_at = if revocable {
        Some(revoked_raw)
    } else {
        None
    };
    let grant = Grant {
        total,
        start,
        cliff,
        duration,
        revoked_at,
    };

    // --- no panic / documented errors only ---
    let r1 = grant.vested_amount(t1);
    match &r1 {
        Ok(_) | Err(Error::Overflow) | Err(Error::Underflow) | Err(Error::DivisionByZero) => {}
        Err(other) => panic!("vested_amount({t1}) returned unexpected error {other:?}"),
    }

    // --- ceiling: Ok result must not exceed total ---
    if let Ok(v) = r1 {
        assert!(
            v <= grant.total,
            "vested_amount({t1}) = {v} exceeds total {}",
            grant.total,
        );
    }

    // --- monotonicity: vested_amount(t2) >= vested_amount(t1) for t2 >= t1 ---
    let t2 = t1.saturating_add(1);
    if let (Ok(v1), Ok(v2)) = (grant.vested_amount(t1), grant.vested_amount(t2)) {
        assert!(
            v2 >= v1,
            "monotonicity violated: vested_amount({t2}) = {v2} < vested_amount({t1}) = {v1}",
        );
    }
});
