use super::*;

// issue #404: unvested and percent_vested_bps views

// ------------------------------------------------------- issue #404: unvested and percent_vested_bps views

#[test]
fn unvested_before_cliff() {
    let env = Env::default();
    let g = bare(&env, CLIFF, DURATION);
    let unvested = g.unvested(START + CLIFF - 1).expect("unvested before cliff");
    assert_eq!(unvested, TOTAL);
}

#[test]
fn unvested_at_cliff() {
    let env = Env::default();
    let g = bare(&env, CLIFF, DURATION);
    let vested = g.vested_amount(START + CLIFF).expect("vested at cliff");
    let unvested = g.unvested(START + CLIFF).expect("unvested at cliff");
    assert_eq!(vested + unvested, TOTAL);
}

#[test]
fn unvested_after_end() {
    let env = Env::default();
    let g = bare(&env, CLIFF, DURATION);
    let unvested = g.unvested(START + DURATION + 1).expect("unvested after end");
    assert_eq!(unvested, 0);
}

#[test]
fn unvested_via_contract_view() {
    let f = Fixture::new(true);
    f.at(START + 500);
    let vested = f.client.vested_amount(&(START + 500));
    let unvested = f.client.unvested(&(START + 500));
    assert_eq!(vested + unvested, TOTAL);
}

#[test]
fn percent_vested_bps_zero_before_cliff() {
    let env = Env::default();
    let g = bare(&env, CLIFF, DURATION);
    let percent = g.percent_vested_bps(START + CLIFF - 1).expect("percent before cliff");
    assert_eq!(percent, 0);
}

#[test]
fn percent_vested_bps_full_after_end() {
    let env = Env::default();
    let g = bare(&env, CLIFF, DURATION);
    let percent = g.percent_vested_bps(START + DURATION + 1).expect("percent after end");
    assert_eq!(percent, 10_000);
}

#[test]
fn percent_vested_bps_monotonic() {
    let env = Env::default();
    let g = bare(&env, CLIFF, DURATION);
    let mut prev = 0;
    for step in 0..=(DURATION + 1) {
        let percent = g
            .percent_vested_bps(START + step)
            .expect("percent at every step");
        assert!(percent >= prev, "percent_vested_bps must be monotonic");
        prev = percent;
    }
}

#[test]
fn percent_vested_bps_at_mid_schedule() {
    let env = Env::default();
    let g = bare(&env, CLIFF, DURATION);
    let percent = g.percent_vested_bps(START + CLIFF + (DURATION - CLIFF) / 2)
        .expect("percent at midpoint");
    assert!(percent > 0 && percent < 10_000, "percent should be between cliff and end");
}

#[test]
fn percent_vested_bps_via_contract_view() {
    let f = Fixture::new(true);
    f.at(START + 500);
    let percent = f.client.percent_vested_bps(&(START + 500));
    assert!(percent > 0 && percent <= 10_000, "percent should be in [0, 10000]");
}

// issue #405: next_unlock_at view

// ------------------------------------------------------- issue #405: next_unlock_at view

#[test]
fn next_unlock_at_before_cliff_returns_cliff() {
    let env = Env::default();
    let g = bare(&env, CLIFF, DURATION);
    let next = g.next_unlock_at(START).expect("next_unlock_at before cliff");
    assert_eq!(next, Some(START + CLIFF));
}

#[test]
fn next_unlock_at_at_cliff_returns_next_time() {
    let env = Env::default();
    let g = bare(&env, CLIFF, DURATION);
    let next = g.next_unlock_at(START + CLIFF).expect("next_unlock_at at cliff");
    // Between cliff and end, return at + 1 as a poll hint
    assert_eq!(next, Some(START + CLIFF + 1));
}

#[test]
fn next_unlock_at_between_cliff_and_end_returns_next_time() {
    let env = Env::default();
    let g = bare(&env, CLIFF, DURATION);
    let mid = START + CLIFF + (DURATION - CLIFF) / 2;
    let next = g.next_unlock_at(mid).expect("next_unlock_at between cliff and end");
    assert_eq!(next, Some(mid + 1));
}

