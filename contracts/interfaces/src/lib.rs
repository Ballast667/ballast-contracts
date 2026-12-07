//! Shared types and cross-contract clients used by the Ballast contracts.
//!
//! * [`Asset`] / [`PriceData`] mirror the SEP-40 oracle consumer interface.
//! * [`Request`] / [`AuctionData`] / [`Positions`] / [`PoolClient`] mirror the
//!   subset of the Blend v2 pool interface that the liquidator calls. The XDR
//!   shapes are exercised against the published Blend v2 pool WASM in
//!   `tests/e2e`.
//! * [`RedeemerClient`] is the pluggable "redeem fund shares for the underlying
//!   asset" adapter surface.
#![no_std]

use soroban_sdk::{contractclient, contracttype, Address, Env, Map, Symbol, Vec};

/// SEP-40 asset identifier.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum Asset {
    Stellar(Address),
    Other(Symbol),
}

/// SEP-40 price record.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PriceData {
    pub price: i128,
    pub timestamp: u64,
}

/// Blend v2 pool request.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Request {
    pub request_type: u32,
    pub address: Address,
    pub amount: i128,
}

/// Blend v2 `RequestType` discriminants that Ballast uses.
pub mod request_type {
    pub const SUPPLY: u32 = 0;
    pub const SUPPLY_COLLATERAL: u32 = 2;
    pub const WITHDRAW_COLLATERAL: u32 = 3;
    pub const BORROW: u32 = 4;
    pub const REPAY: u32 = 5;
    pub const FILL_USER_LIQUIDATION_AUCTION: u32 = 6;
}

/// Blend auction type for user liquidations.
pub const AUCTION_TYPE_USER_LIQUIDATION: u32 = 0;

/// Blend auctions reach a zero bid this many ledgers after `AuctionData::block`.
pub const AUCTION_ZERO_BID_LEDGERS: u32 = 400;

/// Blend v2 auction data. For user liquidations `bid` holds dToken amounts and
/// `lot` holds bToken amounts (not underlying units).
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AuctionData {
    pub bid: Map<Address, i128>,
    pub lot: Map<Address, i128>,
    pub block: u32,
}

/// Blend v2 positions, keyed by reserve index.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Positions {
    pub liabilities: Map<u32, i128>,
    pub collateral: Map<u32, i128>,
    pub supply: Map<u32, i128>,
}

/// The subset of the Blend v2 pool interface used by the liquidator.
#[contractclient(name = "PoolClient")]
pub trait Pool {
    fn submit_with_allowance(
        e: Env,
        from: Address,
        spender: Address,
        to: Address,
        requests: Vec<Request>,
    ) -> Positions;
    fn get_auction(e: Env, auction_type: u32, user: Address) -> AuctionData;
}

/// Adapter that turns fund shares into the underlying (debt) asset.
///
/// `from` must have approved the redeemer for `shares` of the share token. The
/// call must either return at least `min_out` underlying units to `from` or
/// panic; it must never return silently with less.
#[contractclient(name = "RedeemerClient")]
pub trait Redeemer {
    fn redeem(e: Env, from: Address, shares: i128, min_out: i128) -> i128;
}
