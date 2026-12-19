use super::*;

use soroban_sdk::{
    testutils::{Address as _, Events as _, MockAuth, MockAuthInvoke},
    xdr::{ScErrorCode, ScErrorType},
};

use crate::events::BeneficiaryTransferred;

// transfer_beneficiary

// -------------------------------------------------- transfer_beneficiary

/// Claims after a transfer pay the new beneficiary, and the old one gets
/// nothing further.
#[test]
fn claims_after_a_transfer_pay_the_new_beneficiary() {
    let f = Fixture::new(true);
    let new_beneficiary = Address::generate(&f.env);
    f.at(START + 300);
    f.client.transfer_beneficiary(&new_beneficiary);

    f.at(START + 600);
    assert_eq!(f.client.claim(), TOTAL * 6 / 10);
    assert_eq!(f.token.balance(&new_beneficiary), TOTAL * 6 / 10);
    assert_eq!(f.token.balance(&f.beneficiary), 0);
    f.assert_conserved();
}

/// Transferring changes only the beneficiary. `claimed`, the schedule and the
/// rest of the record stay as they were, and vesting carries on unaffected.
#[test]
fn transfer_changes_only_the_beneficiary_and_keeps_claimed() {
    let f = Fixture::new(true);
    f.at(START + 300);
    f.client.claim();
    let before = f.client.get();
    assert_eq!(before.claimed, TOTAL * 3 / 10);

    let new_beneficiary = Address::generate(&f.env);
    f.client.transfer_beneficiary(&new_beneficiary);

    let mut expected = before;
    expected.beneficiary = new_beneficiary;
    assert_eq!(f.client.get(), expected);
    assert_eq!(f.client.claimable(), 0);
    f.assert_conserved();
}

#[test]
fn transfer_emits_the_beneficiary_transferred_event() {
    let f = Fixture::new(true);
    let new_beneficiary = Address::generate(&f.env);
    f.client.transfer_beneficiary(&new_beneficiary);

    let all = f.env.events().all();
    let events = all.events();
    let last = events.last().expect("no events emitted");
    let expected = BeneficiaryTransferred {
        from: f.beneficiary.clone(),
        to: new_beneficiary,
    };
    assert_eq!(last, &expected.to_xdr(&f.env, &f.client.address));
}

/// A revoked grant cannot be transferred. The vested portion stays with the
/// beneficiary who was already entitled to it, and they can still claim it.
#[test]
fn transfer_is_rejected_on_a_revoked_grant() {
    let f = Fixture::new(true);
    f.at(START + 300);
    f.client.revoke();

    let new_beneficiary = Address::generate(&f.env);
    assert_eq!(
        f.client.try_transfer_beneficiary(&new_beneficiary),
        Err(Ok(Error::VestingRevoked))
    );
    assert_eq!(f.client.get().beneficiary, f.beneficiary);

    f.at(START + 900);
    assert_eq!(f.client.claim(), TOTAL * 3 / 10);
    assert_eq!(f.token.balance(&f.beneficiary), TOTAL * 3 / 10);
    f.assert_conserved();
}

/// The new beneficiary must differ from the current beneficiary and from the
/// grantor. A rejected transfer changes nothing.
#[test]
fn transfer_rejects_the_current_beneficiary_and_the_grantor() {
    let f = Fixture::new(true);
    assert_eq!(
        f.client.try_transfer_beneficiary(&f.beneficiary),
        Err(Ok(Error::IdenticalParties))
    );
    assert_eq!(
        f.client.try_transfer_beneficiary(&f.grantor),
        Err(Ok(Error::IdenticalParties))
    );
    assert_eq!(f.client.get().beneficiary, f.beneficiary);
}

// transfer_beneficiary followed by revoke

// ------------------------- transfer_beneficiary followed by revoke

/// Transfer, then revoke: the new beneficiary claims the vested portion, the
/// grantor reclaims the unvested remainder, and the old beneficiary cannot
/// claim. Balances and auths are both asserted.
#[test]
fn revoke_after_a_transfer_pays_the_new_beneficiary_and_locks_out_the_old_one() {
    let f = Fixture::new(true);
    let new_beneficiary = Address::generate(&f.env);
    let old_beneficiary = f.beneficiary.clone();

    f.at(START + 300);
    f.client.transfer_beneficiary(&new_beneficiary);
    assert_eq!(f.client.get().beneficiary, new_beneficiary);

    // 60% has vested by now: revoke freezes there and returns the 40%
    // unvested to the grantor.
    f.at(START + 600);
    let grantor_before = f.token.balance(&f.grantor);
    assert_eq!(f.client.revoke(), TOTAL * 4 / 10);
    assert_eq!(f.token.balance(&f.grantor), grantor_before + TOTAL * 4 / 10);

    // The old beneficiary is no longer the beneficiary: authorizing only as
    // them cannot satisfy `claim`, which requires the current beneficiary.
    f.env.mock_auths(&[MockAuth {
        address: old_beneficiary.clone(),
        invoke: &MockAuthInvoke {
            contract: &f.client.address,
            fn_name: "claim",
            args: ().into_val(&f.env),
            sub_invokes: &[],
        },
    }]);
    assert_eq!(
        f.env.try_invoke_contract::<i128, soroban_sdk::Error>(
            &f.client.address,
            &Symbol::new(&f.env, "claim"),
            vec![&f.env],
        ),
        Err(Ok(soroban_sdk::Error::from_type_and_code(
            ScErrorType::Context,
            ScErrorCode::InvalidAction,
        )))
    );
    assert_eq!(f.token.balance(&old_beneficiary), 0);
    assert_eq!(f.token.balance(&new_beneficiary), 0);

    // The new beneficiary claims the vested 60%.
    f.env.mock_all_auths();
    assert_eq!(f.client.claim(), TOTAL * 6 / 10);
    assert_eq!(f.token.balance(&new_beneficiary), TOTAL * 6 / 10);
    assert_eq!(f.token.balance(&old_beneficiary), 0);
    assert_eq!(f.held(), 0);
    f.assert_conserved();

    // Nothing is left for anyone, least of all the old beneficiary.
    assert_eq!(f.client.try_claim(), Err(Ok(Error::VestingNothingToClaim)));
    assert_eq!(f.token.balance(&old_beneficiary), 0);
    f.assert_conserved();
}
