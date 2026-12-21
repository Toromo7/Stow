//! Policy transfer tests (#752).

extern crate std;

use soroban_sdk::{
    testutils::{Address as _, Events as _, Ledger},
    token::StellarAssetClient,
    Address, BytesN, Env, Symbol, TryFromVal,
};

use crate::{Error, InsurancePool, InsurancePoolClient, PolicyStatus, YEAR_SECONDS};

const CAPITAL: i128 = 500_000;
const COVERAGE: i128 = 1_000_000;

struct Setup<'a> {
    env: Env,
    pool: InsurancePoolClient<'a>,
    holder: Address,
    recipient: Address,
    policy_id: u64,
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
    let policy_id = pool.buy_policy(&holder, &COVERAGE, &YEAR_SECONDS);

    Setup {
        recipient: Address::generate(&env),
        pool,
        holder,
        policy_id,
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
fn transfer_policy_succeeds_for_holder() {
    let s = setup();
    let transfer = s.pool.transfer_policy(&s.holder, &s.policy_id, &s.recipient);
    assert!(emitted(&s.env, "policy_transfer_initiated"));

    assert_eq!(transfer.policy_id, s.policy_id);
    assert_eq!(transfer.from, s.holder);
    assert_eq!(transfer.to, s.recipient);
    assert_eq!(transfer.initiated_at, 1_000);
    assert_eq!(s.pool.policy_transfer(&s.policy_id), transfer);
    // Ownership does not change until accepted.
    assert_eq!(s.pool.policy(&s.policy_id).holder, s.holder);
}

#[test]
fn unauthorized_callers_rejected() {
    let s = setup();
    let intruder = Address::generate(&s.env);

    assert_eq!(
        s.pool
            .try_transfer_policy(&intruder, &s.policy_id, &s.recipient),
        Err(Ok(Error::Unauthorized))
    );
    s.pool.transfer_policy(&s.holder, &s.policy_id, &s.recipient);
    assert_eq!(
        s.pool.try_accept_policy_transfer(&intruder, &s.policy_id),
        Err(Ok(Error::Unauthorized))
    );
}

#[test]
fn accept_policy_transfer_changes_holder() {
    let s = setup();
    s.pool.transfer_policy(&s.holder, &s.policy_id, &s.recipient);

    let policy = s.pool.accept_policy_transfer(&s.recipient, &s.policy_id);
    assert!(emitted(&s.env, "policy_transfer_accepted"));
    assert_eq!(policy.holder, s.recipient);
    assert_eq!(policy.status, PolicyStatus::Active);
    assert_eq!(s.pool.policy(&s.policy_id).holder, s.recipient);
    assert_eq!(
        s.pool.try_policy_transfer(&s.policy_id),
        Err(Ok(Error::TransferNotFound))
    );

    // The new holder can file claims; the old one cannot.
    let incident = BytesN::from_array(&s.env, &[1; 32]);
    assert_eq!(
        s.pool
            .try_file_claim(&s.holder, &s.policy_id, &1_000, &incident),
        Err(Ok(Error::Unauthorized))
    );
    s.pool
        .file_claim(&s.recipient, &s.policy_id, &1_000, &incident);
}

#[test]
fn invalid_inputs_rejected() {
    let s = setup();

    // Transfer to self.
    assert_eq!(
        s.pool
            .try_transfer_policy(&s.holder, &s.policy_id, &s.holder),
        Err(Ok(Error::InvalidParameters))
    );
    // Unknown policy.
    assert_eq!(
        s.pool.try_transfer_policy(&s.holder, &99, &s.recipient),
        Err(Ok(Error::PolicyNotFound))
    );
    // Nothing to accept.
    assert_eq!(
        s.pool.try_accept_policy_transfer(&s.recipient, &s.policy_id),
        Err(Ok(Error::TransferNotFound))
    );
    // Pending claim blocks transfers.
    let incident = BytesN::from_array(&s.env, &[1; 32]);
    s.pool
        .file_claim(&s.holder, &s.policy_id, &1_000, &incident);
    assert_eq!(
        s.pool
            .try_transfer_policy(&s.holder, &s.policy_id, &s.recipient),
        Err(Ok(Error::ClaimPending))
    );
}

#[test]
fn expired_policy_cannot_be_transferred() {
    let s = setup();
    s.pool.transfer_policy(&s.holder, &s.policy_id, &s.recipient);
    s.env
        .ledger()
        .with_mut(|l| l.timestamp += YEAR_SECONDS);
    assert_eq!(
        s.pool.try_accept_policy_transfer(&s.recipient, &s.policy_id),
        Err(Ok(Error::PolicyInactive))
    );
}
