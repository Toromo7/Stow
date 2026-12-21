//! Creator-managed challenge leaderboard tests.

extern crate std;

use soroban_sdk::testutils::{Address as _, Events as _, Ledger};
use soroban_sdk::{token, Address, Env, Symbol, TryFromVal};

use crate::{ChallengeConfig, ChallengeContract, ChallengeContractClient, ChallengeKind, Error};

const START: u64 = 1_000_000;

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
            entry_fee: 1_000,
            penalty_bps: 2_000,
            deadline: START + 86_400,
            period: 0,
            min_participants: 1,
            max_participants: 10,
        };
        self.client.create_challenge(creator, &config)
    }

    fn join(&self, challenge_id: u64) -> Address {
        let participant = Address::generate(&self.env);
        token::StellarAssetClient::new(&self.env, &self.token).mint(&participant, &2_000);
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
                && topics
                    .get(1)
                    .and_then(|value| u64::try_from_val(&self.env, &value).ok())
                    == Some(challenge_id)
        })
    }
}

#[test]
fn creator_updates_persisted_score_and_leaderboard_query_emits_event() {
    let c = setup();
    let creator = Address::generate(&c.env);
    let challenge_id = c.create(&creator);
    let first = c.join(challenge_id);
    let second = c.join(challenge_id);

    c.client.update_score(&creator, &challenge_id, &first, &500);
    assert!(c.emitted("ScoreUpdated", challenge_id));
    c.client
        .update_score(&creator, &challenge_id, &second, &1_000);

    let leaderboard = c.client.get_leaderboard(&challenge_id);
    assert!(c.emitted("LeaderboardQueried", challenge_id));
    assert_eq!(leaderboard.len(), 2);
    assert_eq!(leaderboard.get(0).unwrap().participant, second);
    assert_eq!(leaderboard.get(0).unwrap().score, 1_000);
    assert_eq!(leaderboard.get(1).unwrap().participant, first);
    assert_eq!(leaderboard.get(1).unwrap().score, 500);
}

#[test]
fn unauthorized_and_invalid_score_updates_are_rejected() {
    let c = setup();
    let creator = Address::generate(&c.env);
    let outsider = Address::generate(&c.env);
    let challenge_id = c.create(&creator);
    let participant = c.join(challenge_id);

    assert_eq!(
        c.client
            .try_update_score(&outsider, &challenge_id, &participant, &500),
        Err(Ok(Error::Unauthorized))
    );
    assert_eq!(
        c.client
            .try_update_score(&creator, &challenge_id, &participant, &-1),
        Err(Ok(Error::InvalidScore))
    );
    let stranger = Address::generate(&c.env);
    assert_eq!(
        c.client
            .try_update_score(&creator, &challenge_id, &stranger, &500),
        Err(Ok(Error::NotAParticipant))
    );
}

#[test]
fn equal_scores_keep_join_order_and_updates_stop_after_deadline() {
    let c = setup();
    let creator = Address::generate(&c.env);
    let challenge_id = c.create(&creator);
    let first = c.join(challenge_id);
    let second = c.join(challenge_id);

    c.client.update_score(&creator, &challenge_id, &first, &100);
    c.client
        .update_score(&creator, &challenge_id, &second, &100);
    let leaderboard = c.client.get_leaderboard(&challenge_id);
    assert_eq!(leaderboard.get(0).unwrap().participant, first);
    assert_eq!(leaderboard.get(1).unwrap().participant, second);

    c.env
        .ledger()
        .with_mut(|ledger| ledger.timestamp = START + 86_400);
    assert_eq!(
        c.client
            .try_update_score(&creator, &challenge_id, &first, &200),
        Err(Ok(Error::ChallengeEnded))
    );
}

#[test]
fn unknown_challenge_leaderboard_is_rejected() {
    let c = setup();
    assert_eq!(c.client.try_get_leaderboard(&999), Err(Ok(Error::NotFound)));
}
