#![no_std]
// Every module-internal helper (storage, fee validation, etc.) is currently
// unreferenced because the entrypoints that would call them are stubbed with
// `unimplemented!()`. Silence dead_code until those stubs are implemented —
// remove this once the crate is no longer a skeleton.
#![allow(dead_code)]
//! # Stow Yield Adapter
//!
//! Optional, opt-in yield routing for idle balances held by the
//! `savings-vault` contract (or any SEP-41-denominated depositor). Deposits
//! mint shares; a swappable external "strategy" contract is where deployed
//! funds actually earn yield; `harvest` periodically reports that strategy's
//! performance back into this contract's exchange rate.
//!
//! This crate is a **skeleton**: every entrypoint is stubbed with
//! `unimplemented!()` and a `TODO(issue)` describing the work. Each stub is
//! one contributor issue. See `README.md` for the module → issue map and the
//! full entrypoint / event reference.
//!
//! Modules:
//! - [`admin`] — init, admin/treasury rotation, fee config, pause, upgrade
//! - [`strategy`] — register / activate / migrate the external yield strategy
//! - [`deposit`] — mint shares for incoming funds
//! - [`withdraw`] — cooldown-queued withdrawals
//! - [`accounting`] — share ↔ asset conversion, exchange rate
//! - [`harvest`] — report strategy yield/loss, apply performance fee
//! - [`fees`] — sweep accrued performance fees to the treasury
//! - [`circuit_breaker`] — emergency pull of funds out of the strategy
//! - [`pause`] — adapter pause switch
//! - [`min_harvest`] — minimum harvest threshold
//! - [`strategy_whitelist`] — strategy address allow-list
//! - [`withdraw_queue`] — FIFO yield withdrawal queue

mod accounting;
mod adapter_fee;
mod admin;
mod allocation;
mod circuit_breaker;
mod deposit;
mod emergency_exit;
mod error;
mod events;
mod fees;
mod harvest;
mod min_harvest;
mod pause;
mod risk_tier;
mod routing;
mod storage;
mod strategy;
mod strategy_whitelist;
mod types;
mod withdraw;
mod withdraw_queue;

#[cfg(test)]
mod mock_strategy;
#[cfg(test)]
mod test;

use soroban_sdk::{contract, contractimpl, Address, BytesN, Env, String, Vec};

use crate::emergency_exit::EmergencyExit;
use crate::error::Error;
use crate::pause::AdapterPauseState;
use crate::types::{Position, StrategyInfo, WithdrawRequest};
use crate::withdraw_queue::QueuedWithdrawal;

#[contract]
pub struct YieldAdapter;

#[contractimpl]
impl YieldAdapter {
    // --- lifecycle -----------------------------------------------------
    pub fn initialize(
        env: Env,
        admin: Address,
        treasury: Address,
        token: Address,
    ) -> Result<(), Error> {
        admin::initialize(&env, admin, treasury, token)
    }

    pub fn admin(env: Env) -> Result<Address, Error> {
        admin::admin(&env)
    }

    pub fn treasury(env: Env) -> Result<Address, Error> {
        admin::treasury(&env)
    }

    pub fn token(env: Env) -> Result<Address, Error> {
        admin::token(&env)
    }

    pub fn set_admin(env: Env, new_admin: Address) -> Result<(), Error> {
        admin::set_admin(&env, new_admin)
    }

    pub fn transfer_admin(env: Env, caller: Address, new_admin: Address) -> Result<(), Error> {
        admin::transfer_admin(&env, caller, new_admin)
    }

    pub fn set_treasury(env: Env, caller: Address, new_treasury: Address) -> Result<(), Error> {
        admin::set_treasury(&env, caller, new_treasury)
    }

    pub fn performance_fee_bps(env: Env) -> u32 {
        admin::performance_fee_bps(&env)
    }

    pub fn set_performance_fee_bps(env: Env, caller: Address, bps: u32) -> Result<(), Error> {
        admin::set_performance_fee_bps(&env, caller, bps)
    }

    pub fn harvest_interval(env: Env) -> u64 {
        admin::harvest_interval(&env)
    }

    pub fn set_harvest_interval(env: Env, caller: Address, seconds: u64) -> Result<(), Error> {
        admin::set_harvest_interval(&env, caller, seconds)
    }

    pub fn set_paused(env: Env, caller: Address, paused: bool) -> Result<(), Error> {
        admin::set_paused(&env, caller, paused)
    }

