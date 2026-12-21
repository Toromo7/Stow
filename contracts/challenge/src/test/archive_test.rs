//! Challenge archive and restore tests (Issue #731).

extern crate std;

use soroban_sdk::testutils::{Address as _, Events as _, Ledger};
use soroban_sdk::{token, Address, Env, Symbol, TryFromVal};

use crate::{
    ChallengeConfig, ChallengeContract, ChallengeContractClient, ChallengeKind, ChallengeStatus,
    Error,
};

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
    fn config(&self, kind: ChallengeKind, target: i128) -> ChallengeConfig {
        ChallengeConfig {
            token: self.token.clone(),
            kind,
            target,
            entry_fee: STAKE,
            penalty_bps: 2_000, // 20%
            deadline: START + 7 * DAY,
            period: DAY,
            min_participants: 2,
            max_participants: 10,
        }
    }

    fn create(&self, config: &ChallengeConfig, creator: &Address) -> u64 {
        self.client.create_challenge(creator, config)
    }

    fn funded(&self, amount: i128) -> Address {
        let who = Address::generate(&self.env);
        token::StellarAssetClient::new(&self.env, &self.token).mint(&who, &amount);
        who
    }

    fn joined(&self, id: u64, funds: i128) -> Address {
        let who = self.funded(funds);
        self.client.join(&who, &id);
        who
    }

    fn end(&self, id: u64) {
        let deadline = self.client.get_challenge(&id).config.deadline;
        self.env.ledger().with_mut(|l| l.timestamp = deadline);
    }

    /// Whether the last invocation emitted a `(challenge, <name>)` event.
    fn emitted(&self, name: &str) -> bool {
        let challenge = Symbol::new(&self.env, "challenge");
        let name = Symbol::new(&self.env, name);
        self.env.events().all().iter().any(|(contract, topics, _)| {
            contract == self.client.address
                && topics
                    .get(0)
                    .and_then(|v| Symbol::try_from_val(&self.env, &v).ok())
                    == Some(challenge.clone())
                && topics
                    .get(1)
                    .and_then(|v| Symbol::try_from_val(&self.env, &v).ok())
                    == Some(name.clone())
        })
    }

    /// Create a fully closed challenge ready for archiving
    fn create_closed_challenge(&self, creator: &Address) -> u64 {
        let config = self.config(ChallengeKind::TotalSaved, 1_000);
        let id = self.create(&config, creator);

        // Add participants and complete the challenge
        let p1 = self.joined(id, 10_000);
        let p2 = self.joined(id, 10_000);

        self.client.deposit(&p1, &id, &1_000);
        self.end(id);

        // Settle all participants to reach Closed status
        self.client.settle(&id, &p1);
        self.client.settle(&id, &p2);

        // Verify it's closed
        assert_eq!(
            self.client.get_challenge(&id).status,
            ChallengeStatus::Closed
        );
        id
    }
}

// ── Archive Tests ──────────────────────────────────────────────────────────

#[test]
fn creator_can_archive_closed_challenge() {
    let c = setup();
    let creator = Address::generate(&c.env);
    let id = c.create_closed_challenge(&creator);

    // Archive the challenge
    c.client.archive_challenge(&id, &creator);
    assert!(c.emitted("archived"));

    // Verify status is now Archived
    let challenge = c.client.get_challenge(&id);
    assert_eq!(challenge.status, ChallengeStatus::Archived);
    assert_eq!(challenge.creator, creator);
}

#[test]
fn archive_rejects_non_creator() {
    let c = setup();
    let creator = Address::generate(&c.env);
    let stranger = Address::generate(&c.env);
    let id = c.create_closed_challenge(&creator);

    // Non-creator cannot archive
    assert_eq!(
        c.client.try_archive_challenge(&id, &stranger),
        Err(Ok(Error::CannotArchive))
    );

    // Challenge remains Closed
    assert_eq!(c.client.get_challenge(&id).status, ChallengeStatus::Closed);
}

