//! Additional entry-fee configuration and collection tests.

extern crate std;

use soroban_sdk::testutils::{Address as _, Events as _, Ledger};
use soroban_sdk::{token, Address, Env, Symbol, TryFromVal};

use crate::{ChallengeConfig, ChallengeContract, ChallengeContractClient, ChallengeKind, Error};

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
            deadline: START + 86_400,
            period: 0,
            min_participants: 1,
            max_participants: 10,
        };
        self.client.create_challenge(creator, &config)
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
                && topics
                    .get(1)
                    .and_then(|value| u64::try_from_val(&self.env, &value).ok())
                    == Some(challenge_id)
        })
    }
}

#[test]
fn creator_configures_persistent_entry_fee_and_emits_event() {
    let c = setup();
    let creator = Address::generate(&c.env);
    let challenge_id = c.create(&creator);

    c.client.set_entry_fee(&creator, &challenge_id, &250);

    assert!(c.emitted("EntryFeeSet", challenge_id));
    let state = c.client.get_entry_fee(&challenge_id).unwrap();
    assert_eq!(state.challenge_id, challenge_id);
    assert_eq!(state.amount, 250);
    assert_eq!(state.accrued, 0);
    assert_eq!(state.total_collected, 0);
    assert_eq!(state.configured_at, START);
}

#[test]
fn only_creator_can_set_or_collect_entry_fees() {
    let c = setup();
    let creator = Address::generate(&c.env);
    let outsider = Address::generate(&c.env);
    let challenge_id = c.create(&creator);

    assert_eq!(
        c.client.try_set_entry_fee(&outsider, &challenge_id, &250),
        Err(Ok(Error::Unauthorized))
    );
    c.client.set_entry_fee(&creator, &challenge_id, &250);
    assert_eq!(
        c.client.try_collect_entry_fee(&outsider, &challenge_id),
        Err(Ok(Error::Unauthorized))
    );
}

#[test]
fn joining_accrues_fee_and_creator_collects_it_once() {
    let c = setup();
    let creator = Address::generate(&c.env);
    let challenge_id = c.create(&creator);
    c.client.set_entry_fee(&creator, &challenge_id, &250);

    let participant = Address::generate(&c.env);
    token::StellarAssetClient::new(&c.env, &c.token).mint(&participant, &5_000);
    c.client.join(&participant, &challenge_id);

    assert_eq!(
        token::Client::new(&c.env, &c.token).balance(&participant),
        5_000 - STAKE - 250
    );
    assert_eq!(
        c.client.get_participant(&challenge_id, &participant).stake,
        STAKE
    );
    let state = c.client.get_entry_fee(&challenge_id).unwrap();
    assert_eq!(state.accrued, 250);

    assert_eq!(c.client.collect_entry_fee(&creator, &challenge_id), 250);
    assert!(c.emitted("EntryFeeCollected", challenge_id));
    assert_eq!(token::Client::new(&c.env, &c.token).balance(&creator), 250);
    let state = c.client.get_entry_fee(&challenge_id).unwrap();
    assert_eq!(state.accrued, 0);
    assert_eq!(state.total_collected, 250);

    assert_eq!(c.client.collect_entry_fee(&creator, &challenge_id), 0);
}

#[test]
fn invalid_fee_and_late_configuration_are_rejected() {
    let c = setup();
    let creator = Address::generate(&c.env);
    let challenge_id = c.create(&creator);

    assert_eq!(
        c.client.try_set_entry_fee(&creator, &challenge_id, &-1),
        Err(Ok(Error::InvalidAmount))
    );
    c.client.set_entry_fee(&creator, &challenge_id, &250);
    assert_eq!(
        c.client
            .try_set_entry_fee(&creator, &challenge_id, &i128::MAX),
        Err(Ok(Error::Overflow))
    );

    let participant = Address::generate(&c.env);
    token::StellarAssetClient::new(&c.env, &c.token).mint(&participant, &5_000);
    c.client.join(&participant, &challenge_id);
    assert_eq!(
        c.client.try_set_entry_fee(&creator, &challenge_id, &500),
        Err(Ok(Error::InvalidParameters))
    );
}

#[test]
fn collecting_unconfigured_entry_fee_returns_clear_error() {
    let c = setup();
    let creator = Address::generate(&c.env);
    let challenge_id = c.create(&creator);

    assert_eq!(
        c.client.try_collect_entry_fee(&creator, &challenge_id),
        Err(Ok(Error::EntryFeeNotConfigured))
    );
}
