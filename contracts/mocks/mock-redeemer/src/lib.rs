//! Mock issuer redemption contract: burns fund shares and pays the underlying
//! asset at the issuer NAV, instantly. Can be closed to simulate gated or
//! halted redemptions. TEST ONLY.
#![no_std]

use soroban_sdk::{
    contract, contracterror, contractimpl, contracttype, panic_with_error, token, Address, Env,
};

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum Error {
    RedemptionClosed = 1,
    BelowMinOut = 2,
    InvalidAmount = 3,
}

#[contracttype]
#[derive(Clone)]
struct State {
    admin: Address,
    share: Address,
    underlying: Address,
    /// Issuer NAV with 7 decimals (1.0000000 = 10_000_000).
    nav: i128,
    fee_bps: u32,
    open: bool,
}

const NAV_SCALE: i128 = 10_000_000;

#[contract]
pub struct MockRedeemer;

fn state(e: &Env) -> State {
    e.storage().instance().get(&1u32).unwrap()
}

#[contractimpl]
impl MockRedeemer {
    pub fn __constructor(
        e: Env,
        admin: Address,
        share: Address,
        underlying: Address,
        nav: i128,
        fee_bps: u32,
    ) {
        e.storage().instance().set(
            &1u32,
            &State {
                admin,
                share,
                underlying,
                nav,
                fee_bps,
                open: true,
            },
        );
    }

    pub fn set_nav(e: Env, nav: i128) {
        let mut s = state(&e);
        s.admin.require_auth();
        s.nav = nav;
        e.storage().instance().set(&1u32, &s);
    }

    pub fn set_open(e: Env, open: bool) {
        let mut s = state(&e);
        s.admin.require_auth();
        s.open = open;
        e.storage().instance().set(&1u32, &s);
    }

    pub fn quote(e: Env, shares: i128) -> i128 {
        let s = state(&e);
        shares * s.nav / NAV_SCALE * (10_000 - s.fee_bps as i128) / 10_000
    }

    /// Redeem `shares` held by `from` (who must have approved this contract).
    pub fn redeem(e: Env, from: Address, shares: i128, min_out: i128) -> i128 {
        from.require_auth();
        let s = state(&e);
        if !s.open {
            panic_with_error!(&e, Error::RedemptionClosed);
        }
        if shares <= 0 {
            panic_with_error!(&e, Error::InvalidAmount);
        }
        let out = Self::quote(e.clone(), shares);
        if out < min_out {
            panic_with_error!(&e, Error::BelowMinOut);
        }
        let me = e.current_contract_address();
        let share = token::TokenClient::new(&e, &s.share);
        share.transfer_from(&me, &from, &me, &shares);
        share.burn(&me, &shares);
        token::TokenClient::new(&e, &s.underlying).transfer(&me, &from, &out);
        out
    }
}
