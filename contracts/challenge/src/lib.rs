#![no_std]
//! # Stow Savings Challenges
//!
//! A standalone contract for savings challenges with an entry stake, a goal
//! and a deadline.
//!
//! # Lifecycle
//!
//! 1. **Create** — [`ChallengeContract::create_challenge`] opens a challenge
//!    with a [`ChallengeConfig`]. Emits `(challenge, created)`.
//! 2. **Join** — [`ChallengeContract::join`] pays the entry stake and any
//!    configured additional entry fee. Open until the deadline. Emits
//!    `(challenge, joined)`.
//! 3. **Save** — [`ChallengeContract::deposit`] saves toward the goal and
//!    updates the participant's progress. Emits `(challenge, progress)`.
//! 4. **Settle** — after the deadline, [`ChallengeContract::settle`] pays out
//!    one participant. The first settlement fixes the outcome and emits
//!    `(challenge, final)`. Each settlement emits `(challenge, settled)`, and
//!    the last one emits `(challenge, closed)`.
//!
//! # Payouts
//!
//! Savings are always returned in full. An unsuccessful participant gets
//! their stake back minus `penalty_bps` of it. The penalties form the prize
//! pool, which successful participants share equally on top of their full
//! stake; the last winner to settle also receives any rounding remainder, so
//! the pool is paid out exactly.
//!
//! If nobody succeeds, or fewer than `min_participants` joined, no penalty is
//! taken and everyone gets their stake and savings back.

mod archive;
mod cancel_refund;
mod categories;
mod deadline;
mod difficulty;
mod disputes;
mod dropout;
mod entry_fee;
mod leaderboard;
mod milestones;
mod participant_cap;
mod recurring;
mod referral;
mod reward_split;
mod types;
mod winner;

#[cfg(test)]
#[path = "test/cancel_refund_test.rs"]
mod cancel_refund_test;

#[cfg(test)]
#[path = "test/challenge_test.rs"]
mod challenge_test;

#[cfg(test)]
#[path = "test/invites_test.rs"]
mod invites_test;

use soroban_sdk::{contract, contractimpl, symbol_short, token, Address, Env, String, Vec};

#[cfg(test)]
#[path = "test/referral_test.rs"]
mod referral_test;

#[cfg(test)]
#[path = "test/recurring_test.rs"]
mod recurring_test;

#[cfg(test)]
#[path = "test/categories_test.rs"]
mod categories_test;
#[cfg(test)]
#[path = "test/deadline_test.rs"]
mod deadline_test;
#[cfg(test)]
#[path = "test/difficulty_test.rs"]
mod difficulty_test;
#[cfg(test)]
#[path = "test/disputes_test.rs"]
mod disputes_test;
#[cfg(test)]
#[path = "test/dropout_test.rs"]
mod dropout_test;
#[cfg(test)]
#[path = "test/entry_fee_test.rs"]
mod entry_fee_test;
#[cfg(test)]
#[path = "test/leaderboard_test.rs"]
mod leaderboard_test;
#[cfg(test)]
#[path = "test/milestones_test.rs"]
mod milestones_test;
#[cfg(test)]
#[path = "test/participant_cap_test.rs"]
mod participant_cap_test;
#[cfg(test)]
#[path = "test/reward_split_test.rs"]
mod reward_split_test;
#[cfg(test)]
#[path = "test/winner_test.rs"]
mod winner_test;

pub use crate::difficulty::Difficulty;
pub use crate::disputes::{Dispute, DisputeStatus};
pub use crate::recurring::RecurrenceSchedule;
pub use crate::referral::ReferralEntry;
pub use crate::reward_split::{MAX_SPLIT_RECIPIENTS, TOTAL_SHARE_BPS};
pub use crate::types::{
    Challenge, ChallengeConfig, ChallengeKind, ChallengeRefund, ChallengeStatus, DataKey,
    EntryFeeState, Error, JoinDeadline, LeaderboardEntry, Milestone, Participant, ParticipantCap,
    RewardSplit,
};

/// Most participants a single challenge can hold. Settlement walks the
/// participant list once, so this keeps it within resource limits.
pub const MAX_PARTICIPANTS: u32 = 100;

const BPS_DENOMINATOR: i128 = 10_000;

const DAY_IN_LEDGERS: u32 = 17_280;
const INSTANCE_BUMP_AMOUNT: u32 = 30 * DAY_IN_LEDGERS;
const INSTANCE_LIFETIME_THRESHOLD: u32 = INSTANCE_BUMP_AMOUNT - DAY_IN_LEDGERS;
const PERSISTENT_BUMP_AMOUNT: u32 = 90 * DAY_IN_LEDGERS;
const PERSISTENT_LIFETIME_THRESHOLD: u32 = PERSISTENT_BUMP_AMOUNT - DAY_IN_LEDGERS;

#[contract]
pub struct ChallengeContract;

