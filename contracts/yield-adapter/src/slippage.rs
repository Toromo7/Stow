//! Slippage protection (issue #757).
//!
//! The admin configures the maximum tolerated slippage, in basis points,
//! between an expected amount and the amount actually received (e.g. from a
//! strategy withdrawal). `check_slippage` computes the slippage of a given
//! `(expected, actual)` pair and rejects it if it exceeds the configured
//! maximum. Absent configuration means `0` bps: no shortfall is tolerated.

use soroban_sdk::{contracttype, Address, Env, Symbol, I256};

use crate::admin;
use crate::error::Error;
use crate::storage::{extend_instance_ttl, PERSISTENT_BUMP_AMOUNT, PERSISTENT_LIFETIME_THRESHOLD};

/// Highest configurable max slippage, in basis points (10%).
pub const MAX_SLIPPAGE_BPS: u32 = 1_000;

/// Basis-point denominator: `10_000` bps == 100%.
pub const BPS_DENOMINATOR: i128 = 10_000;

/// Topics `(Symbol("max_slippage_set"),)` → data `(caller, bps, timestamp)`.
pub const TOPIC_MAX_SLIPPAGE_SET: &str = "max_slippage_set";
/// Topics `(Symbol("slippage_checked"),)` → data
/// `(expected, actual, slippage_bps, timestamp)`.
pub const TOPIC_SLIPPAGE_CHECKED: &str = "slippage_checked";

#[contracttype]
#[derive(Clone)]
pub enum SlippageKey {
    /// Max tolerated slippage in bps. Persistent; TTL bumped on read/write.
    MaxSlippageBps,
}

fn bump(env: &Env, key: &SlippageKey) {
    env.storage()
        .persistent()
        .extend_ttl(key, PERSISTENT_LIFETIME_THRESHOLD, PERSISTENT_BUMP_AMOUNT);
}

/// The configured max slippage in bps (`0` if never set).
pub fn max_slippage_bps(env: &Env) -> u32 {
    let key = SlippageKey::MaxSlippageBps;
    match env.storage().persistent().get(&key) {
        Some(bps) => {
            bump(env, &key);
            bps
        }
        None => 0,
    }
}

/// Set the max tolerated slippage. Admin only.
///
/// Errors `NotInitialized` before `initialize`, `Unauthorized` for a
/// non-admin caller, `SlippageTooHigh` if `bps > MAX_SLIPPAGE_BPS`.
/// Emits `max_slippage_set`.
pub fn set_max_slippage(env: &Env, caller: Address, bps: u32) -> Result<(), Error> {
    extend_instance_ttl(env);
    admin::require_admin(env, &caller)?;
    if bps > MAX_SLIPPAGE_BPS {
        return Err(Error::SlippageTooHigh);
    }
    let key = SlippageKey::MaxSlippageBps;
    env.storage().persistent().set(&key, &bps);
    bump(env, &key);
    env.events().publish(
        (Symbol::new(env, TOPIC_MAX_SLIPPAGE_SET),),
        (caller, bps, env.ledger().timestamp()),
    );
    Ok(())
}

/// Compute the slippage of receiving `actual` when `expected` was quoted,
/// in basis points, rounded **up** (so a shortfall is never understated).
/// Receiving at least `expected` is `0` bps.
///
/// - Errors `InvalidAmount` if `expected <= 0` or `actual < 0`.
/// - Errors `SlippageExceeded` if the slippage is above the configured max.
/// - Emits `slippage_checked` and returns the slippage in bps.
pub fn check_slippage(env: &Env, expected: i128, actual: i128) -> Result<u32, Error> {
    if expected <= 0 || actual < 0 {
        return Err(Error::InvalidAmount);
    }

    let slippage_bps: u32 = if actual >= expected {
        0
    } else {
        let shortfall = expected.checked_sub(actual).ok_or(Error::Overflow)?;
        // ceil(shortfall * 10_000 / expected), with a 256-bit intermediate
        // so the product can never overflow.
        let scale = I256::from_i128(env, BPS_DENOMINATOR);
        let numerator = I256::from_i128(env, shortfall).mul(&scale);
        let denominator = I256::from_i128(env, expected);
        let quotient = numerator.div(&denominator);
        let remainder = numerator.rem_euclid(&denominator);
        let floor = quotient.to_i128().ok_or(Error::Overflow)?;
        let rounded = if remainder == I256::from_i32(env, 0) {
            floor
        } else {
            floor.checked_add(1).ok_or(Error::Overflow)?
        };
        // shortfall < expected, so the result is at most 10_000.
        u32::try_from(rounded).map_err(|_| Error::Overflow)?
    };

    if slippage_bps > max_slippage_bps(env) {
        return Err(Error::SlippageExceeded);
    }

    env.events().publish(
        (Symbol::new(env, TOPIC_SLIPPAGE_CHECKED),),
        (expected, actual, slippage_bps, env.ledger().timestamp()),
    );
    Ok(slippage_bps)
}
