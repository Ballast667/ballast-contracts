# How Ballast works

```mermaid
flowchart LR
  I[Issuer signs NAV] --> R[Relayer: ballast-sdk] --> O[nav-oracle, SEP-40]
  O --> P[Blend v2 pool]
  P -- user liquidation auction --> L[liquidator]
  K[Keeper: ballast-sdk] -- liquidate --> L
  L -- redeem shares --> D[Issuer redemption contract]
```

## Pricing

The issuer signs `(domain "bst_nav1", oracle address, asset, nav, timestamp)` with an ed25519 key. Anyone can relay
the report with `push_nav`; the oracle checks the signature, that the timestamp is newer than the last one and at
most 60 seconds ahead of the ledger, and that the move is within `max_change_bps` (the circuit breaker). A larger
move needs the admin's `force_nav`.

`lastprice` returns the latest NAV while it is younger than `max_age`, the NAV minus `haircut_bps` until
`hard_max_age`, and nothing after that. The pool's debt asset (for example USDC) is registered with
`add_pegged_asset` and always priced at one unit of the base, because a Blend pool reads all reserves from one oracle.

## Liquidation

When a borrower's health falls below 1, anyone opens a Blend user-liquidation auction. The lot (collateral) grows
over 200 ledgers, then the bid (debt) shrinks over the next 200. The keeper simulates `liquidate` each tick and
submits once the simulated profit reaches `min_profit`.

`liquidate` does everything in one transaction:

1. Fill the auction, taking over the debt and the collateral.
2. Repay the debt from the contract's working capital.
3. Withdraw the collateral.
4. Redeem the fund shares through the redeemer configured for that token.
5. Require that the debt-asset balance grew by at least `min_profit`.

If any step fails, the transaction reverts, so the contract never keeps debt or unredeemed shares from a fill.

## Permissioned tokens

Fund tokens are often `AUTH_REQUIRED`. The issuer authorizes the pool, the liquidator and the redemption contract
once. The end-to-end tests run with such a token.
