//! Adapter pause switch (issue #763).
//!
//! A dedicated, admin-controlled kill switch for the adapter, kept separate
//! from the legacy `set_paused` flag so pausing records *who* paused the
//! adapter and *when*. While the adapter is paused, every entrypoint guarded
//! by `admin::require_not_paused` (deposits, withdraw requests, ...) is
//! rejected with `Error::Paused`, exactly as with `set_paused(true)`.
//!
//! State lives in persistent storage under [`PauseKey::State`] and is
//! TTL-bumped on every read and write.

use soroban_sdk::{contracttype, Address, Env, Symbol};

use crate::admin;
use crate::error::Error;
use crate::storage::{extend_instance_ttl, PERSISTENT_BUMP_AMOUNT, PERSISTENT_LIFETIME_THRESHOLD};

/// Topics `(Symbol("adapter_paused"),)` → data `(caller, timestamp)`.
pub const TOPIC_ADAPTER_PAUSED: &str = "adapter_paused";
/// Topics `(Symbol("adapter_unpaused"),)` → data `(caller, paused_at, timestamp)`.
pub const TOPIC_ADAPTER_UNPAUSED: &str = "adapter_unpaused";

#[contracttype]
#[derive(Clone)]
pub enum PauseKey {
    /// The adapter's current [`AdapterPauseState`]. Persistent; absent means
    /// never paused.
    State,
}

/// Current pause state of the adapter.
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct AdapterPauseState {
    pub paused: bool,
    /// Admin that last paused the adapter (`None` if never paused).
    pub paused_by: Option<Address>,
    /// Ledger timestamp of the last pause (`0` if never paused).
    pub paused_at: u64,
}

fn bump(env: &Env) {
    env.storage().persistent().extend_ttl(
        &PauseKey::State,
        PERSISTENT_LIFETIME_THRESHOLD,
        PERSISTENT_BUMP_AMOUNT,
    );
}

fn save(env: &Env, state: &AdapterPauseState) {
    env.storage().persistent().set(&PauseKey::State, state);
    bump(env);
}

/// The adapter's pause state. Defaults to unpaused if never set.
pub fn pause_state(env: &Env) -> AdapterPauseState {
    match env
        .storage()
        .persistent()
        .get::<_, AdapterPauseState>(&PauseKey::State)
    {
        Some(state) => {
            bump(env);
            state
        }
        None => AdapterPauseState {
            paused: false,
            paused_by: None,
            paused_at: 0,
        },
    }
}

/// Whether the adapter pause switch is currently engaged.
pub fn is_adapter_paused(env: &Env) -> bool {
    pause_state(env).paused
}

/// Engage the adapter pause switch. Admin-only.
///
/// Errors: `NotInitialized`, `Unauthorized`, `AdapterAlreadyPaused`.
/// Emits `adapter_paused`.
pub fn pause_adapter(env: &Env, caller: Address) -> Result<(), Error> {
    extend_instance_ttl(env);
    admin::require_admin(env, &caller)?;

    if is_adapter_paused(env) {
        return Err(Error::AdapterAlreadyPaused);
    }

    let now = env.ledger().timestamp();
    save(
        env,
        &AdapterPauseState {
            paused: true,
            paused_by: Some(caller.clone()),
            paused_at: now,
        },
    );

    env.events()
        .publish((Symbol::new(env, TOPIC_ADAPTER_PAUSED),), (caller, now));
    Ok(())
}

/// Release the adapter pause switch. Admin-only.
///
/// Errors: `NotInitialized`, `Unauthorized`, `AdapterNotPaused`.
/// Emits `adapter_unpaused`.
pub fn unpause_adapter(env: &Env, caller: Address) -> Result<(), Error> {
    extend_instance_ttl(env);
    admin::require_admin(env, &caller)?;

    let state = pause_state(env);
    if !state.paused {
        return Err(Error::AdapterNotPaused);
    }

    save(
        env,
        &AdapterPauseState {
            paused: false,
            paused_by: state.paused_by,
            paused_at: state.paused_at,
        },
    );

    env.events().publish(
        (Symbol::new(env, TOPIC_ADAPTER_UNPAUSED),),
        (caller, state.paused_at, env.ledger().timestamp()),
    );
    Ok(())
}
