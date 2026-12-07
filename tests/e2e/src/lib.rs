//! End-to-end scenarios against the **published Blend v2 contracts**.
//!
//! * Blend backstop, emitter, pool factory and pool run from the vendored WASM
//!   in `../blend-wasm`.
//! * The fund token is a real Stellar Asset Contract with `AUTH_REQUIRED` and
//!   `AUTH_REVOCABLE`, so every holder must be authorized by the issuer.
//! * `nav-oracle` is the pool oracle; `liquidator` fills the auctions.
//! * Only the issuer redemption desk is a mock (`mock-redeemer`).
//!
//! Run with `cargo test -p ballast-e2e`.
#![cfg(test)]
// The imported Blend bindings are generated code.
#![allow(clippy::too_many_arguments)]

extern crate std;

use ballast_interfaces::{request_type, Asset};
use ed25519_dalek::{Signer, SigningKey};
use liquidator::{Liquidator, LiquidatorClient};
use mock_redeemer::{MockRedeemer, MockRedeemerClient};
use nav_oracle::{Config, NavOracle, NavOracleClient};
use soroban_sdk::{
    testutils::{Address as _, IssuerFlags, Ledger, MockAuth, MockAuthInvoke},
    token::{StellarAssetClient, TokenClient},
    vec, Address, BytesN, Env, IntoVal, String, Symbol, Vec,
};

mod pool {
    soroban_sdk::contractimport!(file = "blend-wasm/pool.wasm");
}
mod pool_factory {
    soroban_sdk::contractimport!(file = "blend-wasm/pool_factory.wasm");
}
mod backstop {
    soroban_sdk::contractimport!(file = "blend-wasm/backstop.wasm");
}
mod emitter {
    soroban_sdk::contractimport!(file = "blend-wasm/emitter.wasm");
}
mod comet {
    soroban_sdk::contractimport!(file = "blend-wasm/comet.wasm");
}

const ONE: i128 = 10_000_000;
const START_TS: u64 = 1_700_000_000;

struct World {
    e: Env,
    admin: Address,
    key: SigningKey,
    fund: Address,
    usdc: Address,
    oracle: NavOracleClient<'static>,
    factory: pool_factory::Client<'static>,
    backstop: backstop::Client<'static>,
    pool: pool::Client<'static>,
    redeemer: MockRedeemerClient<'static>,
    liq: LiquidatorClient<'static>,
    keeper: Address,
    borrower: Address,
}

impl World {
    fn asset(&self) -> Asset {
        Asset::Stellar(self.fund.clone())
    }

    fn balance(&self, token: &Address, who: &Address) -> i128 {
        TokenClient::new(&self.e, token).balance(who)
    }

    fn authorize_holder(&self, who: &Address) {
        StellarAssetClient::new(&self.e, &self.fund).set_authorized(who, &true);
    }

    fn push_nav(&self, nav: i128) {
        // Move the clock so every report has a strictly newer timestamp.
        self.e.ledger().with_mut(|l| l.timestamp += 10);
        let ts = self.e.ledger().timestamp();
        let msg = self.oracle.nav_message(&self.asset(), &nav, &ts);
        let mut buf = std::vec![0u8; msg.len() as usize];
        msg.copy_into_slice(&mut buf);
        let sig = BytesN::from_array(&self.e, &self.key.sign(&buf).to_bytes());
        self.oracle.push_nav(&self.asset(), &nav, &ts, &sig);
    }

    fn request(&self, request_type: u32, address: &Address, amount: i128) -> pool::Request {
        pool::Request {
            request_type,
            address: address.clone(),
            amount,
        }
    }

    fn submit(&self, who: &Address, requests: Vec<pool::Request>) {
        self.pool.submit(who, who, who, &requests);
    }

    /// NAV falls 8% and the issuer redeems at the new value.
    fn shock(&self) {
        let nav = ONE * 92 / 100;
        self.push_nav(nav);
        self.redeemer.set_nav(&nav);
    }

