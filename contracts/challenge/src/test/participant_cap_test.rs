//! Participant-cap contract tests (#722).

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
    env.ledger().with_mut(|l| l.timestamp = START);
    let client = ChallengeContractClient::new(&env, &env.register(ChallengeContract, ()));
    let token = env
        .register_stellar_asset_contract_v2(Address::generate(&env))
        .address();
    Ctx { env, client, token }
}

impl Ctx<'_> {
    fn create(&self) -> (Address, u64) {
        let creator = Address::generate(&self.env);
        let config = ChallengeConfig {
            token: self.token.clone(),
            kind: ChallengeKind::TotalSaved,
            target: 5_000,
            entry_fee: STAKE,
            penalty_bps: 2_000,
            deadline: START + 7 * DAY,
            period: DAY,
            min_participants: 1,
            max_participants: 10,
        };
        let id = self.client.create_challenge(&creator, &config);
        (creator, id)
    }

    fn participant(&self) -> Address {
        let who = Address::generate(&self.env);
        token::StellarAssetClient::new(&self.env, &self.token).mint(&who, &10_000);
        who
    }

    fn emitted(&self, name: &str) -> bool {
        let event_name = Symbol::new(&self.env, name);
        self.env.events().all().iter().any(|(contract, topics, _)| {
            contract == self.client.address
                && topics
                    .get(0)
                    .and_then(|v| Symbol::try_from_val(&self.env, &v).ok())
                    == Some(event_name.clone())
        })
    }
}

#[test]
fn authorized_caller_configures_valid_cap() {
    let c = setup();
    let (creator, id) = c.create();
    c.client.set_participant_cap(&creator, &id, &3);
    assert_eq!(c.client.get_participant_cap(&id).unwrap().limit, 3);
}

#[test]
fn unauthorized_caller_cannot_configure_cap() {
    let c = setup();
    let (_, id) = c.create();
    let intruder = Address::generate(&c.env);
    assert_eq!(
        c.client.try_set_participant_cap(&intruder, &id, &3),
        Err(Ok(Error::Unauthorized))
    );
}

#[test]
fn configured_cap_is_persisted() {
    let c = setup();
    let (creator, id) = c.create();
    c.client.set_participant_cap(&creator, &id, &4);
    assert_eq!(c.client.get_participant_cap(&id).unwrap().challenge_id, id);
    assert_eq!(c.client.get_participant_cap(&id).unwrap().limit, 4);
}

#[test]
fn check_participant_cap_returns_expected_state() {
    let c = setup();
    let (creator, id) = c.create();
    assert!(!c.client.check_participant_cap(&id));
    c.client.set_participant_cap(&creator, &id, &2);
    assert!(!c.client.check_participant_cap(&id));
}

#[test]
fn zero_cap_is_rejected() {
    let c = setup();
    let (creator, id) = c.create();
    assert_eq!(
        c.client.try_set_participant_cap(&creator, &id, &0),
        Err(Ok(Error::InvalidParameters))
    );
}

#[test]
fn cap_below_current_participant_count_is_rejected() {
    let c = setup();
    let (creator, id) = c.create();
    c.client.join(&c.participant(), &id);
    c.client.join(&c.participant(), &id);
    assert_eq!(
        c.client.try_set_participant_cap(&creator, &id, &1),
        Err(Ok(Error::InvalidParameters))
    );
}

#[test]
fn participants_join_while_capacity_remains() {
    let c = setup();
    let (creator, id) = c.create();
    c.client.set_participant_cap(&creator, &id, &2);
    c.client.join(&c.participant(), &id);
    assert_eq!(c.client.get_challenge(&id).participant_count, 1);
}

#[test]
fn registration_is_rejected_when_cap_is_reached() {
    let c = setup();
    let (creator, id) = c.create();
    c.client.set_participant_cap(&creator, &id, &1);
    c.client.join(&c.participant(), &id);
    assert_eq!(
        c.client.try_join(&c.participant(), &id),
        Err(Ok(Error::ChallengeFull))
    );
}

#[test]
fn participant_cap_set_event_is_emitted() {
    let c = setup();
    let (creator, id) = c.create();
    c.client.set_participant_cap(&creator, &id, &3);
    assert!(c.emitted("ParticipantCapSet"));
}

#[test]
fn participant_cap_reached_event_is_emitted_once() {
    let c = setup();
    let (creator, id) = c.create();
    c.client.set_participant_cap(&creator, &id, &1);
    c.client.join(&c.participant(), &id);
    assert!(c.emitted("ParticipantCapReached"));
    assert!(c.client.check_participant_cap(&id));
}

#[test]
fn no_success_event_is_emitted_after_failed_configuration() {
    let c = setup();
    let (creator, id) = c.create();
    let _ = c.client.try_set_participant_cap(&creator, &id, &0);
    assert!(!c.emitted("ParticipantCapSet"));
}

#[test]
fn updating_existing_cap_preserves_participant_state() {
    let c = setup();
    let (creator, id) = c.create();
    c.client.set_participant_cap(&creator, &id, &3);
    c.client.join(&c.participant(), &id);
    c.client.set_participant_cap(&creator, &id, &2);
    assert_eq!(c.client.get_challenge(&id).participant_count, 1);
    assert_eq!(c.client.get_participant_cap(&id).unwrap().limit, 2);
}

#[test]
fn challenges_without_cap_retain_existing_behavior() {
    let c = setup();
    let (_, id) = c.create();
    c.client.join(&c.participant(), &id);
    assert!(c.client.get_participant_cap(&id).is_none());
    assert!(!c.client.check_participant_cap(&id));
}

#[test]
fn final_available_slot_is_handled_at_boundary() {
    let c = setup();
    let (creator, id) = c.create();
    c.client.set_participant_cap(&creator, &id, &2);
    c.client.join(&c.participant(), &id);
    c.client.join(&c.participant(), &id);
    assert!(c.client.check_participant_cap(&id));
    assert_eq!(
        c.client.try_join(&c.participant(), &id),
        Err(Ok(Error::ChallengeFull))
    );
}
