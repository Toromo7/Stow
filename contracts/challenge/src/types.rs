//! Types, error codes and storage keys for the challenge contract.

use soroban_sdk::{contracterror, contracttype, Address, Vec};

/// Contract error codes.
///
/// Keep these stable and append-only — clients and the indexer map to them.
#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum Error {
    /// An amount is invalid for the operation.
    InvalidAmount = 1,
    /// A challenge parameter is out of range (see [`ChallengeConfig`]).
    InvalidParameters = 2,
    /// The deadline is not in the future.
    InvalidTimestamp = 3,
    /// The challenge or participant does not exist.
    NotFound = 4,
    /// The address has already joined this challenge.
    AlreadyJoined = 5,
    /// The address has not joined this challenge.
    NotAParticipant = 6,
    /// The challenge has reached `max_participants`.
    ChallengeFull = 7,
    /// The deadline has passed: joins and deposits are closed.
    ChallengeEnded = 8,
    /// The deadline has not passed yet: settlement is not open.
    ChallengeNotEnded = 9,
    /// The participant has already been settled.
    AlreadySettled = 10,
    /// An arithmetic operation overflowed.
    Overflow = 11,
    /// The challenge cannot be archived (not in Closed state or not authorized).
    CannotArchive = 12,
    /// The challenge is already archived.
    AlreadyArchived = 13,
    /// The challenge cannot be restored (not in Archived state or not authorized).
    CannotRestore = 14,
    /// The caller is not authorized to perform the operation.
    Unauthorized = 15,
    /// The challenge is closed or otherwise cannot accept the operation.
    ChallengeClosed = 16,
    /// The challenge has already been cancelled.
    ChallengeAlreadyCancelled = 17,
    /// No cancellation refund has been configured.
    RefundNotConfigured = 18,
    /// The participant has already claimed the cancellation refund.
    RefundAlreadyClaimed = 19,
    /// The join deadline has already taken effect.
    DeadlineAlreadyEnforced = 20,
    /// No join deadline is configured.
    DeadlineNotSet = 21,
    /// No entry fee is configured.
    EntryFeeNotConfigured = 22,
    /// A leaderboard score is negative.
    InvalidScore = 23,
    /// A reward split is malformed.
    InvalidSplit = 24,
    /// The reward pool split has already been distributed.
    SplitAlreadyDistributed = 25,
    /// No reward pool split is configured.
    SplitNotConfigured = 26,
    /// The participant milestone is already completed.
    MilestoneAlreadyCompleted = 27,
    /// No milestone is pinned for the participant.
    MilestoneNotFound = 28,
}

/// How a participant's success is measured. The unit of
/// [`ChallengeConfig::target`] depends on the kind.
#[contracttype]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum ChallengeKind {
    /// Total amount saved, in stroops, must reach `target`.
    TotalSaved,
    /// Number of distinct periods (of `period` seconds, counted from the
    /// challenge start) with at least one deposit must reach `target`.
    Consistency,
    /// Growth of savings over the participant's first deposit, in basis
    /// points, must reach `target`. `10_000` means the participant at least
    /// doubled their opening deposit.
    GrowthRate,
}

/// Lifecycle state of a [`Challenge`].
#[contracttype]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum ChallengeStatus {
    /// Accepting joins and deposits until the deadline. Settlement opens once
    /// the deadline passes.
    Open,
    /// The deadline has passed and the outcome is fixed (winners and prize
    /// pool). Participants are being settled.
    Settling,
    /// Every participant has been settled; no funds remain.
    Closed,
    /// Challenge has been archived by the creator; can be restored.
    Archived,
    /// Challenge was cancelled and is being refunded.
    Cancelled,
}

