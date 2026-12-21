//! Harvest scheduling (issue #756).
//!
//! The admin schedules the next harvest for a future ledger timestamp; once
//! that time is reached, any keeper may execute it via `execute_harvest`,
//! which runs the regular [`crate::harvest::harvest`] flow and marks the
//! schedule as executed. At most one schedule is pending at a time — a new
//! `schedule_harvest` call replaces a pending one.

use soroban_sdk::{contracttype, Address, Env, Symbol};

use crate::admin;
use crate::error::Error;
use crate::harvest;
use crate::storage::{extend_instance_ttl, PERSISTENT_BUMP_AMOUNT, PERSISTENT_LIFETIME_THRESHOLD};

/// Furthest into the future a harvest may be scheduled, in seconds (30 days).
pub const MAX_HARVEST_SCHEDULE_DELAY: u64 = 30 * 24 * 60 * 60;

/// Topics `(Symbol("harvest_scheduled"),)` → data `(caller, execute_after, timestamp)`.
pub const TOPIC_HARVEST_SCHEDULED: &str = "harvest_scheduled";
/// Topics `(Symbol("harvest_executed"),)` → data `(caller, delta, timestamp)`.
pub const TOPIC_HARVEST_EXECUTED: &str = "harvest_executed";

/// The current (pending or last executed) harvest schedule.
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct HarvestSchedule {
    pub scheduled_by: Address,
    /// Ledger timestamp at or after which `execute_harvest` is permitted.
    pub execute_after: u64,
    pub scheduled_at: u64,
    /// Set once the scheduled harvest has run.
    pub executed_at: Option<u64>,
    /// Yield (positive) or loss (negative) reported by the executed harvest.
    /// `0` while pending.
    pub delta: i128,
}

#[contracttype]
#[derive(Clone)]
pub enum HarvestScheduleKey {
    /// The current schedule. Persistent; TTL bumped on read/write.
    Schedule,
}

fn bump(env: &Env, key: &HarvestScheduleKey) {
    env.storage()
        .persistent()
        .extend_ttl(key, PERSISTENT_LIFETIME_THRESHOLD, PERSISTENT_BUMP_AMOUNT);
}

fn save(env: &Env, schedule: &HarvestSchedule) {
    let key = HarvestScheduleKey::Schedule;
    env.storage().persistent().set(&key, schedule);
    bump(env, &key);
}

/// Read the current schedule, if any.
pub fn get_harvest_schedule(env: &Env) -> Option<HarvestSchedule> {
    let key = HarvestScheduleKey::Schedule;
    let schedule: Option<HarvestSchedule> = env.storage().persistent().get(&key);
    if schedule.is_some() {
        bump(env, &key);
    }
    schedule
}

/// Schedule the next harvest for `execute_after`. Admin only.
///
/// - Errors `NotInitialized` before `initialize`, `Unauthorized` for a
///   non-admin caller, `Paused` while paused.
/// - Errors `InvalidHarvestSchedule` unless
///   `now < execute_after <= now + MAX_HARVEST_SCHEDULE_DELAY`.
/// - Replaces any pending schedule. Emits `harvest_scheduled`.
pub fn schedule_harvest(env: &Env, caller: Address, execute_after: u64) -> Result<(), Error> {
    extend_instance_ttl(env);
    admin::require_admin(env, &caller)?;
    admin::require_not_paused(env)?;

    let now = env.ledger().timestamp();
    let latest = now
        .checked_add(MAX_HARVEST_SCHEDULE_DELAY)
        .ok_or(Error::Overflow)?;
    if execute_after <= now || execute_after > latest {
        return Err(Error::InvalidHarvestSchedule);
    }

    let schedule = HarvestSchedule {
        scheduled_by: caller.clone(),
        execute_after,
        scheduled_at: now,
        executed_at: None,
        delta: 0,
    };
    save(env, &schedule);

    env.events().publish(
        (Symbol::new(env, TOPIC_HARVEST_SCHEDULED),),
        (caller, execute_after, now),
    );
    Ok(())
}

/// Execute the pending scheduled harvest. Callable by any authorized keeper
/// (`caller.require_auth()`, for attribution).
///
/// - Errors `HarvestNotScheduled` if there is no pending schedule (none set,
///   or the last one already ran).
/// - Errors `HarvestNotDue` before `execute_after`.
/// - Otherwise runs [`harvest::harvest`] (so its own pause, interval and
///   strategy errors apply), records the result on the schedule, emits
///   `harvest_executed`, and returns the harvest delta.
pub fn execute_harvest(env: &Env, caller: Address) -> Result<i128, Error> {
    extend_instance_ttl(env);
    caller.require_auth();

    let mut schedule = match get_harvest_schedule(env) {
        Some(pending) if pending.executed_at.is_none() => pending,
        _ => return Err(Error::HarvestNotScheduled),
    };
    let now = env.ledger().timestamp();
    if now < schedule.execute_after {
        return Err(Error::HarvestNotDue);
    }

    let delta = harvest::harvest(env, caller.clone())?;

    schedule.executed_at = Some(now);
    schedule.delta = delta;
    save(env, &schedule);

    env.events().publish(
        (Symbol::new(env, TOPIC_HARVEST_EXECUTED),),
        (caller, delta, now),
    );
    Ok(delta)
}
