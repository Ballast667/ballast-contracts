# Issuer guide

## Signing NAV

Sign with an ed25519 key dedicated to NAV (not your token issuing key). The message is the XDR of the `ScVal`
vector:

```
[ Symbol("bst_nav1"), Address(oracle), Vec[Symbol("Stellar"), Address(fund_token)], i128(nav), u64(timestamp) ]
```

`nav` is scaled by the oracle `decimals`; `timestamp` is Unix seconds. `nav_message` returns the exact bytes, and
`ballast-sdk` provides `signNav`. Publish at least once every 20 hours, including non-business days (re-sign the
last NAV with a new timestamp only if it is still correct).

## Token authorization

Authorize the pool, liquidator and redemption contracts on your Stellar Asset Contract.

## Redemption

Provide a contract implementing `redeem(from, shares, min_out) -> i128`. It must pay at least `min_out` or panic.
