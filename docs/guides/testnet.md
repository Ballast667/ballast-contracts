# Try it on testnet

## Whole flow (ballast-sdk)

`examples/testnet-pool-setup.ts` creates throwaway Friendbot accounts and a permissioned fund asset, deploys a
private Blend v2 instance, the Ballast contracts and a pool, then borrows, drops the NAV and lets the keeper
liquidate.

```sh
# in ballast-contracts (Stellar CLI 30+)
stellar contract build
# in ballast-sdk, cloned next to it
npm ci
npm run example:setup              # prints the plan
DRY_RUN=0 npm run example:setup    # about 25 minutes, mostly the Dutch auction
```

The run on 2026-12-07 is recorded in `ballast-sdk/docs/testnet-deployment.json`: health factor 1.069 before and
0.983 after an 8% NAV drop, and 5.4 USDC returned to the liquidator, which ended with no fund shares and no debt.

## Oracle only (this repository)

```sh
stellar keys generate deployer --network testnet --fund
SOURCE=deployer ISSUER_KEY_HEX=<issuer ed25519 public key, 64 hex> \
  FUND_TOKEN_ID=C... USDC_TOKEN_ID=C... bash examples/deploy-testnet.sh
```

Set `WASM=path/to/nav_oracle.wasm` to skip the build. The script needs Stellar CLI 30 or later. The `testnet` job of
the CI workflow runs it when started by hand.

## Relay and keeper (ballast-sdk)

```sh
STELLAR_RPC_URL=https://soroban-testnet.stellar.org RELAYER_SECRET=S... NAV_ORACLE_ID=C... \
  ISSUER_PUBLIC_KEY=G... npm run example:relay -- feed.json
STELLAR_RPC_URL=... KEEPER_SECRET=S... BLEND_POOL_ID=C... LIQUIDATOR_ID=C... BORROWERS=G... \
  npm run example:keeper          # dry run unless DRY_RUN=0
```

On 2026-12-08 the relay example pushed two signed reports to a new testnet oracle and held back a third, a 9.9% move,
as exceeding the circuit breaker.