    /// Blend only accepts a liquidation percentage that restores the borrower to
    /// a target health band, so search for the smallest accepted one.
    fn start_auction(&self) -> pool::AuctionData {
        for percent in 1..=100u32 {
            let res = self.pool.try_new_auction(
                &0,
                &self.borrower,
                &vec![&self.e, self.usdc.clone()],
                &vec![&self.e, self.fund.clone()],
                &percent,
            );
            if let Ok(Ok(auction)) = res {
                return auction;
            }
        }
        panic!("Blend rejected every liquidation percentage");
    }

    /// Move to `elapsed` ledgers after the auction start block.
    fn at_auction_age(&self, auction: &pool::AuctionData, elapsed: u32) {
        self.e
            .ledger()
            .with_mut(|l| l.sequence_number = auction.block + elapsed);
    }

    fn assert_liquidator_is_flat(&self) {
        assert_eq!(self.balance(&self.fund, &self.liq.address), 0);
        let p = self.pool.get_positions(&self.liq.address);
        assert_eq!(p.liabilities.len(), 0, "liquidator holds no debt");
        assert_eq!(p.collateral.len(), 0, "liquidator holds no collateral");
    }
}

fn reserve_config(c_factor: u32, l_factor: u32) -> pool::ReserveConfig {
    pool::ReserveConfig {
        index: 0,
        decimals: 7,
        c_factor,
        l_factor,
        util: 7_500_000,
        max_util: 9_500_000,
        r_base: 100_000,
        r_one: 500_000,
        r_two: 5_000_000,
        r_three: 15_000_000,
        reactivity: 20,
        supply_cap: 100_000_000 * ONE,
        enabled: true,
    }
}

/// Deploy a pool with the fund token and USDC as reserves and activate it.
fn deploy_pool(
    e: &Env,
    factory: &pool_factory::Client<'static>,
    backstop: &backstop::Client<'static>,
    admin: &Address,
    oracle: &Address,
    fund: &Address,
    usdc: &Address,
    salt: u8,
) -> pool::Client<'static> {
    let id = factory.deploy(
        admin,
        &String::from_str(e, "ballast"),
        &BytesN::from_array(e, &[salt; 32]),
        oracle,
        &1_000_000, // 10% backstop take rate
        &4,
        &ONE,
    );
    let client = pool::Client::new(e, &id);
    client.queue_set_reserve(fund, &reserve_config(9_000_000, 9_000_000));
    client.set_reserve(fund);
    client.queue_set_reserve(usdc, &reserve_config(9_000_000, 9_500_000));
    client.set_reserve(usdc);
    backstop.deposit(admin, &id, &(50_000 * ONE));
    client.set_status(&3);
    client.update_status();
    client
}

