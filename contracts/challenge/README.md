# challenge

Savings challenges for **Stow**, on Stellar/Soroban (Rust, `soroban-sdk` 22).

Participants pay an entry stake to join, save toward a goal before a deadline,
and are paid out after it. Successful participants share a prize pool made of
the penalties taken from unsuccessful participants' stakes.

## Layout

- `src/lib.rs` — the `ChallengeContract` entrypoints and payout logic
- `src/deadline.rs` — join deadline configuration and enforcement
- `src/milestones.rs` — participant progress milestones
- `src/reward_split.rs` — reward pool split configuration and distribution
- `src/types.rs` — `ChallengeConfig`, `Challenge`, `Participant`, `RewardSplit`, `JoinDeadline`, `Milestone`, `Error`, storage keys
- `src/test/challenge_test.rs` — contract tests
- `src/test/deadline_test.rs` — join deadline tests
- `src/test/milestones_test.rs` — progress milestone tests
- `src/test/reward_split_test.rs` — reward pool split tests

## Build & test

```bash
cargo test
cargo build --target wasm32-unknown-unknown --release
```

## Challenge kinds

| Kind          | `target` means                                                       |
|---------------|----------------------------------------------------------------------|
| `TotalSaved`  | stroops saved                                                        |
| `Consistency` | distinct periods (`period` seconds, from creation) with a deposit    |
| `GrowthRate`  | growth over the first deposit, in basis points (`10_000` = doubled)  |

## Entrypoints

| Entrypoint                                   | Notes                                                    |
|----------------------------------------------|----------------------------------------------------------|
| `create_challenge(creator, config) -> u64`   | Creator auth. The creator does not join automatically.   |
| `set_entry_fee(creator, challenge_id, amount)` | Creator auth. Sets an additional per-participant fee before anyone joins; zero disables it. |
| `join(participant, challenge_id)`            | Participant auth. Transfers the stake and configured entry fee in. |
| `collect_entry_fee(creator, challenge_id) -> i128` | Creator auth. Transfers accrued entry fees to the creator. |
| `get_entry_fee(challenge_id) -> Option<EntryFeeState>` | Read configured, accrued and collected fee state. |
| `update_score(creator, challenge_id, participant, score)` | Creator auth. Sets a nonnegative participant score while the challenge is open. |
| `get_leaderboard(challenge_id) -> Result<Vec<LeaderboardEntry>, Error>` | Read scores descending; ties keep join order. Emits `LeaderboardQueried`. |
| `award_badge(creator, challenge_id, participant, name) -> Result<BadgeState, Error>` | Creator auth. Award a named badge to a joined participant; names are limited to 32 bytes and each participant may have up to 20 distinct badges. |
| `revoke_badge(creator, challenge_id, participant, name) -> Result<BadgeState, Error>` | Creator auth. Revoke an active badge. Revoked badges may be re-awarded. |
| `pause_challenge(creator, challenge_id) -> Result<PauseState, Error>` | Creator auth. Pauses joins, deposits, settlement and reward distribution. |
| `resume_challenge(creator, challenge_id) -> Result<PauseState, Error>` | Creator auth. Resumes and extends the deadline by the paused duration. |
| `get_pause_state(challenge_id) -> Result<PauseState, Error>` | Read current pause state and cumulative pause duration. |
| `deposit(participant, challenge_id, amount)` | Participant auth. Before the deadline only.              |
| `settle(challenge_id, participant) -> i128` | Anyone, after the deadline. Pays the participant.        |
| `configure_split(creator, challenge_id, recipients, shares_bps)` | Creator auth. Earmarks the prize pool for the recipients; shares are bps summing to 10 000. Emits `SplitConfigured`. |
| `distribute_rewards(caller, challenge_id) -> i128` | Anyone, after the deadline. Pays the remaining pool to the split's recipients; the last one also gets the rounding remainder. Emits `RewardsDistributed`. |
| `get_reward_split(challenge_id) -> Option<RewardSplit>` | Read. |
| `set_join_deadline(creator, challenge_id, deadline)` | Creator auth. Closes joins from the timestamp (which must be inside the join window); deposits stay open until the challenge deadline. Re-settable until it takes effect. Emits `DeadlineSet`. |
| `check_deadline(challenge_id) -> JoinDeadline` | Read; also completes (enforces) the deadline the first time it is observed at or past its timestamp. Emits `DeadlineEnforced`. |
| `get_join_deadline(challenge_id) -> Option<JoinDeadline>` | Read. |
| `add_milestone(participant, challenge_id, target) -> Milestone` | Participant auth. Pins (or re-pins, until completed) a savings checkpoint in stroops on the caller's own progress; live challenges only. Emits `MilestoneAdded`. |
| `complete_milestone(caller, challenge_id, participant) -> Milestone` | Participant auth (`caller` must be `participant`). Reads the milestone back, completing it the first time the participant's savings are observed at or past its target. Emits `MilestoneCompleted`. Never moves funds. |
| `get_milestone(challenge_id, participant) -> Option<Milestone>` | Read. |
| `get_challenge`, `get_participant`, `get_participants`, `is_on_track` | Reads.          |

