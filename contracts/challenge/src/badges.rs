//! Creator-managed participant badge awards and revocations.

use soroban_sdk::{Address, Env, String, Symbol, Vec};

use crate::types::{BadgeState, DataKey, Error};
use crate::{bump, extend_instance_ttl, load_challenge, load_participant};

/// Maximum UTF-8 byte length for a badge name.
pub const MAX_BADGE_NAME_LEN: u32 = 32;

/// Maximum distinct badges one participant may receive for a challenge.
pub const MAX_BADGES_PER_PARTICIPANT: u32 = 20;

/// Award or re-award a named badge to a challenge participant.
pub fn award(
    env: &Env,
    creator: Address,
    challenge_id: u64,
    participant: Address,
    name: String,
) -> Result<BadgeState, Error> {
    creator.require_auth();
    extend_instance_ttl(env);

    let challenge = load_challenge(env, challenge_id)?;
    if challenge.creator != creator {
        return Err(Error::Unauthorized);
    }
    validate_name(&name)?;
    load_participant(env, challenge_id, participant.clone()).ok_or(Error::NotAParticipant)?;

    let badge_key = DataKey::Badge(challenge_id, participant.clone(), name.clone());
    let list_key = DataKey::ParticipantBadges(challenge_id, participant.clone());
    let mut names: Vec<String> = env
        .storage()
        .persistent()
        .get(&list_key)
        .unwrap_or(Vec::new(env));
    let now = env.ledger().timestamp();
    let state: BadgeState = if let Some(mut existing) =
        env.storage().persistent().get(&badge_key)
    {
        if !existing.revoked {
            return Err(Error::BadgeAlreadyAwarded);
        }
        if env.storage().persistent().has(&list_key) {
            bump(env, &list_key);
        }
        existing.awarded_by = creator.clone();
        existing.awarded_at = now;
        existing.revoked = false;
        existing.revoked_at = 0;
        existing
    } else {
        if names.len() >= MAX_BADGES_PER_PARTICIPANT {
            return Err(Error::BadgeLimitReached);
        }
        names.push_back(name.clone());
        env.storage().persistent().set(&list_key, &names);
        bump(env, &list_key);

        BadgeState {
            challenge_id,
            participant: participant.clone(),
            name: name.clone(),
            awarded_by: creator.clone(),
            awarded_at: now,
            revoked: false,
            revoked_at: 0,
        }
    };

    env.storage().persistent().set(&badge_key, &state);
    bump(env, &badge_key);
    env.events().publish(
        (Symbol::new(env, "BadgeAwarded"), challenge_id),
        (challenge_id, creator, participant, name, now),
    );
    Ok(state)
}

/// Revoke an active badge. Returns its updated persistent state.
pub fn revoke(
    env: &Env,
    creator: Address,
    challenge_id: u64,
    participant: Address,
    name: String,
) -> Result<BadgeState, Error> {
    creator.require_auth();
    extend_instance_ttl(env);

    let challenge = load_challenge(env, challenge_id)?;
    if challenge.creator != creator {
        return Err(Error::Unauthorized);
    }
    validate_name(&name)?;

    let key = DataKey::Badge(challenge_id, participant.clone(), name.clone());
    let mut state: BadgeState = env
        .storage()
        .persistent()
        .get(&key)
        .ok_or(Error::BadgeNotFound)?;
    if state.revoked {
        return Err(Error::BadgeAlreadyRevoked);
    }
    bump(env, &key);
    let list_key = DataKey::ParticipantBadges(challenge_id, participant.clone());
    if env.storage().persistent().has(&list_key) {
        bump(env, &list_key);
    }

    let now = env.ledger().timestamp();
    state.revoked = true;
    state.revoked_at = now;
    env.storage().persistent().set(&key, &state);
    bump(env, &key);
    env.events().publish(
        (Symbol::new(env, "BadgeRevoked"), challenge_id),
        (challenge_id, creator, participant, name, now),
    );
    Ok(state)
}

fn validate_name(name: &String) -> Result<(), Error> {
    if name.len() == 0 || name.len() > MAX_BADGE_NAME_LEN {
        return Err(Error::InvalidBadge);
    }
    Ok(())
}