fn world() -> World {
    let e = Env::default();
    e.mock_all_auths();
    e.cost_estimate().budget().reset_unlimited();
    e.ledger().with_mut(|l| {
        l.timestamp = START_TS;
        l.sequence_number = 1_000;
        l.min_temp_entry_ttl = 1_000;
        l.min_persistent_entry_ttl = 1_000_000;
        l.max_entry_ttl = 3_000_000;
    });
    let admin = Address::generate(&e);
    let key = SigningKey::from_bytes(&[7u8; 32]);

    // Tokens. The fund token requires issuer authorization.
    let blnd = e
        .register_stellar_asset_contract_v2(admin.clone())
        .address();
    let usdc = e
        .register_stellar_asset_contract_v2(admin.clone())
        .address();
    let fund_sac = e.register_stellar_asset_contract_v2(Address::generate(&e));
    fund_sac.issuer().set_flag(IssuerFlags::RequiredFlag);
    fund_sac.issuer().set_flag(IssuerFlags::RevocableFlag);
    let fund = fund_sac.address();

    // Blend protocol, following blend-contract-sdk's BlendFixture.
    let blnd_admin = StellarAssetClient::new(&e, &blnd);
    let usdc_admin = StellarAssetClient::new(&e, &usdc);
    blnd_admin.mint(&admin, &(1_000 * ONE * 2_001));
    usdc_admin.mint(&admin, &(25 * ONE * 2_001));
    let emitter_id = e.register(emitter::WASM, ());
    let backstop_id = Address::generate(&e);
    let factory_id = Address::generate(&e);
    let comet_id = e.register(comet::WASM, ());
    let lp = comet::Client::new(&e, &comet_id);
    lp.init(
        &admin,
        &vec![&e, blnd.clone(), usdc.clone()],
        &vec![&e, 8_000_000, 2_000_000],
        &vec![&e, 1_000 * ONE, 25 * ONE],
        &30_000,
    );
    lp.join_pool(
        &(199_900 * ONE),
        &vec![&e, 1_000 * ONE * 2_000, 25 * ONE * 2_000],
        &admin,
    );
    blnd_admin.set_admin(&emitter_id);
    emitter::Client::new(&e, &emitter_id).initialize(&blnd, &backstop_id, &comet_id);
    e.register_at(
        &backstop_id,
        backstop::WASM,
        (
            comet_id,
            emitter_id,
            blnd.clone(),
            usdc.clone(),
            factory_id.clone(),
            Vec::<(Address, i128)>::new(&e),
        ),
    );
    let pool_hash = e.deployer().upload_contract_wasm(pool::WASM);
    e.register_at(
        &factory_id,
        pool_factory::WASM,
        (pool_factory::PoolInitMeta {
            backstop: backstop_id.clone(),
            blnd_id: blnd,
            pool_hash,
        },),
    );
    let factory = pool_factory::Client::new(&e, &factory_id);
    let backstop = backstop::Client::new(&e, &backstop_id);

    // Ballast oracle: NAV for the fund, USDC pegged to the USD base.
    let oracle_id = e.register(
        NavOracle,
        (Config {
            admin: admin.clone(),
            issuer_key: BytesN::from_array(&e, key.verifying_key().as_bytes()),
            base: Asset::Other(Symbol::new(&e, "USD")),
            decimals: 7,
            resolution: 86_400,
            max_age: 72_000,
            hard_max_age: 86_400,
            max_change_bps: 1_000,
            haircut_bps: 100,
        },),
    );
    let oracle = NavOracleClient::new(&e, &oracle_id);
    oracle.add_asset(&Asset::Stellar(fund.clone()));
    oracle.add_pegged_asset(&Asset::Stellar(usdc.clone()));

    let pool = deploy_pool(&e, &factory, &backstop, &admin, &oracle_id, &fund, &usdc, 1);

    // Issuer redemption desk and the liquidator.
    let redeemer_id = e.register(MockRedeemer, (&admin, &fund, &usdc, ONE, 0u32));
    let redeemer = MockRedeemerClient::new(&e, &redeemer_id);
    let liq_id = e.register(Liquidator, (&admin, &pool.address, &usdc));
    let liq = LiquidatorClient::new(&e, &liq_id);
    let keeper = Address::generate(&e);
    liq.set_keeper(&keeper, &true);
    liq.set_redeemer(&fund, &redeemer_id);

    let borrower = Address::generate(&e);
    let w = World {
        e: e.clone(),
        admin: admin.clone(),
        key,
        fund,
        usdc,
        oracle,
        factory,
        backstop,
        pool,
        redeemer,
        liq,
        keeper,
        borrower,
    };

    // The issuer allowlists the pool, liquidator, redeemer and borrower.
    for holder in [&w.pool.address, &liq_id, &redeemer_id, &w.borrower] {
        w.authorize_holder(holder);
    }
    StellarAssetClient::new(&e, &w.fund).mint(&w.borrower, &(1_000 * ONE));
    let usdc_admin = StellarAssetClient::new(&e, &w.usdc);
    let lender = Address::generate(&e);
    usdc_admin.mint(&lender, &(10_000 * ONE));
    usdc_admin.mint(&liq_id, &(2_000 * ONE));
    usdc_admin.mint(&redeemer_id, &(5_000 * ONE));

    w.push_nav(ONE);
    w.submit(
        &lender,
        vec![&e, w.request(request_type::SUPPLY, &w.usdc, 10_000 * ONE)],
    );
    // 1000 FUND collateral, 800 USDC borrowed: HF = 900 / (800 / 0.95) = 1.07.
    w.submit(
        &w.borrower,
        vec![
            &e,
            w.request(request_type::SUPPLY_COLLATERAL, &w.fund, 1_000 * ONE),
            w.request(request_type::BORROW, &w.usdc, 800 * ONE),
        ],
    );
    w
}

