extern crate std;

use super::*;
use ed25519_dalek::{Signer, SigningKey};
use soroban_sdk::{
    testutils::{Address as _, Ledger},
    Env,
};

pub struct Fixture {
    pub e: Env,
    pub client: NavOracleClient<'static>,
    pub asset: Asset,
    pub key: SigningKey,
}

impl Fixture {
    pub fn sign(&self, nav: i128, ts: u64) -> BytesN<64> {
        let msg = self.client.nav_message(&self.asset, &nav, &ts);
        let mut buf = std::vec![0u8; msg.len() as usize];
        msg.copy_into_slice(&mut buf);
        BytesN::from_array(&self.e, &self.key.sign(&buf).to_bytes())
    }

    pub fn push(&self, nav: i128, ts: u64) {
        self.client
            .push_nav(&self.asset, &nav, &ts, &self.sign(nav, ts));
    }
}

pub fn setup() -> Fixture {
    let e = Env::default();
    e.mock_all_auths();
    e.ledger().with_mut(|l| l.timestamp = 1_000_000);
    let key = SigningKey::from_bytes(&[7u8; 32]);
    let admin = Address::generate(&e);
    let cfg = Config {
        admin,
        issuer_key: BytesN::from_array(&e, key.verifying_key().as_bytes()),
        base: Asset::Other(Symbol::new(&e, "USD")),
        decimals: 7,
        resolution: 86_400,
        max_age: 86_400,
        hard_max_age: 3 * 86_400,
        max_change_bps: 200,
        haircut_bps: 100,
    };
    let id = e.register(NavOracle, (cfg,));
    let client = NavOracleClient::new(&e, &id);
    let asset = Asset::Stellar(Address::generate(&e));
    client.add_asset(&asset);
    Fixture {
        e,
        client,
        asset,
        key,
    }
}

const ONE: i128 = 10_000_000;

#[test]
fn sep40_metadata() {
    let f = setup();
    assert_eq!(f.client.decimals(), 7);
    assert_eq!(f.client.resolution(), 86_400);
    assert_eq!(f.client.base(), Asset::Other(Symbol::new(&f.e, "USD")));
    assert_eq!(f.client.assets().len(), 1);
}

#[test]
fn no_price_before_first_push() {
    let f = setup();
    assert_eq!(f.client.lastprice(&f.asset), None);
    assert_eq!(f.client.prices(&f.asset, &3), None);
}

#[test]
fn signed_push_is_served() {
    let f = setup();
    f.push(ONE + 5_000, 999_000);
    let p = f.client.lastprice(&f.asset).unwrap();
    assert_eq!(
        p,
        PriceData {
            price: ONE + 5_000,
            timestamp: 999_000
        }
    );
    assert_eq!(
        f.client.price(&f.asset, &999_500).unwrap().price,
        ONE + 5_000
    );
    assert_eq!(f.client.price(&f.asset, &998_000), None);
}

#[test]
fn history_is_newest_first_and_bounded() {
    let f = setup();
    for i in 0..30u64 {
        f.push(ONE + i as i128, 900_000 + i * 100);
    }
    let all = f.client.prices(&f.asset, &100).unwrap();
    assert_eq!(all.len(), HISTORY);
    assert_eq!(all.get(0).unwrap().price, ONE + 29);
    let two = f.client.prices(&f.asset, &2).unwrap();
    assert_eq!(two.len(), 2);
}

#[test]
#[should_panic]
fn rejects_signature_from_wrong_key() {
    let f = setup();
    let other = SigningKey::from_bytes(&[9u8; 32]);
    let msg = f.client.nav_message(&f.asset, &ONE, &999_000);
    let mut buf = std::vec![0u8; msg.len() as usize];
    msg.copy_into_slice(&mut buf);
    let sig = BytesN::from_array(&f.e, &other.sign(&buf).to_bytes());
    f.client.push_nav(&f.asset, &ONE, &999_000, &sig);
}

#[test]
#[should_panic]
fn rejects_tampered_nav() {
    let f = setup();
    let sig = f.sign(ONE, 999_000);
    f.client.push_nav(&f.asset, &(ONE + 1), &999_000, &sig);
}

#[test]
#[should_panic(expected = "Error(Contract, #5)")]
fn rejects_replayed_or_older_timestamp() {
    let f = setup();
    f.push(ONE, 999_000);
    f.push(ONE, 999_000);
}

#[test]
#[should_panic(expected = "Error(Contract, #6)")]
fn rejects_future_report() {
    let f = setup();
    f.push(ONE, 1_000_000 + 61);
}

#[test]
#[should_panic(expected = "Error(Contract, #4)")]
fn rejects_non_positive_nav() {
    let f = setup();
    let sig = f.sign(0, 999_000);
    f.client.push_nav(&f.asset, &0, &999_000, &sig);
}