/// Parameters for [`crate::ChallengeContract::create_challenge`].
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct ChallengeConfig {
    /// SEP-41 token used for stakes and savings.
    pub token: Address,
    pub kind: ChallengeKind,
    /// Success threshold; its unit depends on `kind`.
    pub target: i128,
    /// Stake, in stroops, each participant pays to join.
    pub entry_fee: i128,
    /// Share of an unsuccessful participant's stake, in basis points
    /// (`0..=10_000`), that goes to the prize pool.
    pub penalty_bps: u32,
    /// Ledger timestamp after which joins and deposits stop and settlement
    /// opens.
    pub deadline: u64,
    /// Period length in seconds for [`ChallengeKind::Consistency`]. Ignored
    /// by the other kinds.
    pub period: u64,
    /// Participants required for prizes to be paid. With fewer, everyone is
    /// refunded in full.
    pub min_participants: u32,
    /// Upper bound on participants (at most [`crate::MAX_PARTICIPANTS`]).
    pub max_participants: u32,
}

/// A savings challenge.
///
/// Stored under [`DataKey::Challenge`] in persistent storage.
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct Challenge {
    pub id: u64,
    pub creator: Address,
    pub config: ChallengeConfig,
    pub status: ChallengeStatus,
    /// Ledger timestamp at creation; consistency periods count from here.
    pub start: u64,
    pub participant_count: u32,
    /// Successful participants. Set when the outcome is fixed; zero when the
    /// challenge refunds everyone.
    pub winners: u32,
    /// Sum of the penalties taken from unsuccessful participants. Set when
    /// the outcome is fixed.
    pub prize_pool: i128,
    /// Prize money already paid out to settled winners.
    pub prize_paid: i128,
    pub winners_settled: u32,
    pub settled_count: u32,
}

/// One participant's progress in a challenge.
///
/// Stored under [`DataKey::Participant`] in persistent storage.
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct Participant {
    pub address: Address,
    /// Stake paid on joining (the challenge's `entry_fee`).
    pub stake: i128,
    /// Total stroops saved in the challenge.
    pub saved: i128,
    /// Number of deposits made.
    pub deposits: u32,
    /// Amount of the first deposit; the baseline for
    /// [`ChallengeKind::GrowthRate`].
    pub first_deposit: i128,
    /// Distinct periods with at least one deposit (for
    /// [`ChallengeKind::Consistency`]).
    pub active_periods: u32,
    /// Index of the last period with a deposit.
    pub last_period: u64,
    pub joined_at: u64,
    /// Whether the participant was paid out — settled, or refunded on a
    /// cancelled challenge.
    pub settled: bool,
    /// Amount paid out on settlement (or on claiming a refund).
    pub payout: i128,
}

/// A configured split of a challenge's reward pool.
///
/// Stored under [`DataKey::RewardSplit`] in persistent storage once the
/// challenge creator has configured it; mutated in place when it is
/// distributed.
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct RewardSplit {
    /// The challenge whose prize pool this split drains.
    pub challenge_id: u64,
    /// Recipients of the pool, in configuration order. The last recipient
    /// also receives the rounding remainder.
    pub recipients: Vec<Address>,
    /// Share of the pool per recipient, in basis points; parallel to
    /// `recipients` and summing to exactly 10 000.
    pub shares_bps: Vec<u32>,
    /// Ledger timestamp of the latest (re)configuration.
    pub configured_at: u64,
    /// Whether [`crate::ChallengeContract::distribute_rewards`] has already
    /// paid the pool out.
    pub distributed: bool,
    /// Ledger timestamp of the distribution; `0` while undistributed.
    pub distributed_at: u64,
    /// Total stroops paid out by the distribution.
    pub total_paid: i128,
}

/// A challenge's join deadline: the timestamp after which new participants
/// may no longer join, earlier than the challenge's own deadline.
///
/// Stored under [`DataKey::JoinDeadline`] in persistent storage once the
/// challenge creator has configured it; mutated in place when it is enforced.
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct JoinDeadline {
    /// The challenge whose join window this deadline closes.
    pub challenge_id: u64,
    /// Ledger timestamp after which joins are rejected.
    pub deadline: u64,
    /// Ledger timestamp of the latest (re)configuration.
    pub set_at: u64,
    /// Whether the deadline has taken effect (joins are closed for good).
    pub enforced: bool,
    /// Ledger timestamp of the enforcement; `0` while not enforced.
    pub enforced_at: u64,
}

