# ballast-contracts

**Documentation:** <https://joseph-6.gitbook.io/ballast-documentation/>

Soroban contracts that let a Blend v2 pool take tokenized funds as collateral: price them at NAV, and liquidate
them through issuer redemption instead of selling on a thin market.

> **Not audited. Testnet and local networks only.**

## Why it matters for Stellar

Stellar holds billions in tokenized real-world assets, but very little is used as collateral. Three things stand in
the way: pools need a SEP-40 oracle and fund tokens should be priced at NAV; dumping fund tokens during stress
causes slippage while the fund itself redeems at NAV; and fund tokens are permissioned, so every contract that
holds them must be authorized by the issuer. These contracts address the first two and test the third.

## What is here

| Crate | Purpose |
|---|---|
| `contracts/nav-oracle` | SEP-40 oracle serving issuer-signed NAV, with staleness limit, circuit breaker, haircut fallback and pause |
| `contracts/liquidator` | Fills a Blend user-liquidation auction, redeems the collateral and enforces a minimum profit, all in one transaction |
| `contracts/interfaces` | SEP-40, Blend pool and redeemer types |
| `contracts/mocks/mock-redeemer` | Test-only instant redemption desk |
| `tests/e2e` | Scenarios against the published Blend v2 WASM and a Stellar Asset Contract with `AUTH_REQUIRED` |

## Install

