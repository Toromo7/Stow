//! Yield withdrawal queue (issue #774).
//!
//! Depositors enqueue share withdrawals with [`queue_withdrawal`]; the admin
//! (or an admin-operated keeper) drains the queue in FIFO order with
//! [`process_withdrawal_queue`], turning each entry into a regular
//! cooldown-gated `WithdrawRequest` (see `withdraw::create_request`). This
//! lets the adapter batch strategy unwinds instead of servicing every
//! withdrawal ad hoc.
//!
//! Queue state lives in persistent storage:
//! - [`WithdrawQueueKey::Head`] / [`WithdrawQueueKey::Tail`] — FIFO cursors
//!   (next id to process / next id to assign; both start at `1`).
//! - [`WithdrawQueueKey::Entry`] — a [`QueuedWithdrawal`] per id.
//! - [`WithdrawQueueKey::PendingShares`] — per-owner sum of unprocessed
//!   queued shares, so an owner can never queue more than their position.
//!
//! Invariants: the queue holds at most [`MAX_QUEUE_LENGTH`] unprocessed
//! entries, and one `process_withdrawal_queue` call handles at most
//! [`MAX_PROCESS_BATCH`] entries.

use soroban_sdk::{contracttype, Address, Env, Symbol};

use crate::admin;
use crate::error::Error;
use crate::storage::{extend_instance_ttl, PERSISTENT_BUMP_AMOUNT, PERSISTENT_LIFETIME_THRESHOLD};
use crate::types::{DataKey, Position};
use crate::withdraw;

/// Maximum number of unprocessed entries the queue may hold.
pub const MAX_QUEUE_LENGTH: u64 = 100;
/// Maximum number of entries a single `process_withdrawal_queue` call handles.
pub const MAX_PROCESS_BATCH: u32 = 20;

/// Topics `(Symbol("withdrawal_queued"), owner)` → data `(queue_id, shares, timestamp)`.
pub const TOPIC_WITHDRAWAL_QUEUED: &str = "withdrawal_queued";
/// Topics `(Symbol("withdrawal_queue_processed"),)` →
/// data `(caller, processed, fulfilled, remaining, timestamp)`.
pub const TOPIC_WITHDRAWAL_QUEUE_PROCESSED: &str = "withdrawal_queue_processed";

#[contracttype]
#[derive(Clone)]
pub enum WithdrawQueueKey {
    /// Id of the next entry to process. Absent means `1`.
    Head,
    /// Id the next queued entry will receive. Absent means `1`.
    Tail,
    /// `QueuedWithdrawal` by queue id.
    Entry(u64),
    /// Unprocessed queued shares for an owner. Absent means `0`.
    PendingShares(Address),
}

/// A queued share withdrawal awaiting processing.
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct QueuedWithdrawal {
    pub id: u64,
    pub owner: Address,
    pub shares: i128,
    pub queued_at: u64,
    /// Set once the entry has been processed.
    pub processed_at: Option<u64>,
    /// The `WithdrawRequest` id created on processing, or `None` if the
    /// entry was skipped (e.g. the owner's position no longer covers it).
    pub request_id: Option<u64>,
}

fn bump(env: &Env, key: &WithdrawQueueKey) {
    env.storage()
        .persistent()
        .extend_ttl(key, PERSISTENT_LIFETIME_THRESHOLD, PERSISTENT_BUMP_AMOUNT);
}

fn get_cursor(env: &Env, key: &WithdrawQueueKey) -> u64 {
    env.storage().persistent().get(key).unwrap_or(1)
}

fn set_cursor(env: &Env, key: &WithdrawQueueKey, value: u64) {
    env.storage().persistent().set(key, &value);
    bump(env, key);
}

fn pending_shares(env: &Env, owner: &Address) -> i128 {
    env.storage()
        .persistent()
        .get(&WithdrawQueueKey::PendingShares(owner.clone()))
        .unwrap_or(0)
}

fn set_pending_shares(env: &Env, owner: &Address, shares: i128) {
    let key = WithdrawQueueKey::PendingShares(owner.clone());
    if shares == 0 {
        env.storage().persistent().remove(&key);
    } else {
        env.storage().persistent().set(&key, &shares);
        bump(env, &key);
    }
}

fn save_entry(env: &Env, entry: &QueuedWithdrawal) {
    let key = WithdrawQueueKey::Entry(entry.id);
    env.storage().persistent().set(&key, entry);
    bump(env, &key);
}

/// Number of unprocessed entries in the queue.
pub fn withdrawal_queue_length(env: &Env) -> u64 {
    get_cursor(env, &WithdrawQueueKey::Tail) - get_cursor(env, &WithdrawQueueKey::Head)
}

