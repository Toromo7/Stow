//! Strategy allocation weights (issue #755).
//!
//! The admin configures how the adapter's deployable funds should be split
//! across registered strategies, as a list of `(strategy_id, weight_bps)`
//! pairs. Weights are in basis points and must sum to exactly
//! [`BPS_DENOMINATOR`] (100%). The allocation is stored as a single
//! persistent record, separate from `StrategyInfo`, so existing strategy
//! records are unchanged.

use soroban_sdk::{contracttype, Address, Env, Symbol, Vec};

use crate::admin;
use crate::error::Error;
use crate::storage::{extend_instance_ttl, PERSISTENT_BUMP_AMOUNT, PERSISTENT_LIFETIME_THRESHOLD};
use crate::strategy;

/// Weights are expressed in basis points; a full allocation sums to this.
pub const BPS_DENOMINATOR: u32 = 10_000;

/// Maximum number of strategies a single allocation may reference. Bounds
/// the storage footprint and the cost of validating / reading it.
pub const MAX_ALLOCATION_ENTRIES: u32 = 10;

/// Topics `(Symbol("allocation_set"),)` → data `(caller, entries, timestamp)`.
pub const TOPIC_ALLOCATION_SET: &str = "allocation_set";
/// Topics `(Symbol("allocation_queried"),)` → data `(entries, timestamp)`.
pub const TOPIC_ALLOCATION_QUERIED: &str = "allocation_queried";

/// One strategy's share of the allocation.
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct StrategyAllocation {
    pub strategy_id: u64,
    /// Share of deployable funds, in basis points (`1..=10_000`).
    pub weight_bps: u32,
}

#[contracttype]
#[derive(Clone)]
pub enum AllocationKey {
    /// The current allocation. Persistent; TTL bumped on read/write.
    Allocation,
}

fn bump(env: &Env, key: &AllocationKey) {
    env.storage()
        .persistent()
        .extend_ttl(key, PERSISTENT_LIFETIME_THRESHOLD, PERSISTENT_BUMP_AMOUNT);
}

/// Replace the allocation. Admin only.
///
/// Invariants:
/// - non-empty and at most [`MAX_ALLOCATION_ENTRIES`] entries
///   (`Error::InvalidAllocation`);
/// - every `strategy_id` is registered (`Error::StrategyNotFound`) and not
///   deregistered (`Error::InvalidAllocation`);
/// - no strategy appears twice and no weight is `0`
///   (`Error::InvalidAllocation`);
/// - weights sum to exactly `10_000` bps (`Error::AllocationWeightsMismatch`).
///
/// Errors `NotInitialized` before `initialize`, `Unauthorized` for a
/// non-admin caller. Emits `allocation_set`.
pub fn set_allocation(
    env: &Env,
    caller: Address,
    allocations: Vec<StrategyAllocation>,
) -> Result<(), Error> {
    extend_instance_ttl(env);
    admin::require_admin(env, &caller)?;

    let len = allocations.len();
    if len == 0 || len > MAX_ALLOCATION_ENTRIES {
        return Err(Error::InvalidAllocation);
    }

    let mut total: u32 = 0;
    for i in 0..len {
        let entry = allocations.get_unchecked(i);
        if entry.weight_bps == 0 || entry.weight_bps > BPS_DENOMINATOR {
            return Err(Error::InvalidAllocation);
        }
        let info = strategy::get_strategy(env, entry.strategy_id)?;
        if info.deregistered_at.is_some() {
            return Err(Error::InvalidAllocation);
        }
        for j in 0..i {
            if allocations.get_unchecked(j).strategy_id == entry.strategy_id {
                return Err(Error::InvalidAllocation);
            }
        }
        total = total.checked_add(entry.weight_bps).ok_or(Error::Overflow)?;
    }
    if total != BPS_DENOMINATOR {
        return Err(Error::AllocationWeightsMismatch);
    }

    let key = AllocationKey::Allocation;
    env.storage().persistent().set(&key, &allocations);
    bump(env, &key);

    env.events().publish(
        (Symbol::new(env, TOPIC_ALLOCATION_SET),),
        (caller, allocations, env.ledger().timestamp()),
    );
    Ok(())
}

/// The current allocation, or an empty list if none has been set.
/// Emits `allocation_queried`.
pub fn get_allocation(env: &Env) -> Vec<StrategyAllocation> {
    let key = AllocationKey::Allocation;
    let allocations: Vec<StrategyAllocation> = match env.storage().persistent().get(&key) {
        Some(a) => {
            bump(env, &key);
            a
        }
        None => Vec::new(env),
    };
    env.events().publish(
        (Symbol::new(env, TOPIC_ALLOCATION_QUERIED),),
        (allocations.clone(), env.ledger().timestamp()),
    );
    allocations
}
