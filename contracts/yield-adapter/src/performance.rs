//! Strategy performance tracking (issue #762).
//!
//! The admin reports a strategy's result for a period with
//! [`record_performance`]: the principal it held and the yield (positive) or
//! loss (negative) it produced. Each report updates a per-strategy running
//! record in persistent storage; [`get_performance`] returns it.
//!
//! Invariants:
//! - Only the admin can record performance, and only for a registered
//!   strategy.
//! - `principal` must be positive, and a loss can never exceed the
//!   principal it was taken on.

use soroban_sdk::{contracttype, Address, Env, Symbol};

use crate::accounting::mul_div_floor;
use crate::admin;
use crate::error::Error;
use crate::fees::BPS_DENOMINATOR;
use crate::storage::{extend_instance_ttl, DAY_IN_LEDGERS};
use crate::strategy;

/// Topics `(Symbol("performance_recorded"), strategy_id)` → data
/// `(caller, period_yield, return_bps, timestamp)`.
pub const TOPIC_PERFORMANCE_RECORDED: &str = "performance_recorded";
/// Topics `(Symbol("performance_queried"), strategy_id)` → data
/// `(cumulative_yield, samples, timestamp)`.
pub const TOPIC_PERFORMANCE_QUERIED: &str = "performance_queried";

/// Running performance record for one strategy.
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct StrategyPerformance {
    pub strategy_id: u64,
    /// Sum of every reported `period_yield` (negative for net losses).
    pub cumulative_yield: i128,
    /// Yield of the most recent report.
    pub last_yield: i128,
    /// Principal of the most recent report.
    pub last_principal: i128,
    /// Return of the most recent report, in basis points of its principal
    /// (rounded toward zero; negative for a loss).
    pub last_return_bps: i128,
    /// Number of reports recorded.
    pub samples: u32,
    pub first_recorded_at: u64,
    pub last_recorded_at: u64,
}

#[contracttype]
#[derive(Clone)]
pub enum PerformanceKey {
    /// `StrategyPerformance` by strategy id. Persistent; TTL bumped on
    /// read/write.
    Performance(u64),
}

fn bump(env: &Env, key: &PerformanceKey) {
    env.storage()
        .persistent()
        .extend_ttl(key, 29 * DAY_IN_LEDGERS, 30 * DAY_IN_LEDGERS);
}

/// `period_yield / principal` in basis points, rounded toward zero.
fn return_bps(env: &Env, period_yield: i128, principal: i128) -> Result<i128, Error> {
    let magnitude = period_yield.checked_abs().ok_or(Error::Overflow)?;
    let bps = mul_div_floor(env, magnitude, BPS_DENOMINATOR, principal)?;
    if period_yield < 0 {
        Ok(-bps)
    } else {
        Ok(bps)
    }
}

/// Record one period's result for `strategy_id`. Admin-only.
///
/// Errors: `NotInitialized`, `Unauthorized`, `StrategyNotFound`,
/// `InvalidPerformance` (`principal <= 0`, or a loss larger than
/// `principal`), `Overflow`.
///
/// Returns the updated record.
pub fn record_performance(
    env: &Env,
    caller: Address,
    strategy_id: u64,
    principal: i128,
    period_yield: i128,
) -> Result<StrategyPerformance, Error> {
    extend_instance_ttl(env);
    admin::require_admin(env, &caller)?;
    strategy::get_strategy(env, strategy_id)?;

    if principal <= 0 {
        return Err(Error::InvalidPerformance);
    }
    // A loss can never exceed the principal it was taken on.
    if period_yield < 0 && period_yield.checked_neg().map_or(true, |loss| loss > principal) {
        return Err(Error::InvalidPerformance);
    }

    let bps = return_bps(env, period_yield, principal)?;
    let now = env.ledger().timestamp();
    let key = PerformanceKey::Performance(strategy_id);
    let existing: Option<StrategyPerformance> = env.storage().persistent().get(&key);

    let record = match existing {
        Some(mut record) => {
            record.cumulative_yield = record
                .cumulative_yield
                .checked_add(period_yield)
                .ok_or(Error::Overflow)?;
            record.last_yield = period_yield;
            record.last_principal = principal;
            record.last_return_bps = bps;
            record.samples = record.samples.checked_add(1).ok_or(Error::Overflow)?;
            record.last_recorded_at = now;
            record
        }
        None => StrategyPerformance {
            strategy_id,
            cumulative_yield: period_yield,
            last_yield: period_yield,
            last_principal: principal,
            last_return_bps: bps,
            samples: 1,
            first_recorded_at: now,
            last_recorded_at: now,
        },
    };

    env.storage().persistent().set(&key, &record);
    bump(env, &key);

    env.events().publish(
        (Symbol::new(env, TOPIC_PERFORMANCE_RECORDED), strategy_id),
        (caller, period_yield, bps, now),
    );
    Ok(record)
}

/// The performance record for `strategy_id`. Emits `performance_queried`.
///
/// Errors: `StrategyNotFound`, `PerformanceNotFound` (nothing recorded yet).
pub fn get_performance(env: &Env, strategy_id: u64) -> Result<StrategyPerformance, Error> {
    strategy::get_strategy(env, strategy_id)?;
    let key = PerformanceKey::Performance(strategy_id);
    let record: StrategyPerformance = env
        .storage()
        .persistent()
        .get(&key)
        .ok_or(Error::PerformanceNotFound)?;
    bump(env, &key);

    env.events().publish(
        (Symbol::new(env, TOPIC_PERFORMANCE_QUERIED), strategy_id),
        (record.cumulative_yield, record.samples, env.ledger().timestamp()),
    );
    Ok(record)
}