/// A queued withdrawal by id. Errors `NotFound`.
pub fn get_queued_withdrawal(env: &Env, queue_id: u64) -> Result<QueuedWithdrawal, Error> {
    let key = WithdrawQueueKey::Entry(queue_id);
    let entry = env
        .storage()
        .persistent()
        .get(&key)
        .ok_or(Error::NotFound)?;
    bump(env, &key);
    Ok(entry)
}

/// Enqueue a withdrawal of `shares` from `owner`'s position.
///
/// - `owner.require_auth()`.
/// - Errors `Paused` while paused, `InvalidAmount` if `shares <= 0`,
///   `NotFound` if `owner` has no position, `InsufficientBalance` if
///   `shares` plus the owner's already-queued shares exceed the position,
///   `WithdrawQueueFull` at [`MAX_QUEUE_LENGTH`] unprocessed entries.
/// - Shares stay in the position (and keep earning) until processed.
/// - Emits `withdrawal_queued`.
///
/// Returns the queue id.
pub fn queue_withdrawal(env: &Env, owner: Address, shares: i128) -> Result<u64, Error> {
    extend_instance_ttl(env);
    owner.require_auth();
    admin::require_not_paused(env)?;

    if shares <= 0 {
        return Err(Error::InvalidAmount);
    }

    let position: Position = env
        .storage()
        .persistent()
        .get(&DataKey::Position(owner.clone()))
        .ok_or(Error::NotFound)?;
    let new_pending = pending_shares(env, &owner)
        .checked_add(shares)
        .ok_or(Error::Overflow)?;
    if new_pending > position.shares {
        return Err(Error::InsufficientBalance);
    }

    if withdrawal_queue_length(env) >= MAX_QUEUE_LENGTH {
        return Err(Error::WithdrawQueueFull);
    }

    let id = get_cursor(env, &WithdrawQueueKey::Tail);
    let next_tail = id.checked_add(1).ok_or(Error::Overflow)?;
    let now = env.ledger().timestamp();

    save_entry(
        env,
        &QueuedWithdrawal {
            id,
            owner: owner.clone(),
            shares,
            queued_at: now,
            processed_at: None,
            request_id: None,
        },
    );
    set_cursor(env, &WithdrawQueueKey::Tail, next_tail);
    set_pending_shares(env, &owner, new_pending);

    env.events().publish(
        (Symbol::new(env, TOPIC_WITHDRAWAL_QUEUED), owner),
        (id, shares, now),
    );

    Ok(id)
}

/// Process up to `max_items` queued withdrawals in FIFO order. Admin-only.
///
/// Each entry becomes a regular `WithdrawRequest` (shares burned, payout
/// fixed, cooldown applied — see `withdraw::request_withdraw`). An entry
/// whose owner's position no longer covers it is marked processed with
/// `request_id: None` and skipped.
///
/// - Errors `NotInitialized`, `Unauthorized`, `Paused`, `EmptyBatch` if
///   `max_items == 0`, `BatchTooLarge` if `max_items > MAX_PROCESS_BATCH`,
///   `WithdrawQueueEmpty` if there is nothing to process.
/// - Emits `withdrawal_queue_processed`.
///
/// Returns the number of entries processed.
pub fn process_withdrawal_queue(env: &Env, caller: Address, max_items: u32) -> Result<u32, Error> {
    extend_instance_ttl(env);
    admin::require_admin(env, &caller)?;
    admin::require_not_paused(env)?;

    if max_items == 0 {
        return Err(Error::EmptyBatch);
    }
    if max_items > MAX_PROCESS_BATCH {
        return Err(Error::BatchTooLarge);
    }

    let mut head = get_cursor(env, &WithdrawQueueKey::Head);
    let tail = get_cursor(env, &WithdrawQueueKey::Tail);
    if head >= tail {
        return Err(Error::WithdrawQueueEmpty);
    }

    let now = env.ledger().timestamp();
    let mut processed: u32 = 0;
    let mut fulfilled: u32 = 0;

    while head < tail && processed < max_items {
        let mut entry = get_queued_withdrawal(env, head)?;

        let remaining_pending = pending_shares(env, &entry.owner)
            .checked_sub(entry.shares)
            .ok_or(Error::Overflow)?;
        set_pending_shares(env, &entry.owner, remaining_pending.max(0));

        let request_id = withdraw::create_request(env, entry.owner.clone(), entry.shares).ok();
        if request_id.is_some() {
            fulfilled += 1;
        }

        entry.processed_at = Some(now);
        entry.request_id = request_id;
        save_entry(env, &entry);

        head += 1;
        processed += 1;
    }

    set_cursor(env, &WithdrawQueueKey::Head, head);

    env.events().publish(
        (Symbol::new(env, TOPIC_WITHDRAWAL_QUEUE_PROCESSED),),
        (caller, processed, fulfilled, tail - head, now),
    );

    Ok(processed)
}