Rust 1.91 or later with the `wasm32v1-none` target, and the [Stellar CLI](https://developers.stellar.org/docs/tools/cli) **30.0.0 or later** (soroban-sdk 30 refuses to build WASM with an older CLI or with plain `cargo build`).

```sh
git clone https://github.com/Ballast667/ballast-contracts
cd ballast-contracts
rustup target add wasm32v1-none
```

## 5-minute quick start

```sh
cargo test --workspace        # unit tests and Blend end-to-end scenarios
stellar contract build        # WASM in target/wasm32v1-none/release/
```

On Windows use the MSVC toolchain (or WSL). With `x86_64-pc-windows-gnu`, linking the host DLLs of the contract
crates fails with `export ordinal too large`; Linux and CI are unaffected by this.

The first build compiles the Soroban host and takes several minutes. Then deploy to testnet with
[examples/deploy-testnet.sh](examples/deploy-testnet.sh), or set up a whole pool with the
[ballast-sdk](https://github.com/Ballast667/ballast-sdk) example.

The tested workflow (see `tests/e2e/src/lib.rs`): the issuer authorizes the pool, liquidator and redeemer; the
oracle serves NAV; a borrower posts fund tokens and borrows USDC; NAV falls; an auction is opened; the keeper calls
`liquidate`; the liquidator repays the debt, redeems the shares and keeps the difference.

## API reference

### nav-oracle

Constructor: `Config { admin, issuer_key, base, decimals, resolution, max_age, hard_max_age, max_change_bps, haircut_bps }`.

| Function | Who | Effect |
|---|---|---|
| `add_asset(asset)` | admin | Register a NAV-priced fund token |
| `add_pegged_asset(asset)` | admin | Register an asset fixed at 1 base unit (the pool's USDC) |
| `push_nav(asset, nav, timestamp, signature)` | anyone | Accept an issuer-signed report |
| `nav_message(asset, nav, timestamp)` | view | The exact bytes the issuer signs |
| `force_nav(asset, nav, timestamp)` | admin | Override after the circuit breaker (no signature) |
| `set_paused`, `set_issuer_key`, `set_params`, `set_admin` | admin | Operations |
| `base`, `assets`, `decimals`, `resolution`, `price`, `prices`, `lastprice` | view | SEP-40 |

Errors: 1 `PeggedAsset`, 2 `Paused`, 3 `UnknownAsset`, 4 `InvalidNav`, 5 `StaleReport`, 6 `FutureReport`,
7 `CircuitBreaker`, 8 `InvalidConfig`, 9 `AssetExists`.

Events: `nav_push`, `nav_force`, `paused` (`PausedSet`), `issuer_key` (`IssuerKeySet`), `params` (`ParamsSet`),
`admin` (`AdminSet`).

### liquidator

Constructor: `(admin, pool, debt_asset)`.

| Function | Who | Effect |
|---|---|---|
| `liquidate(keeper, user, percent, min_profit) -> profit` | listed keeper | Fill, repay, withdraw, redeem; revert if `profit < min_profit` |
| `set_keeper(keeper, allowed)` | admin | Allow-list keepers |
| `set_redeemer(asset, redeemer)` | admin | Route a fund token to a redeemer |
| `withdraw(token, to, amount)` | admin | Take out capital and profit |

Errors: 1 `NotKeeper`, 2 `UnsupportedAuction`, 3 `NoRedeemer`, 4 `Unprofitable`, 5 `InvalidPercent`,
6 `InvalidAmount`, 7 `NoWorkingCapital`.

Events: `liquidated`, `keeper` (`KeeperSet`), `redeemer` (`RedeemerSet`).

A redeemer is any contract with `redeem(from, shares, min_out) -> i128` that takes the shares with
`transfer_from` and pays the debt asset, or panics.

## Configuration

| Parameter | Suggested start | Notes |
|---|---|---|
| `decimals` | 7 | Price scale |
| `max_age` | 72000 (20 h) | Older reports get the haircut |
| `hard_max_age` | 86400 | Blend rejects older prices regardless |
| `max_change_bps` | 200 | Largest move per signed report |
| `haircut_bps` | 100 | Applied between `max_age` and `hard_max_age` |

## Examples

* [examples/deploy-testnet.sh](examples/deploy-testnet.sh): deploy the oracle with the Stellar CLI.
* `tests/e2e/src/lib.rs`: the full flow as executable documentation.

## Compatibility

| Component | Version |
|---|---|
| `soroban-sdk` | 30.0.0 |
| Blend | v2 pool WASM from `blend-contract-sdk` 2.25.0 (tests) |
| Standards | SEP-40, SEP-41 |

## Limitations

* Only instant redemption. No queued (T+1) redeemer and no DEX fallback yet.
* One NAV source (the issuer key). No Reflector or RedStone cross-check.
* One debt asset per liquidator; auctions with several bid assets are rejected.
* The pegged asset does not detect a de-peg.
* No fund-vault wrapper.
* Tested in the Soroban test host, and once end to end on testnet (2026-12-07, deployment and liquidation through
  the SDK example; [record](https://github.com/Ballast667/ballast-sdk/blob/main/docs/testnet-deployment.json)). The
  WASM in that run was built with `cargo build` and `STELLAR_CLI_VERSION` set by hand, because the machine had Stellar
  CLI 27, so it is not byte-identical to a `stellar contract build` artifact. On 2026-12-08 that oracle WASM was
  deployed again with the SDK and served signed NAV pushed by `example:relay`
  ([oracle](https://stellar.expert/explorer/testnet/contract/CCWXIPBWA63BGG4DW4UXN6XE3AZYBK6UDARDBIQMBOQVZYQGQDBPJ2PP)).
* `examples/deploy-testnet.sh` needs Stellar CLI 30 or later: older CLIs cannot read the contract spec of a
  soroban-sdk 30 WASM. Set `WASM=` to deploy an existing build. The `testnet` CI job (manual run) deploys with the
  script and checks the registered assets.
* Resource usage was not measured against network limits.

## Security

See [SECURITY.md](SECURITY.md), [docs/risk.md](docs/risk.md) and
[docs/integration-blend.md](docs/integration-blend.md).

## Contributing and license

See [CONTRIBUTING.md](CONTRIBUTING.md) and [docs/wave-issues.md](docs/wave-issues.md). Licensed under
[Apache-2.0](LICENSE). The vendored Blend test binaries are MIT licensed
([tests/e2e/blend-wasm](tests/e2e/blend-wasm/README.md)).

## Maintainers

| Name | GitHub |
| --- | --- |
| Adeniyi Eniola | [Ennyblack](https://github.com/Ennyblack) |

## Contributors

[![Contributors](https://contrib.rocks/image?repo=Ballast667/ballast-contracts)](https://github.com/Ballast667/ballast-contracts/graphs/contributors)
