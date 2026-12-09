# Setup, build and deploy

## ballast-contracts

Rust 1.91+ with `wasm32v1-none`, and Stellar CLI 30 or later for WASM builds (soroban-sdk 30 requires it).

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace         # unit tests and Blend v2 end-to-end tests
stellar contract build
```

On Windows use the MSVC toolchain or WSL: with `x86_64-pc-windows-gnu` the linker stops with
`export ordinal too large`.

## ballast-sdk

```sh
npm ci
npm run format:check && npm run lint && npm run typecheck && npm test && npm run build
```

## ballast-simulation

Python 3.11+, no dependencies.

```sh
python -m unittest discover -s tests -t .
python -m sim.report           # CI checks that the committed report is reproduced exactly
```

## CI

| Repository | Workflow | Jobs |
|---|---|---|
| ballast-contracts | `CI` | `test`; `testnet` when started by hand |
| ballast-sdk | `CI` | `test` (Node 22 and 24) |
| ballast-simulation | `CI` | `test` |
