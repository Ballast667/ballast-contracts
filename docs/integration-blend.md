# Integrating with Blend v2

Everything below is exercised by `tests/e2e` against the published pool WASM.

1. **Oracle.** A pool has one oracle for all reserves. Register the fund token with `add_asset` and the debt asset
   with `add_pegged_asset`.
2. **Price age.** The pool rejects a price whose timestamp is more than 24 hours old.
3. **Permissioned token.** With an `AUTH_REQUIRED` Stellar Asset Contract, the issuer calls
   `set_authorized(contract, true)` for the pool, the liquidator and the redeemer. Without it the pool cannot
   receive the token; with it, it can.
4. **Auctions.** Anyone opens one with `new_auction(0, user, bid, lot, percent)`. The pool only accepts percentages
   that bring the borrower into its target health band. The lot grows from 0 to 100% over 200 ledgers; the bid then
   shrinks to 0 over the next 200.
5. **Filling.** The liquidator uses `submit_with_allowance` with `FillUserLiquidationAuction`, `Repay`,
   `WithdrawCollateral`. Auction amounts are in dTokens and bTokens, so it offers its whole balance for repayment
   (the pool only takes what is owed) and over-asks the withdrawal (the pool clamps it).

Backstop funding, pool activation, issuer authorization, the auction and the liquidation also ran once on testnet
against a privately deployed Blend v2 instance (see `docs/testnet-deployment.json` in ballast-sdk). Not verified:
Blend's own testnet deployment, and any real fund issuer.
