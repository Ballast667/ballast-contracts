//! Redemption-aware liquidator for Blend v2 user-liquidation auctions.
//!
//! One atomic transaction: fill the auction (taking over the debt and the
//! fund-token collateral), repay the debt from the contract's working capital,
//! withdraw the collateral, redeem it with the issuer through a configured
//! redeemer, and require at least `min_profit` of the debt asset to have come
//! back. If any step fails, or the redemption does not cover the repayment plus
//! `min_profit`, the whole transaction reverts, so a successful call never
//! leaves the contract with debt or unredeemed fund shares from that fill.
//!
//! NOT AUDITED. Testnet only.
#![no_std]

use ballast_interfaces::{
    request_type, PoolClient, RedeemerClient, Request, AUCTION_TYPE_USER_LIQUIDATION,
    AUCTION_ZERO_BID_LEDGERS,
};
use soroban_sdk::{
    contract, contracterror, contractevent, contractimpl, contracttype, panic_with_error, token,
    vec, Address, Env, Vec,
};

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum Error {
    NotKeeper = 1,
    UnsupportedAuction = 2,
    NoRedeemer = 3,
    Unprofitable = 4,
    InvalidPercent = 5,
    InvalidAmount = 6,
    NoWorkingCapital = 7,
}

#[contracttype]
#[derive(Clone)]
pub struct Config {
    pub admin: Address,
    pub pool: Address,
    /// Asset the auction bid is paid in and profit is measured in.
    pub debt_asset: Address,
}

#[contracttype]
enum Key {
    Config,
    Keeper(Address),
    Redeemer(Address),
}

#[contractevent(topics = ["liquidated"])]
pub struct Liquidated {
    #[topic]
    pub user: Address,
    pub percent: u32,
    pub profit: i128,
}

#[contractevent(topics = ["keeper"])]
pub struct KeeperSet {
    #[topic]
    pub keeper: Address,
    pub allowed: bool,
}

#[contractevent(topics = ["redeemer"])]
pub struct RedeemerSet {
    #[topic]
    pub asset: Address,
    pub redeemer: Address,
}

#[contract]
pub struct Liquidator;

const DAY_LEDGERS: u32 = 17_280;
/// "Everything" for Blend withdraw requests: the pool clamps the amount to the
/// position, and this value cannot overflow its bToken conversion.
const WITHDRAW_ALL: i128 = i64::MAX as i128;

fn config(e: &Env) -> Config {
    e.storage()
        .instance()
        .extend_ttl(DAY_LEDGERS, 30 * DAY_LEDGERS);
    e.storage().instance().get(&Key::Config).unwrap()
}

fn require_admin(e: &Env) -> Config {
    let c = config(e);
    c.admin.require_auth();
    c
}

#[contractimpl]
impl Liquidator {
    pub fn __constructor(e: Env, admin: Address, pool: Address, debt_asset: Address) {
        e.storage().instance().set(
            &Key::Config,
            &Config {
                admin,
                pool,
                debt_asset,
            },
        );
    }

    pub fn set_keeper(e: Env, keeper: Address, allowed: bool) {
        require_admin(&e);
        e.storage()
            .instance()
            .set(&Key::Keeper(keeper.clone()), &allowed);
        KeeperSet { keeper, allowed }.publish(&e);
    }

    /// Route redemption of `asset` (a fund token) through `redeemer`.
    pub fn set_redeemer(e: Env, asset: Address, redeemer: Address) {
        require_admin(&e);
        e.storage()
            .instance()
            .set(&Key::Redeemer(asset.clone()), &redeemer);
        RedeemerSet { asset, redeemer }.publish(&e);
    }

    /// Move working capital or profit out of the contract.
    pub fn withdraw(e: Env, token: Address, to: Address, amount: i128) {
        require_admin(&e);
        if amount <= 0 {
            panic_with_error!(&e, Error::InvalidAmount);
        }
        token::TokenClient::new(&e, &token).transfer(&e.current_contract_address(), &to, &amount);
    }

    pub fn config(e: Env) -> Config {
        config(&e)
    }

    pub fn redeemer_of(e: Env, asset: Address) -> Option<Address> {
        e.storage().instance().get(&Key::Redeemer(asset))
    }