#[contractimpl]
impl ChallengeContract {
    /// Create a challenge. The creator does not join automatically.
    ///
    /// Returns the new challenge id (ids start at 1).
    ///
    /// # Errors
    /// - [`Error::InvalidAmount`]     if `entry_fee` or `target` is not positive.
    /// - [`Error::InvalidTimestamp`]  if `deadline` is not in the future.
    /// - [`Error::InvalidParameters`] if `penalty_bps > 10_000`,
    ///   `min_participants` is zero, `max_participants` is below
    ///   `min_participants` or above [`MAX_PARTICIPANTS`], or a consistency
    ///   challenge has a zero `period` or a target that cannot be reached
    ///   before the deadline.
    pub fn create_challenge(
        env: Env,
        creator: Address,
        config: ChallengeConfig,
    ) -> Result<u64, Error> {
        creator.require_auth();
        extend_instance_ttl(&env);

        if config.entry_fee <= 0 || config.target <= 0 {
            return Err(Error::InvalidAmount);
        }
        let now = env.ledger().timestamp();
        if config.deadline <= now {
            return Err(Error::InvalidTimestamp);
        }
        if i128::from(config.penalty_bps) > BPS_DENOMINATOR
            || config.min_participants == 0
            || config.max_participants < config.min_participants
            || config.max_participants > MAX_PARTICIPANTS
        {
            return Err(Error::InvalidParameters);
        }
        if config.kind == ChallengeKind::Consistency {
            if config.period == 0 {
                return Err(Error::InvalidParameters);
            }
            // Periods touched by [now, deadline): a target above this can
            // never be met.
            let reachable = (config.deadline - now - 1) / config.period + 1;
            if config.target > i128::from(reachable) {
                return Err(Error::InvalidParameters);
            }
        }

        let id: u64 = env
            .storage()
            .instance()
            .get(&DataKey::NextChallengeId)
            .unwrap_or(0u64)
            + 1;
        env.storage().instance().set(&DataKey::NextChallengeId, &id);

        let challenge = Challenge {
            id,
            creator: creator.clone(),
            config: config.clone(),
            status: ChallengeStatus::Open,
            start: now,
            participant_count: 0,
            winners: 0,
            prize_pool: 0,
            prize_paid: 0,
            winners_settled: 0,
            settled_count: 0,
        };
        save_challenge(&env, &challenge);
        save_participants(&env, id, &Vec::new(&env));
        pause::initialize(&env, id);

        env.events().publish(
            (symbol_short!("challenge"), symbol_short!("created")),
            (
                id,
                creator,
                config.kind,
                config.target,
                config.entry_fee,
                config.deadline,
            ),
        );
        Ok(id)
    }