#[test]
fn archive_rejects_non_closed_challenges() {
    let c = setup();
    let creator = Address::generate(&c.env);
    let config = c.config(ChallengeKind::TotalSaved, 1_000);

    // Try to archive an Open challenge
    let id = c.create(&config, &creator);
    assert_eq!(c.client.get_challenge(&id).status, ChallengeStatus::Open);
    assert_eq!(
        c.client.try_archive_challenge(&id, &creator),
        Err(Ok(Error::CannotArchive))
    );

    // Try to archive a Settling challenge
    c.joined(id, 10_000);
    c.joined(id, 10_000);
    c.end(id);
    assert_eq!(c.client.get_challenge(&id).status, ChallengeStatus::Open);

    // Settle one participant to trigger Settling status
    let participants = c.client.get_participants(&id);
    c.client.settle(&id, &participants.get(0).unwrap());
    assert_eq!(
        c.client.get_challenge(&id).status,
        ChallengeStatus::Settling
    );

    assert_eq!(
        c.client.try_archive_challenge(&id, &creator),
        Err(Ok(Error::CannotArchive))
    );
}

#[test]
fn archive_rejects_nonexistent_challenge() {
    let c = setup();
    let creator = Address::generate(&c.env);

    assert_eq!(
        c.client.try_archive_challenge(&999, &creator),
        Err(Ok(Error::NotFound))
    );
}

#[test]
fn cannot_archive_already_archived_challenge() {
    let c = setup();
    let creator = Address::generate(&c.env);
    let id = c.create_closed_challenge(&creator);

    // Archive once - succeeds
    c.client.archive_challenge(&id, &creator);
    assert_eq!(
        c.client.get_challenge(&id).status,
        ChallengeStatus::Archived
    );

    // Try to archive again - fails
    assert_eq!(
        c.client.try_archive_challenge(&id, &creator),
        Err(Ok(Error::CannotArchive))
    );
}

// ── Restore Tests ──────────────────────────────────────────────────────────

#[test]
fn creator_can_restore_archived_challenge() {
    let c = setup();
    let creator = Address::generate(&c.env);
    let id = c.create_closed_challenge(&creator);

    // Archive the challenge
    c.client.archive_challenge(&id, &creator);
    assert_eq!(
        c.client.get_challenge(&id).status,
        ChallengeStatus::Archived
    );

    // Restore the challenge
    c.client.restore_challenge(&id, &creator);
    assert!(c.emitted("restored"));

    // Verify status is back to Closed
    let challenge = c.client.get_challenge(&id);
    assert_eq!(challenge.status, ChallengeStatus::Closed);
    assert_eq!(challenge.creator, creator);
}

#[test]
fn restore_rejects_non_creator() {
    let c = setup();
    let creator = Address::generate(&c.env);
    let stranger = Address::generate(&c.env);
    let id = c.create_closed_challenge(&creator);

    // Archive as creator
    c.client.archive_challenge(&id, &creator);

    // Non-creator cannot restore
    assert_eq!(
        c.client.try_restore_challenge(&id, &stranger),
        Err(Ok(Error::CannotRestore))
    );

    // Challenge remains Archived
    assert_eq!(
        c.client.get_challenge(&id).status,
        ChallengeStatus::Archived
    );
}

#[test]
fn restore_rejects_non_archived_challenges() {
    let c = setup();
    let creator = Address::generate(&c.env);
    let id = c.create_closed_challenge(&creator);

    // Try to restore a Closed (not archived) challenge
    assert_eq!(c.client.get_challenge(&id).status, ChallengeStatus::Closed);
    assert_eq!(
        c.client.try_restore_challenge(&id, &creator),
        Err(Ok(Error::CannotRestore))
    );
}

#[test]
fn restore_rejects_nonexistent_challenge() {
    let c = setup();
    let creator = Address::generate(&c.env);

    assert_eq!(
        c.client.try_restore_challenge(&999, &creator),
        Err(Ok(Error::NotFound))
    );
}

// ── Archive/Restore Cycle Tests ────────────────────────────────────────────