fn contract_error(code: u32) -> soroban_sdk::Error {
    soroban_sdk::Error::from_contract_error(code)
}

#[test]
fn blend_pool_is_active_and_holds_the_permissioned_fund_token() {
    let w = world();
    assert_eq!(w.pool.update_status(), 1);
    assert_eq!(w.balance(&w.fund, &w.pool.address), 1_000 * ONE);
    assert_eq!(w.balance(&w.usdc, &w.borrower), 800 * ONE);
}

#[test]
fn pool_cannot_take_the_fund_token_until_the_issuer_authorizes_it() {
    let w = world();
    let other = deploy_pool(
        &w.e,
        &w.factory,
        &w.backstop,
        &w.admin,
        &w.oracle.address,
        &w.fund,
        &w.usdc,
        2,
    );
    let holder = Address::generate(&w.e);
    w.authorize_holder(&holder);
    StellarAssetClient::new(&w.e, &w.fund).mint(&holder, &(10 * ONE));
    let supply = vec![
        &w.e,
        w.request(request_type::SUPPLY_COLLATERAL, &w.fund, 10 * ONE),
    ];
    assert!(other
        .try_submit(&holder, &holder, &holder, &supply)
        .is_err());
    w.authorize_holder(&other.address);
    other.submit(&holder, &holder, &holder, &supply);
    assert_eq!(w.balance(&w.fund, &other.address), 10 * ONE);
}

#[test]
fn healthy_position_cannot_be_auctioned() {
    let w = world();
    let res = w.pool.try_new_auction(
        &0,
        &w.borrower,
        &vec![&w.e, w.usdc.clone()],
        &vec![&w.e, w.fund.clone()],
        &50,
    );
    assert!(res.is_err());
}

#[test]
fn nav_drop_is_liquidated_through_redemption() {
    let w = world();
    w.shock();
    let auction = w.start_auction();
    w.at_auction_age(&auction, 200); // full lot, full bid

    let before = w.balance(&w.usdc, &w.liq.address);
    let profit = w.liq.liquidate(&w.keeper, &w.borrower, &100, &1);

    assert!(profit > 0);
    assert_eq!(w.balance(&w.usdc, &w.liq.address), before + profit);
    w.assert_liquidator_is_flat();
    assert!(w.pool.try_get_auction(&0, &w.borrower).is_err());
}

#[test]
fn liquidate_needs_only_the_keeper_signature() {
    let w = world();
    w.shock();
    let auction = w.start_auction();
    w.at_auction_age(&auction, 200);

    // Replace mock_all_auths with a single explicit authorization.
    let args = (w.keeper.clone(), w.borrower.clone(), 100u32, 1i128).into_val(&w.e);
    let profit = w
        .liq
        .mock_auths(&[MockAuth {
            address: &w.keeper,
            invoke: &MockAuthInvoke {
                contract: &w.liq.address,
                fn_name: "liquidate",
                args,
                sub_invokes: &[],
            },
        }])
        .liquidate(&w.keeper, &w.borrower, &100, &1);
    assert!(profit > 0);
}

#[test]
fn partial_fills_can_be_repeated() {
    let w = world();
    w.shock();
    let auction = w.start_auction();
    w.at_auction_age(&auction, 200);
    assert!(w.liq.liquidate(&w.keeper, &w.borrower, &50, &1) > 0);
    assert!(w.liq.liquidate(&w.keeper, &w.borrower, &100, &1) > 0);
    w.assert_liquidator_is_flat();
}

#[test]
fn premature_fill_reverts_without_losing_capital() {
    let w = world();
    w.shock();
    let auction = w.start_auction();
    w.at_auction_age(&auction, 20); // 10% of the lot for the whole bid
    let before = w.balance(&w.usdc, &w.liq.address);
    let res = w.liq.try_liquidate(&w.keeper, &w.borrower, &100, &0);
    assert!(res.is_err());
    assert_eq!(w.balance(&w.usdc, &w.liq.address), before);
    assert!(w.pool.try_get_auction(&0, &w.borrower).is_ok());
    w.assert_liquidator_is_flat();
}

