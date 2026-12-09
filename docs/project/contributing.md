# Contributing

1. Pick an issue labelled `Stellar Wave` and comment on it before starting.
2. Run the checks in [Setup](../developer/setup.md). Behaviour changes need a test.
3. A change to the signed NAV format needs the golden vector updated in both ballast-contracts and ballast-sdk.
4. Open the pull request with `Closes #<issue>` and update `CHANGELOG.md`.

Never commit keys or `.env` files. Testnet and local networks only.
