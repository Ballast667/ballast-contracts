//! SEP-40 oracle adapter that serves issuer-published fund NAV.
//!
//! Prices are pushed by a permissionless relayer but must carry an ed25519
//! signature from the issuer key. Safety rails: staleness limit, per-update
//! circuit breaker, haircut fallback for slightly stale data, admin pause.
//! A Blend pool reads every reserve from one oracle, so the admin can also
//! register assets pegged 1:1 to the base (for example the pool's USDC).
//!
//! NOT AUDITED. Testnet only.
#![no_std]

use ballast_interfaces::{Asset, PriceData};
use soroban_sdk::{
    contract, contracterror, contractevent, contractimpl, contracttype, panic_with_error,
    symbol_short, xdr::ToXdr, Address, Bytes, BytesN, Env, Symbol, Vec,
};

/// Basis-point denominator.
const BPS: i128 = 10_000;
/// Maximum number of NAV records kept per asset for `price()` / `prices()`.
const HISTORY: u32 = 24;
/// Reports may be at most this many seconds ahead of the ledger clock.
const MAX_FUTURE_SKEW: u64 = 60;
/// Domain separator baked into the signed message.
const DOMAIN: Symbol = symbol_short!("bst_nav1");

const DAY_LEDGERS: u32 = 17_280;
const INSTANCE_BUMP: u32 = 30 * DAY_LEDGERS;
const INSTANCE_THRESHOLD: u32 = INSTANCE_BUMP - DAY_LEDGERS;
const PERSISTENT_BUMP: u32 = 60 * DAY_LEDGERS;
const PERSISTENT_THRESHOLD: u32 = PERSISTENT_BUMP - DAY_LEDGERS;

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum Error {
    PeggedAsset = 1,
    Paused = 2,
    UnknownAsset = 3,
    InvalidNav = 4,
    StaleReport = 5,
    FutureReport = 6,
    CircuitBreaker = 7,
    InvalidConfig = 8,
    AssetExists = 9,
}

/// Oracle parameters (all durations in seconds, all ratios in basis points).
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Config {
    pub admin: Address,
    /// ed25519 public key of the issuer NAV signer.
    pub issuer_key: BytesN<32>,
    pub base: Asset,
    pub decimals: u32,
    pub resolution: u32,
    /// Prices older than this are "stale".
    pub max_age: u64,
    /// Stale prices younger than this are served with a haircut; older are withheld.
    pub hard_max_age: u64,
    /// Largest allowed move between two accepted NAVs.
    pub max_change_bps: u32,
    /// Haircut applied to stale-but-usable prices.
    pub haircut_bps: u32,
}

#[contracttype]
enum Key {
    Config,
    Paused,
    Assets,
    History(Asset),
    Pegged(Asset),
}

#[contractevent(topics = ["nav_push"])]
pub struct NavPushed {
    #[topic]
    pub asset: Asset,
    pub nav: i128,
    pub timestamp: u64,
}

#[contractevent(topics = ["nav_force"])]
pub struct NavForced {
    #[topic]
    pub asset: Asset,
    pub nav: i128,
    pub timestamp: u64,
}

#[contractevent(topics = ["paused"])]
pub struct PausedSet {
    pub paused: bool,
}

#[contractevent(topics = ["issuer_key"])]
pub struct IssuerKeySet {
    pub issuer_key: BytesN<32>,
}

#[contractevent(topics = ["params"])]
pub struct ParamsSet {
    pub max_age: u64,
    pub hard_max_age: u64,
    pub max_change_bps: u32,
    pub haircut_bps: u32,
}

#[contractevent(topics = ["admin"])]
pub struct AdminSet {
    pub previous: Address,
    pub admin: Address,
}

#[contract]
pub struct NavOracle;

fn config(e: &Env) -> Config {
    e.storage()
        .instance()
        .get(&Key::Config)
        .unwrap_or_else(|| panic_with_error!(e, Error::InvalidConfig))
}

fn bump(e: &Env) {
    e.storage()
        .instance()
        .extend_ttl(INSTANCE_THRESHOLD, INSTANCE_BUMP);
}

fn assets(e: &Env) -> Vec<Asset> {
    e.storage()
        .instance()
        .get(&Key::Assets)
        .unwrap_or(Vec::new(e))
}

fn is_pegged(e: &Env, asset: &Asset) -> bool {
    e.storage().instance().has(&Key::Pegged(asset.clone()))
}

/// One unit of the base asset at `timestamp`.
fn unit_price(e: &Env, timestamp: u64) -> PriceData {
    PriceData {
        price: 10i128.pow(config(e).decimals),
        timestamp,
    }
}

fn register(e: &Env, asset: &Asset) {
    let mut list = assets(e);
    if list.contains(asset) {
        panic_with_error!(e, Error::AssetExists);
    }
    list.push_back(asset.clone());
    e.storage().instance().set(&Key::Assets, &list);
}

