use soroban_sdk::{Address, Env, Symbol};

use crate::{
    bump, extend_instance_ttl, join_challenge, load_challenge, load_participant, DataKey, Error,
    Invite, InviteStatus,
};

pub(super) fn send_invite(
    env: &Env,
    inviter: Address,
    challenge_id: u64,
    invitee: Address,
) -> Result<Invite, Error> {
    inviter.require_auth();
    extend_instance_ttl(env);

    let challenge = load_challenge(env, challenge_id)?;
    if challenge.creator != inviter {
        return Err(Error::Unauthorized);
    }
    if challenge.status != crate::ChallengeStatus::Open
        || env.ledger().timestamp() >= challenge.config.deadline
    {
        return Err(Error::ChallengeEnded);
    }
    if inviter == invitee {
        return Err(Error::InvalidInvite);
    }
    if load_participant(env, challenge_id, invitee.clone()).is_some() {
        return Err(Error::AlreadyJoined);
    }
    if load_invite(env, challenge_id, invitee.clone()).is_some() {
        return Err(Error::AlreadyInvited);
    }

    let pending = pending_invite_count(env, challenge_id);
    if challenge
        .participant_count
        .checked_add(pending)
        .ok_or(Error::Overflow)?
        >= challenge.config.max_participants
    {
        return Err(Error::ChallengeFull);
    }

    let sent_at = env.ledger().timestamp();
    let invite = Invite {
        challenge_id,
        inviter: inviter.clone(),
        invitee: invitee.clone(),
        status: InviteStatus::Pending,
        sent_at,
        accepted_at: None,
    };
    let pending = pending.checked_add(1).ok_or(Error::Overflow)?;
    save_invite(env, &invite);
    save_pending_invite_count(env, challenge_id, pending);

    env.events().publish(
        (
            Symbol::new(env, "InviteSent"),
            challenge_id,
            inviter,
            invitee,
        ),
        sent_at,
    );
    Ok(invite)
}

pub(super) fn accept_invite(
    env: &Env,
    invitee: Address,
    challenge_id: u64,
) -> Result<Invite, Error> {
    invitee.require_auth();
    extend_instance_ttl(env);

    let mut invite =
        load_invite(env, challenge_id, invitee.clone()).ok_or(Error::InviteNotFound)?;
    if invite.status == InviteStatus::Accepted {
        return Err(Error::InviteAlreadyAccepted);
    }

    join_challenge(env, invitee.clone(), challenge_id, true)?;

    let accepted_at = env.ledger().timestamp();
    invite.status = InviteStatus::Accepted;
    invite.accepted_at = Some(accepted_at);
    save_invite(env, &invite);

    env.events().publish(
        (
            Symbol::new(env, "InviteAccepted"),
            challenge_id,
            invite.inviter.clone(),
            invitee,
        ),
        accepted_at,
    );
    Ok(invite)
}

fn load_invite(env: &Env, challenge_id: u64, invitee: Address) -> Option<Invite> {
    let key = DataKey::Invite(challenge_id, invitee);
    let value = env.storage().persistent().get(&key);
    if value.is_some() {
        bump(env, &key);
    }
    value
}

pub(super) fn has_pending_invite(env: &Env, challenge_id: u64, invitee: Address) -> bool {
    load_invite(env, challenge_id, invitee)
        .map(|invite| invite.status == InviteStatus::Pending)
        .unwrap_or(false)
}

fn save_invite(env: &Env, invite: &Invite) {
    let key = DataKey::Invite(invite.challenge_id, invite.invitee.clone());
    env.storage().persistent().set(&key, invite);
    bump(env, &key);
}

pub(super) fn pending_invite_count(env: &Env, challenge_id: u64) -> u32 {
    let key = DataKey::PendingInvites(challenge_id);
    let value = env.storage().persistent().get(&key);
    if value.is_some() {
        bump(env, &key);
    }
    value.unwrap_or(0)
}

pub(super) fn save_pending_invite_count(env: &Env, challenge_id: u64, count: u32) {
    let key = DataKey::PendingInvites(challenge_id);
    env.storage().persistent().set(&key, &count);
    bump(env, &key);
}
