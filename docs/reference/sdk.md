# TypeScript SDK

`@ballast667/sdk` 0.1.0, not yet on npm. Node 22.12 or later; `@stellar/stellar-sdk` 17.5.0.

| Export | Purpose |
|---|---|
| `RpcChain` | Soroban RPC adapter: `read`, `invoke`, `latestLedger`, `networkTime` |
| `NavOracle` | `lastPrice`, `latestRecord`, `pushNav`, `maxChangeBps`, `decimals` |
| `buildNavMessage`, `signNav`, `verifyNav` | The signed NAV format, byte-identical to the contract (golden vector test) |
| `Relayer`, `parseFeed` | Check signature, ordering, clock and breaker bound, then push |
| `BlendPool` | `positions`, `reserves`, `health`, `auction`, `planLiquidation`, `createAuction`, `submit` |
| `computeHealth`, `auctionModifiers` | Pure Blend v2 math |
| `Liquidator` | `simulate`, `liquidate` |
| `Keeper` | `tick()` and `run(intervalMs, signal)` |
| `scval` | Argument builders |

`RpcChain` refuses to sign when the network passphrase is the public network's. Transactions are valid for
`TX_VALID_LEDGERS` (60) ledgers.
