//! Challenge pause and resume tests.

extern crate std;

use soroban_sdk::testutils::{Address as _, Events as _, Ledger};
use soroban_sdk::{token, Address, Env, Symbol, TryFromVal};

use crate::{ChallengeConfig, ChallengeContract, ChallengeContractClient, ChallengeKind, Error};

const DAY: u64 = 86_400;
const START: u64 = 1_000_000;
const STAKE: i128 = 1_000;

struct Ctx<'a> {
    env: Env,
    client: ChallengeContractClient<'a>,
    token: Address,
}

fn setup<'a>() -> Ctx<'a> {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|ledger| ledger.timestamp = START);
    let client = ChallengeContractClient::new(&env, &env.register(ChallengeContract, ()));
    let token = env
        .register_stellar_asset_contract_v2(Address::generate(&env))
        .address();
    Ctx { env, client, token }
}

impl Ctx<'_> {
    fn create(&self, creator: &Address) -> u64 {
        let config = ChallengeConfig {
            token: self.token.clone(),
            kind: ChallengeKind::TotalSaved,
            target: 5_000,
            entry_fee: STAKE,
            penalty_bps: 2_000,
            deadline: START + DAY,
            period: 0,
            min_participants: 1,
            max_participants: 10,
        };
        self.client.create_challenge(creator, &config)
    }

    fn join(&self, challenge_id: u64) -> Address {
        let participant = Address::generate(&self.env);
        token::StellarAssetClient::new(&self.env, &self.token).mint(&participant, &5_000);
        self.client.join(&participant, &challenge_id);
        participant
    }

    fn emitted(&self, name: &str, challenge_id: u64) -> bool {
        let event_name = Symbol::new(&self.env, name);
        self.env.events().all().iter().any(|(contract, topics, _)| {
            contract == self.client.address
                && topics.len() == 2
                && topics
                    .get(0)
                    .and_then(|value| Symbol::try_from_val(&self.env, &value).ok())
                    == Some(event_name.clone())
                && topics.get(1).and_then(|value| u64::try_from_val(&self.env, &value).ok())
                    == Some(challenge_id)
        })
    }
}

#[test]
fn creator_pauses_and_resumes_with_persistent_state_and_deadline_extension() {
    let c = setup();
    let creator = Address::generate(&c.env);
    let challenge_id = c.create(&creator);
    let participant = c.join(challenge_id);

    let paused = c.client.pause_challenge(&creator, &challenge_id);
    assert!(c.emitted("ChallengePaused", challenge_id));
    assert!(paused.paused);
    assert_eq!(paused.paused_at, START);
    assert_eq!(paused.pause_count, 1);
    assert_eq!(
        c.client.try_deposit(&participant, &challenge_id, &100),
        Err(Ok(Error::ChallengePaused))
    );

    c.env
        .ledger()
        .with_mut(|ledger| ledger.timestamp = START + 2 * DAY);
    assert_eq!(
        c.client.try_join(&Address::generate(&c.env), &challenge_id),
        Err(Ok(Error::ChallengePaused))
    );
    assert_eq!(
        c.client.try_settle(&challenge_id, &participant),
        Err(Ok(Error::ChallengePaused))
    );

    let resumed = c.client.resume_challenge(&creator, &challenge_id);
    assert!(c.emitted("ChallengeResumed", challenge_id));
    assert!(!resumed.paused);
    assert_eq!(resumed.paused_at, 0);
    assert_eq!(resumed.total_paused, 2 * DAY);
    assert_eq!(resumed.last_resumed_at, START + 2 * DAY);
    assert_eq!(
        c.client.get_challenge(&challenge_id).config.deadline,
        START + 3 * DAY
    );
    assert_eq!(c.client.get_pause_state(&challenge_id), resumed);
}

#[test]
fn only_creator_can_pause_or_resume() {
    let c = setup();
    let creator = Address::generate(&c.env);
    let outsider = Address::generate(&c.env);
    let challenge_id = c.create(&creator);

    assert_eq!(
        c.client.try_pause_challenge(&outsider, &challenge_id),
        Err(Ok(Error::Unauthorized))
    );
    c.client.pause_challenge(&creator, &challenge_id);
    assert_eq!(
        c.client.try_resume_challenge(&outsider, &challenge_id),
        Err(Ok(Error::Unauthorized))
    );
}

#[test]
fn invalid_pause_transitions_and_expired_pause_are_rejected() {
    let c = setup();
    let creator = Address::generate(&c.env);
    let challenge_id = c.create(&creator);

    assert_eq!(
        c.client.try_resume_challenge(&creator, &challenge_id),
        Err(Ok(Error::InvalidPauseState))
    );
    c.client.pause_challenge(&creator, &challenge_id);
    assert_eq!(
        c.client.try_pause_challenge(&creator, &challenge_id),
        Err(Ok(Error::InvalidPauseState))
    );
    c.client.resume_challenge(&creator, &challenge_id);
    c.env
        .ledger()
        .with_mut(|ledger| ledger.timestamp = START + DAY);
    assert_eq!(
        c.client.try_pause_challenge(&creator, &challenge_id),
        Err(Ok(Error::ChallengeEnded))
    );
}

#[test]
fn paused_time_does_not_advance_consistency_periods() {
    let c = setup();
    let creator = Address::generate(&c.env);
    let config = ChallengeConfig {
        token: c.token.clone(),
        kind: ChallengeKind::Consistency,
        target: 2,
        entry_fee: STAKE,
        penalty_bps: 0,
        deadline: START + 2 * DAY,
        period: DAY,
        min_participants: 1,
        max_participants: 10,
    };
    let challenge_id = c.client.create_challenge(&creator, &config);
    let participant = c.join(challenge_id);

    c.env
        .ledger()
        .with_mut(|ledger| ledger.timestamp = START + DAY / 2);
    c.client.deposit(&participant, &challenge_id, &100);
    c.client.pause_challenge(&creator, &challenge_id);
    c.env
        .ledger()
        .with_mut(|ledger| ledger.timestamp = START + DAY / 2 + 2 * DAY);
    c.client.resume_challenge(&creator, &challenge_id);
    c.client.deposit(&participant, &challenge_id, &100);

    assert_eq!(
        c.client
            .get_participant(&challenge_id, &participant)
            .active_periods,
        1
    );
}

