//! Partial payouts for pending claims.
//!
//! Some incidents are only partly covered, or settle for less than the full
//! amount claimed. Instead of waiting for the oracle to confirm the whole
//! claim, the admin can settle a pending claim for a share of its amount:
//!
//! 1. **Set** — the admin calls [`set_partial_payout`] with the share, in
//!    basis points, of the claimed amount to pay (`1..10_000`). The payout is
//!    stored against the claim and can be replaced until it is executed.
//! 2. **Execute** — the admin or the claim's holder calls
//!    [`execute_partial_payout`]. The payout is sent to the holder, the claim
//!    is marked paid, the policy marked claimed and its coverage released.

use soroban_sdk::{contracttype, token, Address, Env, Symbol};

use crate::{
    config, load_persistent, load_policy, require_admin, save_persistent, save_policy,
    save_stats, stats, ClaimStatus, DataKey, Error, PolicyStatus, BPS,
};

/// A partial settlement of a pending claim.
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct PartialPayout {
    pub claim_id: u64,
    /// Share of the claimed amount paid out, in bps (`1..10_000`).
    pub payout_bps: u32,
    /// `claim.amount * payout_bps / 10_000`, rounded down.
    pub amount: i128,
    pub set_at: u64,
    pub executed: bool,
    pub executed_at: Option<u64>,
}

pub(crate) fn get_partial_payout(env: &Env, claim_id: u64) -> Result<PartialPayout, Error> {
    load_persistent(env, &DataKey::PartialPayout(claim_id)).ok_or(Error::PayoutNotFound)
}

/// Configure a partial payout for a pending claim. Admin only.
///
/// Errors: `Unauthorized`, `ClaimNotFound`, `ClaimAlreadyResolved`,
/// `InvalidParameters` (`payout_bps` not in `1..10_000`), `InvalidAmount`
/// (the share rounds down to zero), `PayoutAlreadyExecuted`.
pub(crate) fn set_partial_payout(
    env: &Env,
    caller: Address,
    claim_id: u64,
    payout_bps: u32,
) -> Result<PartialPayout, Error> {
    require_admin(env, &caller)?;
    if payout_bps == 0 || payout_bps as i128 >= BPS {
        return Err(Error::InvalidParameters);
    }
    let claim = crate::claims::get_claim(env, claim_id)?;
    if claim.status != ClaimStatus::Pending {
        return Err(Error::ClaimAlreadyResolved);
    }
    if let Some(existing) =
        load_persistent::<PartialPayout>(env, &DataKey::PartialPayout(claim_id))
    {
        if existing.executed {
            return Err(Error::PayoutAlreadyExecuted);
        }
    }

    let amount = claim
        .amount
        .checked_mul(payout_bps as i128)
        .ok_or(Error::Overflow)?
        / BPS;
    if amount <= 0 {
        return Err(Error::InvalidAmount);
    }

    let payout = PartialPayout {
        claim_id,
        payout_bps,
        amount,
        set_at: env.ledger().timestamp(),
        executed: false,
        executed_at: None,
    };
    save_persistent(env, &DataKey::PartialPayout(claim_id), &payout);

    env.events().publish(
        (Symbol::new(env, "partial_payout_set"), claim.holder),
        (claim_id, payout_bps, amount),
    );
    Ok(payout)
}

/// Pay out a configured partial payout and settle the claim. Callable by the
/// admin or the claim's holder.
///
/// Errors: `Unauthorized`, `ClaimNotFound`, `PayoutNotFound`,
/// `PayoutAlreadyExecuted`, `ClaimAlreadyResolved`, `InsufficientPoolFunds`.
pub(crate) fn execute_partial_payout(
    env: &Env,
    caller: Address,
    claim_id: u64,
) -> Result<PartialPayout, Error> {
    let config = config(env)?;
    caller.require_auth();

    let mut claim = crate::claims::get_claim(env, claim_id)?;
    if caller != config.admin && caller != claim.holder {
        return Err(Error::Unauthorized);
    }
    let mut payout = get_partial_payout(env, claim_id)?;
    if payout.executed {
        return Err(Error::PayoutAlreadyExecuted);
    }
    if claim.status != ClaimStatus::Pending {
        return Err(Error::ClaimAlreadyResolved);
    }

    let mut stats = stats(env);
    if payout.amount > stats.balance {
        return Err(Error::InsufficientPoolFunds);
    }
    let mut policy = load_policy(env, claim.policy_id)?;

    token::Client::new(env, &config.token).transfer(
        &env.current_contract_address(),
        &claim.holder,
        &payout.amount,
    );

    stats.balance -= payout.amount;
    stats.total_payouts = stats
        .total_payouts
        .checked_add(payout.amount)
        .ok_or(Error::Overflow)?;
    if policy.status == PolicyStatus::Active {
        stats.active_coverage = stats.active_coverage.saturating_sub(policy.coverage).max(0);
        policy.status = PolicyStatus::Claimed;
        save_policy(env, &policy);
    }
    save_stats(env, &stats);

    let now = env.ledger().timestamp();
    claim.status = ClaimStatus::Paid;
    claim.resolved_at = Some(now);
    save_persistent(env, &DataKey::Claim(claim_id), &claim);
    env.storage()
        .persistent()
        .remove(&DataKey::PendingClaim(claim.policy_id));

    payout.executed = true;
    payout.executed_at = Some(now);
    save_persistent(env, &DataKey::PartialPayout(claim_id), &payout);

    env.events().publish(
        (Symbol::new(env, "partial_payout_executed"), claim.holder),
        (claim_id, claim.policy_id, payout.amount),
    );
    Ok(payout)
}