#[test]
fn unmet_min_profit_reverts() {
    let w = world();
    w.shock();
    let auction = w.start_auction();
    w.at_auction_age(&auction, 200);
    let res = w
        .liq
        .try_liquidate(&w.keeper, &w.borrower, &100, &(1_000 * ONE));
    assert_eq!(res.err(), Some(Ok(contract_error(4))));
}

#[test]
fn closed_redemption_reverts_the_whole_fill() {
    let w = world();
    w.shock();
    let auction = w.start_auction();
    w.at_auction_age(&auction, 200);
    w.redeemer.set_open(&false);
    let before = w.balance(&w.usdc, &w.liq.address);
    assert!(w
        .liq
        .try_liquidate(&w.keeper, &w.borrower, &100, &0)
        .is_err());
    assert_eq!(w.balance(&w.usdc, &w.liq.address), before);
    w.assert_liquidator_is_flat();
    w.redeemer.set_open(&true);
    assert!(w.liq.liquidate(&w.keeper, &w.borrower, &100, &1) > 0);
}

#[test]
fn too_little_working_capital_reverts() {
    let w = world();
    w.shock();
    let auction = w.start_auction();
    w.at_auction_age(&auction, 200);
    let balance = w.balance(&w.usdc, &w.liq.address);
    w.liq.withdraw(&w.usdc, &w.admin, &(balance - ONE));
    assert!(w
        .liq
        .try_liquidate(&w.keeper, &w.borrower, &100, &0)
        .is_err());
    w.assert_liquidator_is_flat();
}

#[test]
fn fully_decayed_auction_is_filled_without_repaying() {
    let w = world();
    w.shock();
    let auction = w.start_auction();
    w.at_auction_age(&auction, 400); // bid has decayed to zero
    let before = w.balance(&w.usdc, &w.liq.address);
    let profit = w.liq.liquidate(&w.keeper, &w.borrower, &100, &1);
    assert!(profit > 0);
    assert_eq!(w.balance(&w.usdc, &w.liq.address), before + profit);
    w.assert_liquidator_is_flat();
}

#[test]
fn unlisted_keeper_and_negative_min_profit_are_rejected() {
    let w = world();
    w.shock();
    let auction = w.start_auction();
    w.at_auction_age(&auction, 200);
    let stranger = Address::generate(&w.e);
    let res = w.liq.try_liquidate(&stranger, &w.borrower, &100, &0);
    assert_eq!(res.err(), Some(Ok(contract_error(1))));
    let res = w.liq.try_liquidate(&w.keeper, &w.borrower, &100, &-1);
    assert_eq!(res.err(), Some(Ok(contract_error(6))));
}

#[test]
fn missing_redeemer_route_is_rejected() {
    let w = world();
    let other =
        w.e.register(Liquidator, (&w.admin, &w.pool.address, &w.usdc));
    let other = LiquidatorClient::new(&w.e, &other);
    other.set_keeper(&w.keeper, &true);
    StellarAssetClient::new(&w.e, &w.usdc).mint(&other.address, &(2_000 * ONE));
    w.shock();
    let auction = w.start_auction();
    w.at_auction_age(&auction, 200);
    let res = other.try_liquidate(&w.keeper, &w.borrower, &100, &0);
    assert_eq!(res.err(), Some(Ok(contract_error(3))));
}

#[test]
fn blend_rejects_nav_older_than_a_day_even_if_the_oracle_would_serve_it() {
    let w = world();
    w.oracle.set_params(&72_000, &(3 * 86_400), &1_000, &100);
    w.e.ledger().with_mut(|l| l.timestamp += 25 * 3_600);
    assert!(w.oracle.lastprice(&w.asset()).is_some());
    let borrow = vec![&w.e, w.request(request_type::BORROW, &w.usdc, ONE)];
    assert!(w
        .pool
        .try_submit(&w.borrower, &w.borrower, &w.borrower, &borrow)
        .is_err());
}

#[test]
fn paused_oracle_stops_new_borrowing() {
    let w = world();
    w.oracle.set_paused(&true);
    let borrow = vec![&w.e, w.request(request_type::BORROW, &w.usdc, ONE)];
    assert!(w
        .pool
        .try_submit(&w.borrower, &w.borrower, &w.borrower, &borrow)
        .is_err());
}
