//! Minimum harvest threshold (issue #764).
//!
//! The admin configures the smallest yield amount (in vault-token stroops)
//! that is worth harvesting. Keepers call [`check_min_harvest`] with the
//! pending yield to learn whether a `harvest` would clear the threshold,
//! avoiding fee-burning harvests of dust. A threshold of `0` disables the
//! check (any non-negative yield qualifies).
//!
//! The threshold lives in persistent storage under [`MinHarvestKey::Threshold`].

use soroban_sdk::{contracttype, Address, Env, Symbol};

use crate::admin;
use crate::error::Error;
use crate::storage::{extend_instance_ttl, PERSISTENT_BUMP_AMOUNT, PERSISTENT_LIFETIME_THRESHOLD};

/// Topics `(Symbol("min_harvest_set"),)` → data `(caller, previous, threshold, timestamp)`.
pub const TOPIC_MIN_HARVEST_SET: &str = "min_harvest_set";
/// Topics `(Symbol("min_harvest_checked"),)` → data `(amount, threshold, meets_threshold, timestamp)`.
pub const TOPIC_MIN_HARVEST_CHECKED: &str = "min_harvest_checked";

#[contracttype]
#[derive(Clone)]
pub enum MinHarvestKey {
    /// Minimum harvestable yield in stroops. Persistent; absent means `0`.
    Threshold,
}

fn bump(env: &Env) {
    env.storage().persistent().extend_ttl(
        &MinHarvestKey::Threshold,
        PERSISTENT_LIFETIME_THRESHOLD,
        PERSISTENT_BUMP_AMOUNT,
    );
}

/// The configured minimum harvest threshold (`0` if never set).
pub fn min_harvest(env: &Env) -> i128 {
    match env
        .storage()
        .persistent()
        .get::<_, i128>(&MinHarvestKey::Threshold)
    {
        Some(threshold) => {
            bump(env);
            threshold
        }
        None => 0,
    }
}

/// Set the minimum harvest threshold. Admin-only. `0` disables the check.
///
/// Errors: `NotInitialized`, `Unauthorized`, `InvalidAmount` if
/// `threshold < 0`. Emits `min_harvest_set`.
pub fn set_min_harvest(env: &Env, caller: Address, threshold: i128) -> Result<(), Error> {
    extend_instance_ttl(env);
    admin::require_admin(env, &caller)?;

    if threshold < 0 {
        return Err(Error::InvalidAmount);
    }

    let previous = min_harvest(env);
    env.storage()
        .persistent()
        .set(&MinHarvestKey::Threshold, &threshold);
    bump(env);

    env.events().publish(
        (Symbol::new(env, TOPIC_MIN_HARVEST_SET),),
        (caller, previous, threshold, env.ledger().timestamp()),
    );
    Ok(())
}

/// Whether `amount` of pending yield meets the configured threshold.
///
/// Errors: `InvalidAmount` if `amount < 0`. Emits `min_harvest_checked`.
pub fn check_min_harvest(env: &Env, amount: i128) -> Result<bool, Error> {
    if amount < 0 {
        return Err(Error::InvalidAmount);
    }

    let threshold = min_harvest(env);
    let meets = amount >= threshold;

    env.events().publish(
        (Symbol::new(env, TOPIC_MIN_HARVEST_CHECKED),),
        (amount, threshold, meets, env.ledger().timestamp()),
    );
    Ok(meets)
}
