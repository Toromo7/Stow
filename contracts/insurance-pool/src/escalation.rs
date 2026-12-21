//! Escalating disputed claim rejections to the admin.
//!
//! When the incident oracle rejects a claim, the holder may dispute it:
//!
//! 1. **Escalate** — within [`ESCALATION_WINDOW`] of the rejection, the
//!    claim's holder calls [`escalate_claim`] with a 32-byte reference to
//!    their evidence (e.g. a hash of an off-chain document). A claim can be
//!    escalated once. While the escalation is open the policy cannot be
//!    expired or transferred.
//! 2. **Resolve** — the admin calls [`resolve_escalation`]:
//!    - `overturn = false` → the rejection is upheld; nothing is paid.
//!    - `overturn = true`  → the claim is paid in full, the policy marked
//!      claimed and its coverage released, as if the oracle had confirmed it.

use soroban_sdk::{contracttype, token, Address, BytesN, Env, Symbol};

use crate::{
    claims::get_claim, config, load_persistent, load_policy, require_admin, save_persistent,
    save_policy, save_stats, stats, ClaimStatus, DataKey, Error, PolicyStatus,
};

/// How long after a rejection the holder may escalate it: 30 days.
pub const ESCALATION_WINDOW: u64 = 30 * 86_400;

#[contracttype]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EscalationStatus {
    /// Awaiting the admin's decision.
    Open,
    /// The admin agreed with the rejection.
    Upheld,
    /// The admin overturned the rejection and the claim was paid.
    Overturned,
}

#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct Escalation {
    pub claim_id: u64,
    pub policy_id: u64,
    pub holder: Address,
    /// Reference to the holder's evidence.
    pub reason: BytesN<32>,
    pub status: EscalationStatus,
    pub escalated_at: u64,
    pub resolved_at: Option<u64>,
}

pub(crate) fn get_escalation(env: &Env, claim_id: u64) -> Result<Escalation, Error> {
    load_persistent(env, &DataKey::Escalation(claim_id)).ok_or(Error::EscalationNotFound)
}

/// Escalate a rejected claim for admin review.
///
/// Errors: `ClaimNotFound`, `Unauthorized` (caller is not the claim's
/// holder), `ClaimNotRejected`, `EscalationWindowClosed`, `AlreadyEscalated`.
pub(crate) fn escalate_claim(
    env: &Env,
    holder: Address,
    claim_id: u64,
    reason: BytesN<32>,
) -> Result<Escalation, Error> {
    config(env)?;
    holder.require_auth();

    let claim = get_claim(env, claim_id)?;
    if claim.holder != holder {
        return Err(Error::Unauthorized);
    }
    if claim.status != ClaimStatus::Rejected {
        return Err(Error::ClaimNotRejected);
    }
    let now = env.ledger().timestamp();
    let rejected_at = claim.resolved_at.unwrap_or(claim.filed_at);
    if now > rejected_at.saturating_add(ESCALATION_WINDOW) {
        return Err(Error::EscalationWindowClosed);
    }
    if env
        .storage()
        .persistent()
        .has(&DataKey::Escalation(claim_id))
    {
        return Err(Error::AlreadyEscalated);
    }

    let escalation = Escalation {
        claim_id,
        policy_id: claim.policy_id,
        holder: holder.clone(),
        reason: reason.clone(),
        status: EscalationStatus::Open,
        escalated_at: now,
        resolved_at: None,
    };
    save_persistent(env, &DataKey::Escalation(claim_id), &escalation);
    save_persistent(env, &DataKey::OpenEscalation(claim.policy_id), &claim_id);

    env.events().publish(
        (Symbol::new(env, "claim_escalated"), holder),
        (claim_id, claim.policy_id, reason),
    );
    Ok(escalation)
}

/// Resolve an open escalation. Admin only. Overturning pays the claim in
/// full to its holder.
///
/// Errors: `Unauthorized`, `EscalationNotFound`, `EscalationAlreadyResolved`,
/// and when overturning: `PolicyInactive` (the policy is no longer active),
/// `ClaimPending` (another claim on the policy is pending),
/// `InsufficientPoolFunds`.
pub(crate) fn resolve_escalation(
    env: &Env,
    caller: Address,
    claim_id: u64,
    overturn: bool,
) -> Result<Escalation, Error> {
    let config = require_admin(env, &caller)?;
    let mut escalation = get_escalation(env, claim_id)?;
    if escalation.status != EscalationStatus::Open {
        return Err(Error::EscalationAlreadyResolved);
    }
    let now = env.ledger().timestamp();

    if overturn {
        let mut claim = get_claim(env, claim_id)?;
        let mut policy = load_policy(env, claim.policy_id)?;
        if policy.status != PolicyStatus::Active {
            return Err(Error::PolicyInactive);
        }
        if env
            .storage()
            .persistent()
            .has(&DataKey::PendingClaim(claim.policy_id))
        {
            return Err(Error::ClaimPending);
        }
        let mut stats = stats(env);
        if claim.amount > stats.balance {
            return Err(Error::InsufficientPoolFunds);
        }

        token::Client::new(env, &config.token).transfer(
            &env.current_contract_address(),
            &claim.holder,
            &claim.amount,
        );

        stats.balance -= claim.amount;
        stats.total_payouts = stats
            .total_payouts
            .checked_add(claim.amount)
            .ok_or(Error::Overflow)?;
        stats.active_coverage = stats.active_coverage.saturating_sub(policy.coverage).max(0);
        save_stats(env, &stats);

        policy.status = PolicyStatus::Claimed;
        save_policy(env, &policy);

        claim.status = ClaimStatus::Paid;
        claim.resolved_at = Some(now);
        save_persistent(env, &DataKey::Claim(claim_id), &claim);

        escalation.status = EscalationStatus::Overturned;
    } else {
        escalation.status = EscalationStatus::Upheld;
    }

    escalation.resolved_at = Some(now);
    save_persistent(env, &DataKey::Escalation(claim_id), &escalation);
    env.storage()
        .persistent()
        .remove(&DataKey::OpenEscalation(escalation.policy_id));

    env.events().publish(
        (
            Symbol::new(env, "escalation_resolved"),
            escalation.holder.clone(),
        ),
        (claim_id, escalation.policy_id, overturn),
    );
    Ok(escalation)
}