    /// Fill `percent` (1..=100) of what is left of `user`'s liquidation auction,
    /// redeem the collateral and return the profit in the debt asset.
    ///
    /// `min_profit` must not be negative: a keeper can never make the contract
    /// accept a loss. The repayment is limited to the contract's debt-asset
    /// balance; the pool only pulls the debt actually taken over.
    pub fn liquidate(
        e: Env,
        keeper: Address,
        user: Address,
        percent: u32,
        min_profit: i128,
    ) -> i128 {
        keeper.require_auth();
        let c = config(&e);
        let allowed: bool = e
            .storage()
            .instance()
            .get(&Key::Keeper(keeper))
            .unwrap_or(false);
        if !allowed {
            panic_with_error!(&e, Error::NotKeeper);
        }
        if percent == 0 || percent > 100 {
            panic_with_error!(&e, Error::InvalidPercent);
        }
        if min_profit < 0 {
            panic_with_error!(&e, Error::InvalidAmount);
        }
        let me = e.current_contract_address();
        let pool = PoolClient::new(&e, &c.pool);
        let auction = pool.get_auction(&AUCTION_TYPE_USER_LIQUIDATION, &user);

        if auction.bid.len() != 1 || !auction.bid.contains_key(c.debt_asset.clone()) {
            panic_with_error!(&e, Error::UnsupportedAuction);
        }

        let debt = token::TokenClient::new(&e, &c.debt_asset);
        let debt_before = debt.balance(&me);

        let mut requests: Vec<Request> = vec![
            &e,
            Request {
                request_type: request_type::FILL_USER_LIQUIDATION_AUCTION,
                address: user.clone(),
                amount: percent as i128,
            },
        ];
        // The auction bid is in dTokens, so the exact repayment is only known to
        // the pool. Offer the whole balance; Blend refunds what it does not need.
        // After AUCTION_ZERO_BID_LEDGERS no debt is transferred and a repay
        // request would be rejected.
        if e.ledger().sequence() < auction.block.saturating_add(AUCTION_ZERO_BID_LEDGERS) {
            if debt_before <= 0 {
                panic_with_error!(&e, Error::NoWorkingCapital);
            }
            requests.push_back(Request {
                request_type: request_type::REPAY,
                address: c.debt_asset.clone(),
                amount: debt_before,
            });
        }

        // (asset, balance before the fill) for every fund token that must be redeemed.
        let mut to_redeem: Vec<(Address, i128)> = Vec::new(&e);
        for asset in auction.lot.keys() {
            if asset != c.debt_asset {
                if !e.storage().instance().has(&Key::Redeemer(asset.clone())) {
                    panic_with_error!(&e, Error::NoRedeemer);
                }
                let before = token::TokenClient::new(&e, &asset).balance(&me);
                to_redeem.push_back((asset.clone(), before));
            }
            requests.push_back(Request {
                request_type: request_type::WITHDRAW_COLLATERAL,
                address: asset,
                amount: WITHDRAW_ALL,
            });
        }

        let ledger = e.ledger().sequence();
        debt.approve(&me, &c.pool, &debt_before, &ledger);
        pool.submit_with_allowance(&me, &me, &me, &requests);
        debt.approve(&me, &c.pool, &0, &ledger);

        // Redeem only what this call received.
        for (asset, before) in to_redeem.iter() {
            let t = token::TokenClient::new(&e, &asset);
            let shares = t.balance(&me) - before;
            if shares > 0 {
                let redeemer: Address = e.storage().instance().get(&Key::Redeemer(asset)).unwrap();
                t.approve(&me, &redeemer, &shares, &ledger);
                RedeemerClient::new(&e, &redeemer).redeem(&me, &shares, &0);
            }
        }

        let profit = debt.balance(&me) - debt_before;
        if profit < min_profit {
            panic_with_error!(&e, Error::Unprofitable);
        }
        Liquidated {
            user,
            percent,
            profit,
        }
        .publish(&e);
        profit
    }
}

#[cfg(test)]
mod test {
    use super::*;
    use soroban_sdk::{
        map,
        testutils::{Address as _, Events},
        IntoVal, Map, Symbol, Val,
    };

    #[test]
    fn admin_changes_emit_events() {
        let e = Env::default();
        e.mock_all_auths();
        let admin = Address::generate(&e);
        let pool = Address::generate(&e);
        let debt_asset = Address::generate(&e);
        let id = e.register(Liquidator, (admin, pool, debt_asset));
        let client = LiquidatorClient::new(&e, &id);

        let keeper = Address::generate(&e);
        client.set_keeper(&keeper, &true);
        let data: Map<Symbol, Val> = map![&e, (Symbol::new(&e, "allowed"), true.into_val(&e))];
        assert_eq!(
            e.events().all(),
            vec![
                &e,
                (
                    id.clone(),
                    vec![
                        &e,
                        Symbol::new(&e, "keeper").into_val(&e),
                        keeper.into_val(&e),
                    ],
                    data.into_val(&e),
                )
            ]
        );

        let asset = Address::generate(&e);
        let redeemer = Address::generate(&e);
        client.set_redeemer(&asset, &redeemer);
        let data: Map<Symbol, Val> = map![&e, (Symbol::new(&e, "redeemer"), redeemer.into_val(&e))];
        assert_eq!(
            e.events().all(),
            vec![
                &e,
                (
                    id,
                    vec![
                        &e,
                        Symbol::new(&e, "redeemer").into_val(&e),
                        asset.into_val(&e),
                    ],
                    data.into_val(&e),
                )
            ]
        );
    }
}