    pub fn is_paused(env: Env) -> bool {
        admin::is_paused(&env)
    }

    /// Engage the adapter pause switch. Admin only. Emits `adapter_paused`.
    pub fn pause_adapter(env: Env, caller: Address) -> Result<(), Error> {
        pause::pause_adapter(&env, caller)
    }

    /// Release the adapter pause switch. Admin only. Emits `adapter_unpaused`.
    pub fn unpause_adapter(env: Env, caller: Address) -> Result<(), Error> {
        pause::unpause_adapter(&env, caller)
    }

    /// Whether the adapter pause switch is engaged.
    pub fn is_adapter_paused(env: Env) -> bool {
        pause::is_adapter_paused(&env)
    }

    /// Full adapter pause state (who paused it and when).
    pub fn adapter_pause_state(env: Env) -> AdapterPauseState {
        pause::pause_state(&env)
    }

    pub fn withdraw_cooldown(env: Env) -> u64 {
        admin::withdraw_cooldown(&env)
    }

    pub fn set_withdraw_cooldown(env: Env, caller: Address, seconds: u64) -> Result<(), Error> {
        admin::set_withdraw_cooldown(&env, caller, seconds)
    }

    pub fn upgrade(env: Env, caller: Address, new_wasm_hash: BytesN<32>) -> Result<(), Error> {
        admin::upgrade(&env, caller, new_wasm_hash)
    }

    // --- strategy --------------------------------------------------------
    pub fn register_strategy(
        env: Env,
        caller: Address,
        address: Address,
        name: String,
    ) -> Result<u64, Error> {
        strategy::register_strategy(&env, caller, address, name)
    }

    pub fn deregister_strategy(env: Env, caller: Address, strategy_id: u64) -> Result<(), Error> {
        strategy::deregister_strategy(&env, caller, strategy_id)
    }

    pub fn set_active_strategy(env: Env, caller: Address, strategy_id: u64) -> Result<(), Error> {
        strategy::set_active_strategy(&env, caller, strategy_id)
    }

    pub fn migrate_strategy(env: Env, caller: Address, new_strategy_id: u64) -> Result<(), Error> {
        strategy::migrate_strategy(&env, caller, new_strategy_id)
    }

    pub fn set_strategy_deposit_cap(
        env: Env,
        caller: Address,
        strategy_id: u64,
        cap: i128,
    ) -> Result<(), Error> {
        strategy::set_strategy_deposit_cap(&env, caller, strategy_id, cap)
    }

    /// Set the risk tier (1 = lowest risk) of a registered strategy. Admin only.
    pub fn set_risk_tier(
        env: Env,
        caller: Address,
        strategy_id: u64,
        tier: u32,
    ) -> Result<(), Error> {
        risk_tier::set_risk_tier(&env, caller, strategy_id, tier)
    }

    /// Risk tier of a strategy (0 if never set). Emits `risk_tier_queried`.
    pub fn get_risk_tier(env: Env, strategy_id: u64) -> Result<u32, Error> {
        risk_tier::get_risk_tier(&env, strategy_id)
    }

    /// Add a strategy address to the whitelist. Admin only.
    /// Emits `strategy_whitelisted`.
    pub fn whitelist_strategy(env: Env, caller: Address, strategy: Address) -> Result<(), Error> {
        strategy_whitelist::whitelist_strategy(&env, caller, strategy)
    }

    /// Remove a strategy address from the whitelist. Admin only.
    /// Emits `strategy_unwhitelisted`.
    pub fn unwhitelist_strategy(
        env: Env,
        caller: Address,
        strategy: Address,
    ) -> Result<(), Error> {
        strategy_whitelist::unwhitelist_strategy(&env, caller, strategy)
    }

    /// Whether a strategy address is whitelisted.
    pub fn is_strategy_whitelisted(env: Env, strategy: Address) -> bool {
        strategy_whitelist::is_strategy_whitelisted(&env, &strategy)
    }

    /// Number of whitelisted strategy addresses.
    pub fn whitelisted_strategy_count(env: Env) -> u32 {
        strategy_whitelist::whitelisted_strategy_count(&env)
    }

    pub fn get_strategy(env: Env, strategy_id: u64) -> Result<StrategyInfo, Error> {
        strategy::get_strategy(&env, strategy_id)
    }