## Payouts

- Savings are always returned in full.
- Unsuccessful: stake minus `penalty_bps` of it.
- Successful: full stake plus an equal share of the pool. The last winner to
  settle also receives the rounding remainder, so the pool is paid exactly.
- Nobody succeeded, or fewer than `min_participants` joined: everyone gets
  their stake back, no penalty.
- With a configured reward split, winners settle without a prize share; the
  pool is instead paid to the split's recipients by `distribute_rewards`.
- Pauses suspend joins, deposits, settlement and reward distribution. Resuming
  shifts the deadline by the pause duration; consistency periods exclude paused
  time.

## Events

All challenge lifecycle topics are `("challenge", <name>)`.

| Name       | Data                                                         |
|------------|--------------------------------------------------------------|
| `created`  | `(id, creator, kind, target, entry_fee, deadline)`           |
| `joined`   | `(id, participant, stake)`                                   |
| `progress` | `(id, participant, amount, saved, deposits)`                 |
| `final`    | `(id, winners, prize_pool)` — on the first settlement        |
| `settled`  | `(id, participant, won, payout)`                             |
| `closed`   | `(id, prize_pool)` — after the last participant settles      |

Badge, entry-fee, leaderboard, pause and reward-split events use their own topic symbols,
each paired with the challenge id for filtering:

| Topic | Topics | Data |
|-------|--------|------|
| `BadgeAwarded` | `(BadgeAwarded, id)` | `(id, creator, participant, name, timestamp)` |
| `BadgeRevoked` | `(BadgeRevoked, id)` | `(id, creator, participant, name, timestamp)` |
| `ChallengePaused` | `(ChallengePaused, id)` | `(id, creator, timestamp)` |
| `ChallengeResumed` | `(ChallengeResumed, id)` | `(id, creator, duration, new_deadline, total_paused, timestamp)` |
| `EntryFeeSet` | `(EntryFeeSet, id)` | `(id, creator, amount, timestamp)` |
| `EntryFeeCollected` | `(EntryFeeCollected, id)` | `(id, creator, amount, total_collected, timestamp)` |
| `ScoreUpdated` | `(ScoreUpdated, id)` | `(id, creator, participant, previous_score, score, timestamp)` |
| `LeaderboardQueried` | `(LeaderboardQueried, id)` | `(id, entry_count, timestamp)` |

| Topic                | Topics                          | Data                                                    |
|----------------------|---------------------------------|---------------------------------------------------------|
| `SplitConfigured`    | `(SplitConfigured, id)`         | `(id, creator, recipients, shares_bps, timestamp)`      |
| `RewardsDistributed` | `(RewardsDistributed, id)`      | `(id, caller, pool, recipients, shares_bps, timestamp)` |

Join-deadline events follow the same pattern:

| Topic              | Topics                     | Data                                   |
|--------------------|----------------------------|----------------------------------------|
| `DeadlineSet`      | `(DeadlineSet, id)`        | `(id, creator, deadline, timestamp)`   |
| `DeadlineEnforced` | `(DeadlineEnforced, id)`   | `(id, deadline, timestamp)`            |

Milestone events follow the same pattern:

| Topic                | Topics                        | Data                                            |
|----------------------|-------------------------------|-------------------------------------------------|
| `MilestoneAdded`     | `(MilestoneAdded, id)`       | `(id, participant, target, timestamp)`          |
| `MilestoneCompleted` | `(MilestoneCompleted, id)`   | `(id, participant, target, saved, timestamp)`   |
