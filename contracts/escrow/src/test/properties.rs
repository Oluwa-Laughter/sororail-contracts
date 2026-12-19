//! State-transition property tests (#589).
//!
//! Random call sequences over the eight entry points that change escrow state,
//! valid or not. After every call:
//!
//! - a terminal state (`Released`, `Refunded`, `Resolved`) never changes, and no
//!   balance moves once it is reached;
//! - tokens are conserved across the contract and the four parties, and the
//!   contract holds exactly `amount` while `Funded` or `Disputed` and nothing
//!   otherwise.

use super::*;

const DISPUTE_TIMEOUT: u64 = 500;
const FEE_BPS: u32 = 1_000;

/// One step of a random call sequence. Invalid calls are included on purpose:
/// a rejected call must leave every invariant intact just as a valid one does.
#[derive(Clone, Copy, Debug)]
enum Op {
    Advance(u64),
    Fund,
    Cancel,
    Release(usize),
    Refund(usize),
    Dispute(usize),
    ResolveTimeout(usize),
    Resolve(u32),
    ExtendDeadline(u64),
}

/// An arbiter-backed escrow with a dispute timeout and a non-zero arbiter fee.
/// Index 0 is the depositor, 1 the beneficiary, 2 the arbiter, 3 an outsider.
struct Harness<'a> {
    env: Env,
    client: EscrowContractClient<'a>,
    token: TokenClient<'a>,
    parties: [Address; 4],
    minted: i128,
}

impl Harness<'_> {
    fn new(amount: i128) -> Self {
        let minted = amount * 10;
        let te = TestEnv::at(START_TS);
        let (token, depositor) = te.make_token(minted);
        let token_address = token.address.clone();
        let beneficiary = te.make_address();
        let arbiter = te.make_address();
        let outsider = te.make_address();
        let env = te.env().clone();

        let contract_id = env.register(EscrowContract, ());
        let client = EscrowContractClient::new(&env, &contract_id);
        client.init(
            &depositor,
            &beneficiary,
            &Some(arbiter.clone()),
            &token_address,
            &amount,
            &DEADLINE,
            &Some(DISPUTE_TIMEOUT),
            &None,
            &FEE_BPS,
        );

        Harness {
            token: TokenClient::new(&env, &token_address),
            env,
            client,
            parties: [depositor, beneficiary, arbiter, outsider],
            minted,
        }
    }

    /// Contract balance first, then the parties in declaration order.
    fn balances(&self) -> Vec<i128> {
        let mut out = vec![self.token.balance(&self.client.address)];
        out.extend(self.parties.iter().map(|who| self.token.balance(who)));
        out
    }

    /// Applies one operation. Errors are discarded: the invariants are checked
    /// against the state the contract actually reached.
    fn apply(&self, op: Op) {
        let c = &self.client;
        let p = &self.parties;
        match op {
            Op::Advance(secs) => self
                .env
                .ledger()
                .with_mut(|l| l.timestamp = l.timestamp.saturating_add(secs)),
            Op::Fund => {
                let _ = c.try_fund();
            }
            Op::Cancel => {
                let _ = c.try_cancel();
            }
            Op::Release(i) => {
                let _ = c.try_release(&p[i]);
            }
            Op::Refund(i) => {
                let _ = c.try_refund(&p[i]);
            }
            Op::Dispute(i) => {
                let _ = c.try_dispute(&p[i]);
            }
            Op::ResolveTimeout(i) => {
                let _ = c.try_resolve_timeout(&p[i]);
            }
            Op::Resolve(bps) => {
                let _ = c.try_resolve(&bps);
            }
            Op::ExtendDeadline(extra) => {
                let _ = c.try_extend_deadline(&DEADLINE.saturating_add(extra));
            }
        }
    }
}

mod state_transition_properties {
    use proptest::prelude::*;

    use super::*;

    fn op_strategy() -> impl Strategy<Value = Op> {
        prop_oneof![
            (1u64..=3_000).prop_map(Op::Advance),
            Just(Op::Fund),
            Just(Op::Cancel),
            (0usize..4).prop_map(Op::Release),
            (0usize..4).prop_map(Op::Refund),
            (0usize..4).prop_map(Op::Dispute),
            (0usize..4).prop_map(Op::ResolveTimeout),
            (0u32..=10_001).prop_map(Op::Resolve),
            (0u64..=20_000).prop_map(Op::ExtendDeadline),
        ]
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(64))]

        /// Terminal states are final, and every call, valid or not, conserves
        /// the minted supply and keeps the contract's holdings in line with the
        /// lifecycle state.
        #[test]
        fn terminal_states_are_final_and_tokens_are_conserved(
            amount in 1i128..=1_000_000,
            ops in proptest::collection::vec(op_strategy(), 1..=32),
        ) {
            let h = Harness::new(amount);
            for op in ops {
                let state_before = h.client.state();
                let balances_before = h.balances();

                h.apply(op);

                let state_after = h.client.state();
                let balances_after = h.balances();

                if state_before.is_terminal() {
                    prop_assert_eq!(state_after, state_before, "terminal state changed on {:?}", op);
                    prop_assert_eq!(&balances_after, &balances_before, "balances moved after a terminal state on {:?}", op);
                }

                let total: i128 = balances_after.iter().sum();
                prop_assert_eq!(total, h.minted, "supply not conserved after {:?}", op);

                let held = if matches!(state_after, State::Funded | State::Disputed) {
                    amount
                } else {
                    0
                };
                prop_assert_eq!(
                    balances_after[0],
                    held,
                    "contract holds the wrong amount in {:?} after {:?}",
                    state_after,
                    op
                );
            }
        }
    }
}
