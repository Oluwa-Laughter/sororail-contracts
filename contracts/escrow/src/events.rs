//! Escrow events.
//!
//! Typed `#[contractevent]` structs following the org convention documented in
//! `sororail_common::events`: fixed topics `[contract, action]`, then the
//! attributed address as the single `#[topic]` field, with amounts as data.

use soroban_sdk::{contractevent, Address, BytesN};

/// `init` succeeded. The escrow is configured but not yet funded.
#[contractevent(topics = ["escrow", "created"])]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Created {
    #[topic]
    pub depositor: Address,
    pub beneficiary: Address,
    pub token: Address,
    pub amount: i128,
    pub deadline: u64,
    /// Arbiter fee in basis points, applied when a dispute is resolved.
    pub arbiter_fee_bps: u32,
    /// Seconds after `disputed_at` before `resolve_timeout` may refund the
    /// depositor, or `None` when no timeout was configured.
    pub dispute_timeout: Option<u64>,
    pub reference: Option<BytesN<32>>,
}

/// Funds have been pulled from the depositor into the contract.
#[contractevent(topics = ["escrow", "funded"])]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Funded {
    #[topic]
    pub depositor: Address,
    pub amount: i128,
    pub reference: Option<BytesN<32>>,
}

/// Paid out to the beneficiary.
#[contractevent(topics = ["escrow", "released"])]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Released {
    #[topic]
    pub beneficiary: Address,
    pub amount: i128,
    /// The depositor or the arbiter.
    pub released_by: Address,
}

/// Returned to the depositor.
#[contractevent(topics = ["escrow", "refunded"])]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Refunded {
    #[topic]
    pub depositor: Address,
    pub amount: i128,
    /// The depositor (after the deadline) or the arbiter (at any time).
    pub refunded_by: Address,
}

/// A party froze the escrow pending an arbiter decision.
///
/// `disputed_at` is the ledger timestamp of this dispute. When a timeout is
/// configured, `resolve_timeout` opens at `disputed_at + dispute_timeout`.
#[contractevent(topics = ["escrow", "disputed"])]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Disputed {
    #[topic]
    pub raised_by: Address,
    pub disputed_at: u64,
}

/// The arbiter split the funds between the parties.
///
/// `split_bps` is the beneficiary's share: `0` is a full win for the depositor,
/// `10000` is a full win for the beneficiary, and values in between are a
/// genuine split. There is no separate event for a full win — indexers should
/// treat the boundary values as the full-win cases of this same event.
#[contractevent(topics = ["escrow", "resolved"])]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Resolved {
    #[topic]
    pub arbiter: Address,
    pub fee: i128,
    /// Share paid to the beneficiary, in basis points (`0`..=`10000`).
    pub split_bps: u32,
    pub to_beneficiary: i128,
    pub to_depositor: i128,
}

/// The depositor cancelled a Created escrow before funding it.
#[contractevent(topics = ["escrow", "cancelled"])]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Cancelled {
    #[topic]
    pub depositor: Address,
}

/// The depositor and beneficiary agreed to move a funded escrow's deadline later.
#[contractevent(topics = ["escrow", "deadline_extended"])]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DeadlineExtended {
    #[topic]
    pub depositor: Address,
    pub beneficiary: Address,
    /// The deadline before the extension.
    pub old_deadline: u64,
    /// The deadline after the extension. Always strictly later than `old_deadline`.
    pub new_deadline: u64,
}
