//! Recorded pool solvency checks.
//!
//! [`crate::InsurancePool::is_solvent`] answers "is the pool solvent right
//! now?" but leaves no trace. This module lets the admin record a solvency
//! snapshot on-chain and lets anyone assert, against live figures, that the
//! pool still meets its minimum coverage ratio:
//!
//! - [`compute_solvency`] — admin only; computes the pool's balance, active
//!   coverage and coverage ratio, stores them as the latest
//!   [`SolvencySnapshot`] and emits `solvency_computed`.
//! - [`assert_solvent`] — permissionless; recomputes the snapshot from live
//!   figures and fails with `PoolInsolvent` when the pool is below its
//!   minimum coverage ratio. Needs a stored snapshot first
//!   (`SolvencyNotComputed`).

use soroban_sdk::{contracttype, Address, Env, Symbol};

use crate::{
    config, load_persistent, meets_min_ratio, ratio_bps, require_admin, save_persistent, stats,
    DataKey, Error, PoolConfig,
};

/// Pool solvency at a point in time.
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct SolvencySnapshot {
    pub balance: i128,
    pub active_coverage: i128,
    /// `balance * 10_000 / active_coverage`; `None` when nothing is covered.
    pub coverage_ratio_bps: Option<i128>,
    pub min_coverage_ratio_bps: u32,
    pub solvent: bool,
    pub computed_at: u64,
}

fn snapshot(env: &Env, config: &PoolConfig) -> Result<SolvencySnapshot, Error> {
    let stats = stats(env);
    let coverage_ratio_bps = if stats.active_coverage > 0 {
        Some(ratio_bps(stats.balance, stats.active_coverage).ok_or(Error::Overflow)?)
    } else {
        None
    };
    let solvent = meets_min_ratio(
        stats.balance,
        stats.active_coverage,
        config.min_coverage_ratio_bps,
    )?;
    Ok(SolvencySnapshot {
        balance: stats.balance,
        active_coverage: stats.active_coverage,
        coverage_ratio_bps,
        min_coverage_ratio_bps: config.min_coverage_ratio_bps,
        solvent,
        computed_at: env.ledger().timestamp(),
    })
}

/// Latest stored snapshot. Errors: `SolvencyNotComputed`.
pub(crate) fn get_solvency(env: &Env) -> Result<SolvencySnapshot, Error> {
    load_persistent(env, &DataKey::Solvency).ok_or(Error::SolvencyNotComputed)
}

/// Compute and store the pool's solvency. Admin only.
///
/// Errors: `NotInitialized`, `Unauthorized`, `Overflow`.
pub(crate) fn compute_solvency(env: &Env, caller: Address) -> Result<SolvencySnapshot, Error> {
    let config = require_admin(env, &caller)?;
    let snapshot = snapshot(env, &config)?;
    save_persistent(env, &DataKey::Solvency, &snapshot);

    env.events().publish(
        (Symbol::new(env, "solvency_computed"), caller),
        (
            snapshot.balance,
            snapshot.active_coverage,
            snapshot.solvent,
        ),
    );
    Ok(snapshot)
}

/// Check live figures against the minimum coverage ratio and return them.
///
/// Errors: `NotInitialized`, `SolvencyNotComputed` (no snapshot has been
/// computed yet), `PoolInsolvent`, `Overflow`.
pub(crate) fn assert_solvent(env: &Env) -> Result<SolvencySnapshot, Error> {
    let config = config(env)?;
    get_solvency(env)?;
    let snapshot = snapshot(env, &config)?;
    if !snapshot.solvent {
        return Err(Error::PoolInsolvent);
    }

    env.events().publish(
        (Symbol::new(env, "solvency_asserted"),),
        (snapshot.balance, snapshot.active_coverage),
    );
    Ok(snapshot)
}
