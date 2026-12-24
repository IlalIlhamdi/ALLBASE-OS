#![forbid(unsafe_code)]

// ALLBASE OS Adaptive Daemon (`allbase-adaptive`) — GPL-3.0-or-later
// Target RAM < 5 MB: runtime single-thread Tokio, satu instance sysinfo reusable,
// hysteresis/cooldown anti-flicker, D-Bus `id.my.allbase.Adaptive`, dan state runtime JSON.

mod dbus_service;
mod picom;
mod runtime_state;
mod sampler;
mod state_machine;

use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::sync::Mutex;

use crate::dbus_service::{
    AdaptiveDbusInterface, DBUS_OBJECT_PATH, DBUS_SERVICE_NAME, SharedDaemonState,
    try_start_dbus_service,
};
use crate::picom::apply_picom_mode;
use crate::runtime_state::{
    RuntimeAdaptiveState, default_runtime_state_path, write_runtime_state_atomic,
};
use crate::sampler::MetricsSampler;
use crate::state_machine::{AdaptiveMode, AdaptiveStateMachine, HysteresisConfig, SystemMetrics};

#[derive(Debug, Clone, PartialEq)]
struct CliArgs {
    dry_run: bool,
    simulate_ram: Option<f64>,
    simulate_swap: Option<f64>,
    interval_secs: u64,
    cycles: Option<u32>,
    show_help: bool,
}

fn parse_cli_args(args: &[String]) -> Result<CliArgs, String> {
    let mut parsed = CliArgs {
        dry_run: false,
        simulate_ram: None,
        simulate_swap: None,
        interval_secs: 3,
        cycles: None,
        show_help: false,
    };

    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--dry-run" => parsed.dry_run = true,
            "--simulate-ram" => {
                let val = args
                    .get(i + 1)
                    .ok_or_else(|| "nilai --simulate-ram wajib diisi (0..=100)".to_string())?;
                let pct: f64 = val
                    .parse()
                    .map_err(|_| format!("nilai --simulate-ram tidak valid: '{val}'"))?;
                if !(0.0..=100.0).contains(&pct) {
                    return Err("nilai --simulate-ram harus antara 0 sampai 100".into());
                }
                parsed.simulate_ram = Some(pct);
                i += 1;
            }
            "--simulate-swap" => {
                let val = args
                    .get(i + 1)
                    .ok_or_else(|| "nilai --simulate-swap wajib diisi (0..=100)".to_string())?;
                let pct: f64 = val
                    .parse()
                    .map_err(|_| format!("nilai --simulate-swap tidak valid: '{val}'"))?;
                if !(0.0..=100.0).contains(&pct) {
                    return Err("nilai --simulate-swap harus antara 0 sampai 100".into());
                }
                parsed.simulate_swap = Some(pct);
                i += 1;
            }
            "--interval-secs" => {
                let val = args
                    .get(i + 1)
                    .ok_or_else(|| "nilai --interval-secs wajib diisi".to_string())?;
                let secs: u64 = val
                    .parse()
                    .map_err(|_| format!("nilai --interval-secs tidak valid: '{val}'"))?;
                parsed.interval_secs = secs.max(1);
                i += 1;
            }
            "--cycles" => {
                let val = args
                    .get(i + 1)
                    .ok_or_else(|| "nilai --cycles wajib diisi".to_string())?;
                let count: u32 = val
                    .parse()
                    .map_err(|_| format!("nilai --cycles tidak valid: '{val}'"))?;
                parsed.cycles = Some(count.max(1));
                i += 1;
            }
            "-h" | "--help" => parsed.show_help = true,
            other => return Err(format!("argumen tidak dikenal: '{other}'")),
        }
        i += 1;
    }

    Ok(parsed)
}