#[test]
fn multiple_archive_restore_cycles_work() {
    let c = setup();
    let creator = Address::generate(&c.env);
    let id = c.create_closed_challenge(&creator);

    // First cycle
    c.client.archive_challenge(&id, &creator);
    assert_eq!(
        c.client.get_challenge(&id).status,
        ChallengeStatus::Archived
    );

    c.client.restore_challenge(&id, &creator);
    assert_eq!(c.client.get_challenge(&id).status, ChallengeStatus::Closed);

    // Second cycle
    c.client.archive_challenge(&id, &creator);
    assert_eq!(
        c.client.get_challenge(&id).status,
        ChallengeStatus::Archived
    );

    c.client.restore_challenge(&id, &creator);
    assert_eq!(c.client.get_challenge(&id).status, ChallengeStatus::Closed);

    // Third cycle
    c.client.archive_challenge(&id, &creator);
    assert_eq!(
        c.client.get_challenge(&id).status,
        ChallengeStatus::Archived
    );

    c.client.restore_challenge(&id, &creator);
    assert_eq!(c.client.get_challenge(&id).status, ChallengeStatus::Closed);
}

#[test]
fn archived_challenge_data_persists_correctly() {
    let c = setup();
    let creator = Address::generate(&c.env);
    let config = c.config(ChallengeKind::TotalSaved, 1_000);
    let id = c.create(&config, &creator);

    let p1 = c.joined(id, 10_000);
    let p2 = c.joined(id, 10_000);

    c.client.deposit(&p1, &id, &2_500);
    c.client.deposit(&p2, &id, &500);

    c.end(id);
    c.client.settle(&id, &p1);
    c.client.settle(&id, &p2);

    let original = c.client.get_challenge(&id);
    let original_p1 = c.client.get_participant(&id, &p1);
    let original_p2 = c.client.get_participant(&id, &p2);

    // Archive and restore
    c.client.archive_challenge(&id, &creator);
    c.client.restore_challenge(&id, &creator);

    // Verify all data is preserved
    let restored = c.client.get_challenge(&id);
    assert_eq!(restored.id, original.id);
    assert_eq!(restored.creator, original.creator);
    assert_eq!(restored.participant_count, original.participant_count);
    assert_eq!(restored.winners, original.winners);
    assert_eq!(restored.prize_pool, original.prize_pool);
    assert_eq!(restored.status, ChallengeStatus::Closed);

    // Verify participant data is intact
    let restored_p1 = c.client.get_participant(&id, &p1);
    let restored_p2 = c.client.get_participant(&id, &p2);
    assert_eq!(restored_p1, original_p1);
    assert_eq!(restored_p2, original_p2);
}

#[test]
fn multiple_challenges_can_be_archived_independently() {
    let c = setup();
    let creator1 = Address::generate(&c.env);
    let creator2 = Address::generate(&c.env);

    let id1 = c.create_closed_challenge(&creator1);

    // Reset time for second challenge
    c.env.ledger().with_mut(|l| l.timestamp = START);

    let id2 = c.create_closed_challenge(&creator2);

    // Archive both
    c.client.archive_challenge(&id1, &creator1);
    c.client.archive_challenge(&id2, &creator2);

    assert_eq!(
        c.client.get_challenge(&id1).status,
        ChallengeStatus::Archived
    );
    assert_eq!(
        c.client.get_challenge(&id2).status,
        ChallengeStatus::Archived
    );

    // Restore only the first one
    c.client.restore_challenge(&id1, &creator1);

    assert_eq!(c.client.get_challenge(&id1).status, ChallengeStatus::Closed);
    assert_eq!(
        c.client.get_challenge(&id2).status,
        ChallengeStatus::Archived
    );

    // Restore the second one
    c.client.restore_challenge(&id2, &creator2);

    assert_eq!(c.client.get_challenge(&id1).status, ChallengeStatus::Closed);
    assert_eq!(c.client.get_challenge(&id2).status, ChallengeStatus::Closed);
}

// ── Event Emission Tests ───────────────────────────────────────────────────

