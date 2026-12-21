//! Pool solvency check tests (#751).

extern crate std;

use soroban_sdk::{
    testutils::{Address as _, Events as _, Ledger},
    token::StellarAssetClient,
    Address, Env, Symbol, TryFromVal,
};

use crate::{Error, InsurancePool, InsurancePoolClient, YEAR_SECONDS};

const CAPITAL: i128 = 500_000;
const COVERAGE: i128 = 1_000_000;

struct Setup<'a> {
    env: Env,
    pool: InsurancePoolClient<'a>,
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
    // Pool must hold at least 50% of active coverage.
    pool.initialize(&admin, &token_id, &oracle, &200, &5_000);

    Setup {
        pool,
        admin,
        holder,
        env,
    }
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
fn compute_solvency_succeeds_for_admin() {
    let s = setup();
    s.pool.deposit_capital(&s.admin, &CAPITAL);
    s.pool.buy_policy(&s.holder, &COVERAGE, &YEAR_SECONDS);

    let snapshot = s.pool.compute_solvency(&s.admin);
    assert!(emitted(&s.env, "solvency_computed"));
    // 500_000 capital + 20_000 premium against 1_000_000 coverage.
    assert_eq!(snapshot.balance, 520_000);
    assert_eq!(snapshot.active_coverage, COVERAGE);
    assert_eq!(snapshot.coverage_ratio_bps, Some(5_200));
    assert_eq!(snapshot.min_coverage_ratio_bps, 5_000);
    assert!(snapshot.solvent);
    assert_eq!(snapshot.computed_at, 1_000);
    assert_eq!(s.pool.solvency(), snapshot);
}

#[test]
fn compute_solvency_with_no_coverage() {
    let s = setup();
    let snapshot = s.pool.compute_solvency(&s.admin);
    assert_eq!(snapshot.coverage_ratio_bps, None);
    assert!(snapshot.solvent);
}

#[test]
fn unauthorized_callers_rejected() {
    let s = setup();
    assert_eq!(
        s.pool.try_compute_solvency(&s.holder),
        Err(Ok(Error::Unauthorized))
    );
}

#[test]
fn assert_solvent_returns_live_state() {
    let s = setup();
    s.pool.deposit_capital(&s.admin, &CAPITAL);
    s.pool.compute_solvency(&s.admin);
    s.pool.buy_policy(&s.holder, &COVERAGE, &YEAR_SECONDS);

    let snapshot = s.pool.assert_solvent();
    assert!(emitted(&s.env, "solvency_asserted"));
    // Reflects the policy bought after the stored snapshot.
    assert_eq!(snapshot.active_coverage, COVERAGE);
    assert_eq!(snapshot.coverage_ratio_bps, Some(5_200));
    assert!(snapshot.solvent);
}

#[test]
fn assert_solvent_fails_when_pool_is_insolvent() {
    let s = setup();
    s.pool.deposit_capital(&s.admin, &CAPITAL);
    s.pool.buy_policy(&s.holder, &COVERAGE, &YEAR_SECONDS);
    // Raise the floor above the pool's 52% ratio.
    s.pool.set_min_coverage_ratio(&s.admin, &6_000);

    let snapshot = s.pool.compute_solvency(&s.admin);
    assert!(!snapshot.solvent);
    assert_eq!(s.pool.try_assert_solvent(), Err(Ok(Error::PoolInsolvent)));
}

#[test]
fn invalid_inputs_rejected() {
    let s = setup();
    // Nothing to assert against before a snapshot exists.
    assert_eq!(
        s.pool.try_assert_solvent(),
        Err(Ok(Error::SolvencyNotComputed))
    );
    assert_eq!(s.pool.try_solvency(), Err(Ok(Error::SolvencyNotComputed)));
}
