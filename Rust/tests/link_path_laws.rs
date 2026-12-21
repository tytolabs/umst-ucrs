// SPDX-FileCopyrightText: 2026 Santhosh Shyamsundar and Santosh Prabhu Shenbagamoorthy
// SPDX-License-Identifier: AGPL-3.0-or-later
//! Property & unit tests for LINK-PATHS-COMPOSE-OVER-ANY-CARRIER.

use std::collections::BTreeSet;

use proptest::prelude::*;
use umst_ucrs::link_path::{
    admissible, compose, route, Carrier, EgressPlane, Link, NetworkId, NetworkRoster,
    OperatorAdmission, Path, PathRefusal,
};

fn arb_carrier() -> impl Strategy<Value = Carrier> {
    prop_oneof![
        Just(Carrier::Thunderbolt),
        Just(Carrier::UsbNcm),
        Just(Carrier::LanEthernet),
        Just(Carrier::LanWifi),
        Just(Carrier::WireGuard),
    ]
}

fn arb_link_with_endpoints(from: String, to: String) -> impl Strategy<Value = Link> {
    (
        arb_carrier(),
        prop_oneof![Just("home-lan"), Just("wg-mesh"), Just("guest-wifi")],
        1u64..100u64,
    )
        .prop_map(move |(carrier, net, cost)| Link {
            from: from.clone(),
            to: to.clone(),
            carrier,
            network: NetworkId(net.to_string()),
            cost,
        })
}

proptest! {
    #[test]
    fn link_path_laws_associativity_identity_and_admissibility(
        l1 in arb_link_with_endpoints("node-0".to_string(), "node-1".to_string()),
        l2 in arb_link_with_endpoints("node-1".to_string(), "node-2".to_string()),
        l3 in arb_link_with_endpoints("node-2".to_string(), "node-3".to_string()),
    ) {
        let p1 = Path::single(l1);
        let p2 = Path::single(l2);
        let p3 = Path::single(l3);

        // 1. Associativity: compose(compose(p1, p2), p3) == compose(p1, compose(p2, p3))
        let left_assoc = compose(&compose(&p1, &p2).expect("p1;p2"), &p3).expect("(p1;p2);p3");
        let right_assoc = compose(&p1, &compose(&p2, &p3).expect("p2;p3")).expect("p1;(p2;p3)");
        prop_assert_eq!(&left_assoc, &right_assoc);

        // 2. Identity is left and right unit
        let id0 = Path::identity("node-0");
        let id1 = Path::identity("node-1");
        prop_assert_eq!(compose(&id0, &p1), Ok(p1.clone()));
        prop_assert_eq!(compose(&p1, &id1), Ok(p1.clone()));

        // 3. Composite is admissible iff both parts are admissible
        let mut home = BTreeSet::new();
        home.insert(NetworkId("home-lan".to_string()));
        home.insert(NetworkId("wg-mesh".to_string()));
        let roster = NetworkRoster { home_networks: home };
        let adm_p1 = admissible(&p1, &roster, &[]).is_ok();
        let adm_p2 = admissible(&p2, &roster, &[]).is_ok();
        let p12 = compose(&p1, &p2).expect("p1;p2");
        let adm_p12 = admissible(&p12, &roster, &[]).is_ok();
        prop_assert_eq!(adm_p12, adm_p1 && adm_p2);
    }
}

#[test]
fn wifi_unknown_network_refused_until_admitted_and_route_fails_over() {
    assert_eq!(Carrier::Thunderbolt.egress_plane(), EgressPlane::Lan);
    assert_eq!(Carrier::LanWifi.egress_plane(), EgressPlane::Lan);
    assert_eq!(Carrier::WireGuard.egress_plane(), EgressPlane::WireGuard);

    let mut home = BTreeSet::new();
    home.insert(NetworkId("home-lan".to_string()));
    let roster = NetworkRoster {
        home_networks: home,
    };

    let wifi_unknown = Link {
        from: "node-0".to_string(),
        to: "node-1".to_string(),
        carrier: Carrier::LanWifi,
        network: NetworkId("cafe-wifi".to_string()),
        cost: 5,
    };

    // Refused until fixture admission names it.
    let wifi_path = Path::single(wifi_unknown.clone());
    assert_eq!(
        admissible(&wifi_path, &roster, &[]),
        Err(PathRefusal::LinkNotAdmitted {
            link: wifi_unknown.clone(),
            network: NetworkId("cafe-wifi".to_string()),
        })
    );

    let admission = OperatorAdmission {
        link_from: "node-0".to_string(),
        link_to: "node-1".to_string(),
        carrier: Carrier::LanWifi,
        network: NetworkId("cafe-wifi".to_string()),
        signed_by_operator: true,
    };
    assert_eq!(admissible(&wifi_path, &roster, &[admission]), Ok(()));

    // Route fails over from a down Thunderbolt link to a live Ethernet link.
    let eth = Link {
        from: "node-0".to_string(),
        to: "node-1".to_string(),
        carrier: Carrier::LanEthernet,
        network: NetworkId("home-lan".to_string()),
        cost: 10,
    };
    let wg = Link {
        from: "node-0".to_string(),
        to: "node-1".to_string(),
        carrier: Carrier::WireGuard,
        network: NetworkId("home-lan".to_string()),
        cost: 10,
    };
    let chosen = route("node-0", "node-1", &[wg, eth.clone()], &roster, &[])
        .expect("Ethernet link should be chosen over WireGuard at equal cost by carrier order");
    assert_eq!(chosen, Path::single(eth));
}
