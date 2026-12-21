//! Emergency strategy exit (issue #760).
//!
//! A two-step, admin-only exit from a single strategy:
//!
//! 1. [`trigger_emergency_exit`] flags the strategy as exiting. From then on
//!    it is excluded from multi-strategy routing (see `routing`) and cannot
//!    be added as a new route.
//! 2. [`complete_emergency_exit`] pulls the adapter's whole balance out of
//!    the strategy (when it is the active one), clears it as the active
//!    strategy, and marks the exit completed.
//!
//! Exit records are kept in persistent storage, one per strategy id. Once an
//! exit is completed a new one may be triggered for the same strategy (e.g.
//! if it was re-activated after an investigation).
//!
//! Neither step is blocked by `set_paused`: like
//! `circuit_breaker::emergency_withdraw_all`, these entrypoints exist for the
//! same incident a pause is usually the first response to.

use soroban_sdk::{contracttype, Address, Env, Symbol};

use crate::admin;
use crate::error::Error;
use crate::events;
use crate::storage::{extend_instance_ttl, DAY_IN_LEDGERS};
use crate::strategy;

/// Topics `(Symbol("emergency_exit_triggered"), strategy_id)` → data
/// `(caller, timestamp)`.
pub const TOPIC_EMERGENCY_EXIT_TRIGGERED: &str = "emergency_exit_triggered";
/// Topics `(Symbol("emergency_exit_completed"), strategy_id)` → data
/// `(caller, recovered, timestamp)`.
pub const TOPIC_EMERGENCY_EXIT_COMPLETED: &str = "emergency_exit_completed";

/// State of an emergency exit for one strategy.
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct EmergencyExit {
    pub strategy_id: u64,
    /// Admin that triggered the exit.
    pub triggered_by: Address,
    pub triggered_at: u64,
    /// Set by `complete_emergency_exit`; `None` while the exit is pending.
    pub completed_at: Option<u64>,
    /// Vault-token amount that arrived back in the adapter on completion,
    /// measured from the adapter's own balance. `0` while pending, and `0`
    /// when the strategy was not the active one (it held no adapter funds).
    pub recovered: i128,
}

#[contracttype]
#[derive(Clone)]
pub enum EmergencyExitKey {
    /// `EmergencyExit` by strategy id. Persistent; TTL bumped on read/write.
    Exit(u64),
}

fn bump(env: &Env, key: &EmergencyExitKey) {
    env.storage()
        .persistent()
        .extend_ttl(key, 29 * DAY_IN_LEDGERS, 30 * DAY_IN_LEDGERS);
}

fn load(env: &Env, strategy_id: u64) -> Option<EmergencyExit> {
    let key = EmergencyExitKey::Exit(strategy_id);
    let exit: Option<EmergencyExit> = env.storage().persistent().get(&key);
    if exit.is_some() {
        bump(env, &key);
    }
    exit
}

fn save(env: &Env, exit: &EmergencyExit) {
    let key = EmergencyExitKey::Exit(exit.strategy_id);
    env.storage().persistent().set(&key, exit);
    bump(env, &key);
}

/// `true` while an exit for `strategy_id` has been triggered but not yet
/// completed.
pub fn is_exit_pending(env: &Env, strategy_id: u64) -> bool {
    matches!(load(env, strategy_id), Some(exit) if exit.completed_at.is_none())
}

/// Flag `strategy_id` for emergency exit. Admin-only.
///
/// Errors: `NotInitialized`, `Unauthorized`, `StrategyNotFound`,
/// `EmergencyExitAlreadyTriggered` (an exit is already pending).
pub fn trigger_emergency_exit(
    env: &Env,
    caller: Address,
    strategy_id: u64,
) -> Result<EmergencyExit, Error> {
    extend_instance_ttl(env);
    admin::require_admin(env, &caller)?;
    strategy::get_strategy(env, strategy_id)?;

    if is_exit_pending(env, strategy_id) {
        return Err(Error::EmergencyExitAlreadyTriggered);
    }

    let now = env.ledger().timestamp();
    let exit = EmergencyExit {
        strategy_id,
        triggered_by: caller.clone(),
        triggered_at: now,
        completed_at: None,
        recovered: 0,
    };
    save(env, &exit);

    env.events().publish(
        (Symbol::new(env, TOPIC_EMERGENCY_EXIT_TRIGGERED), strategy_id),
        (caller, now),
    );
    Ok(exit)
}

/// Complete a pending emergency exit for `strategy_id`. Admin-only.
///
/// If the strategy is the active one, its entire reported balance is
/// withdrawn back to the adapter and `ActiveStrategy` is cleared (emitting
/// `strategy_changed` with `to: None`, as `emergency_withdraw_all` does).
/// The strategy stays registered.
///
/// Errors: `NotInitialized`, `Unauthorized`, `StrategyNotFound`,
/// `EmergencyExitNotTriggered` (no pending exit), `StrategyCallFailed`.
///
/// Returns the completed exit record.
pub fn complete_emergency_exit(
    env: &Env,
    caller: Address,
    strategy_id: u64,
) -> Result<EmergencyExit, Error> {
    extend_instance_ttl(env);
    admin::require_admin(env, &caller)?;
    let info = strategy::get_strategy(env, strategy_id)?;

    let mut exit = match load(env, strategy_id) {
        Some(exit) if exit.completed_at.is_none() => exit,
        _ => return Err(Error::EmergencyExitNotTriggered),
    };

    let mut recovered: i128 = 0;
    if strategy::active_strategy_id(env) == Some(strategy_id) {
        let deployed = strategy::strategy_balance(env, &info.address)?;
        if deployed > 0 {
            recovered = strategy::withdraw_from_strategy(env, &info.address, deployed)?;
        }
        strategy::clear_active_strategy(env);
        events::publish_strategy_changed(env, Some(strategy_id), None, recovered);
    }

    let now = env.ledger().timestamp();
    exit.completed_at = Some(now);
    exit.recovered = recovered;
    save(env, &exit);

    env.events().publish(
        (Symbol::new(env, TOPIC_EMERGENCY_EXIT_COMPLETED), strategy_id),
        (caller, recovered, now),
    );
    Ok(exit)
}

/// The latest emergency exit record for `strategy_id`.
///
/// Errors: `EmergencyExitNotTriggered` if no exit was ever triggered.
pub fn get_emergency_exit(env: &Env, strategy_id: u64) -> Result<EmergencyExit, Error> {
    load(env, strategy_id).ok_or(Error::EmergencyExitNotTriggered)
}