/// A cancelled challenge's refund: the state created by
/// [`crate::ChallengeContract::cancel_challenge`] and completed one claim at
/// a time by [`crate::ChallengeContract::claim_refund`].
///
/// Stored under [`DataKey::Refund`] in persistent storage once the challenge
/// creator has cancelled it; mutated in place as participants claim.
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct ChallengeRefund {
    /// The cancelled challenge whose funds this record refunds.
    pub challenge_id: u64,
    /// Ledger timestamp of the cancellation.
    pub cancelled_at: u64,
    /// Participants whose stake and savings the refund covers.
    pub participant_count: u32,
    /// Total stroops the refund covers: every stake plus every saving.
    pub total_refund: i128,
    /// Participants who have claimed so far.
    pub claimed_count: u32,
    /// Total stroops paid out by claims so far.
    pub refunded_amount: i128,
    /// Whether every participant has claimed.
    pub completed: bool,
    /// Ledger timestamp of the completing claim; `0` until then.
    pub completed_at: u64,
}

/// A participant's progress milestone: a savings checkpoint pinned on their
/// own progress in a challenge.
///
/// Stored under [`DataKey::Milestone`] in persistent storage once the
/// participant has pinned it; mutated in place when it is completed.
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct Milestone {
    /// The challenge the milestone tracks progress in.
    pub challenge_id: u64,
    /// The participant whose savings the milestone watches; only they may
    /// pin or complete it.
    pub participant: Address,
    /// Savings threshold, in stroops, at which the milestone completes.
    pub target: i128,
    /// Ledger timestamp of the latest (re)pinning.
    pub added_at: u64,
    /// Whether the participant's savings have been observed at or past
    /// `target` since the milestone was pinned.
    pub completed: bool,
    /// Ledger timestamp of the completion; `0` while uncompleted.
    pub completed_at: u64,
    /// The participant's total savings when the milestone completed; `0`
    /// while uncompleted.
    pub saved_at_completion: i128,
}

/// A participant cap configured by the challenge creator.
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct ParticipantCap {
    pub challenge_id: u64,
    pub limit: u32,
    pub set_at: u64,
    pub reached: bool,
    pub reached_at: u64,
}

/// A configured additional entry fee.
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct EntryFeeState {
    pub challenge_id: u64,
    pub amount: i128,
    pub accrued: i128,
    pub total_collected: i128,
    pub configured_at: u64,
}

/// One participant's leaderboard entry.
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct LeaderboardEntry {
    pub challenge_id: u64,
    pub participant: Address,
    pub score: i128,
    pub updated_at: u64,
}

/// Storage keys.
#[contracttype]
#[derive(Clone)]
pub enum DataKey {
    /// Monotonic challenge id counter (instance storage).
    NextChallengeId,
    /// [`Challenge`] by id (persistent).
    Challenge(u64),
    /// Addresses that joined a challenge, in join order (persistent).
    Participants(u64),
    /// [`Participant`] by challenge id and address (persistent).
    Participant(u64, Address),
    /// Archived [`Challenge`] by id (persistent).
    ArchivedChallenge(u64),
    /// Participant cap for a challenge (persistent).
    ParticipantCap(u64),
    /// Additional entry fee state for a challenge (persistent).
    EntryFee(u64),
    /// Reward split state for a challenge (persistent).
    RewardSplit(u64),
    /// Join deadline state for a challenge (persistent).
    JoinDeadline(u64),
    /// Cancellation refund state for a challenge (persistent).
    Refund(u64),
    /// Milestone state for a challenge and participant (persistent).
    Milestone(u64, Address),
    /// Category tags for a challenge (persistent).
    Categories(u64),
    /// Leaderboard score for a challenge and participant (persistent).
    Score(u64, Address),
    /// Recurrence schedule for a challenge (persistent).
    Recurrence(u64),
    /// Referral entry for a challenge and referee (persistent).
    Referral(u64, Address),
    /// Dispute for a challenge (persistent).
    Dispute(u64),
    /// Difficulty tier for a challenge (persistent).
    Difficulty(u64),
    /// Dropout penalty in basis points for a challenge (persistent).
    DropoutPenalty(u64),
    /// Manual winner for a challenge (persistent).
    Winner(u64),
}
