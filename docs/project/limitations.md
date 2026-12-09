# Limitations and roadmap

## Today

* Instant redemption only; no queued (T+1) redeemer and no DEX fallback.
* One NAV source, the issuer key, with no cross-check against Reflector or RedStone.
* One debt asset per liquidator; auctions with several bid assets are rejected.
* The pegged debt asset does not detect a de-peg; the admin pauses the oracle.
* No SEP-56 fund-vault wrapper.
* The keeper fills 100% of an auction, so working capital must cover the whole debt.
* The keeper watches a list of borrowers; it does not discover them from events.
* Not audited.

## Roadmap

The [Wave issues](../wave-issues.md) and those in ballast-sdk and ballast-simulation: queued redemption, DEX
fallback, a secondary price source, cumulative rate limits, flash-loan fills, a SEP-56 vault, borrower discovery,
partial fills, intraday simulation and keeper capital limits.
