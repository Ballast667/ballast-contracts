# Contracts

Full tables, errors and suggested parameters are in the repository README.

## `nav-oracle`

Constructor `Config { admin, issuer_key, base, decimals, resolution, max_age, hard_max_age, max_change_bps,
haircut_bps }`.

| Function | Caller |
|---|---|
| `add_asset`, `add_pegged_asset` | admin |
| `push_nav(asset, nav, timestamp, signature)` | anyone, with an issuer signature |
| `nav_message(asset, nav, timestamp)` | view: the bytes to sign |
| `force_nav`, `set_paused`, `set_issuer_key`, `set_params`, `set_admin` | admin |
| `base`, `assets`, `decimals`, `resolution`, `price`, `prices`, `lastprice` | SEP-40 views |
| `is_paused`, `config` | views |

Events: `nav_push` and `nav_force` with the asset as topic.

## `liquidator`

Constructor `(admin, pool, debt_asset)`.

| Function | Caller |
|---|---|
| `liquidate(keeper, user, percent, min_profit) -> i128` | allow-listed keeper |
| `set_keeper`, `set_redeemer`, `withdraw` | admin |
| `config`, `redeemer_of` | views |

Event: `liquidated` with the user as topic, percent and profit as data.

## Redeemer interface

`redeem(from, shares, min_out) -> i128`: take `shares` from `from` with `transfer_from` and pay at least `min_out`
of the debt asset, or panic. `contracts/mocks/mock-redeemer` is a test implementation.
