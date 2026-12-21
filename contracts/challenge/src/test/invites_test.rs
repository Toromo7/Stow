//! Challenge invitation contract tests.

extern crate std;

use soroban_sdk::testutils::{Address as _, Events as _, Ledger};
use soroban_sdk::{token, Address, Env, Symbol, TryFromVal};

use crate::{
    ChallengeConfig, ChallengeContract, ChallengeContractClient, ChallengeKind, DataKey, Error,
    Invite, InviteStatus,
};

const START: u64 = 1_000_000;
const STAKE: i128 = 1_000;

struct Ctx<'a> {
    env: Env,
    client: ChallengeContractClient<'a>,
    token: Address,
    creator: Address,
}

fn setup<'a>() -> Ctx<'a> {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|l| l.timestamp = START);
    let client = ChallengeContractClient::new(&env, &env.register(ChallengeContract, ()));
    let token = env
        .register_stellar_asset_contract_v2(Address::generate(&env))
        .address();
    let creator = Address::generate(&env);
    token::StellarAssetClient::new(&env, &token).mint(&creator, &10_000);
    Ctx {
        env,
        client,
        token,
        creator,
    }
}

impl Ctx<'_> {
    fn config(&self, max_participants: u32) -> ChallengeConfig {
        ChallengeConfig {
            token: self.token.clone(),
            kind: ChallengeKind::TotalSaved,
            target: 5_000,
            entry_fee: STAKE,
            penalty_bps: 0,
            deadline: START + 86_400,
            period: 0,
            min_participants: 1,
            max_participants,
        }
    }

    fn create(&self, max_participants: u32) -> u64 {
        self.client
            .create_challenge(&self.creator, &self.config(max_participants))
    }

    fn funded(&self) -> Address {
        let invitee = Address::generate(&self.env);
        token::StellarAssetClient::new(&self.env, &self.token).mint(&invitee, &10_000);
        invitee
    }

    fn emitted_invite(
        &self,
        name: &str,
        challenge_id: u64,
        inviter: &Address,
        invitee: &Address,
        timestamp: u64,
    ) -> bool {
        let expected = Symbol::new(&self.env, name);
        self.env
            .events()
            .all()
            .iter()
            .any(|(contract, topics, data)| {
                contract == self.client.address
                    && topics
                        .get(0)
                        .and_then(|value| Symbol::try_from_val(&self.env, &value).ok())
                        == Some(expected.clone())
                    && topics
                        .get(1)
                        .and_then(|value| u64::try_from_val(&self.env, &value).ok())
                        == Some(challenge_id)
                    && topics
                        .get(2)
                        .and_then(|value| Address::try_from_val(&self.env, &value).ok())
                        == Some(inviter.clone())
                    && topics
                        .get(3)
                        .and_then(|value| Address::try_from_val(&self.env, &value).ok())
                        == Some(invitee.clone())
                    && u64::try_from_val(&self.env, &data).ok() == Some(timestamp)
            })
    }
}

#[test]
fn authorized_invite_is_persisted_and_emits_invite_sent() {
    let c = setup();
    let challenge_id = c.create(3);
    let invitee = c.funded();

    let invite = c.client.send_invite(&c.creator, &challenge_id, &invitee);

    assert_eq!(invite.status, InviteStatus::Pending);
    assert_eq!(invite.challenge_id, challenge_id);
    assert_eq!(invite.inviter, c.creator);
    assert_eq!(invite.invitee, invitee);
    assert_eq!(invite.sent_at, START);
    assert_eq!(invite.accepted_at, None);
    assert!(c.emitted_invite("InviteSent", challenge_id, &c.creator, &invitee, START));
    let key = DataKey::Invite(challenge_id, invitee);
    let stored: Option<Invite> = c
        .env
        .as_contract(&c.client.address, || c.env.storage().persistent().get(&key));
    assert_eq!(stored, Some(invite));
}

#[test]
fn only_creator_can_send_an_invitation() {
    let c = setup();
    let challenge_id = c.create(3);
    let other = Address::generate(&c.env);
    let invitee = c.funded();

    assert_eq!(
        c.client.try_send_invite(&other, &challenge_id, &invitee),
        Err(Ok(Error::Unauthorized))
    );
}

