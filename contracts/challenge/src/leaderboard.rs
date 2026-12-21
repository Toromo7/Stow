//! Creator-managed challenge scores and sorted leaderboard queries.

use soroban_sdk::{Address, Env, Symbol, Vec};

use crate::types::{DataKey, Error, LeaderboardEntry};
use crate::{
    bump, extend_instance_ttl, load_challenge, load_participant, load_participants, ChallengeStatus,
};

/// Initialize a joined participant's leaderboard entry with a score of zero.
pub fn initialize(env: &Env, challenge_id: u64, participant: Address, joined_at: u64) {
    let key = DataKey::Score(challenge_id, participant.clone());
    if !env.storage().persistent().has(&key) {
        let entry = LeaderboardEntry {
            challenge_id,
            participant,
            score: 0,
            updated_at: joined_at,
        };
        env.storage().persistent().set(&key, &entry);
    }
    bump(env, &key);
}

/// Update one joined participant's score. Only the challenge creator may set
/// scores, and only while the challenge is open.
pub fn update(
    env: &Env,
    creator: Address,
    challenge_id: u64,
    participant: Address,
    score: i128,
) -> Result<(), Error> {
    extend_instance_ttl(env);
    creator.require_auth();

    let challenge = load_challenge(env, challenge_id)?;
    if challenge.creator != creator {
        return Err(Error::Unauthorized);
    }
    if challenge.status != ChallengeStatus::Open
        || env.ledger().timestamp() >= challenge.config.deadline
    {
        return Err(Error::ChallengeEnded);
    }
    if score < 0 {
        return Err(Error::InvalidScore);
    }
    load_participant(env, challenge_id, participant.clone()).ok_or(Error::NotAParticipant)?;

    let key = DataKey::Score(challenge_id, participant.clone());
    let previous: Option<LeaderboardEntry> = env.storage().persistent().get(&key);
    let previous_score = previous.as_ref().map(|entry| entry.score).unwrap_or(0);
    let entry = LeaderboardEntry {
        challenge_id,
        participant: participant.clone(),
        score,
        updated_at: env.ledger().timestamp(),
    };
    env.storage().persistent().set(&key, &entry);
    bump(env, &key);

    env.events().publish(
        (Symbol::new(env, "ScoreUpdated"), challenge_id),
        (
            challenge_id,
            creator,
            participant,
            previous_score,
            score,
            entry.updated_at,
        ),
    );
    Ok(())
}

/// Return entries sorted by descending score, preserving join order for ties.
pub fn get(env: &Env, challenge_id: u64) -> Result<Vec<LeaderboardEntry>, Error> {
    extend_instance_ttl(env);
    load_challenge(env, challenge_id)?;

    let participants = load_participants(env, challenge_id)?;
    let mut leaderboard = Vec::new(env);
    for participant in participants.iter() {
        let key = DataKey::Score(challenge_id, participant.clone());
        let entry: LeaderboardEntry = match env.storage().persistent().get(&key) {
            Some(entry) => {
                bump(env, &key);
                entry
            }
            None => LeaderboardEntry {
                challenge_id,
                participant,
                score: 0,
                updated_at: 0,
            },
        };
        insert_sorted(env, &mut leaderboard, entry);
    }

    env.events().publish(
        (Symbol::new(env, "LeaderboardQueried"), challenge_id),
        (challenge_id, leaderboard.len(), env.ledger().timestamp()),
    );
    Ok(leaderboard)
}

/// Insert after any existing equal scores, keeping stable join-order ties.
fn insert_sorted(env: &Env, leaderboard: &mut Vec<LeaderboardEntry>, entry: LeaderboardEntry) {
    let mut sorted = Vec::new(env);
    let mut inserted = false;
    for current in leaderboard.iter() {
        if !inserted && entry.score > current.score {
            sorted.push_back(entry.clone());
            inserted = true;
        }
        sorted.push_back(current);
    }
    if !inserted {
        sorted.push_back(entry);
    }
    *leaderboard = sorted;
}
