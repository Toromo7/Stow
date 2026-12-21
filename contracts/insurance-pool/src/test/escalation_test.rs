//! Claim dispute escalation tests (#753).

extern crate std;

use soroban_sdk::{
    contract, contractimpl,
    testutils::{Address as _, Events as _, Ledger},
    token::{Client as TokenClient, StellarAssetClient},
    Address, BytesN, Env, Symbol, TryFromVal,
};

use crate::{
    ClaimStatus, Error, EscalationStatus, IncidentStatus, InsurancePool, InsurancePoolClient,
    PolicyStatus, ESCALATION_WINDOW, YEAR_SECONDS,
};

/// Mock incident oracle that denies every incident.
#[contract]
struct DenyingOracle;

#[contractimpl]
impl DenyingOracle {
    pub fn incident_status(_env: Env, _incident_id: BytesN<32>) -> IncidentStatus {
        IncidentStatus::Denied
    }
}

const CAPITAL: i128 = 500_000;
const COVERAGE: i128 = 1_000_000;
const CLAIM: i128 = 100_000;

struct Setup<'a> {
    env: Env,
    pool: InsurancePoolClient<'a>,
    token: TokenClient<'a>,
    admin: Address,
    holder: Address,
    policy_id: u64,
    /// A claim the oracle has rejected.
    claim_id: u64,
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

    let oracle = env.register(DenyingOracle, ());
    let pool = InsurancePoolClient::new(&env, &env.register(InsurancePool, ()));
    pool.initialize(&admin, &token_id, &oracle, &200, &5_000);
    pool.deposit_capital(&admin, &CAPITAL);

    let policy_id = pool.buy_policy(&holder, &COVERAGE, &YEAR_SECONDS);
    let claim_id = pool.file_claim(&holder, &policy_id, &CLAIM, &reason(&env, 9));
    assert_eq!(pool.process_claim(&claim_id), ClaimStatus::Rejected);

    Setup {
        token: TokenClient::new(&env, &token_id),
        pool,
        admin,
        holder,
        policy_id,
        claim_id,
        env,
    }
}

fn reason(env: &Env, byte: u8) -> BytesN<32> {
    BytesN::from_array(env, &[byte; 32])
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
fn escalate_claim_succeeds_for_holder() {
    let s = setup();
    let escalation = s
        .pool
        .escalate_claim(&s.holder, &s.claim_id, &reason(&s.env, 1));
    assert!(emitted(&s.env, "claim_escalated"));

    assert_eq!(escalation.claim_id, s.claim_id);
    assert_eq!(escalation.policy_id, s.policy_id);
    assert_eq!(escalation.holder, s.holder);
    assert_eq!(escalation.status, EscalationStatus::Open);
    assert_eq!(escalation.resolved_at, None);
    assert_eq!(s.pool.escalation(&s.claim_id), escalation);

    // An open escalation keeps the policy from expiring.
    s.env
        .ledger()
        .with_mut(|l| l.timestamp += YEAR_SECONDS);
    assert_eq!(
        s.pool.try_expire_policy(&s.policy_id),
        Err(Ok(Error::PolicyStillActive))
    );
}

#[test]
fn unauthorized_callers_rejected() {
    let s = setup();
    let intruder = Address::generate(&s.env);

    assert_eq!(
        s.pool
            .try_escalate_claim(&intruder, &s.claim_id, &reason(&s.env, 1)),
        Err(Ok(Error::Unauthorized))
    );
    s.pool
        .escalate_claim(&s.holder, &s.claim_id, &reason(&s.env, 1));
    assert_eq!(
        s.pool.try_resolve_escalation(&s.holder, &s.claim_id, &true),
        Err(Ok(Error::Unauthorized))
    );
}

#[test]
fn resolve_escalation_upheld_pays_nothing() {
    let s = setup();
    s.pool
        .escalate_claim(&s.holder, &s.claim_id, &reason(&s.env, 1));

    let before = s.token.balance(&s.holder);
    let escalation = s.pool.resolve_escalation(&s.admin, &s.claim_id, &false);
    assert!(emitted(&s.env, "escalation_resolved"));

    assert_eq!(escalation.status, EscalationStatus::Upheld);
    assert_eq!(escalation.resolved_at, Some(1_000));
    assert_eq!(s.token.balance(&s.holder), before);
    assert_eq!(s.pool.claim(&s.claim_id).status, ClaimStatus::Rejected);
    assert_eq!(s.pool.policy(&s.policy_id).status, PolicyStatus::Active);
}

#[test]
fn resolve_escalation_overturned_pays_claim() {
    let s = setup();
    s.pool
        .escalate_claim(&s.holder, &s.claim_id, &reason(&s.env, 1));

    let before = s.token.balance(&s.holder);
    let balance_before = s.pool.stats().balance;
    let escalation = s.pool.resolve_escalation(&s.admin, &s.claim_id, &true);
    assert!(emitted(&s.env, "escalation_resolved"));

    assert_eq!(escalation.status, EscalationStatus::Overturned);
    assert_eq!(s.token.balance(&s.holder), before + CLAIM);
    let stats = s.pool.stats();
    assert_eq!(stats.balance, balance_before - CLAIM);
    assert_eq!(stats.total_payouts, CLAIM);
    assert_eq!(stats.active_coverage, 0);
    assert_eq!(s.pool.claim(&s.claim_id).status, ClaimStatus::Paid);
    assert_eq!(s.pool.policy(&s.policy_id).status, PolicyStatus::Claimed);

    // Resolving twice or escalating again is refused.
    assert_eq!(
        s.pool.try_resolve_escalation(&s.admin, &s.claim_id, &true),
        Err(Ok(Error::EscalationAlreadyResolved))
    );
    assert_eq!(
        s.pool
            .try_escalate_claim(&s.holder, &s.claim_id, &reason(&s.env, 2)),
        Err(Ok(Error::ClaimNotRejected))
    );
}

#[test]
fn invalid_inputs_rejected() {
    let s = setup();

    assert_eq!(
        s.pool.try_escalate_claim(&s.holder, &99, &reason(&s.env, 1)),
        Err(Ok(Error::ClaimNotFound))
    );
    assert_eq!(
        s.pool.try_resolve_escalation(&s.admin, &s.claim_id, &false),
        Err(Ok(Error::EscalationNotFound))
    );

    // A pending claim cannot be escalated.
    let pending = s
        .pool
        .file_claim(&s.holder, &s.policy_id, &CLAIM, &reason(&s.env, 3));
    assert_eq!(
        s.pool
            .try_escalate_claim(&s.holder, &pending, &reason(&s.env, 1)),
        Err(Ok(Error::ClaimNotRejected))
    );

    // Only once per claim.
    s.pool
        .escalate_claim(&s.holder, &s.claim_id, &reason(&s.env, 1));
    assert_eq!(
        s.pool
            .try_escalate_claim(&s.holder, &s.claim_id, &reason(&s.env, 1)),
        Err(Ok(Error::AlreadyEscalated))
    );
}

#[test]
fn escalation_window_enforced() {
    let s = setup();
    s.env
        .ledger()
        .with_mut(|l| l.timestamp += ESCALATION_WINDOW + 1);
    assert_eq!(
        s.pool
            .try_escalate_claim(&s.holder, &s.claim_id, &reason(&s.env, 1)),
        Err(Ok(Error::EscalationWindowClosed))
    );
}