#[test]
fn archive_emits_correct_event() {
    let c = setup();
    let creator = Address::generate(&c.env);
    let id = c.create_closed_challenge(&creator);

    c.client.archive_challenge(&id, &creator);

    // Check for the archived event
    let events = c.env.events().all();
    let archived_event = events.iter().rev().find(|(contract, topics, _)| {
        if contract != &c.client.address {
            return false;
        }
        let challenge_symbol = topics
            .get(0)
            .and_then(|v| Symbol::try_from_val(&c.env, &v).ok());
        let event_name = topics
            .get(1)
            .and_then(|v| Symbol::try_from_val(&c.env, &v).ok());

        challenge_symbol == Some(Symbol::new(&c.env, "challenge"))
            && event_name == Some(Symbol::new(&c.env, "archived"))
    });

    assert!(archived_event.is_some());
}

#[test]
fn restore_emits_correct_event() {
    let c = setup();
    let creator = Address::generate(&c.env);
    let id = c.create_closed_challenge(&creator);

    c.client.archive_challenge(&id, &creator);
    c.client.restore_challenge(&id, &creator);

    // Check for the restored event
    let events = c.env.events().all();
    let restored_event = events.iter().rev().find(|(contract, topics, _)| {
        if contract != &c.client.address {
            return false;
        }
        let challenge_symbol = topics
            .get(0)
            .and_then(|v| Symbol::try_from_val(&c.env, &v).ok());
        let event_name = topics
            .get(1)
            .and_then(|v| Symbol::try_from_val(&c.env, &v).ok());

        challenge_symbol == Some(Symbol::new(&c.env, "challenge"))
            && event_name == Some(Symbol::new(&c.env, "restored"))
    });

    assert!(restored_event.is_some());
}

// ── Edge Cases and Integration ─────────────────────────────────────────────

#[test]
fn archived_challenge_cannot_be_joined() {
    let c = setup();
    let creator = Address::generate(&c.env);
    let id = c.create_closed_challenge(&creator);

    c.client.archive_challenge(&id, &creator);

    let new_participant = c.funded(10_000);
    // Attempting to join an archived challenge should fail
    // (ChallengeEnded because archived challenges are past their deadline and closed)
    assert_eq!(
        c.client.try_join(&new_participant, &id),
        Err(Ok(Error::ChallengeEnded))
    );
}

#[test]
fn archived_challenge_cannot_receive_deposits() {
    let c = setup();
    let creator = Address::generate(&c.env);
    let config = c.config(ChallengeKind::TotalSaved, 1_000);
    let id = c.create(&config, &creator);

    let participant = c.joined(id, 10_000);
    let p2 = c.joined(id, 10_000);
    c.end(id);

    c.client.settle(&id, &participant);
    c.client.settle(&id, &p2);

    c.client.archive_challenge(&id, &creator);

    // Attempting to deposit to an archived challenge should fail
    assert_eq!(
        c.client.try_deposit(&participant, &id, &500),
        Err(Ok(Error::ChallengeEnded))
    );
}

#[test]
fn archived_challenge_participants_remain_accessible() {
    let c = setup();
    let creator = Address::generate(&c.env);
    let config = c.config(ChallengeKind::TotalSaved, 1_000);
    let id = c.create(&config, &creator);

    let p1 = c.joined(id, 10_000);
    let p2 = c.joined(id, 10_000);

    c.client.deposit(&p1, &id, &1_000);
    c.end(id);

    c.client.settle(&id, &p1);
    c.client.settle(&id, &p2);

    // Archive the challenge
    c.client.archive_challenge(&id, &creator);

    // Participant data should still be accessible
    let participant_data = c.client.get_participant(&id, &p1);
    assert_eq!(participant_data.saved, 1_000);
    assert!(participant_data.settled);

    let participants = c.client.get_participants(&id);
    assert_eq!(participants.len(), 2);
    assert_eq!(participants.get(0), Some(p1.clone()));
    assert_eq!(participants.get(1), Some(p2.clone()));
}

#[test]
fn cannot_settle_archived_challenge() {
    let c = setup();
    let creator = Address::generate(&c.env);
    let config = c.config(ChallengeKind::TotalSaved, 1_000);
    let id = c.create(&config, &creator);

    let p1 = c.joined(id, 10_000);
    let p2 = c.joined(id, 10_000);

    c.client.deposit(&p1, &id, &1_000);
    c.end(id);

    // Settle only one participant
    c.client.settle(&id, &p1);

    // Now close by settling the second
    c.client.settle(&id, &p2);

    // Archive the challenge
    c.client.archive_challenge(&id, &creator);

    // Trying to settle an already-settled participant in archived state
    assert_eq!(
        c.client.try_settle(&id, &p1),
        Err(Ok(Error::AlreadySettled))
    );
}

