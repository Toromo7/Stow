//! Configurable participant-cap storage and enforcement.

use soroban_sdk::{Address, Env, Symbol};

use crate::types::{DataKey, Error, ParticipantCap};
use crate::{bump, extend_instance_ttl, load_challenge, Challenge, ChallengeStatus};

/// Configure or update the participant cap for a challenge.
pub fn set(env: &Env, caller: Address, challenge_id: u64, limit: u32) -> Result<(), Error> {
    extend_instance_ttl(env);
    caller.require_auth();

    let challenge = load_challenge(env, challenge_id)?;
    if challenge.creator != caller {
        return Err(Error::Unauthorized);
    }
    if challenge.status != ChallengeStatus::Open
        || env.ledger().timestamp() >= challenge.config.deadline
    {
        return Err(Error::ChallengeEnded);
    }
    if limit == 0 {
        return Err(Error::InvalidParameters);
    }
    if limit < challenge.participant_count {
        return Err(Error::InvalidParameters);
    }

    let reached = challenge.participant_count >= limit;
    let key = DataKey::ParticipantCap(challenge_id);
    let existing: Option<ParticipantCap> = env.storage().persistent().get(&key);
    let record = ParticipantCap {
        challenge_id,
        limit,
        set_at: env.ledger().timestamp(),
        reached,
        reached_at: if reached {
            existing
                .as_ref()
                .filter(|state| state.reached)
                .map(|state| state.reached_at)
                .unwrap_or(env.ledger().timestamp())
        } else {
            0
        },
    };

    if existing.as_ref() != Some(&record) {
        env.storage().persistent().set(&key, &record);
        bump(env, &key);
    }

    env.events().publish(
        (Symbol::new(env, "ParticipantCapSet"), challenge_id),
        (challenge_id, caller, limit, record.set_at),
    );
    Ok(())
}

/// Check whether the configured cap has been reached.
/// A challenge without a cap returns `false`.
pub fn check(env: &Env, challenge_id: u64) -> Result<bool, Error> {
    extend_instance_ttl(env);
    let challenge = load_challenge(env, challenge_id)?;
    let key = DataKey::ParticipantCap(challenge_id);
    let mut record: ParticipantCap = match env.storage().persistent().get(&key) {
        Some(record) => record,
        None => return Ok(false),
    };
    bump(env, &key);

    let reached = challenge.participant_count >= record.limit;
    if reached && !record.reached {
        record.reached = true;
        record.reached_at = env.ledger().timestamp();
        env.storage().persistent().set(&key, &record);
        bump(env, &key);
        env.events().publish(
            (Symbol::new(env, "ParticipantCapReached"), challenge_id),
            (
                challenge_id,
                record.limit,
                challenge.participant_count,
                record.reached_at,
            ),
        );
    }
    Ok(reached)
}

/// Internal join guard. A missing cap leaves the existing `max_participants`
/// behavior unchanged.
pub fn is_full(env: &Env, challenge_id: u64, challenge: &Challenge) -> bool {
    let key = DataKey::ParticipantCap(challenge_id);
    let record: Option<ParticipantCap> = env.storage().persistent().get(&key);
    match record {
        Some(record) => {
            bump(env, &key);
            challenge.participant_count >= record.limit
        }
        None => false,
    }
}

/// Read the configured cap, if present.
pub fn get(env: &Env, challenge_id: u64) -> Option<ParticipantCap> {
    let key = DataKey::ParticipantCap(challenge_id);
    let record = env.storage().persistent().get(&key);
    if record.is_some() {
        bump(env, &key);
    }
    record
}