fn history(e: &Env, asset: &Asset) -> Vec<PriceData> {
    let key = Key::History(asset.clone());
    match e.storage().persistent().get::<_, Vec<PriceData>>(&key) {
        Some(h) => {
            e.storage()
                .persistent()
                .extend_ttl(&key, PERSISTENT_THRESHOLD, PERSISTENT_BUMP);
            h
        }
        None => {
            if !assets(e).contains(asset) {
                panic_with_error!(e, Error::UnknownAsset);
            }
            Vec::new(e)
        }
    }
}

fn store_record(e: &Env, asset: &Asset, nav: i128, timestamp: u64) {
    let mut h = history(e, asset);
    h.push_front(PriceData {
        price: nav,
        timestamp,
    });
    while h.len() > HISTORY {
        h.pop_back();
    }
    let key = Key::History(asset.clone());
    e.storage().persistent().set(&key, &h);
    e.storage()
        .persistent()
        .extend_ttl(&key, PERSISTENT_THRESHOLD, PERSISTENT_BUMP);
}

fn validate(e: &Env, c: &Config) {
    if c.max_age == 0
        || c.hard_max_age < c.max_age
        || c.max_change_bps == 0
        || c.max_change_bps as i128 > BPS
        || c.haircut_bps as i128 >= BPS
        || c.resolution == 0
        || c.decimals > 18
    {
        panic_with_error!(e, Error::InvalidConfig);
    }
}

fn require_admin(e: &Env) -> Config {
    let c = config(e);
    c.admin.require_auth();
    bump(e);
    c
}

/// Canonical bytes the issuer signs for a NAV report.
fn report_message(e: &Env, asset: &Asset, nav: i128, timestamp: u64) -> Bytes {
    (
        DOMAIN,
        e.current_contract_address(),
        asset.clone(),
        nav,
        timestamp,
    )
        .to_xdr(e)
}

#[contractimpl]
impl NavOracle {
    pub fn __constructor(e: Env, config: Config) {
        validate(&e, &config);
        e.storage().instance().set(&Key::Config, &config);
        e.storage().instance().set(&Key::Paused, &false);
        e.storage()
            .instance()
            .set(&Key::Assets, &Vec::<Asset>::new(&e));
    }

    // ---------------------------------------------------------------- admin

    /// Register a fund-token asset. Its first NAV must be pushed afterwards.
    pub fn add_asset(e: Env, asset: Asset) {
        require_admin(&e);
        register(&e, &asset);
    }

    /// Register an asset that is always worth exactly one unit of the base, such
    /// as the stablecoin a pool lends. A depeg is NOT detected: the admin has to
    /// pause the oracle.
    pub fn add_pegged_asset(e: Env, asset: Asset) {
        require_admin(&e);
        register(&e, &asset);
        e.storage().instance().set(&Key::Pegged(asset), &true);
    }

    pub fn set_paused(e: Env, paused: bool) {
        require_admin(&e);
        e.storage().instance().set(&Key::Paused, &paused);
        PausedSet { paused }.publish(&e);
    }

    pub fn set_issuer_key(e: Env, issuer_key: BytesN<32>) {
        let mut c = require_admin(&e);
        c.issuer_key = issuer_key.clone();
        e.storage().instance().set(&Key::Config, &c);
        IssuerKeySet { issuer_key }.publish(&e);
    }

    pub fn set_params(
        e: Env,
        max_age: u64,
        hard_max_age: u64,
        max_change_bps: u32,
        haircut_bps: u32,
    ) {
        let mut c = require_admin(&e);
        c.max_age = max_age;
        c.hard_max_age = hard_max_age;
        c.max_change_bps = max_change_bps;
        c.haircut_bps = haircut_bps;
        validate(&e, &c);
        e.storage().instance().set(&Key::Config, &c);
        ParamsSet {
            max_age,
            hard_max_age,
            max_change_bps,
            haircut_bps,
        }
        .publish(&e);
    }

    pub fn set_admin(e: Env, admin: Address) {
        let mut c = require_admin(&e);
        admin.require_auth();
        let previous = c.admin;
        c.admin = admin.clone();
        e.storage().instance().set(&Key::Config, &c);
        AdminSet { previous, admin }.publish(&e);
    }

    /// Admin override that bypasses signature and circuit breaker (for example
    /// after the breaker tripped on a genuine NAV move). Timestamp must still
    /// move forward and not lie in the future.
    pub fn force_nav(e: Env, asset: Asset, nav: i128, timestamp: u64) {
        require_admin(&e);
        if is_pegged(&e, &asset) {
            panic_with_error!(&e, Error::PeggedAsset);
        }
        if nav <= 0 {
            panic_with_error!(&e, Error::InvalidNav);
        }
        check_time(&e, &asset, timestamp);
        store_record(&e, &asset, nav, timestamp);
        NavForced {
            asset,
            nav,
            timestamp,
        }
        .publish(&e);
    }

