//! Creator-controlled challenge pause and resume.

use soroban_sdk::{Address, Env, Symbol};

use crate::types::{DataKey, Error, PauseState};
use crate::{
    bump, extend_instance_ttl, load_challenge, save_challenge, ChallengeStatus,
};

/// Initialize persistent pause state when a challenge is created.
pub fn initialize(env: &Env, challenge_id: u64) {
    let key = DataKey::Pause(challenge_id);
    let state = PauseState {
        challenge_id,
        paused: false,
        paused_at: 0,
        total_paused: 0,
        pause_count: 0,
        last_resumed_at: 0,
    };
    env.storage().persistent().set(&key, &state);
    bump(env, &key);
}

/// Pause an active challenge.
pub fn pause(env: &Env, creator: Address, challenge_id: u64) -> Result<PauseState, Error> {
    creator.require_auth();
    extend_instance_ttl(env);

    let challenge = load_challenge(env, challenge_id)?;
    if challenge.creator != creator {
        return Err(Error::Unauthorized);
    }

    let mut state = load_state(env, challenge_id);
    if state.paused {
        return Err(Error::InvalidPauseState);
    }
    let now = env.ledger().timestamp();
    if challenge.status != ChallengeStatus::Open || now >= challenge.config.deadline {
        return Err(Error::ChallengeEnded);
    }

    state.pause_count = state.pause_count.checked_add(1).ok_or(Error::Overflow)?;
    state.paused = true;
    state.paused_at = now;
    save_state(env, &state);
    env.events().publish(
        (Symbol::new(env, "ChallengePaused"), challenge_id),
        (challenge_id, creator, now),
    );
    Ok(state)
}

/// Resume a challenge, extending its deadline by the time spent paused.
pub fn resume(env: &Env, creator: Address, challenge_id: u64) -> Result<PauseState, Error> {
    creator.require_auth();
    extend_instance_ttl(env);

    let mut challenge = load_challenge(env, challenge_id)?;
    if challenge.creator != creator {
        return Err(Error::Unauthorized);
    }

    let mut state = load_state(env, challenge_id);
    if !state.paused {
        return Err(Error::InvalidPauseState);
    }
    if challenge.status != ChallengeStatus::Open {
        return Err(Error::ChallengeEnded);
    }

    let now = env.ledger().timestamp();
    let duration = now
        .checked_sub(state.paused_at)
        .ok_or(Error::InvalidTimestamp)?;
    challenge.config.deadline = challenge
        .config
        .deadline
        .checked_add(duration)
        .ok_or(Error::Overflow)?;
    state.total_paused = state
        .total_paused
        .checked_add(duration)
        .ok_or(Error::Overflow)?;
    state.paused = false;
    state.paused_at = 0;
    state.last_resumed_at = now;

    save_challenge(env, &challenge);
    save_state(env, &state);
    env.events().publish(
        (Symbol::new(env, "ChallengeResumed"), challenge_id),
        (
            challenge_id,
            creator,
            duration,
            challenge.config.deadline,
            state.total_paused,
            now,
        ),
    );
    Ok(state)
}

/// Read pause state for an existing challenge.
pub fn get(env: &Env, challenge_id: u64) -> Result<PauseState, Error> {
    extend_instance_ttl(env);
    load_challenge(env, challenge_id)?;
    Ok(load_state(env, challenge_id))
}

/// Reject gameplay operations while the challenge is paused.
pub fn ensure_active(env: &Env, challenge_id: u64) -> Result<(), Error> {
    if load_state(env, challenge_id).paused {
        return Err(Error::ChallengePaused);
    }
    Ok(())
}

/// Total paused duration used when computing active consistency periods.
pub fn total_paused(env: &Env, challenge_id: u64) -> u64 {
    load_state(env, challenge_id).total_paused
}

fn load_state(env: &Env, challenge_id: u64) -> PauseState {
    let key = DataKey::Pause(challenge_id);
    match env.storage().persistent().get(&key) {
        Some(state) => {
            bump(env, &key);
            state
        }
        None => PauseState {
            challenge_id,
            paused: false,
            paused_at: 0,
            total_paused: 0,
            pause_count: 0,
            last_resumed_at: 0,
        },
    }
}

fn save_state(env: &Env, state: &PauseState) {
    let key = DataKey::Pause(state.challenge_id);
    env.storage().persistent().set(&key, state);
    bump(env, &key);
}
