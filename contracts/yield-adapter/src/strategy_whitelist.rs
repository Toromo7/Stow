//! Strategy whitelist (issue #765).
//!
//! The admin maintains an allow-list of external strategy contract
//! addresses that are vetted for use with this adapter. Entries live in
//! persistent storage keyed by address; the number of whitelisted
//! strategies is capped at [`MAX_WHITELISTED_STRATEGIES`].

use soroban_sdk::{contracttype, Address, Env, Symbol};

use crate::admin;
use crate::error::Error;
use crate::storage::{extend_instance_ttl, PERSISTENT_BUMP_AMOUNT, PERSISTENT_LIFETIME_THRESHOLD};

/// Maximum number of simultaneously whitelisted strategies.
pub const MAX_WHITELISTED_STRATEGIES: u32 = 50;

/// Topics `(Symbol("strategy_whitelisted"), strategy)` → data `(caller, timestamp)`.
pub const TOPIC_STRATEGY_WHITELISTED: &str = "strategy_whitelisted";
/// Topics `(Symbol("strategy_unwhitelisted"), strategy)` → data `(caller, timestamp)`.
pub const TOPIC_STRATEGY_UNWHITELISTED: &str = "strategy_unwhitelisted";

#[contracttype]
#[derive(Clone)]
pub enum WhitelistKey {
    /// Present (`true`) when the strategy address is whitelisted. Persistent.
    Strategy(Address),
    /// Number of whitelisted strategies. Persistent; absent means `0`.
    Count,
}

fn bump(env: &Env, key: &WhitelistKey) {
    env.storage()
        .persistent()
        .extend_ttl(key, PERSISTENT_LIFETIME_THRESHOLD, PERSISTENT_BUMP_AMOUNT);
}

fn count(env: &Env) -> u32 {
    env.storage()
        .persistent()
        .get(&WhitelistKey::Count)
        .unwrap_or(0)
}

fn set_count(env: &Env, value: u32) {
    env.storage().persistent().set(&WhitelistKey::Count, &value);
    bump(env, &WhitelistKey::Count);
}

/// Whether `strategy` is currently whitelisted.
pub fn is_strategy_whitelisted(env: &Env, strategy: &Address) -> bool {
    let key = WhitelistKey::Strategy(strategy.clone());
    let listed = env.storage().persistent().has(&key);
    if listed {
        bump(env, &key);
    }
    listed
}

/// Number of currently whitelisted strategies.
pub fn whitelisted_strategy_count(env: &Env) -> u32 {
    count(env)
}

/// Add `strategy` to the whitelist. Admin-only.
///
/// Errors: `NotInitialized`, `Unauthorized`, `InvalidStrategy` if
/// `strategy` is this adapter itself, `StrategyAlreadyWhitelisted`,
/// `WhitelistFull`. Emits `strategy_whitelisted`.
pub fn whitelist_strategy(env: &Env, caller: Address, strategy: Address) -> Result<(), Error> {
    extend_instance_ttl(env);
    admin::require_admin(env, &caller)?;

    if strategy == env.current_contract_address() {
        return Err(Error::InvalidStrategy);
    }
    if is_strategy_whitelisted(env, &strategy) {
        return Err(Error::StrategyAlreadyWhitelisted);
    }
    let current = count(env);
    if current >= MAX_WHITELISTED_STRATEGIES {
        return Err(Error::WhitelistFull);
    }

    let key = WhitelistKey::Strategy(strategy.clone());
    env.storage().persistent().set(&key, &true);
    bump(env, &key);
    set_count(env, current + 1);

    env.events().publish(
        (Symbol::new(env, TOPIC_STRATEGY_WHITELISTED), strategy),
        (caller, env.ledger().timestamp()),
    );
    Ok(())
}

/// Remove `strategy` from the whitelist. Admin-only.
///
/// Errors: `NotInitialized`, `Unauthorized`, `StrategyNotWhitelisted`.
/// Emits `strategy_unwhitelisted`.
pub fn unwhitelist_strategy(env: &Env, caller: Address, strategy: Address) -> Result<(), Error> {
    extend_instance_ttl(env);
    admin::require_admin(env, &caller)?;

    let key = WhitelistKey::Strategy(strategy.clone());
    if !env.storage().persistent().has(&key) {
        return Err(Error::StrategyNotWhitelisted);
    }

    env.storage().persistent().remove(&key);
    set_count(env, count(env).saturating_sub(1));

    env.events().publish(
        (Symbol::new(env, TOPIC_STRATEGY_UNWHITELISTED), strategy),
        (caller, env.ledger().timestamp()),
    );
    Ok(())
}
