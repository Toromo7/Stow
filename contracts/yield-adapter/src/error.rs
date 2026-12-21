use soroban_sdk::contracterror;

/// Contract-wide error codes.
///
/// Keep these stable and append-only — clients and the indexer map to them.
#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum Error {
    // --- lifecycle ---
    /// Contract has already been initialized.
    AlreadyInitialized = 1,
    /// Contract must be initialized before this call.
    NotInitialized = 2,

    // --- auth ---
    /// Caller is not authorized for this action.
    Unauthorized = 3,

    // --- generic validation ---
    /// A provided amount was zero or negative.
    InvalidAmount = 4,
    /// The referenced strategy/position/request does not exist.
    NotFound = 5,
    /// The caller has insufficient shares/balance for the requested action.
    InsufficientBalance = 6,
    /// A monetary or share computation would have overflowed or underflowed `i128`.
    Overflow = 7,

    // --- lifecycle (admin) ---
    /// The contract is paused; mutating entrypoints are rejected.
    Paused = 15,
    /// The proposed admin is invalid (it is already the current admin).
    InvalidAdmin = 16,
    /// The risk tier is outside `1..=risk_tier::MAX_RISK_TIER`.
    InvalidRiskTier = 17,
    /// `pause_adapter` was called while the adapter is already paused.
    AdapterAlreadyPaused = 18,
    /// `unpause_adapter` was called while the adapter is not paused.
    AdapterNotPaused = 19,

    // --- strategy ---
    /// The referenced strategy is not registered.
    StrategyNotFound = 20,
    /// The strategy is already registered.
    StrategyAlreadyRegistered = 21,
    /// The strategy is currently active and cannot be deregistered directly —
    /// migrate to a different strategy first.
    StrategyActive = 22,
    /// The requested strategy is already the active strategy.
    StrategyAlreadyActive = 23,
    /// The per-strategy deposit cap would be exceeded.
    StrategyCapExceeded = 24,
    /// The strategy address is already whitelisted.
    StrategyAlreadyWhitelisted = 25,
    /// The strategy address is not whitelisted.
    StrategyNotWhitelisted = 26,
    /// The whitelist already holds
    /// `strategy_whitelist::MAX_WHITELISTED_STRATEGIES` entries.
    WhitelistFull = 27,
    /// The strategy address is invalid (e.g. the adapter itself).
    InvalidStrategy = 28,

    // --- withdrawal queue ---
    /// The withdrawal cooldown period has not yet elapsed.
    CooldownNotElapsed = 30,
    /// The withdrawal request has already been claimed or cancelled.
    WithdrawAlreadyResolved = 31,
    /// The withdrawal queue already holds
    /// `withdraw_queue::MAX_QUEUE_LENGTH` unprocessed entries.
    WithdrawQueueFull = 32,
    /// There are no queued withdrawals to process.
    WithdrawQueueEmpty = 33,

    // --- fees ---
    /// The provided fee (basis points) exceeds the allowed maximum.
    FeeTooHigh = 40,
    /// There are no accrued fees available to withdraw.
    NoFeesAccrued = 41,
    /// The provided adapter fee (basis points per year) exceeds
    /// `MAX_ADAPTER_FEE_BPS`.
    AdapterFeeTooHigh = 42,

    // --- harvest ---
    /// `harvest` was called before the minimum interval since the last
    /// harvest has elapsed.
    HarvestTooSoon = 50,
    /// The scheduled harvest time is not in the future, or is further out
    /// than `MAX_HARVEST_SCHEDULE_DELAY`.
    InvalidHarvestSchedule = 51,
    /// There is no pending scheduled harvest to execute.
    HarvestNotScheduled = 52,
    /// The scheduled harvest time has not been reached yet.
    HarvestNotDue = 53,

    // --- cross-contract calls ---
    /// A cross-contract call to the active strategy failed (the strategy
    /// contract panicked or returned an error). Replaces the previous
    /// behaviour of propagating an untyped host trap.
    StrategyCallFailed = 60,

    // --- batch ---
    /// A batch operation was submitted with zero items.
    EmptyBatch = 61,
    /// A batch operation exceeded the maximum allowed number of items
    /// (`MAX_BATCH_SIZE`).
    BatchTooLarge = 62,

    // --- multi-strategy routing ---
    /// A routing weight was zero, above `10_000` bps, or would push the
    /// total configured weight above `10_000` bps.
    InvalidRouteWeight = 70,
    /// Adding the strategy would exceed `routing::MAX_ROUTES` routes.
    TooManyRoutes = 71,
    /// No eligible routes are configured, so a deposit cannot be routed.
    NoRoutes = 72,

    // --- emergency strategy exit ---
    /// An emergency exit is already pending for this strategy.
    EmergencyExitAlreadyTriggered = 73,
    /// No pending emergency exit exists for this strategy.
    EmergencyExitNotTriggered = 74,
    /// The strategy is under emergency exit and cannot receive new routes.
    StrategyInEmergencyExit = 75,

    // --- yield reinvestment ---
    /// The reinvest flag is already set to the requested value.
    ReinvestUnchanged = 76,
    /// Yield reinvestment is disabled.
    ReinvestDisabled = 77,

    // --- performance tracking ---
    /// A performance report was malformed (non-positive principal, or a
    /// loss larger than the principal).
    InvalidPerformance = 78,
    /// No performance has been recorded for this strategy yet.
    PerformanceNotFound = 79,
}
