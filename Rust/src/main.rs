// SPDX-FileCopyrightText: 2026 Santosh Prabhu Shenbagamoorthy and Santhosh Shyamsundar
// SPDX-License-Identifier: MIT
//! UMST-UCRS daemon binary.
//!
//! Thin wrapper around the `umst_ucrs` library. Parses CLI flags, optionally
//! starts the Prometheus metrics server, and runs the Tokio agent loop.

use std::time::Duration;

use clap::Parser;
use tracing::info;

use umst_ucrs::clock::LocalClock;
use umst_ucrs::credit::CreditLedger;
use umst_ucrs::ffu_clock_unit::{
    ClockCandidate, ClockEvidence, ClockOriginWireRef, ClockStepReceipt, ClockUnit,
    ClockUnitRefusal, SpineEvidenceLog, SpineEvidenceWriter, SpineId,
};
use umst_ucrs::landauer;
use umst_ucrs::telemetry;
use umst_ucrs::{agent_tick, AgentConfig};

/// UMST-UCRS thermodynamic clock daemon.
#[derive(Debug, Parser)]
#[command(
    name = "umst-ucrs",
    version,
    about = "UMST Universal Calendar Resolution Spine daemon"
)]
struct Cli {
    /// Local peer identifier in the credit ledger.
    #[arg(long, default_value_t = 1)]
    peer_id: u64,
    /// TCP listen port (P2P swarm when `p2p` feature enabled; logged in stub mode).
    #[arg(long, default_value_t = 4001)]
    port: u16,
    /// Bootstrap multiaddr for libp2p mesh (repeatable).
    #[arg(long = "bootstrap")]
    bootstrap: Vec<String>,
    /// Landauer sync budget per window (bits).
    #[arg(long, default_value_t = 20.0)]
    budget_bits: f64,
    /// Agent tick interval in seconds.
    #[arg(long, default_value_t = 60)]
    tick_secs: u64,
    /// Prometheus scrape bind address.
    #[arg(long, default_value = "0.0.0.0:9090")]
    metrics_addr: String,
    /// Disable Prometheus HTTP server even when `daemon` feature is enabled.
    #[arg(long)]
    no_metrics: bool,
    /// Run one priced FFU clock unit step with bidirectional evidence return and exit.
    #[arg(long)]
    ffu_clock_check: bool,
}

fn run_ffu_clock_check(
    peer_id: u64,
    budget_bits: f64,
) -> Result<(ClockStepReceipt, usize, usize, usize), ClockUnitRefusal> {
    let temperature_k = 300.0;
    let budget_j = landauer::landauer_cost(budget_bits, temperature_k);
    let mut unit = ClockUnit::new(peer_id, 10.0, temperature_k, budget_j, 8.0)?;
    unit.consume_spine(SpineId::Urge);
    unit.consume_spine(SpineId::Forecast);

    let obs_j = landauer::landauer_cost(1.0, temperature_k) * 2.0;
    let _obs: ClockEvidence = unit.observe("host_clock_v1", Some(obs_j), 1.0)?;
    let cands: Vec<ClockCandidate> = unit.propose_candidates("peer_ref", 1.0)?;
    let chosen: ClockCandidate = unit.select_by_cand_energy(&cands)?.clone();

    let mut ucrs_log = SpineEvidenceLog::new(SpineId::Ucrs);
    let mut urge_log = SpineEvidenceLog::new(SpineId::Urge);
    let mut forecast_log = SpineEvidenceLog::new(SpineId::Forecast);
    let wire_origin = ClockOriginWireRef::registered([0x5Au8; 32]);

    let receipt = unit.clock_step_with_evidence_return(
        &chosen,
        wire_origin,
        Some(&mut ucrs_log),
        Some(&mut urge_log),
        Some(&mut forecast_log),
    )?;
    let _ucrs_spine = ucrs_log.spine();
    unit.admissible_unit()?;
    Ok((
        receipt,
        ucrs_log.rows().len(),
        urge_log.rows().len(),
        forecast_log.rows().len(),
    ))
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt::init();
    let cli = Cli::parse();

    if cli.ffu_clock_check {
        match run_ffu_clock_check(cli.peer_id, cli.budget_bits) {
            Ok((receipt, ucrs_n, urge_n, forecast_n)) => {
                info!(
                    chosen_id = receipt.chosen_id,
                    had_origin = receipt.had_origin,
                    ucrs_rows = ucrs_n,
                    urge_rows = urge_n,
                    forecast_rows = forecast_n,
                    "FFU clock unit check admitted"
                );
                return;
            }
            Err(refusal) => {
                tracing::error!(?refusal, "FFU clock unit check refused");
                std::process::exit(1);
            }
        }
    }

    info!("UMST-UCRS daemon v{}", env!("CARGO_PKG_VERSION"));
    info!(
        "Landauer bit energy at 300K: {:.3e} J",
        landauer::landauer_bit_energy(300.0)
    );

    let config = AgentConfig {
        peer_id: cli.peer_id,
        budget_bits: cli.budget_bits,
        sync_interval_sec: cli.tick_secs as f64,
        ..AgentConfig::default()
    };

    let mut clock = LocalClock::new(config.drift_ppb, config.temperature_k);
    let mut ledger = CreditLedger::new(config.peer_id, config.temperature_k);

    if !cli.bootstrap.is_empty() {
        info!(count = cli.bootstrap.len(), "bootstrap peers configured");
        for addr in &cli.bootstrap {
            info!(%addr, "bootstrap");
        }
    }

    info!(
        peer_id = config.peer_id,
        port = cli.port,
        budget_bits = config.budget_bits,
        "agent configured"
    );

    let metrics_enabled = !cli.no_metrics
        && (cfg!(feature = "prometheus")
            || cfg!(feature = "daemon")
            || std::env::var("UMST_UCRS_METRICS").is_ok());

    if metrics_enabled {
        let addr = cli.metrics_addr.clone();
        tokio::spawn(async move {
            if let Err(e) = telemetry::serve_metrics(&addr).await {
                tracing::error!(%addr, ?e, "metrics server failed");
            }
        });
        info!(addr = %cli.metrics_addr, "Prometheus metrics on /metrics");
    }

    #[cfg(feature = "p2p")]
    {
        info!(
            port = cli.port,
            "P2P feature enabled — use `umst-ucrs-p2p` for full swarm"
        );
    }

    let mut interval = tokio::time::interval(Duration::from_secs(cli.tick_secs));
    loop {
        interval.tick().await;
        clock.update_uncertainty();

        let phase_entropy = clock.phase_entropy_bits();
        let desync_energy = clock.desync_energy_joules();
        telemetry::update_gauges(
            phase_entropy,
            desync_energy,
            ledger.peers.len(),
            ledger.total_credit(),
        );

        if let Some(record) = agent_tick(&mut clock, &mut ledger, &config) {
            umst_ucrs::rapl::export_sync_overhead(&record);
        }
    }
}