    /// Join a challenge by paying its entry stake.
    ///
    /// # Errors
    /// - [`Error::NotFound`]       if the challenge does not exist.
    /// - [`Error::ChallengeEnded`] if the deadline has passed.
    /// - [`Error::AlreadyJoined`]  if `participant` already joined.
    /// - [`Error::ChallengeFull`]  if `max_participants` is reached.
    /// - [`Error::ChallengePaused`] if the challenge is paused.
    pub fn join(env: Env, participant: Address, challenge_id: u64) -> Result<(), Error> {
        participant.require_auth();
        extend_instance_ttl(&env);

        let mut challenge = load_challenge(&env, challenge_id)?;
        let now = env.ledger().timestamp();
        pause::ensure_active(&env, challenge_id)?;
        if challenge.status != ChallengeStatus::Open || now >= challenge.config.deadline {
            return Err(Error::ChallengeEnded);
        }
        // A configured join deadline closes the roster earlier than the
        // challenge's own deadline; deposits stay open until that one.
        if deadline::joins_closed(&env, challenge_id) {
            return Err(Error::ChallengeEnded);
        }
        if load_participant(&env, challenge_id, participant.clone()).is_some() {
            return Err(Error::AlreadyJoined);
        }
        if challenge.participant_count >= challenge.config.max_participants {
            return Err(Error::ChallengeFull);
        }
        if participant_cap::is_full(&env, challenge_id, &challenge) {
            return Err(Error::ChallengeFull);
        }

        let stake = challenge.config.entry_fee;
        let fee_key = DataKey::EntryFee(challenge_id);
        let mut entry_fee: Option<EntryFeeState> = env.storage().persistent().get(&fee_key);
        let fee = if let Some(state) = &entry_fee {
            bump(&env, &fee_key);
            state.amount
        } else {
            0
        };
        let payment = stake.checked_add(fee).ok_or(Error::Overflow)?;
        token::Client::new(&env, &challenge.config.token).transfer(
            &participant,
            &env.current_contract_address(),
            &payment,
        );

        if let Some(state) = entry_fee.as_mut() {
            state.accrued = state.accrued.checked_add(fee).ok_or(Error::Overflow)?;
            env.storage().persistent().set(&fee_key, state);
            bump(&env, &fee_key);
        }

        save_participant(
            &env,
            challenge_id,
            &Participant {
                address: participant.clone(),
                stake,
                saved: 0,
                deposits: 0,
                first_deposit: 0,
                active_periods: 0,
                last_period: 0,
                joined_at: now,
                settled: false,
                payout: 0,
            },
        );
        leaderboard::initialize(&env, challenge_id, participant.clone(), now);
        let mut list = load_participants(&env, challenge_id)?;
        list.push_back(participant.clone());
        save_participants(&env, challenge_id, &list);

        challenge.participant_count += 1;
        save_challenge(&env, &challenge);
        let _ = participant_cap::check(&env, challenge_id);

    /// Accept an invitation and join the challenge by paying its entry fee.
    ///
    /// Returns the invitation in the `Accepted` state.
    ///
    /// # Errors
    /// - [`Error::InviteNotFound`]         if no invitation exists for `invitee`.
    /// - [`Error::InviteAlreadyAccepted`]  if this invitation was already accepted.
    /// - [`Error::ChallengeEnded`]         if joins are closed.
    /// - [`Error::AlreadyJoined`]          if `invitee` already joined.
    /// - [`Error::ChallengeFull`]          if no participant slot is available.
    pub fn accept_invite(env: Env, invitee: Address, challenge_id: u64) -> Result<Invite, Error> {
        invites::accept_invite(&env, invitee, challenge_id)
    }

    /// Save `amount` toward the participant's goal.
    ///
    /// # Errors
    /// - [`Error::InvalidAmount`]   if `amount` is not positive.
    /// - [`Error::NotFound`]        if the challenge does not exist.
    /// - [`Error::ChallengeEnded`]  if the deadline has passed.
    /// - [`Error::ChallengePaused`] if the challenge is paused.
    /// - [`Error::NotAParticipant`] if `participant` has not joined.
    pub fn deposit(
        env: Env,
        participant: Address,
        challenge_id: u64,
        amount: i128,
    ) -> Result<(), Error> {
        participant.require_auth();
        extend_instance_ttl(&env);

        if amount <= 0 {
            return Err(Error::InvalidAmount);
        }
        let challenge = load_challenge(&env, challenge_id)?;
        pause::ensure_active(&env, challenge_id)?;
        let now = env.ledger().timestamp();
        if challenge.status != ChallengeStatus::Open || now >= challenge.config.deadline {
            return Err(Error::ChallengeEnded);
        }
        let mut p = load_participant(&env, challenge_id, participant.clone())
            .ok_or(Error::NotAParticipant)?;

        token::Client::new(&env, &challenge.config.token).transfer(
            &participant,
            &env.current_contract_address(),
            &amount,
        );

        if p.deposits == 0 {
            p.first_deposit = amount;
        }
        if challenge.config.period > 0 {
            let elapsed = now
                .checked_sub(challenge.start)
                .ok_or(Error::InvalidTimestamp)?;
            let active_elapsed = elapsed
                .checked_sub(pause::total_paused(&env, challenge_id))
                .ok_or(Error::Overflow)?;
            let period = active_elapsed / challenge.config.period;
            if p.deposits == 0 || period != p.last_period {
                p.active_periods = p.active_periods.checked_add(1).ok_or(Error::Overflow)?;
                p.last_period = period;
            }
        }
        p.saved = p.saved.checked_add(amount).ok_or(Error::Overflow)?;
        p.deposits = p.deposits.checked_add(1).ok_or(Error::Overflow)?;
        save_participant(&env, challenge_id, &p);

        env.events().publish(
            (symbol_short!("challenge"), symbol_short!("progress")),
            (challenge_id, participant, amount, p.saved, p.deposits),
        );
        Ok(())
    }

    /// Settle one participant after the deadline and pay them out. Anyone can
    /// call this; funds only ever go to the participant. While a reward split
    /// is configured, winners settle without a prize share — the pool stays
    /// reserved for [`ChallengeContract::distribute_rewards`].
    ///
    /// Returns the amount paid.
    ///
    /// # Errors
    /// - [`Error::NotFound`]          if the challenge does not exist.
    /// - [`Error::ChallengeClosed`]   if the challenge was cancelled.
    /// - [`Error::ChallengeNotEnded`] if the deadline has not passed.
    /// - [`Error::ChallengePaused`]  if the challenge is paused.
    /// - [`Error::NotAParticipant`]   if `participant` did not join.
    /// - [`Error::AlreadySettled`]    if `participant` was already settled.
    pub fn settle(env: Env, challenge_id: u64, participant: Address) -> Result<i128, Error> {
        extend_instance_ttl(&env);

        let mut challenge = load_challenge(&env, challenge_id)?;
        // A cancelled challenge pays out only through the refund path.
        if challenge.status == ChallengeStatus::Cancelled {
            return Err(Error::ChallengeClosed);
        }
        if env.ledger().timestamp() < challenge.config.deadline {
            return Err(Error::ChallengeNotEnded);
        }
        let mut p = load_participant(&env, challenge_id, participant.clone())
            .ok_or(Error::NotAParticipant)?;
        if p.settled {
            return Err(Error::AlreadySettled);
        }

        if challenge.status == ChallengeStatus::Open {
            finalize(&env, &mut challenge)?;
        }

        // A configured reward split reserves the whole prize pool for
        // `distribute_rewards`, so winners settle without a prize share.
        let split_reserved = reward_split::is_configured(&env, challenge_id);

        let base = p.stake.checked_add(p.saved).ok_or(Error::Overflow)?;
        let won = challenge.winners > 0 && is_successful(&challenge.config, &p)?;
        let payout = if won && challenge.winners > 0 && !split_reserved {
            challenge.winners_settled += 1;
            let prize = if challenge.winners_settled == challenge.winners {
                challenge.prize_pool - challenge.prize_paid
            } else {
                challenge.prize_pool / i128::from(challenge.winners)
            };
            challenge.prize_paid = challenge
                .prize_paid
                .checked_add(prize)
                .ok_or(Error::Overflow)?;
            base.checked_add(prize).ok_or(Error::Overflow)?
        } else if !won && challenge.winners > 0 {
            base.checked_sub(penalty(&challenge.config, p.stake)?)
                .ok_or(Error::Overflow)?
        } else {
            base
        };

        p.settled = true;
        p.payout = payout;
        save_participant(&env, challenge_id, &p);
        challenge.settled_count += 1;
        if challenge.settled_count == challenge.participant_count {
            challenge.status = ChallengeStatus::Closed;
        }
        save_challenge(&env, &challenge);

        if payout > 0 {
            token::Client::new(&env, &challenge.config.token).transfer(
                &env.current_contract_address(),
                &participant,
                &payout,
            );
        }

        env.events().publish(
            (symbol_short!("challenge"), symbol_short!("settled")),
            (challenge_id, participant, won, payout),
        );
        if challenge.status == ChallengeStatus::Closed {
            env.events().publish(
                (symbol_short!("challenge"), symbol_short!("closed")),
                (challenge_id, challenge.prize_pool),
            );
        }
        Ok(payout)
    }

    /// Configure the reward pool split for a challenge: the prize pool is
    /// earmarked for `recipients`, split by the parallel `shares_bps` (basis
    /// points summing to exactly 10 000), instead of being shared by the
    /// winners at settlement. Creator-only; see [`reward_split`]. Emits
    /// `SplitConfigured`.
    ///
    /// # Errors
    /// - [`Error::NotFound`]                if the challenge does not exist.
    /// - [`Error::Unauthorized`]            if `creator` did not create it.
    /// - [`Error::ChallengeClosed`]         if the challenge is fully settled.
    /// - [`Error::SplitAlreadyDistributed`] if the pool was already paid out.
    /// - [`Error::InvalidSplit`]            if the share list is malformed.
    pub fn configure_split(
        env: Env,
        creator: Address,
        challenge_id: u64,
        recipients: Vec<Address>,
        shares_bps: Vec<u32>,
    ) -> Result<(), Error> {
        reward_split::configure(&env, creator, challenge_id, recipients, shares_bps)
    }

    /// Pay the challenge's remaining reward pool to the split's recipients.
    /// Permissionless after the deadline; funds go only to the recorded
    /// recipients, the last of which also receives the rounding remainder.
    /// Returns the total paid. Emits `RewardsDistributed`.
    ///
    /// # Errors
    /// - [`Error::NotFound`]                if the challenge does not exist.
    /// - [`Error::ChallengeNotEnded`]       if the deadline has not passed.
    /// - [`Error::SplitNotConfigured`]      if no split was configured.
    /// - [`Error::SplitAlreadyDistributed`] if the pool was already paid out.
    /// - [`Error::Overflow`]                on arithmetic overflow.
    pub fn distribute_rewards(env: Env, caller: Address, challenge_id: u64) -> Result<i128, Error> {
        reward_split::distribute(&env, caller, challenge_id)
    }

    /// Configure an additional fee paid by each participant when joining.
    /// The challenge creator may set or change it only before anyone joins.
    /// A zero fee disables the charge. Emits `EntryFeeSet`.
    pub fn set_entry_fee(
        env: Env,
        creator: Address,
        challenge_id: u64,
        amount: i128,
    ) -> Result<(), Error> {
        entry_fee::set(&env, creator, challenge_id, amount)
    }

    /// Transfer accrued entry fees from the contract to the challenge creator.
    /// Returns the amount collected. Emits `EntryFeeCollected`.
    pub fn collect_entry_fee(env: Env, creator: Address, challenge_id: u64) -> Result<i128, Error> {
        entry_fee::collect(&env, creator, challenge_id)
    }

    /// Read the configured fee and the amount accrued but not yet collected.
    pub fn get_entry_fee(env: Env, challenge_id: u64) -> Option<EntryFeeState> {
        entry_fee::get(&env, challenge_id)
    }

    /// Set a participant's nonnegative leaderboard score. The challenge
    /// creator may update scores only while the challenge is open.
    ///
    /// # Errors
    /// - [`Error::NotFound`]        if the challenge does not exist.
    /// - [`Error::Unauthorized`]    if `creator` did not create the challenge.
    /// - [`Error::InvalidScore`]    if `score` is negative.
    /// - [`Error::NotAParticipant`] if `participant` has not joined.
    /// - [`Error::ChallengeEnded`]  if the challenge is no longer open.
    pub fn update_score(
        env: Env,
        creator: Address,
        challenge_id: u64,
        participant: Address,
        score: i128,
    ) -> Result<(), Error> {
        leaderboard::update(&env, creator, challenge_id, participant, score)
    }

    /// Return participants ordered by score descending. Ties retain join order.
    /// Emits `LeaderboardQueried`.
    ///
    /// # Errors
    /// - [`Error::NotFound`] if the challenge does not exist.
    pub fn get_leaderboard(env: Env, challenge_id: u64) -> Result<Vec<LeaderboardEntry>, Error> {
        leaderboard::get(&env, challenge_id)
    }

    /// Pause challenge joins, deposits, settlement, and reward distribution.
    /// Creator-only. Emits `ChallengePaused`.
    ///
    /// # Errors
    /// - [`Error::NotFound`]          if the challenge does not exist.
    /// - [`Error::Unauthorized`]      if `creator` did not create the challenge.
    /// - [`Error::ChallengeEnded`]    if the challenge is no longer open.
    /// - [`Error::InvalidPauseState`] if the challenge is already paused.
    /// - [`Error::Overflow`]          if the pause count overflows.
    pub fn pause_challenge(
        env: Env,
        creator: Address,
        challenge_id: u64,
    ) -> Result<PauseState, Error> {
        pause::pause(&env, creator, challenge_id)
    }

    /// Resume a paused challenge and extend its deadline by the pause duration.
    /// Creator-only. Emits `ChallengeResumed`.
    ///
    /// # Errors
    /// - [`Error::NotFound`]          if the challenge does not exist.
    /// - [`Error::Unauthorized`]      if `creator` did not create the challenge.
    /// - [`Error::InvalidPauseState`] if the challenge is not paused.
    /// - [`Error::InvalidTimestamp`]  if the ledger timestamp predates the pause.
    /// - [`Error::Overflow`]          if the extended deadline or total duration overflows.
    pub fn resume_challenge(
        env: Env,
        creator: Address,
        challenge_id: u64,
    ) -> Result<PauseState, Error> {
        pause::resume(&env, creator, challenge_id)
    }

    /// Read pause state for a challenge.
    pub fn get_pause_state(env: Env, challenge_id: u64) -> Result<PauseState, Error> {
        pause::get(&env, challenge_id)
    }

    /// Award a named badge to a joined participant. Creator-only; a badge can
    /// be re-awarded after revocation. Emits `BadgeAwarded`.
    ///
    /// # Errors
    /// - [`Error::NotFound`]           if the challenge does not exist.
    /// - [`Error::Unauthorized`]       if `creator` did not create the challenge.
    /// - [`Error::NotAParticipant`]    if `participant` has not joined.
    /// - [`Error::InvalidBadge`]       if `name` is empty or too long.
    /// - [`Error::BadgeAlreadyAwarded`] if the same badge is already active.
    /// - [`Error::BadgeLimitReached`]  if the participant has reached the badge cap.
    pub fn award_badge(
        env: Env,
        creator: Address,
        challenge_id: u64,
        participant: Address,
        name: soroban_sdk::String,
    ) -> Result<BadgeState, Error> {
        badges::award(&env, creator, challenge_id, participant, name)
    }

    /// Revoke a participant's active badge. Creator-only. Returns the updated
    /// badge state and emits `BadgeRevoked`.
    ///
    /// # Errors
    /// - [`Error::NotFound`]          if the challenge does not exist.
    /// - [`Error::Unauthorized`]      if `creator` did not create the challenge.
    /// - [`Error::InvalidBadge`]      if `name` is empty or too long.
    /// - [`Error::BadgeNotFound`]     if the participant has not been awarded the badge.
    /// - [`Error::BadgeAlreadyRevoked`] if the badge is already revoked.
    pub fn revoke_badge(
        env: Env,
        creator: Address,
        challenge_id: u64,
        participant: Address,
        name: soroban_sdk::String,
    ) -> Result<BadgeState, Error> {
        badges::revoke(&env, creator, challenge_id, participant, name)
    }

    /// Read a challenge's reward split, if one is configured.
    pub fn get_reward_split(env: Env, challenge_id: u64) -> Option<RewardSplit> {
        reward_split::get(&env, challenge_id)
    }

    /// Cancel a challenge and initiate the refund of every participant's
    /// stake and savings. Creator-only, and only before the deadline while
    /// nothing has settled; the refund totals are fixed in persistent
    /// storage and the challenge stops accepting joins, deposits and
    /// settlement. Emits `ChallengeCancelled`. See [`cancel_refund`].
    ///
    /// # Errors
    /// - [`Error::NotFound`]                  if the challenge does not exist.
    /// - [`Error::Unauthorized`]              if `creator` did not create it.
    /// - [`Error::ChallengeAlreadyCancelled`] if it was already cancelled.
    /// - [`Error::ChallengeClosed`]           if the challenge is fully settled.
    /// - [`Error::ChallengeEnded`]            if the deadline has passed.
    /// - [`Error::Overflow`]                  on arithmetic overflow.
    pub fn cancel_challenge(env: Env, creator: Address, challenge_id: u64) -> Result<(), Error> {
        cancel_refund::cancel(&env, creator, challenge_id)
    }

    /// Claim one participant's refund on a cancelled challenge: their stake
    /// plus everything they saved, paid in full (no penalty is ever taken on
    /// a refund). Advances the stored refund state and completes it on the
    /// last participant's claim; returns the resulting [`ChallengeRefund`]
    /// record. Emits `RefundClaimed`.
    ///
    /// # Errors
    /// - [`Error::NotFound`]              if the challenge does not exist.
    /// - [`Error::RefundNotConfigured`]  if the challenge was not cancelled.
    /// - [`Error::NotAParticipant`]      if `participant` did not join.
    /// - [`Error::RefundAlreadyClaimed`] if `participant` already claimed.
    /// - [`Error::Overflow`]             on arithmetic overflow.
    pub fn claim_refund(
        env: Env,
        participant: Address,
        challenge_id: u64,
    ) -> Result<ChallengeRefund, Error> {
        cancel_refund::claim(&env, participant, challenge_id)
    }

    /// Read a challenge's refund record, if the challenge was cancelled.
    pub fn get_refund(env: Env, challenge_id: u64) -> Option<ChallengeRefund> {
        cancel_refund::get(&env, challenge_id)
    }

    /// Close a challenge's join window earlier than its deadline: from the
    /// given timestamp new participants can no longer join, while deposits
    /// stay open until the challenge's own deadline. Creator-only; see
    /// [`deadline`]. Re-settable until the deadline takes effect. Emits
    /// `DeadlineSet`.
    ///
    /// # Errors
    /// - [`Error::NotFound`]                if the challenge does not exist.
    /// - [`Error::Unauthorized`]            if `creator` did not create it.
    /// - [`Error::ChallengeClosed`]         if the challenge is fully settled.
    /// - [`Error::DeadlineAlreadyEnforced`] if the join deadline already took effect.
    /// - [`Error::InvalidTimestamp`]        if `deadline` is not in the future.
    /// - [`Error::InvalidParameters`]       if `deadline` is past the challenge's
    ///   own deadline.
    pub fn set_join_deadline(
        env: Env,
        creator: Address,
        challenge_id: u64,
        deadline: u64,
    ) -> Result<(), Error> {
        deadline::set(&env, creator, challenge_id, deadline)
    }

    /// Read a challenge's join deadline, completing it if its timestamp has
    /// passed: that first observation marks it enforced and emits
    /// `DeadlineEnforced`; later calls only read the state back. Returns the
    /// stored [`JoinDeadline`] record.
    ///
    /// # Errors
    /// - [`Error::NotFound`]        if the challenge does not exist.
    /// - [`Error::DeadlineNotSet`]  if no join deadline was configured.
    pub fn check_deadline(env: Env, challenge_id: u64) -> Result<JoinDeadline, Error> {
        deadline::check(&env, challenge_id)
    }

    /// Read a challenge's join deadline, if one is configured.
    pub fn get_join_deadline(env: Env, challenge_id: u64) -> Option<JoinDeadline> {
        deadline::get(&env, challenge_id)
    }

    pub fn add_category(
        env: Env,
        caller: Address,
        challenge_id: u64,
        tag: String,
    ) -> Result<Vec<String>, Error> {
        categories::add_category(&env, caller, challenge_id, tag)
    }

    pub fn remove_category(
        env: Env,
        caller: Address,
        challenge_id: u64,
        tag: String,
    ) -> Result<Vec<String>, Error> {
        categories::remove_category(&env, caller, challenge_id, tag)
    }

    pub fn set_difficulty(
        env: Env,
        caller: Address,
        challenge_id: u64,
        difficulty: Difficulty,
    ) -> Result<Difficulty, Error> {
        difficulty::set_difficulty(&env, caller, challenge_id, difficulty)
    }

    pub fn get_difficulty(env: Env, challenge_id: u64) -> Result<Difficulty, Error> {
        difficulty::get_difficulty(&env, challenge_id)
    }

    pub fn set_dropout_penalty(
        env: Env,
        caller: Address,
        challenge_id: u64,
        penalty_bps: u32,
    ) -> Result<u32, Error> {
        dropout::set_dropout_penalty(&env, caller, challenge_id, penalty_bps)
    }

    pub fn apply_dropout_penalty(
        env: Env,
        caller: Address,
        challenge_id: u64,
        participant: Address,
    ) -> Result<i128, Error> {
        dropout::apply_dropout_penalty(&env, caller, challenge_id, participant)
    }

    pub fn set_recurrence(
        env: Env,
        caller: Address,
        challenge_id: u64,
        interval_seconds: u64,
        max_rounds: u32,
    ) -> Result<RecurrenceSchedule, Error> {
        recurring::set_recurrence(&env, caller, challenge_id, interval_seconds, max_rounds)
    }

    pub fn trigger_next_round(
        env: Env,
        caller: Address,
        challenge_id: u64,
    ) -> Result<RecurrenceSchedule, Error> {
        recurring::trigger_next_round(&env, caller, challenge_id)
    }

    pub fn register_referral(
        env: Env,
        referrer: Address,
        challenge_id: u64,
        referee: Address,
        bonus: i128,
    ) -> Result<ReferralEntry, Error> {
        referral::register_referral(&env, referrer, challenge_id, referee, bonus)
    }

    pub fn credit_referral(
        env: Env,
        caller: Address,
        challenge_id: u64,
        referee: Address,
    ) -> Result<ReferralEntry, Error> {
        referral::credit_referral(&env, caller, challenge_id, referee)
    }

    pub fn raise_dispute(
        env: Env,
        caller: Address,
        challenge_id: u64,
        reason: String,
    ) -> Result<Dispute, Error> {
        disputes::raise_dispute(&env, caller, challenge_id, reason)
    }

    pub fn resolve_dispute(
        env: Env,
        caller: Address,
        challenge_id: u64,
        upheld: bool,
    ) -> Result<Dispute, Error> {
        disputes::resolve_dispute(&env, caller, challenge_id, upheld)
    }

    pub fn select_winner(
        env: Env,
        caller: Address,
        challenge_id: u64,
        winner: Address,
    ) -> Result<Address, Error> {
        winner::select_winner(&env, caller, challenge_id, winner)
    }

    pub fn get_winner(env: Env, challenge_id: u64) -> Result<Address, Error> {
        winner::get_winner(&env, challenge_id)
    }

    /// Configure or update a challenge's participant cap.
    pub fn set_participant_cap(
        env: Env,
        caller: Address,
        challenge_id: u64,
        limit: u32,
    ) -> Result<(), Error> {
        participant_cap::set(&env, caller, challenge_id, limit)
    }

    /// Check the configured participant cap and whether it has been reached.
    pub fn check_participant_cap(env: Env, challenge_id: u64) -> Result<bool, Error> {
        participant_cap::check(&env, challenge_id)
    }

    /// Read the configured participant cap, if one exists.
    pub fn get_participant_cap(env: Env, challenge_id: u64) -> Option<ParticipantCap> {
        participant_cap::get(&env, challenge_id)
    }

    /// Pin (or re-pin) a progress milestone on the caller's own savings in a
    /// challenge: a stroop target that [`ChallengeContract::complete_milestone`]
    /// checks the participant's progress against. Participant-only, and only
    /// while the challenge is live; re-pinnable until the milestone is
    /// completed. Emits `MilestoneAdded`. See [`milestones`].
    ///
    /// # Errors
    /// - [`Error::NotFound`]                  if the challenge does not exist.
    /// - [`Error::NotAParticipant`]           if `participant` has not joined.
    /// - [`Error::ChallengeEnded`]            if the challenge is settling,
    ///   fully settled, or past its deadline.
    /// - [`Error::ChallengeAlreadyCancelled`] if the challenge was cancelled.
    /// - [`Error::MilestoneAlreadyCompleted`]  if the milestone was already
    ///   completed.
    /// - [`Error::InvalidAmount`]             if `target` is not positive.
    pub fn add_milestone(
        env: Env,
        participant: Address,
        challenge_id: u64,
        target: i128,
    ) -> Result<Milestone, Error> {
        milestones::add(&env, participant, challenge_id, target)
    }

    /// Read the participant's milestone, completing it if their savings have
    /// reached its target: the first such observation marks the record
    /// completed, stamps the completion and emits `MilestoneCompleted`;
    /// earlier calls only report the state back, and later ones read the
    /// completed record unchanged. Only the milestone's own participant may
    /// call it. Returns the stored [`Milestone`] record.
    ///
    /// # Errors
    /// - [`Error::NotFound`]                  if the challenge does not exist.
    /// - [`Error::Unauthorized`]              if `caller` is not `participant`.
    /// - [`Error::ChallengeClosed`]           if the challenge is fully settled.
    /// - [`Error::ChallengeAlreadyCancelled`] if the challenge was cancelled.
    /// - [`Error::MilestoneNotFound`]         if no milestone was pinned.
    pub fn complete_milestone(
        env: Env,
        caller: Address,
        challenge_id: u64,
        participant: Address,
    ) -> Result<Milestone, Error> {
        milestones::complete(&env, caller, challenge_id, participant)
    }

    /// Read a participant's milestone, if one is pinned (completed or not).
    pub fn get_milestone(env: Env, challenge_id: u64, participant: Address) -> Option<Milestone> {
        milestones::get(&env, challenge_id, participant)
    }

    /// Read a challenge.
    pub fn get_challenge(env: Env, challenge_id: u64) -> Result<Challenge, Error> {
        load_challenge(&env, challenge_id)
    }

    /// Read a participant's progress.
    pub fn get_participant(
        env: Env,
        challenge_id: u64,
        participant: Address,
    ) -> Result<Participant, Error> {
        load_challenge(&env, challenge_id)?;
        load_participant(&env, challenge_id, participant).ok_or(Error::NotAParticipant)
    }

    /// Addresses that joined, in join order.
    pub fn get_participants(env: Env, challenge_id: u64) -> Result<Vec<Address>, Error> {
        load_participants(&env, challenge_id)
    }

    /// Whether the participant currently meets the challenge goal.
    pub fn is_on_track(env: Env, challenge_id: u64, participant: Address) -> Result<bool, Error> {
        let challenge = load_challenge(&env, challenge_id)?;
        let p = load_participant(&env, challenge_id, participant).ok_or(Error::NotAParticipant)?;
        is_successful(&challenge.config, &p)
    }

    /// Archive a closed challenge. Only the creator can archive.
    ///
    /// # Errors
    /// - [`Error::NotFound`] if the challenge does not exist.
    /// - [`Error::CannotArchive`] if the challenge is not Closed or caller is not the creator.
    /// - [`Error::AlreadyArchived`] if the challenge is already archived.
    pub fn archive_challenge(env: Env, challenge_id: u64, caller: Address) -> Result<(), Error> {
        archive::archive_challenge_internal(&env, challenge_id, &caller)?;

        env.events().publish(
            (symbol_short!("challenge"), symbol_short!("archived")),
            (challenge_id, caller),
        );
        Ok(())
    }

    /// Restore an archived challenge. Only the creator can restore.
    ///
    /// # Errors
    /// - [`Error::NotFound`] if the challenge does not exist.
    /// - [`Error::CannotRestore`] if the challenge is not Archived or caller is not the creator.
    pub fn restore_challenge(env: Env, challenge_id: u64, caller: Address) -> Result<(), Error> {
        archive::restore_challenge_internal(&env, challenge_id, &caller)?;

        env.events().publish(
            (symbol_short!("challenge"), symbol_short!("restored")),
            (challenge_id, caller),
        );
        Ok(())
    }
}

// ── Internal helpers ───────────────────────────────────────────────────────

/// Join a challenge, optionally consuming a previously reserved invitation
/// slot.
pub(crate) fn join_challenge(
    env: &Env,
    participant: Address,
    challenge_id: u64,
    consumes_invite: bool,
) -> Result<(), Error> {
    extend_instance_ttl(env);

    let mut challenge = load_challenge(env, challenge_id)?;
    let now = env.ledger().timestamp();
    if challenge.status != ChallengeStatus::Open || now >= challenge.config.deadline {
        return Err(Error::ChallengeEnded);
    }
    if load_participant(env, challenge_id, participant.clone()).is_some() {
        return Err(Error::AlreadyJoined);
    }
    if !consumes_invite && invites::has_pending_invite(env, challenge_id, participant.clone()) {
        return Err(Error::AlreadyInvited);
    }

    let pending = invites::pending_invite_count(env, challenge_id);
    if consumes_invite {
        if pending == 0 {
            return Err(Error::InvalidParameters);
        }
        invites::save_pending_invite_count(env, challenge_id, pending - 1);
    } else if challenge
        .participant_count
        .checked_add(pending)
        .ok_or(Error::Overflow)?
        >= challenge.config.max_participants
    {
        return Err(Error::ChallengeFull);
    }
    if challenge.participant_count >= challenge.config.max_participants {
        return Err(Error::ChallengeFull);
    }

    let stake = challenge.config.entry_fee;
    token::Client::new(env, &challenge.config.token).transfer(
        &participant,
        &env.current_contract_address(),
        &stake,
    );

    save_participant(
        env,
        challenge_id,
        &Participant {
            address: participant.clone(),
            stake,
            saved: 0,
            deposits: 0,
            first_deposit: 0,
            active_periods: 0,
            last_period: 0,
            joined_at: now,
            settled: false,
            payout: 0,
        },
    );
    let mut list = load_participants(env, challenge_id)?;
    list.push_back(participant.clone());
    save_participants(env, challenge_id, &list);

    challenge.participant_count += 1;
    save_challenge(env, &challenge);

    env.events().publish(
        (symbol_short!("challenge"), symbol_short!("joined")),
        (challenge_id, participant, stake),
    );
    Ok(())
}

/// Whether `p` meets the goal for the challenge's kind.
fn is_successful(config: &ChallengeConfig, p: &Participant) -> Result<bool, Error> {
    Ok(match config.kind {
        ChallengeKind::TotalSaved => p.saved >= config.target,
        ChallengeKind::Consistency => i128::from(p.active_periods) >= config.target,
        ChallengeKind::GrowthRate => {
            if p.first_deposit <= 0 {
                return Ok(false);
            }
            // (saved - first) / first >= target / 10_000, cross-multiplied.
            let growth = p.saved - p.first_deposit;
            let lhs = growth.checked_mul(BPS_DENOMINATOR).ok_or(Error::Overflow)?;
            let rhs = config
                .target
                .checked_mul(p.first_deposit)
                .ok_or(Error::Overflow)?;
            lhs >= rhs
        }
    })
}

fn penalty(config: &ChallengeConfig, stake: i128) -> Result<i128, Error> {
    Ok(stake
        .checked_mul(i128::from(config.penalty_bps))
        .ok_or(Error::Overflow)?
        / BPS_DENOMINATOR)
}

/// Fix the outcome once the deadline has passed: count winners and build the
/// prize pool from the losers' penalties. With no winner, or fewer than
/// `min_participants`, nobody pays a penalty.
fn finalize(env: &Env, challenge: &mut Challenge) -> Result<(), Error> {
    let list = load_participants(env, challenge.id)?;

    let mut winners: u32 = 0;
    let mut pool: i128 = 0;
    for address in list.iter() {
        let p = load_participant(env, challenge.id, address).ok_or(Error::NotFound)?;
        if is_successful(&challenge.config, &p)? {
            winners += 1;
        } else {
            pool = pool
                .checked_add(penalty(&challenge.config, p.stake)?)
                .ok_or(Error::Overflow)?;
        }
    }
    if winners == 0 || challenge.participant_count < challenge.config.min_participants {
        winners = 0;
        pool = 0;
    }

    challenge.winners = winners;
    challenge.prize_pool = pool;
    challenge.status = ChallengeStatus::Settling;

    env.events().publish(
        (symbol_short!("challenge"), symbol_short!("final")),
        (challenge.id, winners, pool),
    );
    Ok(())
}

pub(crate) fn extend_instance_ttl(env: &Env) {
    env.storage()
        .instance()
        .extend_ttl(INSTANCE_LIFETIME_THRESHOLD, INSTANCE_BUMP_AMOUNT);
}

pub(crate) fn bump(env: &Env, key: &DataKey) {
    env.storage().persistent().extend_ttl(
        key,
        PERSISTENT_LIFETIME_THRESHOLD,
        PERSISTENT_BUMP_AMOUNT,
    );
}

fn load_participant(env: &Env, challenge_id: u64, address: Address) -> Option<Participant> {
    let key = DataKey::Participant(challenge_id, address);
    let value = env.storage().persistent().get(&key);
    if value.is_some() {
        bump(env, &key);
    }
    value
}

fn save_participant(env: &Env, challenge_id: u64, participant: &Participant) {
    let key = DataKey::Participant(challenge_id, participant.address.clone());
    env.storage().persistent().set(&key, participant);
    bump(env, &key);
}

fn load_participants(env: &Env, challenge_id: u64) -> Result<Vec<Address>, Error> {
    let key = DataKey::Participants(challenge_id);
    let list = env
        .storage()
        .persistent()
        .get(&key)
        .ok_or(Error::NotFound)?;
    bump(env, &key);
    Ok(list)
}

fn save_participants(env: &Env, challenge_id: u64, list: &Vec<Address>) {
    let key = DataKey::Participants(challenge_id);
    env.storage().persistent().set(&key, list);
    bump(env, &key);
}

pub(crate) fn load_challenge(env: &Env, challenge_id: u64) -> Result<Challenge, Error> {
    let key = DataKey::Challenge(challenge_id);
    let challenge = env
        .storage()
        .persistent()
        .get(&key)
        .ok_or(Error::NotFound)?;
    bump(env, &key);
    Ok(challenge)
}

pub(crate) fn save_challenge(env: &Env, challenge: &Challenge) {
    let key = DataKey::Challenge(challenge.id);
    env.storage().persistent().set(&key, challenge);
    bump(env, &key);
}
