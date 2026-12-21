//! Claim partial payout tests (#749).

extern crate std;

use soroban_sdk::{
    testutils::{Address as _, Events as _, Ledger},
    token::{Client as TokenClient, StellarAssetClient},
    Address, BytesN, Env, Symbol, TryFromVal,
};

use crate::{ClaimStatus, Error, InsurancePool, InsurancePoolClient, PolicyStatus, YEAR_SECONDS};

const CAPITAL: i128 = 500_000;
const COVERAGE: i128 = 1_000_000;

struct Setup<'a> {
    env: Env,
    pool: InsurancePoolClient<'a>,
    token: TokenClient<'a>,
    admin: Address,
    holder: Address,
}

fn setup<'a>() -> Setup<'a> {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|l| l.timestamp = 1_000);

    let admin = Address::generate(&env);
    let holder = Address::generate(&env);
    let token_id = env
        .register_stellar_asset_contract_v2(Address::generate(&env))
        .address();
    let sac = StellarAssetClient::new(&env, &token_id);
    sac.mint(&admin, &10_000_000);
    sac.mint(&holder, &10_000_000);

    let oracle = Address::generate(&env);
    let pool = InsurancePoolClient::new(&env, &env.register(InsurancePool, ()));
    pool.initialize(&admin, &token_id, &oracle, &200, &5_000);
    pool.deposit_capital(&admin, &CAPITAL);

    Setup {
        token: TokenClient::new(&env, &token_id),
        pool,
        admin,
        holder,
        env,
    }
}

/// Buy a policy and file a claim on it; returns `(policy_id, claim_id)`.
fn file_claim(s: &Setup, amount: i128) -> (u64, u64) {
    let policy_id = s.pool.buy_policy(&s.holder, &COVERAGE, &YEAR_SECONDS);
    let incident = BytesN::from_array(&s.env, &[7; 32]);
    let claim_id = s.pool.file_claim(&s.holder, &policy_id, &amount, &incident);
    (policy_id, claim_id)
}

fn emitted(env: &Env, name: &str) -> bool {
    let expected = Symbol::new(env, name);
    env.events().all().iter().any(|(_, topics, _)| {
        topics
            .get(0)
            .and_then(|t| Symbol::try_from_val(env, &t).ok())
            .map_or(false, |s| s == expected)
    })
}

#[test]
fn set_partial_payout_succeeds_for_admin() {
    let s = setup();
    let (_, claim_id) = file_claim(&s, 100_000);

    let payout = s.pool.set_partial_payout(&s.admin, &claim_id, &4_000);
    assert!(emitted(&s.env, "partial_payout_set"));
    assert_eq!(payout.claim_id, claim_id);
    assert_eq!(payout.payout_bps, 4_000);
    assert_eq!(payout.amount, 40_000);
    assert!(!payout.executed);
    assert_eq!(s.pool.partial_payout(&claim_id), payout);

    // Can be replaced until executed.
    let payout = s.pool.set_partial_payout(&s.admin, &claim_id, &2_500);
    assert_eq!(payout.amount, 25_000);
}

#[test]
fn unauthorized_callers_rejected() {
    let s = setup();
    let (_, claim_id) = file_claim(&s, 100_000);
    let intruder = Address::generate(&s.env);

    assert_eq!(
        s.pool.try_set_partial_payout(&s.holder, &claim_id, &4_000),
        Err(Ok(Error::Unauthorized))
    );
    s.pool.set_partial_payout(&s.admin, &claim_id, &4_000);
    assert_eq!(
        s.pool.try_execute_partial_payout(&intruder, &claim_id),
        Err(Ok(Error::Unauthorized))
    );
}

#[test]
fn execute_partial_payout_pays_holder_and_settles_claim() {
    let s = setup();
    let (policy_id, claim_id) = file_claim(&s, 100_000);
    s.pool.set_partial_payout(&s.admin, &claim_id, &4_000);

    let before = s.token.balance(&s.holder);
    let stats_before = s.pool.stats();
    let payout = s.pool.execute_partial_payout(&s.holder, &claim_id);
    assert!(emitted(&s.env, "partial_payout_executed"));

    assert!(payout.executed);
    assert_eq!(payout.executed_at, Some(1_000));
    assert_eq!(s.token.balance(&s.holder), before + 40_000);

    let stats = s.pool.stats();
    assert_eq!(stats.balance, stats_before.balance - 40_000);
    assert_eq!(stats.total_payouts, 40_000);
    assert_eq!(stats.active_coverage, 0);
    assert_eq!(s.pool.claim(&claim_id).status, ClaimStatus::Paid);
    assert_eq!(s.pool.policy(&policy_id).status, PolicyStatus::Claimed);

    // Executing twice is refused, as is changing a paid payout.
    assert_eq!(
        s.pool.try_execute_partial_payout(&s.admin, &claim_id),
        Err(Ok(Error::PayoutAlreadyExecuted))
    );
    assert_eq!(
        s.pool.try_set_partial_payout(&s.admin, &claim_id, &1_000),
        Err(Ok(Error::ClaimAlreadyResolved))
    );
}

#[test]
fn invalid_inputs_rejected() {
    let s = setup();
    let (_, claim_id) = file_claim(&s, 100_000);

    assert_eq!(
        s.pool.try_set_partial_payout(&s.admin, &claim_id, &0),
        Err(Ok(Error::InvalidParameters))
    );
    assert_eq!(
        s.pool.try_set_partial_payout(&s.admin, &claim_id, &10_000),
        Err(Ok(Error::InvalidParameters))
    );
    assert_eq!(
        s.pool.try_set_partial_payout(&s.admin, &99, &4_000),
        Err(Ok(Error::ClaimNotFound))
    );
    assert_eq!(
        s.pool.try_execute_partial_payout(&s.admin, &claim_id),
        Err(Ok(Error::PayoutNotFound))
    );
    assert_eq!(
        s.pool.try_partial_payout(&claim_id),
        Err(Ok(Error::PayoutNotFound))
    );
}

#[test]
fn share_rounding_to_zero_rejected() {
    let s = setup();
    let (_, claim_id) = file_claim(&s, 1);
    assert_eq!(
        s.pool.try_set_partial_payout(&s.admin, &claim_id, &5_000),
        Err(Ok(Error::InvalidAmount))
    );
}