    pub fn list_strategies(env: Env) -> Vec<StrategyInfo> {
        strategy::list_strategies(&env)
    }

    // --- deposit -----------------------------------------------------------
    pub fn deposit(env: Env, from: Address, amount: i128) -> Result<i128, Error> {
        deposit::deposit(&env, from, amount)
    }

    /// Batch deposit: deposit `amounts[i]` on behalf of `froms[i]` for each
    /// item in a single atomic transaction. All items share a single
    /// cross-contract `balance` read (for the cap check) and a single
    /// `deposit` call to the strategy, cutting cross-contract invocations
    /// from `2N` (N balance reads + N deposit calls) to `2` regardless of
    /// batch size.
    ///
    /// Fails atomically: if any item is invalid or the strategy call fails,
    /// no state is changed.
    ///
    /// - `froms.len()` must equal `amounts.len()`.
    /// - Batch must be non-empty (`Error::EmptyBatch`).
    /// - Batch must not exceed `MAX_BATCH_SIZE` items (`Error::BatchTooLarge`).
    pub fn batch_deposit(
        env: Env,
        froms: Vec<Address>,
        amounts: Vec<i128>,
    ) -> Result<Vec<i128>, Error> {
        deposit::batch_deposit(&env, froms, amounts)
    }

    pub fn get_position(env: Env, owner: Address) -> Result<Position, Error> {
        deposit::get_position(&env, owner)
    }

    // --- withdraw ------------------------------------------------------------
    pub fn request_withdraw(env: Env, owner: Address, shares: i128) -> Result<u64, Error> {
        withdraw::request_withdraw(&env, owner, shares)
    }

    pub fn claim_withdraw(env: Env, owner: Address, request_id: u64) -> Result<i128, Error> {
        withdraw::claim_withdraw(&env, owner, request_id)
    }

    pub fn cancel_withdraw(env: Env, owner: Address, request_id: u64) -> Result<(), Error> {
        withdraw::cancel_withdraw(&env, owner, request_id)
    }

    pub fn get_withdraw_request(env: Env, request_id: u64) -> Result<WithdrawRequest, Error> {
        withdraw::get_withdraw_request(&env, request_id)
    }

    /// Queue a withdrawal of `shares` for FIFO processing.
    /// Emits `withdrawal_queued`.
    pub fn queue_withdrawal(env: Env, owner: Address, shares: i128) -> Result<u64, Error> {
        withdraw_queue::queue_withdrawal(&env, owner, shares)
    }

    /// Process up to `max_items` queued withdrawals. Admin only.
    /// Emits `withdrawal_queue_processed`.
    pub fn process_withdrawal_queue(
        env: Env,
        caller: Address,
        max_items: u32,
    ) -> Result<u32, Error> {
        withdraw_queue::process_withdrawal_queue(&env, caller, max_items)
    }

    pub fn get_queued_withdrawal(env: Env, queue_id: u64) -> Result<QueuedWithdrawal, Error> {
        withdraw_queue::get_queued_withdrawal(&env, queue_id)
    }

    pub fn withdrawal_queue_length(env: Env) -> u64 {
        withdraw_queue::withdrawal_queue_length(&env)
    }

    // --- accounting ----------------------------------------------------------
    pub fn total_assets(env: Env) -> i128 {
        accounting::total_assets(&env)
    }

    pub fn total_shares(env: Env) -> i128 {
        accounting::total_shares(&env)
    }

    pub fn exchange_rate(env: Env) -> (i128, i128) {
        accounting::exchange_rate(&env)
    }

    // --- harvest -------------------------------------------------------------
    pub fn harvest(env: Env, caller: Address) -> Result<i128, Error> {
        harvest::harvest(&env, caller)
    }

    /// Set the minimum harvestable yield (stroops; `0` disables). Admin only.
    /// Emits `min_harvest_set`.
    pub fn set_min_harvest(env: Env, caller: Address, threshold: i128) -> Result<(), Error> {
        min_harvest::set_min_harvest(&env, caller, threshold)
    }

    /// Whether `amount` of pending yield meets the minimum harvest threshold.
    /// Emits `min_harvest_checked`.
    pub fn check_min_harvest(env: Env, amount: i128) -> Result<bool, Error> {
        min_harvest::check_min_harvest(&env, amount)
    }

    pub fn min_harvest(env: Env) -> i128 {
        min_harvest::min_harvest(&env)
    }

