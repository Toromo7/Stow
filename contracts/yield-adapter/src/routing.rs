//! Multi-strategy deposit routing (issue #759).
//!
//! The admin configures a weighted set of registered strategies with
//! [`add_strategy`]. [`route_deposit`] splits a deposit amount across those
//! strategies in proportion to their weights and returns the resulting
//! allocation, so integrators can see how a deposit is distributed.
//!
//! Invariants:
//! - Each weight is in `1..=MAX_ROUTE_WEIGHT_BPS`, and the sum of all
//!   weights never exceeds `MAX_ROUTE_WEIGHT_BPS` (100%).
//! - At most [`MAX_ROUTES`] strategies are routed to.
//! - Only registered, non-deregistered strategies that are not under a
//!   pending emergency exit can be added. Strategies that later become
//!   deregistered or enter emergency exit are skipped when routing.
//!
//! The route table is stored as a single persistent entry.

use soroban_sdk::{contracttype, Address, Env, Symbol, Vec};

use crate::accounting::mul_div_floor;
use crate::admin;
use crate::emergency_exit;
use crate::error::Error;
use crate::storage::{extend_instance_ttl, DAY_IN_LEDGERS};
use crate::strategy;

/// Maximum number of strategies in the route table.
pub const MAX_ROUTES: u32 = 10;
/// Total routing weight (100%) in basis points.
pub const MAX_ROUTE_WEIGHT_BPS: u32 = 10_000;

/// Topics `(Symbol("strategy_added"), strategy_id)` → data
/// `(caller, weight_bps, total_weight_bps, timestamp)`.
pub const TOPIC_STRATEGY_ADDED: &str = "strategy_added";
/// Topics `(Symbol("deposit_routed"),)` → data
/// `(amount, allocations, timestamp)`.
pub const TOPIC_DEPOSIT_ROUTED: &str = "deposit_routed";

/// One entry of the route table.
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct StrategyRoute {
    pub strategy_id: u64,
    pub weight_bps: u32,
}

/// The share of a routed deposit allocated to one strategy.
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct RouteAllocation {
    pub strategy_id: u64,
    pub amount: i128,
}

#[contracttype]
#[derive(Clone)]
pub enum RoutingKey {
    /// `Vec<StrategyRoute>`. Persistent; TTL bumped on read/write.
    Routes,
}

fn bump(env: &Env) {
    env.storage().persistent().extend_ttl(
        &RoutingKey::Routes,
        29 * DAY_IN_LEDGERS,
        30 * DAY_IN_LEDGERS,
    );
}

/// The configured route table (empty if none).
pub fn get_routes(env: &Env) -> Vec<StrategyRoute> {
    let routes: Option<Vec<StrategyRoute>> = env.storage().persistent().get(&RoutingKey::Routes);
    match routes {
        Some(routes) => {
            bump(env);
            routes
        }
        None => Vec::new(env),
    }
}

/// `true` if `strategy_id` is registered, not deregistered, and not under a
/// pending emergency exit.
fn is_routable(env: &Env, strategy_id: u64) -> bool {
    match strategy::get_strategy(env, strategy_id) {
        Ok(info) => {
            info.deregistered_at.is_none() && !emergency_exit::is_exit_pending(env, strategy_id)
        }
        Err(_) => false,
    }
}

/// Add `strategy_id` to the route table with `weight_bps`, or update its
/// weight if it is already routed. Admin-only.
///
/// Errors: `NotInitialized`, `Unauthorized`, `StrategyNotFound` (unknown or
/// deregistered), `StrategyInEmergencyExit`, `InvalidRouteWeight` (zero,
/// above 100%, or the table total would exceed 100%), `TooManyRoutes`.
///
/// Returns the new total weight of the route table, in bps.
pub fn add_strategy(
    env: &Env,
    caller: Address,
    strategy_id: u64,
    weight_bps: u32,
) -> Result<u32, Error> {
    extend_instance_ttl(env);
    admin::require_admin(env, &caller)?;

    let info = strategy::get_strategy(env, strategy_id)?;
    if info.deregistered_at.is_some() {
        return Err(Error::StrategyNotFound);
    }
    if emergency_exit::is_exit_pending(env, strategy_id) {
        return Err(Error::StrategyInEmergencyExit);
    }
    if weight_bps == 0 || weight_bps > MAX_ROUTE_WEIGHT_BPS {
        return Err(Error::InvalidRouteWeight);
    }

    let routes = get_routes(env);
    let mut updated: Vec<StrategyRoute> = Vec::new(env);
    let mut total: u32 = 0;
    let mut found = false;
    for route in routes.iter() {
        if route.strategy_id == strategy_id {
            found = true;
            continue;
        }
        total = total.checked_add(route.weight_bps).ok_or(Error::Overflow)?;
        updated.push_back(route);
    }
    if !found && updated.len() >= MAX_ROUTES {
        return Err(Error::TooManyRoutes);
    }
    total = total.checked_add(weight_bps).ok_or(Error::Overflow)?;
    if total > MAX_ROUTE_WEIGHT_BPS {
        return Err(Error::InvalidRouteWeight);
    }
    updated.push_back(StrategyRoute {
        strategy_id,
        weight_bps,
    });

    env.storage().persistent().set(&RoutingKey::Routes, &updated);
    bump(env);

    env.events().publish(
        (Symbol::new(env, TOPIC_STRATEGY_ADDED), strategy_id),
        (caller, weight_bps, total, env.ledger().timestamp()),
    );
    Ok(total)
}

/// Split `amount` across the routable strategies in proportion to their
/// weights. Each allocation is rounded down; the rounding remainder goes to
/// the first routable strategy so the allocations always sum to `amount`.
///
/// Errors: `InvalidAmount` (`amount <= 0`), `NoRoutes` (no routable
/// strategy), `Overflow`.
pub fn route_deposit(env: &Env, amount: i128) -> Result<Vec<RouteAllocation>, Error> {
    if amount <= 0 {
        return Err(Error::InvalidAmount);
    }

    let mut eligible: Vec<StrategyRoute> = Vec::new(env);
    let mut total_weight: u32 = 0;
    for route in get_routes(env).iter() {
        if is_routable(env, route.strategy_id) {
            total_weight = total_weight
                .checked_add(route.weight_bps)
                .ok_or(Error::Overflow)?;
            eligible.push_back(route);
        }
    }
    if eligible.is_empty() || total_weight == 0 {
        return Err(Error::NoRoutes);
    }

    let mut allocations: Vec<RouteAllocation> = Vec::new(env);
    let mut allocated: i128 = 0;
    for route in eligible.iter() {
        let share = mul_div_floor(
            env,
            amount,
            i128::from(route.weight_bps),
            i128::from(total_weight),
        )?;
        allocated = allocated.checked_add(share).ok_or(Error::Overflow)?;
        allocations.push_back(RouteAllocation {
            strategy_id: route.strategy_id,
            amount: share,
        });
    }

    let remainder = amount.checked_sub(allocated).ok_or(Error::Overflow)?;
    if remainder > 0 {
        let mut first = allocations.get(0).ok_or(Error::NoRoutes)?;
        first.amount = first.amount.checked_add(remainder).ok_or(Error::Overflow)?;
        allocations.set(0, first);
    }

    env.events().publish(
        (Symbol::new(env, TOPIC_DEPOSIT_ROUTED),),
        (amount, allocations.clone(), env.ledger().timestamp()),
    );
    Ok(allocations)
}