#[test]
fn archive_preserves_all_challenge_kinds() {
    let c = setup();
    let creator = Address::generate(&c.env);

    // Test TotalSaved
    let config_total = c.config(ChallengeKind::TotalSaved, 1_000);
    let id_total = c.create(&config_total, &creator);
    let p1 = c.joined(id_total, 10_000);
    let p2 = c.joined(id_total, 10_000);
    c.client.deposit(&p1, &id_total, &1_000);
    c.end(id_total);
    c.client.settle(&id_total, &p1);
    c.client.settle(&id_total, &p2);

    c.client.archive_challenge(&id_total, &creator);
    assert_eq!(
        c.client.get_challenge(&id_total).config.kind,
        ChallengeKind::TotalSaved
    );

    // Reset time for next challenge
    c.env.ledger().with_mut(|l| l.timestamp = START);

    // Test Consistency
    let config_consistency = c.config(ChallengeKind::Consistency, 3);
    let id_consistency = c.create(&config_consistency, &creator);
    let p3 = c.joined(id_consistency, 10_000);
    let p4 = c.joined(id_consistency, 10_000);
    c.end(id_consistency);
    c.client.settle(&id_consistency, &p3);
    c.client.settle(&id_consistency, &p4);

    c.client.archive_challenge(&id_consistency, &creator);
    assert_eq!(
        c.client.get_challenge(&id_consistency).config.kind,
        ChallengeKind::Consistency
    );

    // Reset time for next challenge
    c.env.ledger().with_mut(|l| l.timestamp = START);

    // Test GrowthRate
    let config_growth = c.config(ChallengeKind::GrowthRate, 5_000);
    let id_growth = c.create(&config_growth, &creator);
    let p5 = c.joined(id_growth, 10_000);
    let p6 = c.joined(id_growth, 10_000);
    c.end(id_growth);
    c.client.settle(&id_growth, &p5);
    c.client.settle(&id_growth, &p6);

    c.client.archive_challenge(&id_growth, &creator);
    assert_eq!(
        c.client.get_challenge(&id_growth).config.kind,
        ChallengeKind::GrowthRate
    );

    // All remain archived
    assert_eq!(
        c.client.get_challenge(&id_total).status,
        ChallengeStatus::Archived
    );
    assert_eq!(
        c.client.get_challenge(&id_consistency).status,
        ChallengeStatus::Archived
    );
    assert_eq!(
        c.client.get_challenge(&id_growth).status,
        ChallengeStatus::Archived
    );
}

#[test]
fn restored_challenge_maintains_winner_and_prize_data() {
    let c = setup();
    let creator = Address::generate(&c.env);
    let config = c.config(ChallengeKind::TotalSaved, 1_000);
    let id = c.create(&config, &creator);

    let winner = c.joined(id, 10_000);
    let loser = c.joined(id, 10_000);

    c.client.deposit(&winner, &id, &1_000);
    c.end(id);

    c.client.settle(&id, &winner);
    c.client.settle(&id, &loser);

    let before_archive = c.client.get_challenge(&id);
    assert_eq!(before_archive.winners, 1);
    assert_eq!(before_archive.prize_pool, 200); // 20% of 1000

    c.client.archive_challenge(&id, &creator);
    c.client.restore_challenge(&id, &creator);

    let after_restore = c.client.get_challenge(&id);
    assert_eq!(after_restore.winners, before_archive.winners);
    assert_eq!(after_restore.prize_pool, before_archive.prize_pool);
    assert_eq!(after_restore.prize_paid, before_archive.prize_paid);
    assert_eq!(
        after_restore.winners_settled,
        before_archive.winners_settled
    );
    assert_eq!(after_restore.settled_count, before_archive.settled_count);
}
