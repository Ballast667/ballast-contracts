# Vendored Blend v2 contract binaries

These WASM files are the Blend Protocol contracts, unmodified, copied from the
[`blend-contract-sdk` 2.25.0](https://crates.io/crates/blend-contract-sdk/2.25.0) crate
(MIT License, Copyright (c) 2025 Blend; see [LICENSE](LICENSE)). They are used **only by tests**.
The deployment sequence in `../src/lib.rs` follows that crate's `testutils::BlendFixture`.

They are vendored so the tests can use them with this workspace's `soroban-sdk` without also compiling the
older SDK the crate depends on.

| File | sha256 |
|---|---|
| `backstop.wasm` | `c1f4502a757e25c611f5a159bc1ab0eef64085adac6c68123dca66e87faffbc2` |
| `comet.wasm` | `5d721fa580714291f6846fc01738e86d70acb47e449ea75312e272a0f7436dd8` |
| `emitter.wasm` | `438a5528cff17ede6fe515f095c43c5f15727af17d006971485e52462e7e7b89` |
| `pool.wasm` | `a41fc53d6753b6c04eb15b021c55052366a4c8e0e21bc72700f461264ec1350e` |
| `pool_factory.wasm` | `31328050548831f63d2b72e37bcfd0bb7371b7907135755dbe09ed434d755ca9` |

The hashes above are those of the files inside the published crate. The crate's own README lists different
checksums for `backstop`, `pool` and `pool_factory`, so these binaries are not verified against a Blend release
build. Do not treat them as the audited mainnet bytecode.