#[test]
fn circuit_breaker_allows_move_within_bound() {
    let f = setup();
    f.push(ONE, 999_000);
    f.push(ONE * 102 / 100, 999_100); // exactly +2.00%
    assert_eq!(f.client.lastprice(&f.asset).unwrap().price, ONE * 102 / 100);
}

#[test]
#[should_panic(expected = "Error(Contract, #7)")]
fn circuit_breaker_trips_on_large_move() {
    let f = setup();
    f.push(ONE, 999_000);
    f.push(ONE * 97 / 100, 999_100); // -3%
}

#[test]
fn admin_can_force_nav_after_breaker() {
    let f = setup();
    f.push(ONE, 999_000);
    f.client.force_nav(&f.asset, &(ONE * 90 / 100), &999_100);
    assert_eq!(f.client.lastprice(&f.asset).unwrap().price, ONE * 90 / 100);
}

#[test]
fn stale_price_gets_haircut_then_disappears() {
    let f = setup();
    f.push(ONE, 999_000);
    // fresh
    assert_eq!(f.client.lastprice(&f.asset).unwrap().price, ONE);
    // stale (> 1 day), within hard max age: 1% haircut
    f.e.ledger()
        .with_mut(|l| l.timestamp = 999_000 + 86_400 + 1);
    assert_eq!(f.client.lastprice(&f.asset).unwrap().price, ONE * 99 / 100);
    // beyond hard max age: withheld
    f.e.ledger()
        .with_mut(|l| l.timestamp = 999_000 + 3 * 86_400 + 1);
    assert_eq!(f.client.lastprice(&f.asset), None);
}

#[test]
fn stale_price_withheld_when_haircut_disabled() {
    let f = setup();
    f.client.set_params(&86_400, &(3 * 86_400), &200, &0);
    f.push(ONE, 999_000);
    f.e.ledger()
        .with_mut(|l| l.timestamp = 999_000 + 86_400 + 1);
    assert_eq!(f.client.lastprice(&f.asset), None);
}

#[test]
fn pause_hides_prices_and_blocks_pushes() {
    let f = setup();
    f.push(ONE, 999_000);
    f.client.set_paused(&true);
    assert_eq!(f.client.lastprice(&f.asset), None);
    assert!(f
        .client
        .try_push_nav(&f.asset, &ONE, &999_100, &f.sign(ONE, 999_100))
        .is_err());
    f.client.set_paused(&false);
    assert!(f.client.lastprice(&f.asset).is_some());
}

#[test]
fn unknown_asset_has_no_price() {
    let f = setup();
    let other = Asset::Stellar(Address::generate(&f.e));
    assert_eq!(f.client.lastprice(&other), None);
}

#[test]
#[should_panic(expected = "Error(Contract, #9)")]
fn duplicate_asset_rejected() {
    let f = setup();
    f.client.add_asset(&f.asset);
}

#[test]
#[should_panic(expected = "Error(Contract, #8)")]
fn invalid_params_rejected() {
    let f = setup();
    f.client.set_params(&100, &50, &200, &0);
}

#[test]
fn message_is_bound_to_contract_and_fields() {
    let f = setup();
    let m1 = f.client.nav_message(&f.asset, &ONE, &1);
    let m2 = f.client.nav_message(&f.asset, &ONE, &2);
    let m3 = f.client.nav_message(&f.asset, &(ONE + 1), &1);
    assert_ne!(m1, m2);
    assert_ne!(m1, m3);
}

#[test]
fn pegged_asset_is_always_one_base_unit() {
    let f = setup();
    let usdc = Asset::Stellar(Address::generate(&f.e));
    f.client.add_pegged_asset(&usdc);
    assert_eq!(f.client.assets().len(), 2);
    let expected = PriceData {
        price: ONE,
        timestamp: 1_000_000,
    };
    assert_eq!(f.client.lastprice(&usdc), Some(expected.clone()));
    assert_eq!(f.client.prices(&usdc, &5).unwrap().len(), 1);
    assert_eq!(f.client.price(&usdc, &1_000_000), Some(expected));
    assert_eq!(f.client.price(&usdc, &1_000_001), None);
    f.client.set_paused(&true);
    assert_eq!(f.client.lastprice(&usdc), None);
}

#[test]
#[should_panic(expected = "Error(Contract, #1)")]
fn pegged_asset_cannot_be_overwritten() {
    let f = setup();
    let usdc = Asset::Stellar(Address::generate(&f.e));
    f.client.add_pegged_asset(&usdc);
    f.client.force_nav(&usdc, &(ONE / 2), &999_000);
}

