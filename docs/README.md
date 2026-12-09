# Ballast

Ballast lets a Blend v2 lending pool on Stellar accept tokenized fund shares (money-market fund tokens and similar)
as collateral. It prices them at the issuer's NAV through a SEP-40 oracle and liquidates them through issuer
redemption instead of a sale on a thin market.

| Repository | What it is |
|---|---|
| [ballast-contracts](https://github.com/Ballast667/ballast-contracts) | `nav-oracle` (SEP-40, issuer-signed NAV) and `liquidator` (atomic auction fill and redemption). These docs live here |
| [ballast-sdk](https://github.com/Ballast667/ballast-sdk) | TypeScript: NAV relayer, Blend health reads, liquidation keeper, testnet setup example |
| [ballast-simulation](https://github.com/Ballast667/ballast-simulation) | Python stress model that suggests a collateral factor for a fund token |

## Why

Stellar holds billions of dollars of tokenized real-world assets, and SDF names using them as DeFi collateral as the
next step. A pool that lists a fund token needs three things:

1. A price at NAV, published by the issuer, served in the SEP-40 format Blend reads.
2. A liquidation path that turns seized shares back into the debt asset at NAV, through the fund's redemption.
3. Issuer authorization for every contract that holds a permissioned token.

Ballast provides the first two as contracts and tests the third against an `AUTH_REQUIRED` Stellar Asset Contract.

## Status

Version 0.1.0, untagged, not audited. Tested against the published Blend v2 pool WASM in the Soroban test host,
and end to end on testnet on 2026-12-07: a private Blend v2 deployment, a borrower, a NAV drop, an auction and a
liquidation through redemption that returned 5.4 USDC to the liquidator.

Start with [How Ballast works](concepts/how-it-works.md).