#[test]
fn next_unlock_at_after_end_returns_none() {
    let env = Env::default();
    let g = bare(&env, CLIFF, DURATION);
    let next = g.next_unlock_at(START + DURATION + 1);
    assert_eq!(next, None);
}

#[test]
fn next_unlock_at_at_end_returns_none() {
    let env = Env::default();
    let g = bare(&env, CLIFF, DURATION);
    let next = g.next_unlock_at(START + DURATION);
    assert_eq!(next, None);
}

#[test]
fn next_unlock_at_via_contract_view() {
    let f = Fixture::new(true);
    f.at(START + 100);
    let next = f.client.next_unlock_at(&(START + 100));
    assert!(next.is_some());
}

#[test]
fn next_unlock_at_cliffless_schedule() {
    let env = Env::default();
    let g = bare(&env, 0, DURATION);
    // No cliff, so immediately returns at + 1
    let next = g.next_unlock_at(START).expect("next_unlock_at with no cliff");
    assert_eq!(next, Some(START + 1));
}

#[test]
fn next_unlock_at_cliff_equals_duration() {
    let env = Env::default();
    let g = bare(&env, DURATION, DURATION);
    // Cliff equals duration, so only one unlock at cliff/end
    let next = g.next_unlock_at(START).expect("next_unlock_at before all-or-nothing unlock");
    assert_eq!(next, Some(START + DURATION));
}

#[test]
fn parties_and_revocation_views_are_read_only() {
    let f = Fixture::new(true);
    let before = f.env.as_contract(&f.client.address, || f.env.storage().instance().get_ttl());
    assert_eq!(f.client.parties().to_array(), [f.grantor.clone(), f.beneficiary.clone()]);
    assert!(!f.client.is_revoked());
    let after = f.env.as_contract(&f.client.address, || f.env.storage().instance().get_ttl());
    assert_eq!(after, before);
}


// issue #562: claimable_at forecast view

// ------------------------------------------------------- issue #562: claimable_at forecast view

#[test]
fn claimable_at_matches_claimable_at_the_current_time() {
    let f = Fixture::new(true);
    f.at(START + 500);
    assert_eq!(f.client.claimable_at(&START), 0);
    assert_eq!(
        f.client.claimable_at(&(START + 500)),
        f.client.claimable()
    );
}

#[test]
fn claimable_at_before_the_cliff_is_zero() {
    let f = Fixture::new(true);
    assert_eq!(f.client.claimable_at(&(START + CLIFF - 1)), 0);
}

#[test]
fn claimable_at_after_the_end_is_total_minus_claimed() {
    let f = Fixture::new(true);
    f.at(START + 500);
    let claimed = f.client.claim();
    assert_eq!(
        f.client.claimable_at(&(START + DURATION + 1)),
        TOTAL - claimed
    );
}

/// A past timestamp can sit before the claim that already happened, so
/// `claimed` exceeds what had vested then. The forecast saturates at zero
/// instead of returning a negative figure or an error.
#[test]
fn claimable_at_saturates_at_zero_when_claimed_exceeds_vested_at_a_past_timestamp() {
    let f = Fixture::new(true);
    f.at(START + 500);
    let claimed = f.client.claim();
    assert_eq!(claimed, TOTAL / 2);

    // At the cliff only TOTAL/10 had vested -- less than what was later claimed.
    assert_eq!(f.client.claimable_at(&(START + CLIFF)), 0);
    assert_eq!(f.client.claimable_at(&(START + CLIFF - 1)), 0);
    // And the Grant helper agrees, including the plain Ok(0) shape.
    let g = f.client.get();
    assert_eq!(g.claimable_at(START + CLIFF), Ok(0));
    assert!(g.claimable_at(START + CLIFF).expect("saturates") >= 0);
}