#[test]
fn admin_functions_require_the_admin_signature() {
    let f = setup();
    f.e.set_auths(&[]);
    assert!(f.client.try_set_paused(&true).is_err());
    assert!(f.client.try_force_nav(&f.asset, &ONE, &999_000).is_err());
    assert!(f
        .client
        .try_add_asset(&Asset::Stellar(Address::generate(&f.e)))
        .is_err());
    // The relayer path needs no account authorization, only the issuer signature.
    f.push(ONE, 999_000);
}

/// Golden vector shared with `ballast-sdk` (test/relayer.test.ts): the SDK must
/// build byte-identical messages off chain.
#[test]
fn nav_message_golden_vector() {
    let e = Env::default();
    let id = Address::from_str(&e, GOLDEN_ORACLE);
    let admin = Address::generate(&e);
    let key = SigningKey::from_bytes(&[7u8; 32]);
    e.register_at(
        &id,
        NavOracle,
        (Config {
            admin,
            issuer_key: BytesN::from_array(&e, key.verifying_key().as_bytes()),
            base: Asset::Other(Symbol::new(&e, "USD")),
            decimals: 7,
            resolution: 86_400,
            max_age: 86_400,
            hard_max_age: 86_400,
            max_change_bps: 200,
            haircut_bps: 0,
        },),
    );
    let client = NavOracleClient::new(&e, &id);
    let asset = Asset::Stellar(Address::from_str(&e, GOLDEN_ASSET));
    let msg = client.nav_message(&asset, &10_012_345, &1_796_000_000);
    let mut buf = std::vec![0u8; msg.len() as usize];
    msg.copy_into_slice(&mut buf);
    let hex: std::string::String = buf.iter().map(|b| std::format!("{b:02x}")).collect();
    assert_eq!(hex, GOLDEN_MESSAGE);
}

#[test]
fn admin_changes_emit_events() {
    use soroban_sdk::{map, testutils::Events, vec, IntoVal, Map, Val};

    let f = setup();
    let contract_id = f.client.address.clone();

    f.client.set_paused(&true);
    let data: Map<Symbol, Val> = map![&f.e, (Symbol::new(&f.e, "paused"), true.into_val(&f.e))];
    assert_eq!(
        f.e.events().all(),
        vec![
            &f.e,
            (
                contract_id.clone(),
                vec![&f.e, Symbol::new(&f.e, "paused").into_val(&f.e)],
                data.into_val(&f.e),
            )
        ]
    );

    let new_key = BytesN::from_array(&f.e, &[42u8; 32]);
    f.client.set_issuer_key(&new_key);
    let data: Map<Symbol, Val> = map![
        &f.e,
        (Symbol::new(&f.e, "issuer_key"), new_key.into_val(&f.e))
    ];
    assert_eq!(
        f.e.events().all(),
        vec![
            &f.e,
            (
                contract_id.clone(),
                vec![&f.e, Symbol::new(&f.e, "issuer_key").into_val(&f.e)],
                data.into_val(&f.e),
            )
        ]
    );

    f.client.set_params(&3_600, &7_200, &150, &50);
    let data: Map<Symbol, Val> = map![
        &f.e,
        (Symbol::new(&f.e, "haircut_bps"), 50u32.into_val(&f.e)),
        (Symbol::new(&f.e, "hard_max_age"), 7_200u64.into_val(&f.e)),
        (Symbol::new(&f.e, "max_age"), 3_600u64.into_val(&f.e)),
        (Symbol::new(&f.e, "max_change_bps"), 150u32.into_val(&f.e)),
    ];
    assert_eq!(
        f.e.events().all(),
        vec![
            &f.e,
            (
                contract_id.clone(),
                vec![&f.e, Symbol::new(&f.e, "params").into_val(&f.e)],
                data.into_val(&f.e),
            )
        ]
    );

    let previous_admin = f.client.config().admin;
    let next_admin = Address::generate(&f.e);
    f.client.set_admin(&next_admin);
    let data: Map<Symbol, Val> = map![
        &f.e,
        (Symbol::new(&f.e, "admin"), next_admin.into_val(&f.e)),
        (Symbol::new(&f.e, "previous"), previous_admin.into_val(&f.e)),
    ];
    assert_eq!(
        f.e.events().all(),
        vec![
            &f.e,
            (
                contract_id,
                vec![&f.e, Symbol::new(&f.e, "admin").into_val(&f.e)],
                data.into_val(&f.e),
            )
        ]
    );
}

const GOLDEN_ORACLE: &str = "CAAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQC526";
const GOLDEN_ASSET: &str = "CABAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAEAQCAIBAFNSZ";
const GOLDEN_MESSAGE: &str = "0000001000000001000000050000000f000000086273745f6e617631000000120000000101010101010101010101010101010101010101010101010101010101010101010000001000000001000000020000000f000000075374656c6c617200000000120000000102020202020202020202020202020202020202020202020202020202020202020000000a0000000000000000000000000098c6b900000005000000006b0cc900";
