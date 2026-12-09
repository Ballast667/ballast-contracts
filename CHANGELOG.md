# Changelog

## [Unreleased]

### Added
- `nav-oracle`: SEP-40 adapter with issuer-signed pushes, staleness, circuit breaker, haircut fallback, pegged assets.
- `liquidator`: atomic Blend v2 auction fill with redemption and minimum-profit check.
- CI builds WASM with Stellar CLI 30, which soroban-sdk 30 requires.
- `mock-redeemer` and end-to-end tests against the Blend v2 WASM with an authorization-required asset.
- `examples/deploy-testnet.sh` accepts `WASM=` to deploy an existing build.
- Manual `testnet` CI job that deploys `nav-oracle` with the example script.
- GitBook-ready documentation in `docs/` (`SUMMARY.md`).
- `scripts/create-issues.sh`: creates the Wave issues in `docs/wave-issues.md`, skipping existing titles.
