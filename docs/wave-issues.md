# Starter Wave backlog

Complexity: Trivial 100, Medium 150, High 200 points. Each task is open work, not yet implemented.

## 1. Queued redemption with inventory accounting (High, 200)

**Context:** Many funds settle redemptions T+1 or later. `liquidate` requires instant payment.
**Files:** `contracts/interfaces/src/lib.rs`, `contracts/liquidator/src/lib.rs`, new mock under `contracts/mocks/`,
`tests/e2e/src/lib.rs`.
**Scope:** A queued redeemer interface (`request`, `claim`) and liquidator accounting for pending shares and expected
proceeds. The profit check cannot run at fill time, so bound the price paid per share against the oracle and cap the
total pending exposure. Keep the instant path unchanged.
**Done when:** tests cover request, claim, partial claim, failed claim and the exposure cap.
**Test:** `cargo test --workspace`

## 2. DEX fallback redeemer (High, 200)

**Context:** If the issuer gates redemptions, keepers need another exit.
**Files:** new crate under `contracts/`, `tests/e2e/src/lib.rs`.
**Scope:** A redeemer that swaps the fund token on a Soroban AMM with `min_out`. It implements `redeem` from
`contracts/interfaces`; the AMM and this contract both need fund-token authorization.
**Done when:** unit tests with a mock AMM and one end-to-end fill through it.
**Test:** `cargo test --workspace`

## 3. Secondary price source cross-check (High, 200)

**Context:** The issuer key is the only price source, and the debt asset is assumed to hold its peg.
**Files:** `contracts/nav-oracle/src/lib.rs`, `contracts/nav-oracle/src/test.rs`.
**Scope:** Optional SEP-40 secondary oracle (Reflector or RedStone) per asset with a maximum deviation, and a defined
behaviour on disagreement or a stale secondary. Mind the cost: Blend calls `lastprice` in every health check.
**Done when:** tests for agreement, deviation, stale and missing secondary; the README states the rule.
**Test:** `cargo test -p nav-oracle`

## 4. Cumulative rate limit for NAV moves (Medium, 150)

**Context:** The circuit breaker bounds one report. Many reports, each inside the bound, can still walk the price.
**Files:** `contracts/nav-oracle/src/lib.rs`, `contracts/nav-oracle/src/test.rs`, `docs/risk.md`.
**Scope:** Bound the total move over a rolling window (for example 24 h). Reports can be frequent, so do not rely on
the 24-record history alone.
**Done when:** a walk-down attack is rejected in a test and normal daily accrual passes.
**Test:** `cargo test -p nav-oracle`

## 5. Capital-free fills with Blend `flash_loan` (High, 200)

**Context:** `liquidate` needs the whole debt in the contract before it starts.
**Files:** `contracts/liquidator/src/lib.rs`, `contracts/interfaces/src/lib.rs`, `tests/e2e/src/lib.rs`.
**Scope:** An alternative entry point that borrows the repayment with the pool's `flash_loan`, fills, redeems and
repays, keeping the same minimum-profit guarantee. Read the Blend v2 flash-loan receiver interface from its source.
**Done when:** an end-to-end test fills an auction with a liquidator holding no capital.
**Test:** `cargo test --workspace`

## 6. SEP-56 fund vault wrapper (High, 200)

**Context:** An issuer may authorize one wrapper but not every pool.
**Files:** new crate `contracts/fund-vault`, `contracts/nav-oracle` (pricing the receipt), `tests/e2e/src/lib.rs`.
**Scope:** Optional vault holding the fund token and issuing receipts, following SEP-56; document the added trust.
**Done when:** deposit, redeem, rounding and authorization tests, plus one Blend scenario.
**Test:** `cargo test --workspace`

## 7. Events for administrative changes (Trivial, 100)

**Context:** Pause, issuer-key rotation, parameter, keeper and redeemer changes emit no event, so monitors cannot see them.
**Files:** `contracts/nav-oracle/src/lib.rs`, `contracts/liquidator/src/lib.rs` and their tests.
**Scope:** One `#[contractevent]` per change, listed in the README.
**Done when:** each event is asserted in a test.
**Test:** `cargo test --workspace`

## 8. SEP-40 conformance table and cross-price functions (Trivial, 100)

**Context:** Some SEP-40 consumers also call cross-price functions.
**Files:** `contracts/nav-oracle/src/lib.rs`, `README.md`.
**Scope:** Check the current SEP-40 text, add any consumer function it lists that is missing, and add a conformance
table to the README.
**Done when:** tests cover unknown and stale legs for every added function.
**Test:** `cargo test -p nav-oracle`
