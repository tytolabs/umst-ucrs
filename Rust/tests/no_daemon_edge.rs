// SPDX-FileCopyrightText: 2026 Santosh Prabhu Shenbagamoorthy and Santhosh Shyamsundar
// SPDX-License-Identifier: AGPL-3.0-or-later

//! No-daemon edge: tokio and prometheus are optional behind the `daemon` feature (`UCRS-TOKIO-BEHIND-DAEMON-FEATURE`).

use std::path::Path;

#[test]
fn tokio_and_prometheus_are_optional_behind_daemon_feature() {
    let manifest_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let raw = std::fs::read_to_string(&manifest_path).expect("read Cargo.toml");

    let tokio_line = raw
        .lines()
        .find(|l| l.trim_start().starts_with("tokio ="))
        .expect("tokio dep line");
    assert!(
        tokio_line.contains("optional = true"),
        "tokio must be optional: {tokio_line}"
    );

    let prom_line = raw
        .lines()
        .find(|l| l.trim_start().starts_with("prometheus =") && l.contains("version"))
        .expect("prometheus dep line");
    assert!(
        prom_line.contains("optional = true"),
        "prometheus must be optional: {prom_line}"
    );

    // Default library build has neither daemon nor prometheus enabled.
    assert!(!cfg!(feature = "daemon"));
    assert!(!cfg!(feature = "prometheus"));
}