    // --------------------------------------------------------------- relayer

    /// Permissionless: accept an issuer-signed NAV report.
    pub fn push_nav(e: Env, asset: Asset, nav: i128, timestamp: u64, signature: BytesN<64>) {
        bump(&e);
        let c = config(&e);
        if e.storage().instance().get(&Key::Paused).unwrap_or(false) {
            panic_with_error!(&e, Error::Paused);
        }
        if is_pegged(&e, &asset) {
            panic_with_error!(&e, Error::PeggedAsset);
        }
        if nav <= 0 {
            panic_with_error!(&e, Error::InvalidNav);
        }
        let h = history(&e, &asset);
        check_time(&e, &asset, timestamp);
        let msg = report_message(&e, &asset, nav, timestamp);
        e.crypto().ed25519_verify(&c.issuer_key, &msg, &signature);
        if let Some(last) = h.first() {
            let diff = (nav - last.price).abs();
            if diff * BPS > last.price * c.max_change_bps as i128 {
                panic_with_error!(&e, Error::CircuitBreaker);
            }
        }
        store_record(&e, &asset, nav, timestamp);
        NavPushed {
            asset,
            nav,
            timestamp,
        }
        .publish(&e);
    }

    /// Bytes the issuer must sign for `push_nav` (domain-separated, bound to
    /// this contract address). Exposed so signers and tests can cross-check.
    pub fn nav_message(e: Env, asset: Asset, nav: i128, timestamp: u64) -> Bytes {
        report_message(&e, &asset, nav, timestamp)
    }

    // ---------------------------------------------------------------- SEP-40

    pub fn base(e: Env) -> Asset {
        config(&e).base
    }

    pub fn assets(e: Env) -> Vec<Asset> {
        assets(&e)
    }

    pub fn decimals(e: Env) -> u32 {
        config(&e).decimals
    }

    pub fn resolution(e: Env) -> u32 {
        config(&e).resolution
    }

    /// Latest NAV record at or before `timestamp`.
    pub fn price(e: Env, asset: Asset, timestamp: u64) -> Option<PriceData> {
        if Self::is_paused(e.clone()) || !assets(&e).contains(&asset) {
            return None;
        }
        if is_pegged(&e, &asset) {
            return (timestamp <= e.ledger().timestamp()).then(|| unit_price(&e, timestamp));
        }
        history(&e, &asset)
            .iter()
            .find(|r| r.timestamp <= timestamp)
    }

    /// Up to `records` most recent NAV records (newest first).
    pub fn prices(e: Env, asset: Asset, records: u32) -> Option<Vec<PriceData>> {
        if Self::is_paused(e.clone()) || !assets(&e).contains(&asset) {
            return None;
        }
        if is_pegged(&e, &asset) {
            return Some(Vec::from_array(
                &e,
                [unit_price(&e, e.ledger().timestamp())],
            ));
        }
        let h = history(&e, &asset);
        if h.is_empty() {
            return None;
        }
        let mut out = Vec::new(&e);
        for r in h.iter().take(records as usize) {
            out.push_back(r);
        }
        Some(out)
    }

    /// Latest NAV. Fresh price as is; stale price within `hard_max_age` with a
    /// haircut; otherwise `None` (Blend then rejects actions that need a price).
    pub fn lastprice(e: Env, asset: Asset) -> Option<PriceData> {
        if Self::is_paused(e.clone()) || !assets(&e).contains(&asset) {
            return None;
        }
        if is_pegged(&e, &asset) {
            return Some(unit_price(&e, e.ledger().timestamp()));
        }
        let c = config(&e);
        let last = history(&e, &asset).first()?;
        let now = e.ledger().timestamp();
        let age = now.saturating_sub(last.timestamp);
        if age <= c.max_age {
            Some(last)
        } else if c.haircut_bps > 0 && age <= c.hard_max_age {
            Some(PriceData {
                price: last.price * (BPS - c.haircut_bps as i128) / BPS,
                timestamp: last.timestamp,
            })
        } else {
            None
        }
    }

    // ------------------------------------------------------------------ views

    pub fn is_paused(e: Env) -> bool {
        e.storage().instance().get(&Key::Paused).unwrap_or(false)
    }

    pub fn config(e: Env) -> Config {
        config(&e)
    }
}

fn check_time(e: &Env, asset: &Asset, timestamp: u64) {
    if let Some(last) = history(e, asset).first() {
        if timestamp <= last.timestamp {
            panic_with_error!(e, Error::StaleReport);
        }
    }
    if timestamp > e.ledger().timestamp() + MAX_FUTURE_SKEW {
        panic_with_error!(e, Error::FutureReport);
    }
}

#[cfg(test)]
mod test;
