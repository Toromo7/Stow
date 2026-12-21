//! Yield reinvestment toggle (issue #761).
//!
//! The admin turns reinvestment on or off with [`set_reinvest`]. While it is
//! on, [`reinvest_yield`] moves idle vault-token sitting in the adapter (for
//! example funds pulled back by an emergency exit, or yield withdrawn from a
//! strategy) back into the active strategy so it keeps earning.
//!
//! Invariants:
//! - Only the admin can toggle or reinvest.
//! - Reinvesting requires the flag to be on, the contract to be unpaused,
//!   and an active strategy.
//! - Only *free* idle funds can be reinvested: the adapter's idle balance
//!   minus accrued fees and assets reserved for pending withdraw requests.
//! - The active strategy's deposit cap (if any) is respected.
//!
//! The flag and the running total reinvested are kept in persistent storage.

use soroban_sdk::{contracttype, Address, Env, Symbol};

use crate::accounting;
use crate::admin;
use crate::error::Error;
use crate::fees;
use crate::storage::{self, extend_instance_ttl, DAY_IN_LEDGERS};
use crate::strategy;

/// Topics `(Symbol("reinvest_toggled"),)` → data `(caller, enabled, timestamp)`.
pub const TOPIC_REINVEST_TOGGLED: &str = "reinvest_toggled";
/// Topics `(Symbol("yield_reinvested"), strategy_id)` → data
/// `(caller, amount, total_reinvested, timestamp)`.
pub const TOPIC_YIELD_REINVESTED: &str = "yield_reinvested";

#[contracttype]
#[derive(Clone)]
pub enum ReinvestKey {
    /// Reinvest flag. Absent means disabled. Persistent.
    Enabled,
    /// Running total of vault-token reinvested. Absent means `0`. Persistent.
    TotalReinvested,
}

fn bump(env: &Env, key: &ReinvestKey) {
    env.storage()
        .persistent()
        .extend_ttl(key, 29 * DAY_IN_LEDGERS, 30 * DAY_IN_LEDGERS);
}

/// Whether yield reinvestment is enabled.
pub fn is_reinvest_enabled(env: &Env) -> bool {
    let key = ReinvestKey::Enabled;
    match env.storage().persistent().get::<_, bool>(&key) {
        Some(enabled) => {
            bump(env, &key);
            enabled
        }
        None => false,
    }
}

/// Total vault-token reinvested so far.
pub fn total_reinvested(env: &Env) -> i128 {
    let key = ReinvestKey::TotalReinvested;
    match env.storage().persistent().get::<_, i128>(&key) {
        Some(total) => {
            bump(env, &key);
            total
        }
        None => 0,
    }
}

/// Turn yield reinvestment on or off. Admin-only.
///
/// Errors: `NotInitialized`, `Unauthorized`, `ReinvestUnchanged` (the flag
/// already has the requested value).
pub fn set_reinvest(env: &Env, caller: Address, enabled: bool) -> Result<(), Error> {
    extend_instance_ttl(env);
    admin::require_admin(env, &caller)?;

    if is_reinvest_enabled(env) == enabled {
        return Err(Error::ReinvestUnchanged);
    }

    let key = ReinvestKey::Enabled;
    env.storage().persistent().set(&key, &enabled);
    bump(env, &key);

    env.events().publish(
        (Symbol::new(env, TOPIC_REINVEST_TOGGLED),),
        (caller, enabled, env.ledger().timestamp()),
    );
    Ok(())
}

/// Reinvest `amount` of free idle vault-token into the active strategy.
/// Admin-only.
///
/// Errors: `NotInitialized`, `Unauthorized`, `Paused`, `ReinvestDisabled`,
/// `InvalidAmount` (`amount <= 0`), `StrategyNotFound` (no active strategy),
/// `InsufficientBalance` (more than the free idle balance),
/// `StrategyCapExceeded`, `StrategyCallFailed`, `Overflow`.
///
/// Returns the new running total reinvested.
pub fn reinvest_yield(env: &Env, caller: Address, amount: i128) -> Result<i128, Error> {
    extend_instance_ttl(env);
    admin::require_admin(env, &caller)?;
    admin::require_not_paused(env)?;

    if !is_reinvest_enabled(env) {
        return Err(Error::ReinvestDisabled);
    }
    if amount <= 0 {
        return Err(Error::InvalidAmount);
    }

    let strategy_id = strategy::active_strategy_id(env).ok_or(Error::StrategyNotFound)?;
    let info = strategy::get_strategy(env, strategy_id)?;

    let reserved = fees::fees_accrued(env)
        .checked_add(accounting::reserved_withdraw_assets(env))
        .ok_or(Error::Overflow)?;
    let free = storage::idle_balance(env).checked_sub(reserved).ok_or(Error::Overflow)?;
    if amount > free {
        return Err(Error::InsufficientBalance);
    }

    if info.deposit_cap > 0 {
        let deployed = strategy::strategy_balance(env, &info.address)?;
        let deployed_after = deployed.checked_add(amount).ok_or(Error::Overflow)?;
        if deployed_after > info.deposit_cap {
            return Err(Error::StrategyCapExceeded);
        }
    }

    strategy::deploy_to_strategy(env, &info.address, amount)?;

    let total = total_reinvested(env).checked_add(amount).ok_or(Error::Overflow)?;
    let key = ReinvestKey::TotalReinvested;
    env.storage().persistent().set(&key, &total);
    bump(env, &key);

    env.events().publish(
        (Symbol::new(env, TOPIC_YIELD_REINVESTED), strategy_id),
        (caller, amount, total, env.ledger().timestamp()),
    );
    Ok(total)
}
