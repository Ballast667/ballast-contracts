#!/usr/bin/env bash
# Deploy nav-oracle to testnet and register a fund token.
#
#   SOURCE=<stellar CLI identity> ISSUER_KEY_HEX=<64 hex chars> FUND_TOKEN_ID=<C...> USDC_TOKEN_ID=<C...> \
#     ./examples/deploy-testnet.sh
#
# Set WASM=<path to nav_oracle.wasm> to deploy an existing build (for example a release artifact)
# instead of running `stellar contract build`, which needs Stellar CLI 30 or later.
set -euo pipefail
: "${SOURCE:?}" "${ISSUER_KEY_HEX:?}" "${FUND_TOKEN_ID:?}" "${USDC_TOKEN_ID:?}"
NETWORK=testnet

if [[ -z "${WASM:-}" ]]; then
  stellar contract build
  WASM="${CARGO_TARGET_DIR:-target}/wasm32v1-none/release/nav_oracle.wasm"
fi
ADMIN=$(stellar keys address "$SOURCE")

ORACLE=$(stellar contract deploy --network "$NETWORK" --source "$SOURCE" \
  --wasm "$WASM" -- \
  --config "{\"admin\":\"$ADMIN\",\"issuer_key\":\"$ISSUER_KEY_HEX\",\"base\":{\"Other\":\"USD\"},\"decimals\":7,\"resolution\":86400,\"max_age\":72000,\"hard_max_age\":86400,\"max_change_bps\":200,\"haircut_bps\":100}")

stellar contract invoke --network "$NETWORK" --source "$SOURCE" --id "$ORACLE" -- \
  add_asset --asset "{\"Stellar\":\"$FUND_TOKEN_ID\"}"
stellar contract invoke --network "$NETWORK" --source "$SOURCE" --id "$ORACLE" -- \
  add_pegged_asset --asset "{\"Stellar\":\"$USDC_TOKEN_ID\"}"

echo "NAV_ORACLE_ID=$ORACLE"
