use super::*;

use soroban_sdk::testutils::{Address as _, Events as _};

use crate::events::Increased;

// increase

// --------------------------------------------------------------- increase

/// Before the cliff nothing is vested, so a raise only grows the future
/// curve: `total` rises, `claimable` stays zero, and the cliff unlock scales
/// with the new total.
#[test]
fn increase_before_the_cliff_only_grows_the_future_curve() {
    let f = Fixture::new(true);
    f.at(START + 50);
    assert_eq!(f.client.claimable(), 0);

    f.client.increase(&TOTAL);
    let grant = f.client.get();
    assert_eq!(grant.total, 2 * TOTAL);
    assert_eq!(f.client.claimable(), 0);
    assert_eq!(
        f.client.vested_amount(&(START + CLIFF)),
        2 * (TOTAL / 10),
        "cliff unlock must scale with the raised total"
    );
    f.assert_conserved();
}

/// Mid-schedule the raise scales the still-unclaimed vested portion. Amounts
/// already claimed are absolute and do not move.
#[test]
fn increase_mid_schedule_grows_claimable_and_keeps_claimed() {
    let f = Fixture::new(true);
    f.at(START + 500);
    let claimed = f.client.claim();
    assert_eq!(claimed, TOTAL / 2);

    f.client.increase(&TOTAL);
    let grant = f.client.get();
    assert_eq!(grant.total, 2 * TOTAL);
    assert_eq!(grant.claimed, claimed, "already-claimed amounts are absolute");
    assert_eq!(
        f.client.claimable(),
        TOTAL / 2,
        "vested at the midpoint of the raised total, minus what was claimed"
    );
    f.assert_conserved();

    let extra = f.client.claim();
    assert_eq!(extra, TOTAL / 2);
    f.assert_conserved();
}

/// After the end the schedule is fully vested, so a raise is vested
/// immediately and becomes claimable at once.
#[test]
fn increase_after_the_end_vests_immediately() {
    let f = Fixture::new(true);
    f.at(START + DURATION + 1);
    assert_eq!(f.client.claimable(), TOTAL);

    f.client.increase(&TOTAL);
    let grant = f.client.get();
    assert_eq!(grant.total, 2 * TOTAL);
    assert_eq!(f.client.claimable(), 2 * TOTAL);
    f.assert_conserved();

    assert_eq!(f.client.claim(), 2 * TOTAL);
    assert_eq!(f.client.remaining(), 0);
    f.assert_conserved();
}

/// The schedule spans are untouched by a raise -- only `total` moves.
#[test]
fn increase_keeps_the_schedule_spans_unchanged() {
    let f = Fixture::new(true);
    let before = f.client.get();
    f.at(START + 500);
    f.client.increase(&TOTAL);
    let after = f.client.get();
    assert_eq!(after.start, before.start);
    assert_eq!(after.cliff, before.cliff);
    assert_eq!(after.duration, before.duration);
    assert_eq!(after.total, before.total + TOTAL);
}

/// A revoked grant is frozen: its unvested remainder has already been
/// returned, so there is no curve left to raise.
#[test]
fn increase_is_rejected_on_a_revoked_grant() {
    let f = Fixture::new(true);
    f.at(START + 500);
    f.client.revoke();

    assert_eq!(
        f.client.try_increase(&TOTAL),
        Err(Ok(Error::VestingRevoked))
    );
    assert_eq!(f.client.get().total, TOTAL);
    f.assert_conserved();
}

#[test]
fn increase_requires_the_grantors_authorization() {
    let f = Fixture::new(true);
    f.at(START + 500);
    f.env.set_auths(&[]);
    assert!(f.client.try_increase(&TOTAL).is_err());
}

#[test]
fn increase_rejects_zero_and_negative_amounts() {
    let f = Fixture::new(true);
    assert_eq!(
        f.client.try_increase(&0),
        Err(Ok(Error::InvalidAmount))
    );
    assert_eq!(
        f.client.try_increase(&-1),
        Err(Ok(Error::InvalidAmount))
    );
}

#[test]
fn increase_emits_the_increased_event() {
    let f = Fixture::new(true);
    f.at(START + 500);
    f.client.increase(&TOTAL);

    let expected = Increased {
        grantor: f.grantor.clone(),
        amount: TOTAL,
        new_total: 2 * TOTAL,
    };
    let all = f.env.events().all().filter_by_contract(&f.client.address);
    let events = all.events();
    let last = events.last().expect("no events emitted");
    assert_eq!(last, &expected.to_xdr(&f.env, &f.client.address));
}
