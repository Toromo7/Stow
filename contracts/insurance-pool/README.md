# insurance-pool

Soroban contract that protects Stow savings against smart contract failures.

## How it works

1. **Capital** — underwriters call `deposit_capital(provider, amount)`.
2. **Policies** — a saver calls `quote_premium(coverage, duration)` and then
   `buy_policy(holder, coverage, duration)`. The premium is
   `ceil(coverage * premium_rate_bps * duration / (10_000 * YEAR))` and is
   collected into the pool.
3. **Claims** — after a covered failure, the holder calls
   `file_claim(holder, policy_id, amount, incident_id)`. Anyone can then call
   `process_claim(claim_id)`, which asks the incident oracle for a verdict:
   - `Unknown` → `ClaimNotVerified`; the claim stays pending.
   - `Denied` → the claim is rejected; the policy stays active.
   - `Confirmed` → the payout goes to the holder in the same call.
4. **Expiry** — `expire_policy(policy_id)` releases an ended policy's coverage.
5. **Partial payouts** — the admin can settle a pending claim for a share of
   its amount with `set_partial_payout(admin, claim_id, payout_bps)`
   (`1..10_000`); the admin or holder then calls
   `execute_partial_payout(caller, claim_id)` to pay it and close the claim.
6. **Policy transfers** — the holder calls `transfer_policy(holder, policy_id, to)`
   and the recipient completes it with `accept_policy_transfer(to, policy_id)`.
   Only active policies without a pending claim or open escalation can move.
7. **Escalations** — within 30 days of a rejection the holder can call
   `escalate_claim(holder, claim_id, reason)`. The admin calls
   `resolve_escalation(admin, claim_id, overturn)`: upholding pays nothing,
   overturning pays the claim in full.

## Solvency

`stats()` reports the pool balance, active coverage, premiums, capital and
payouts. `coverage_ratio_bps()` is `balance * 10_000 / active_coverage`
(`None` when nothing is covered), and `is_solvent()` compares it with
`min_coverage_ratio_bps`. `buy_policy` and `withdraw_capital` are refused with
`CoverageRatioBreached` when they would push the ratio below that floor.

The admin can record a snapshot with `compute_solvency(admin)` (read back with
`solvency()`). Once one exists, anyone can call `assert_solvent()`, which
recomputes the figures and fails with `PoolInsolvent` below the floor.

## Oracle interface

```rust
fn incident_status(env: Env, incident_id: BytesN<32>) -> IncidentStatus;
// IncidentStatus = Unknown | Confirmed | Denied
```

## Build & test

```sh
cargo test
cargo build --target wasm32-unknown-unknown --release
```
