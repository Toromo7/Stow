//! Creator-managed challenge badge tests.

extern crate std;

use soroban_sdk::testutils::{Address as _, Events as _, Ledger};
use soroban_sdk::{token, Address, Env, String, Symbol, TryFromVal};

use crate::{
    ChallengeConfig, ChallengeContract, ChallengeContractClient, ChallengeKind, Error,
    MAX_BADGE_NAME_LEN, MAX_BADGES_PER_PARTICIPANT,
};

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
                && topics.get(1).and_then(|value| u64::try_from_val(&self.env, &value).ok())
                    == Some(challenge_id)
        })
    }
}

#[test]
fn creator_awards_badge_and_revokes_it_with_persistent_state_and_events() {
    let c = setup();
    let creator = Address::generate(&c.env);
    let challenge_id = c.create(&creator);
    let participant = c.join(challenge_id);
    let name = String::from_str(&c.env, "consistent-saver");

    let awarded = c
        .client
        .award_badge(&creator, &challenge_id, &participant, &name);
    assert!(c.emitted("BadgeAwarded", challenge_id));
    assert_eq!(awarded.challenge_id, challenge_id);
    assert_eq!(awarded.participant, participant);
    assert_eq!(awarded.name, name);
    assert_eq!(awarded.awarded_by, creator);
    assert!(!awarded.revoked);
    assert_eq!(awarded.awarded_at, START);

    let revoked = c
        .client
        .revoke_badge(&creator, &challenge_id, &participant, &name);
    assert!(c.emitted("BadgeRevoked", challenge_id));
    assert!(revoked.revoked);
    assert_eq!(revoked.revoked_at, START);

    assert_eq!(
        c.client
            .try_revoke_badge(&creator, &challenge_id, &participant, &name),
        Err(Ok(Error::BadgeAlreadyRevoked))
    );
    let reawarded = c
        .client
        .award_badge(&creator, &challenge_id, &participant, &name);
    assert!(!reawarded.revoked);
    assert_eq!(reawarded.revoked_at, 0);
}

#[test]
fn only_challenge_creator_can_award_or_revoke_badges() {
    let c = setup();
    let creator = Address::generate(&c.env);
    let outsider = Address::generate(&c.env);
    let challenge_id = c.create(&creator);
    let participant = c.join(challenge_id);
    let name = String::from_str(&c.env, "first-deposit");

    assert_eq!(
        c.client
            .try_award_badge(&outsider, &challenge_id, &participant, &name),
        Err(Ok(Error::Unauthorized))
    );
    c.client
        .award_badge(&creator, &challenge_id, &participant, &name);
    assert_eq!(
        c.client
            .try_revoke_badge(&outsider, &challenge_id, &participant, &name),
        Err(Ok(Error::Unauthorized))
    );
}

#[test]
fn invalid_badge_names_duplicates_and_unjoined_participants_are_rejected() {
    let c = setup();
    let creator = Address::generate(&c.env);
    let challenge_id = c.create(&creator);
    let participant = c.join(challenge_id);
    let empty = String::from_str(&c.env, "");
    let too_long = String::from_str(&c.env, "abcdefghijklmnopqrstuvwxyz1234567");

    assert_eq!(
        c.client
            .try_award_badge(&creator, &challenge_id, &participant, &empty),
        Err(Ok(Error::InvalidBadge))
    );
    assert_eq!(too_long.len(), MAX_BADGE_NAME_LEN + 1);
    assert_eq!(
        c.client
            .try_award_badge(&creator, &challenge_id, &participant, &too_long),
        Err(Ok(Error::InvalidBadge))
    );

    let name = String::from_str(&c.env, "milestone");
    c.client
        .award_badge(&creator, &challenge_id, &participant, &name);
    assert_eq!(
        c.client
            .try_award_badge(&creator, &challenge_id, &participant, &name),
        Err(Ok(Error::BadgeAlreadyAwarded))
    );

    let stranger = Address::generate(&c.env);
    assert_eq!(
        c.client
            .try_award_badge(&creator, &challenge_id, &stranger, &name),
        Err(Ok(Error::NotAParticipant))
    );
}

#[test]
fn participant_cannot_exceed_distinct_badge_limit() {
    let c = setup();
    let creator = Address::generate(&c.env);
    let challenge_id = c.create(&creator);
    let participant = c.join(challenge_id);

    for index in 0..MAX_BADGES_PER_PARTICIPANT {
        let name = String::from_str(&c.env, &std::format!("badge-{index}"));
        c.client
            .award_badge(&creator, &challenge_id, &participant, &name);
    }
    let extra = String::from_str(&c.env, "badge-extra");
    assert_eq!(
        c.client
            .try_award_badge(&creator, &challenge_id, &participant, &extra),
        Err(Ok(Error::BadgeLimitReached))
    );
}