fn print_help() {
    println!(
        "allbase-adaptive — Daemon Pemantau Memori Adaptif ALLBASE OS\n\
         Opsi:\n\
         \t--dry-run                  Simulasi tanpa mengubah Picom atau mensyaratkan D-Bus\n\
         \t--simulate-ram <persen>    Ganti pembacaan RAM (%) untuk simulasi (0..100)\n\
         \t--simulate-swap <persen>   Ganti pembacaan Swap/ZRAM (%) untuk simulasi (0..100)\n\
         \t--interval-secs <detik>    Interval polling dalam detik (default: 3)\n\
         \t--cycles <jumlah>          Jalankan N siklus lalu keluar (berguna untuk --dry-run)"
    );
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> std::process::ExitCode {
    let raw_args: Vec<String> = std::env::args().skip(1).collect();
    let cli = match parse_cli_args(&raw_args) {
        Ok(args) => args,
        Err(msg) => {
            eprintln!("Galat argumen: {msg}");
            return std::process::ExitCode::from(2);
        }
    };

    if cli.show_help {
        print_help();
        return std::process::ExitCode::SUCCESS;
    }

    let mut sampler = MetricsSampler::new();
    let initial_sample = sampler.sample();
    let initial_mode = if initial_sample.ram_pct >= 75.0 {
        AdaptiveMode::Performance
    } else {
        AdaptiveMode::Aesthetic
    };

    let runtime_path = default_runtime_state_path();
    let shared = Arc::new(Mutex::new(SharedDaemonState {
        state_machine: AdaptiveStateMachine::new(initial_mode, HysteresisConfig::default()),
        last_metrics: initial_sample,
        dry_run: cli.dry_run,
        runtime_path: runtime_path.clone(),
    }));

    let dbus_conn = if cli.dry_run {
        None
    } else {
        try_start_dbus_service(Arc::clone(&shared)).await
    };

    if cli.dry_run {
        println!(
            "[allbase-adaptive] mode=dry-run interval={}s initial_mode={} runtime_json={}",
            cli.interval_secs,
            initial_mode.as_str(),
            runtime_path.display()
        );
    } else if dbus_conn.is_some() {
        println!(
            "[allbase-adaptive] aktif pada D-Bus {DBUS_SERVICE_NAME} ({DBUS_OBJECT_PATH}), interval={}s",
            cli.interval_secs
        );
    } else {
        println!(
            "[allbase-adaptive] session D-Bus belum tersedia; berjalan dengan fallback {}",
            runtime_path.display()
        );
    }

    let poll_interval = Duration::from_secs(cli.interval_secs);
    let max_cycles = cli.cycles.or(if cli.dry_run && cli.simulate_ram.is_some() {
        Some(3)
    } else {
        None
    });

    let mut completed_cycles: u32 = 0;

    loop {
        let mut metrics: SystemMetrics = sampler.sample();
        if let Some(sim_ram) = cli.simulate_ram {
            metrics.ram_pct = sim_ram;
        }
        if let Some(sim_swap) = cli.simulate_swap {
            metrics.swap_pct = sim_swap;
        }

        let (transition, snapshot) = {
            let mut guard = shared.lock().await;
            guard.last_metrics = metrics;
            let changed = guard.state_machine.evaluate(metrics, Instant::now());
            let snap = RuntimeAdaptiveState::from_snapshot(
                guard.state_machine.current_mode(),
                guard.state_machine.override_mode(),
                metrics,
            );
            (changed, snap)
        };

        let _ = write_runtime_state_atomic(&runtime_path, &snapshot).await;

        if let Some(new_mode) = transition {
            if let Err(err) = apply_picom_mode(new_mode, cli.dry_run).await {
                eprintln!("[allbase-adaptive] info picom: {err}");
            }

            if let Some(conn) = dbus_conn.as_ref()
                && let Ok(iface_ref) = conn
                    .object_server()
                    .interface::<_, AdaptiveDbusInterface>(DBUS_OBJECT_PATH)
                    .await
            {
                let _ = AdaptiveDbusInterface::mode_changed(
                    iface_ref.signal_emitter(),
                    new_mode.as_str(),
                    "auto_hysteresis",
                )
                .await;
            }

            println!(
                "[allbase-adaptive] TRANSISI -> {} (ram={:.1}% swap={:.1}% cpu={:.1}%)",
                new_mode.as_str(),
                metrics.ram_pct,
                metrics.swap_pct,
                metrics.cpu_pct
            );
        } else if cli.dry_run {
            println!(
                "[allbase-adaptive] siklus={} mode={} override={} ram={:.1}% swap={:.1}% cpu={:.1}%",
                completed_cycles + 1,
                snapshot.current_mode.as_str(),
                snapshot.override_mode.as_str(),
                metrics.ram_pct,
                metrics.swap_pct,
                metrics.cpu_pct
            );
        }

        completed_cycles = completed_cycles.saturating_add(1);
        if let Some(limit) = max_cycles
            && completed_cycles >= limit
        {
            break;
        }

        tokio::select! {
            () = tokio::time::sleep(poll_interval) => {}
            _ = tokio::signal::ctrl_c() => {
                break;
            }
        }
    }

    std::process::ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_dry_run_and_simulation_cli_flags() -> Result<(), String> {
        let parsed = parse_cli_args(&[
            "--dry-run".into(),
            "--simulate-ram".into(),
            "82.5".into(),
            "--simulate-swap".into(),
            "65".into(),
            "--interval-secs".into(),
            "1".into(),
            "--cycles".into(),
            "2".into(),
        ])?;
        assert!(parsed.dry_run);
        assert_eq!(parsed.simulate_ram, Some(82.5));
        assert_eq!(parsed.simulate_swap, Some(65.0));
        assert_eq!(parsed.interval_secs, 1);
        assert_eq!(parsed.cycles, Some(2));

        assert!(parse_cli_args(&["--simulate-ram".into(), "150".into()]).is_err());
        Ok(())
    }
}