#[test]
fn sending_an_invitation_requires_inviter_authorization() {
    let c = setup();
    let challenge_id = c.create(3);
    let invitee = c.funded();
    c.env.mock_auths(&[]);

    assert!(c
        .client
        .try_send_invite(&c.creator, &challenge_id, &invitee)
        .is_err());
}

#[test]
fn accept_invite_joins_challenge_and_persists_accepted_state() {
    let c = setup();
    let challenge_id = c.create(2);
    let invitee = c.funded();
    c.client.send_invite(&c.creator, &challenge_id, &invitee);

    assert_eq!(
        c.client.try_join(&invitee, &challenge_id),
        Err(Ok(Error::AlreadyInvited))
    );
    let accepted = c.client.accept_invite(&invitee, &challenge_id);

    assert!(c.emitted_invite("InviteAccepted", challenge_id, &c.creator, &invitee, START));
    assert_eq!(accepted.status, InviteStatus::Accepted);
    assert_eq!(accepted.accepted_at, Some(START));
    assert_eq!(
        c.client.get_participant(&challenge_id, &invitee).stake,
        STAKE
    );
    assert_eq!(c.client.get_challenge(&challenge_id).participant_count, 1);
    let key = DataKey::Invite(challenge_id, invitee);
    let stored: Option<Invite> = c
        .env
        .as_contract(&c.client.address, || c.env.storage().persistent().get(&key));
    assert_eq!(stored, Some(accepted));
}

#[test]
fn accepting_requires_invitee_authorization() {
    let c = setup();
    let challenge_id = c.create(2);
    let invitee = c.funded();
    c.client.send_invite(&c.creator, &challenge_id, &invitee);
    c.env.mock_auths(&[]);

    assert!(c.client.try_accept_invite(&invitee, &challenge_id).is_err());
}

#[test]
fn duplicate_invalid_and_full_invitations_are_rejected() {
    let c = setup();
    let challenge_id = c.create(2);
    let invitee = c.funded();
    let second_invitee = c.funded();
    let third_invitee = c.funded();

    assert_eq!(
        c.client
            .try_send_invite(&c.creator, &challenge_id, &c.creator),
        Err(Ok(Error::InvalidInvite))
    );
    c.client.send_invite(&c.creator, &challenge_id, &invitee);
    assert_eq!(
        c.client
            .try_send_invite(&c.creator, &challenge_id, &invitee),
        Err(Ok(Error::AlreadyInvited))
    );
    c.client
        .send_invite(&c.creator, &challenge_id, &second_invitee);
    assert_eq!(
        c.client
            .try_send_invite(&c.creator, &challenge_id, &third_invitee),
        Err(Ok(Error::ChallengeFull))
    );
}

#[test]
fn pending_invites_reserve_slots_and_acceptance_releases_one() {
    let c = setup();
    let challenge_id = c.create(2);
    let first = c.funded();
    let second = c.funded();
    c.client.send_invite(&c.creator, &challenge_id, &first);
    c.client.join(&c.creator, &challenge_id);

    assert_eq!(
        c.client.try_send_invite(&c.creator, &challenge_id, &second),
        Err(Ok(Error::ChallengeFull))
    );
    c.client.accept_invite(&first, &challenge_id);
    assert_eq!(c.client.get_challenge(&challenge_id).participant_count, 2);
}

#[test]
fn missing_expired_and_accepted_invites_cannot_be_accepted() {
    let c = setup();
    let challenge_id = c.create(2);
    let invitee = c.funded();
    assert_eq!(
        c.client.try_accept_invite(&invitee, &challenge_id),
        Err(Ok(Error::InviteNotFound))
    );

    c.client.send_invite(&c.creator, &challenge_id, &invitee);
    c.client.accept_invite(&invitee, &challenge_id);
    assert_eq!(
        c.client.try_accept_invite(&invitee, &challenge_id),
        Err(Ok(Error::InviteAlreadyAccepted))
    );

    let expired_challenge = c.create(2);
    let expired_invitee = c.funded();
    c.client
        .send_invite(&c.creator, &expired_challenge, &expired_invitee);
    c.env
        .ledger()
        .with_mut(|ledger| ledger.timestamp = START + 86_400);
    assert_eq!(
        c.client
            .try_accept_invite(&expired_invitee, &expired_challenge),
        Err(Ok(Error::ChallengeEnded))
    );
}
