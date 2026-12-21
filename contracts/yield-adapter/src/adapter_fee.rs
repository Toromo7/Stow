//! Adapter (management) fee collection (issue #758).
//!
//! Separate from the performance fee charged at `harvest` time: the adapter
//! fee is an annualized fee, in basis points, on the assets the adapter
//! manages. It accrues linearly over time and is swept from the adapter's
//! idle balance to the treasury via `collect_adapter_fee`.
//!
//! Accrual is checkpointed on every `set_adapter_fee` and
//! `collect_adapter_fee` call, so a rate change only applies from the moment
//! it is made — time elapsed before it is charged at the previous rate.

use soroban_sdk::{contracttype, Address, Env, Symbol};

use crate::accounting::{self, mul_div_floor};
use crate::admin;
use crate::error::Error;
use crate::fees;
use crate::storage::{
    self, extend_instance_ttl, PERSISTENT_BUMP_AMOUNT, PERSISTENT_LIFETIME_THRESHOLD,
};

/// Highest configurable adapter fee, in basis points per year (2%).
pub const MAX_ADAPTER_FEE_BPS: u32 = 200;

/// Basis-point denominator: `10_000` bps == 100%.
pub const BPS_DENOMINATOR: i128 = 10_000;

/// Seconds in a (365-day) year, the accrual period for `fee_bps`.
pub const SECONDS_PER_YEAR: i128 = 365 * 24 * 60 * 60;

/// Topics `(Symbol("adapter_fee_set"),)` → data `(caller, fee_bps, timestamp)`.
pub const TOPIC_ADAPTER_FEE_SET: &str = "adapter_fee_set";
/// Topics `(Symbol("adapter_fee_collected"),)` → data
/// `(caller, treasury, amount, timestamp)`.
pub const TOPIC_ADAPTER_FEE_COLLECTED: &str = "adapter_fee_collected";

/// Adapter fee configuration and accrual state.
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct AdapterFeeState {
    /// Annualized fee in basis points (`0..=MAX_ADAPTER_FEE_BPS`).
    pub fee_bps: u32,
    /// Fee accrued and not yet collected, in vault-token stroops.
    pub accrued: i128,
    /// Ledger timestamp accrual was last checkpointed at.
    pub last_accrued_at: u64,
}

#[contracttype]
#[derive(Clone)]
pub enum AdapterFeeKey {
    /// The adapter fee state. Persistent; TTL bumped on read/write.
    State,
}

fn bump(env: &Env, key: &AdapterFeeKey) {
    env.storage()
        .persistent()
        .extend_ttl(key, PERSISTENT_LIFETIME_THRESHOLD, PERSISTENT_BUMP_AMOUNT);
}

fn save(env: &Env, state: &AdapterFeeState) {
    let key = AdapterFeeKey::State;
    env.storage().persistent().set(&key, state);
    bump(env, &key);
}

/// The stored adapter fee state, if the fee was ever configured.
pub fn get_adapter_fee(env: &Env) -> Option<AdapterFeeState> {
    let key = AdapterFeeKey::State;
    let state: Option<AdapterFeeState> = env.storage().persistent().get(&key);
    if state.is_some() {
        bump(env, &key);
    }
    state
}

/// Bring `state.accrued` up to the current ledger time at `state.fee_bps`.
///
/// The fee base is `total_assets()` less the fee already accrued (which is
/// still held by the adapter but owed to the treasury), so accrued fees are
/// not themselves charged a fee.
fn accrue(env: &Env, state: &mut AdapterFeeState) -> Result<(), Error> {
    let now = env.ledger().timestamp();
    let elapsed = now.saturating_sub(state.last_accrued_at);
    if state.fee_bps > 0 && elapsed > 0 {
        let base = accounting::try_total_assets(env)?
            .checked_sub(state.accrued)
            .ok_or(Error::Overflow)?
            .max(0);
        let rate = i128::from(state.fee_bps)
            .checked_mul(i128::from(elapsed))
            .ok_or(Error::Overflow)?;
        let denominator = BPS_DENOMINATOR
            .checked_mul(SECONDS_PER_YEAR)
            .ok_or(Error::Overflow)?;
        let pending = mul_div_floor(env, base, rate, denominator)?;
        state.accrued = state.accrued.checked_add(pending).ok_or(Error::Overflow)?;
    }
    state.last_accrued_at = now;
    Ok(())
}

/// Set the annualized adapter fee. Admin only.
///
/// Errors `NotInitialized` before `initialize`, `Unauthorized` for a
/// non-admin caller, `AdapterFeeTooHigh` if `bps > MAX_ADAPTER_FEE_BPS`.
/// Fee accrued at the previous rate is checkpointed first.
/// Emits `adapter_fee_set`.
pub fn set_adapter_fee(env: &Env, caller: Address, bps: u32) -> Result<(), Error> {
    extend_instance_ttl(env);
    admin::require_admin(env, &caller)?;
    if bps > MAX_ADAPTER_FEE_BPS {
        return Err(Error::AdapterFeeTooHigh);
    }

    let mut state = match get_adapter_fee(env) {
        Some(mut existing) => {
            accrue(env, &mut existing)?;
            existing
        }
        None => AdapterFeeState {
            fee_bps: 0,
            accrued: 0,
            last_accrued_at: env.ledger().timestamp(),
        },
    };
    state.fee_bps = bps;
    save(env, &state);

    env.events().publish(
        (Symbol::new(env, TOPIC_ADAPTER_FEE_SET),),
        (caller, bps, env.ledger().timestamp()),
    );
    Ok(())
}

/// Sweep the accrued adapter fee to the treasury. Admin only.
///
/// - Errors `NotInitialized` before `initialize`, `Unauthorized` for a
///   non-admin caller, `NoFeesAccrued` if nothing has accrued.
/// - Pays out at most the adapter's *available* idle balance (idle balance
///   minus accrued performance fees and assets reserved for pending
///   withdrawals); any remainder stays accrued for a later collection.
///   Errors `InsufficientBalance` if nothing is available.
/// - Updates state before transferring, so a reentrant token cannot
///   double-collect. Emits `adapter_fee_collected`; returns the amount paid.
pub fn collect_adapter_fee(env: &Env, caller: Address) -> Result<i128, Error> {
    extend_instance_ttl(env);
    admin::require_admin(env, &caller)?;

    let mut state = get_adapter_fee(env).ok_or(Error::NoFeesAccrued)?;
    accrue(env, &mut state)?;
    if state.accrued <= 0 {
        return Err(Error::NoFeesAccrued);
    }

    let liabilities = fees::fees_accrued(env)
        .checked_add(accounting::reserved_withdraw_assets(env))
        .ok_or(Error::Overflow)?;
    let available = storage::idle_balance(env)
        .checked_sub(liabilities)
        .ok_or(Error::Overflow)?
        .max(0);
    let amount = state.accrued.min(available);
    if amount <= 0 {
        return Err(Error::InsufficientBalance);
    }

    state.accrued = state.accrued.checked_sub(amount).ok_or(Error::Overflow)?;
    save(env, &state);

    let treasury = admin::treasury(env)?;
    storage::transfer_out(env, &treasury, amount)?;

    env.events().publish(
        (Symbol::new(env, TOPIC_ADAPTER_FEE_COLLECTED),),
        (caller, treasury, amount, env.ledger().timestamp()),
    );
    Ok(amount)
}
