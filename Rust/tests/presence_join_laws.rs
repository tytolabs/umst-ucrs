// SPDX-FileCopyrightText: 2026 Santhosh Shyamsundar and Santosh Prabhu Shenbagamoorthy
// SPDX-License-Identifier: AGPL-3.0-or-later
//! Property & unit tests for PRESENCE-IS-A-JOIN-OF-SIGNED-HEARTBEATS.

use std::fs;
use std::sync::atomic::{AtomicU64, Ordering};

use proptest::prelude::*;
use umst_ucrs::link_path::Carrier;
use umst_ucrs::presence::{
    admit, status, write_node_presence_doc, Heartbeat, HeartbeatStamp, PeerState, Presence,
    PresencePolicy, PresenceRefusal,
};

static DOC_SEQ: AtomicU64 = AtomicU64::new(0);

fn mk_hb(node: &str, seq: u64, hlc: u64, boot: &str, sig: &[u8]) -> Heartbeat {
    Heartbeat {
        node_did: format!("did:umst:{node}"),
        carriers: vec![Carrier::WireGuard],
        stamp: HeartbeatStamp {
            node: node.to_string(),
            ucrs_seq: seq,
        },
        hlc_wall_secs: hlc,
        boot_id: boot.to_string(),
        signature: sig.to_vec(),
    }
}

fn accept_all(hb: &Heartbeat) -> bool {
    hb.signature == b"valid"
}

fn arb_presence_set() -> impl Strategy<Value = Vec<Heartbeat>> {
    prop::collection::vec(
        (
            prop_oneof![Just("node-0"), Just("node-1"), Just("node-2")],
            1u64..20u64,
            1000u64..1500u64,
            prop_oneof![Just("boot-a"), Just("boot-b")],
        ),
        1..12,
    )
    .prop_map(|items| {
        items
            .into_iter()
            .map(|(node, seq, hlc, boot)| mk_hb(node, seq, hlc, boot, b"valid"))
            .collect()
    })
}

proptest! {
    #[test]
    fn presence_join_is_commutative_associative_idempotent_and_order_independent(
        hbs in arb_presence_set()
    ) {
        let singletons: Vec<Presence> = hbs
            .iter()
            .map(|hb| admit(hb.clone(), accept_all).expect("valid"))
            .collect();

        // Fold forward vs reverse (delivery in any order folds equal).
        let fwd = singletons.iter().fold(Presence::empty(), |acc, p| acc.join(p));
        let rev = singletons.iter().rev().fold(Presence::empty(), |acc, p| acc.join(p));
        prop_assert_eq!(&fwd, &rev);

        // Idempotence: P join P == P
        prop_assert_eq!(fwd.join(&fwd), fwd.clone());

        // Associativity over first 3 if available
        if singletons.len() >= 3 {
            let a = &singletons[0];
            let b = &singletons[1];
            let c = &singletons[2];
            prop_assert_eq!(a.join(b).join(c), a.join(&b.join(c)));
        }
    }
}

#[test]
fn presence_refuses_unsigned_detects_equivocation_stale_offline_reboot_and_writes_doc() {
    let policy = PresencePolicy {
        reboot_hold_secs: 60,
        stale_after_secs: 120,
        offline_after_secs: 300,
    };

    // 1. Unsigned heartbeat is refused.
    let unsigned = mk_hb("node-1", 1, 1000, "boot-1", &[]);
    assert_eq!(
        admit(unsigned, accept_all),
        Err(PresenceRefusal::HeartbeatUnsigned {
            node: "node-1".to_string(),
            seq: 1,
        })
    );

    // 2. Unknown signer is refused.
    let bad_sig = mk_hb("node-1", 1, 1000, "boot-1", b"forged");
    assert_eq!(
        admit(bad_sig, accept_all),
        Err(PresenceRefusal::SignerUnknown {
            node: "node-1".to_string(),
            did: "did:umst:node-1".to_string(),
        })
    );

    // 3. Equivocating node reads Equivocating.
    let eq_a = admit(mk_hb("node-1", 5, 1000, "boot-1", b"valid"), accept_all).expect("ok");
    let eq_b = admit(mk_hb("node-1", 5, 1005, "boot-1", b"valid"), accept_all).expect("ok");
    let eq_joined = eq_a.join(&eq_b);
    assert_eq!(
        status(&eq_joined, "node-1", 1010, &policy),
        PeerState::Equivocating
    );

    // 4. Stale then Offline past policy age.
    let n2_p1 = admit(mk_hb("node-2", 1, 1000, "boot-a", b"valid"), accept_all).expect("ok");
    assert_eq!(
        status(&n2_p1, "node-2", 1050, &policy),
        PeerState::Live {
            carriers: vec![Carrier::WireGuard],
            age_secs: 50,
        }
    );
    assert_eq!(
        status(&n2_p1, "node-2", 1200, &policy),
        PeerState::Stale { age_secs: 200 }
    );
    assert_eq!(
        status(&n2_p1, "node-2", 1400, &policy),
        PeerState::Offline { last_seen: 1000 }
    );

    // 5. Boot id change reads Rebooted then Live after Policy age (even if joined out of order).
    let n3_b1 = admit(mk_hb("node-3", 1, 1000, "boot-old", b"valid"), accept_all).expect("ok");
    let n3_b2 = admit(mk_hb("node-3", 2, 1100, "boot-new", b"valid"), accept_all).expect("ok");
    let n3_joined_rev = n3_b2.join(&n3_b1);
    assert_eq!(
        status(&n3_joined_rev, "node-3", 1120, &policy),
        PeerState::Rebooted {
            since: 1100,
            previous_boot: "boot-old".to_string(),
        }
    );
    assert_eq!(
        status(&n3_joined_rev, "node-3", 1180, &policy),
        PeerState::Live {
            carriers: vec![Carrier::WireGuard],
            age_secs: 80,
        }
    );

    // 6. Write NODE_PRESENCE.json listing every roster node.
    let combined = n2_p1.join(&n3_joined_rev).join(&eq_joined);
    let seq = DOC_SEQ.fetch_add(1, Ordering::Relaxed);
    let doc_path = std::env::temp_dir().join(format!(
        "urge_node_presence_{}_{seq}.json",
        std::process::id()
    ));
    let roster = vec![
        "node-0".to_string(),
        "node-1".to_string(),
        "node-2".to_string(),
        "node-3".to_string(),
    ];
    let doc = write_node_presence_doc(
        &doc_path,
        &combined,
        &roster,
        1401,
        "2026-12-08T10:15:01Z",
        300,
        &policy,
    )
    .expect("writes NODE_PRESENCE.json");
    assert_eq!(doc.nodes.len(), 4);
    assert_eq!(doc.nodes[0].state, PeerState::Never);
    assert_eq!(doc.nodes[1].state, PeerState::Equivocating);
    assert_eq!(doc.nodes[2].state, PeerState::Offline { last_seen: 1000 });
    assert_eq!(doc.nodes[3].state, PeerState::Offline { last_seen: 1100 });
    let _ = fs::remove_file(&doc_path);
}
