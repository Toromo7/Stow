//! Two-step policy transfers.
//!
//! 1. **Initiate** — the policy holder calls [`transfer_policy`] naming the
//!    new holder. Calling it again replaces the pending transfer.
//! 2. **Accept** — the new holder calls [`accept_policy_transfer`]; the
//!    policy's holder changes and the pending transfer is cleared.
//!
//! Only active, in-term policies without a pending claim or an open claim
//! escalation can change hands, so claims always pay the holder who filed
//! them.

use soroban_sdk::{contracttype, Address, Env, Symbol};

use crate::{
    config, load_persistent, load_policy, save_persistent, save_policy, DataKey, Error, Policy,
    PolicyStatus,
};

/// A policy transfer waiting for the new holder to accept it.
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct PolicyTransfer {
    pub policy_id: u64,
    pub from: Address,
    pub to: Address,
    pub initiated_at: u64,
}

pub(crate) fn get_policy_transfer(env: &Env, policy_id: u64) -> Result<PolicyTransfer, Error> {
    load_persistent(env, &DataKey::PolicyTransfer(policy_id)).ok_or(Error::TransferNotFound)
}

/// Errors when `policy` cannot change hands right now.
fn ensure_transferable(env: &Env, policy: &Policy) -> Result<(), Error> {
    let now = env.ledger().timestamp();
    if policy.status != PolicyStatus::Active || now >= policy.end {
        return Err(Error::PolicyInactive);
    }
    let storage = env.storage().persistent();
    if storage.has(&DataKey::PendingClaim(policy.id))
        || storage.has(&DataKey::OpenEscalation(policy.id))
    {
        return Err(Error::ClaimPending);
    }
    Ok(())
}

/// Start transferring `policy_id` from its holder to `to`.
///
/// Errors: `PolicyNotFound`, `Unauthorized` (caller is not the holder),
/// `InvalidParameters` (`to` is the current holder), `PolicyInactive`,
/// `ClaimPending`.
pub(crate) fn transfer_policy(
    env: &Env,
    holder: Address,
    policy_id: u64,
    to: Address,
) -> Result<PolicyTransfer, Error> {
    config(env)?;
    holder.require_auth();

    let policy = load_policy(env, policy_id)?;
    if policy.holder != holder {
        return Err(Error::Unauthorized);
    }
    if to == holder {
        return Err(Error::InvalidParameters);
    }
    ensure_transferable(env, &policy)?;

    let transfer = PolicyTransfer {
        policy_id,
        from: holder.clone(),
        to: to.clone(),
        initiated_at: env.ledger().timestamp(),
    };
    save_persistent(env, &DataKey::PolicyTransfer(policy_id), &transfer);

    env.events().publish(
        (Symbol::new(env, "policy_transfer_initiated"), holder),
        (policy_id, to),
    );
    Ok(transfer)
}

/// Accept a pending transfer of `policy_id`; `new_holder` becomes its holder.
///
/// Errors: `PolicyNotFound`, `TransferNotFound`, `Unauthorized` (caller is
/// not the named recipient, or the policy changed hands since),
/// `PolicyInactive`, `ClaimPending`.
pub(crate) fn accept_policy_transfer(
    env: &Env,
    new_holder: Address,
    policy_id: u64,
) -> Result<Policy, Error> {
    config(env)?;
    new_holder.require_auth();

    let mut policy = load_policy(env, policy_id)?;
    let transfer = get_policy_transfer(env, policy_id)?;
    if transfer.to != new_holder || transfer.from != policy.holder {
        return Err(Error::Unauthorized);
    }
    ensure_transferable(env, &policy)?;

    policy.holder = new_holder.clone();
    save_policy(env, &policy);
    env.storage()
        .persistent()
        .remove(&DataKey::PolicyTransfer(policy_id));

    env.events().publish(
        (Symbol::new(env, "policy_transfer_accepted"), new_holder),
        (policy_id, transfer.from),
    );
    Ok(policy)
}