    // --- fees ------------------------------------------------------------------
    pub fn fees_accrued(env: Env) -> i128 {
        fees::fees_accrued(&env)
    }

    pub fn withdraw_fees(env: Env, caller: Address) -> Result<i128, Error> {
        fees::withdraw_fees(&env, caller)
    }

    /// Set the annualized adapter fee in bps. Admin only. Emits
    /// `adapter_fee_set`.
    pub fn set_adapter_fee(env: Env, caller: Address, bps: u32) -> Result<(), Error> {
        adapter_fee::set_adapter_fee(&env, caller, bps)
    }

    /// Sweep the accrued adapter fee to the treasury. Admin only. Emits
    /// `adapter_fee_collected`; returns the amount paid.
    pub fn collect_adapter_fee(env: Env, caller: Address) -> Result<i128, Error> {
        adapter_fee::collect_adapter_fee(&env, caller)
    }

    /// Adapter fee configuration and accrual state, if ever configured.
    pub fn get_adapter_fee(env: Env) -> Option<AdapterFeeState> {
        adapter_fee::get_adapter_fee(&env)
    }

    // --- circuit breaker -------------------------------------------------------
    pub fn emergency_withdraw_all(env: Env, caller: Address) -> Result<i128, Error> {
        circuit_breaker::emergency_withdraw_all(&env, caller)
    }

    // --- multi-strategy routing -----------------------------------------------
    /// Add a registered strategy to the route table with `weight_bps`, or
    /// update its weight. Admin only. Returns the table's total weight.
    pub fn add_strategy(
        env: Env,
        caller: Address,
        strategy_id: u64,
        weight_bps: u32,
    ) -> Result<u32, Error> {
        routing::add_strategy(&env, caller, strategy_id, weight_bps)
    }

    /// Split `amount` across the routed strategies by weight.
    pub fn route_deposit(env: Env, amount: i128) -> Result<Vec<RouteAllocation>, Error> {
        routing::route_deposit(&env, amount)
    }

    pub fn get_routes(env: Env) -> Vec<StrategyRoute> {
        routing::get_routes(&env)
    }

    // --- emergency strategy exit ----------------------------------------------
    /// Flag a strategy for emergency exit. Admin only.
    pub fn trigger_emergency_exit(
        env: Env,
        caller: Address,
        strategy_id: u64,
    ) -> Result<EmergencyExit, Error> {
        emergency_exit::trigger_emergency_exit(&env, caller, strategy_id)
    }

    /// Pull funds out of a strategy flagged for emergency exit. Admin only.
    pub fn complete_emergency_exit(
        env: Env,
        caller: Address,
        strategy_id: u64,
    ) -> Result<EmergencyExit, Error> {
        emergency_exit::complete_emergency_exit(&env, caller, strategy_id)
    }

    pub fn get_emergency_exit(env: Env, strategy_id: u64) -> Result<EmergencyExit, Error> {
        emergency_exit::get_emergency_exit(&env, strategy_id)
    }

    // --- yield reinvestment ---------------------------------------------------
    /// Turn yield reinvestment on or off. Admin only.
    pub fn set_reinvest(env: Env, caller: Address, enabled: bool) -> Result<(), Error> {
        reinvest::set_reinvest(&env, caller, enabled)
    }

    /// Reinvest free idle funds into the active strategy. Admin only.
    /// Returns the running total reinvested.
    pub fn reinvest_yield(env: Env, caller: Address, amount: i128) -> Result<i128, Error> {
        reinvest::reinvest_yield(&env, caller, amount)
    }

    pub fn is_reinvest_enabled(env: Env) -> bool {
        reinvest::is_reinvest_enabled(&env)
    }

    pub fn total_reinvested(env: Env) -> i128 {
        reinvest::total_reinvested(&env)
    }

    // --- performance tracking -------------------------------------------------
    /// Record one period's yield/loss for a strategy. Admin only.
    pub fn record_performance(
        env: Env,
        caller: Address,
        strategy_id: u64,
        principal: i128,
        period_yield: i128,
    ) -> Result<StrategyPerformance, Error> {
        performance::record_performance(&env, caller, strategy_id, principal, period_yield)
    }

    /// Performance record of a strategy. Emits `performance_queried`.
    pub fn get_performance(env: Env, strategy_id: u64) -> Result<StrategyPerformance, Error> {
        performance::get_performance(&env, strategy_id)
    }
}
