// ALLBASE OS System Monitor (`allbase-monitor`, Shortcut Ctrl+Shift+Esc) — GPL-3.0-or-later

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod desktop_map;
mod history;
mod processes;

use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use allbase_core::hardware::{VisualMode, detect_hardware_profile};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use crate::history::PerformanceHistory;
use crate::processes::{
    AppProcessGroup, ProcessSampler, SortColumn, filter_still_running_pids, format_memory_size,
    send_signal_to_pids,
};

#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod ui_generated {
    slint::include_modules!();
}

use ui_generated::{AppRowItem, MonitorWindow, ThemeState};

struct MonitorState {
    sort_col: SortColumn,
    descending: bool,
    groups: Vec<AppProcessGroup>,
    history: PerformanceHistory,
    pending_kill_name: String,
    pending_kill_pids: Vec<u32>,
}

fn col_from_index(idx: i32) -> SortColumn {
    match idx {
        0 => SortColumn::Name,
        1 => SortColumn::Cpu,
        _ => SortColumn::Memory,
    }
}

fn groups_to_rows(groups: &[AppProcessGroup]) -> Vec<AppRowItem> {
    groups
        .iter()
        .map(|g| AppRowItem {
            name: SharedString::from(g.friendly_name.as_str()),
            badge: SharedString::from(g.badge_letter.as_str()),
            process_count_label: SharedString::from(if g.pids.len() == 1 {
                "1 proses aktif".to_string()
            } else {
                format!("{} proses aktif", g.pids.len())
            }),
            cpu_label: SharedString::from(format!("{:.1}%", g.cpu_pct)),
            memory_label: SharedString::from(format_memory_size(g.memory_bytes)),
        })
        .collect()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "-h" || a == "--help") {
        println!("allbase-monitor — Pemantau Sistem ALLBASE OS (--demo)");
        return Ok(());
    }
    let demo = args.iter().any(|a| a == "--demo");

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;
    let rt = runtime.handle().clone();

    let ui = MonitorWindow::new()?;
    ui.set_demo_mode(demo);

    let shared = Arc::new(Mutex::new(MonitorState {
        sort_col: SortColumn::Memory,
        descending: true,
        groups: Vec::new(),
        history: PerformanceHistory::default(),
        pending_kill_name: String::new(),
        pending_kill_pids: Vec::new(),
    }));

    // Loop sampling non-blocking 1 detik (seluruh kerja `sysinfo` di background thread Tokio)
    {
        let ui_weak = ui.as_weak();
        let state_arc = Arc::clone(&shared);
        rt.spawn(async move {
            let hw = tokio::task::spawn_blocking(detect_hardware_profile)
                .await
                .unwrap_or_else(|_| detect_hardware_profile());
            let is_aesthetic = hw.recommended_mode == VisualMode::Aesthetic;

            let ui_init = ui_weak.clone();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(ui) = ui_init.upgrade() {
                    ui.global::<ThemeState>().set_aesthetic_mode(is_aesthetic);
                }
            });

            let sampler = Arc::new(Mutex::new(ProcessSampler::new()));

            loop {
                let (sort_col, descending) = state_arc
                    .lock()
                    .map(|g| (g.sort_col, g.descending))
                    .unwrap_or((SortColumn::Memory, true));

                let sampler_bg = Arc::clone(&sampler);
                let snap = tokio::task::spawn_blocking(move || {
                    sampler_bg
                        .lock()
                        .map(|mut s| s.sample(sort_col, descending))
                        .ok()
                })
                .await
                .ok()
                .flatten();

                if let Some(snap) = snap {
                    let rows = groups_to_rows(&snap.groups);
                    let (cpu_vec, ram_vec, swap_vec, disk_vec) = {
                        let Ok(mut guard) = state_arc.lock() else {
                            break;
                        };
                        guard.groups = snap.groups;
                        guard.history.push_sample(
                            snap.cpu_pct,
                            snap.ram_pct,
                            snap.swap_pct,
                            snap.disk_pct,
                        );
                        (
                            guard.history.cpu.iter().copied().collect::<Vec<f32>>(),
                            guard.history.ram.iter().copied().collect::<Vec<f32>>(),
                            guard.history.swap.iter().copied().collect::<Vec<f32>>(),
                            guard.history.disk.iter().copied().collect::<Vec<f32>>(),
                        )
                    };

                    let cpu_h = format!("{:.0}%", snap.cpu_pct);
                    let ram_h = format!("{:.0}%", snap.ram_pct);
                    let swap_h = format!("{:.0}%", snap.swap_pct);
                    let disk_h = format!("{:.0}%", snap.disk_pct);
                    let ram_d = snap.ram_detail;
                    let swap_d = snap.swap_detail;
                    let disk_d = snap.disk_detail;

                    let ui_tick = ui_weak.clone();
                    let still_open = slint::invoke_from_event_loop(move || {
                        if let Some(ui) = ui_tick.upgrade() {
                            ui.set_app_rows(ModelRc::from(Rc::new(VecModel::from(rows))));
                            ui.set_cpu_headline(SharedString::from(cpu_h));
                            ui.set_ram_headline(SharedString::from(ram_h));
                            ui.set_ram_detail(SharedString::from(ram_d));
                            ui.set_swap_headline(SharedString::from(swap_h));
                            ui.set_swap_detail(SharedString::from(swap_d));
                            ui.set_disk_headline(SharedString::from(disk_h));
                            ui.set_disk_detail(SharedString::from(disk_d));
                            ui.set_cpu_history(ModelRc::from(Rc::new(VecModel::from(cpu_vec))));
                            ui.set_ram_history(ModelRc::from(Rc::new(VecModel::from(ram_vec))));
                            ui.set_swap_history(ModelRc::from(Rc::new(VecModel::from(swap_vec))));
                            ui.set_disk_history(ModelRc::from(Rc::new(VecModel::from(disk_vec))));
                        }
                    });
                    if still_open.is_err() {
                        break;
                    }
                }

                tokio::time::sleep(Duration::from_secs(1)).await;
            }
        });
    }

    // Callback sortir kolom
    {
        let ui_weak = ui.as_weak();
        let state_arc = Arc::clone(&shared);
        ui.on_change_sort(move |col_idx| {
            let new_col = col_from_index(col_idx);
            let (rows, desc) = {
                let Ok(mut guard) = state_arc.lock() else {
                    return;
                };
                if guard.sort_col == new_col {
                    guard.descending = !guard.descending;
                } else {
                    guard.sort_col = new_col;
                    guard.descending = new_col != SortColumn::Name;
                }
                let col = guard.sort_col;
                let desc = guard.descending;
                crate::processes::sort_process_groups(&mut guard.groups, col, desc);
                (groups_to_rows(&guard.groups), desc)
            };

            if let Some(ui) = ui_weak.upgrade() {
                ui.set_sort_column(col_idx);
                ui.set_sort_descending(desc);
                ui.set_app_rows(ModelRc::from(Rc::new(VecModel::from(rows))));
            }
        });
    }

    // Callback Tutup Paksa bertahap: kirim SIGTERM dulu, tunggu 2.5 detik, konfirmasi SIGKILL hanya bila macet
    {
        let rt_c = rt.clone();
        let ui_weak = ui.as_weak();
        let state_arc = Arc::clone(&shared);

        ui.on_request_close_app(move |app_name| {
            let name_str = app_name.to_string();
            let pids = state_arc
                .lock()
                .ok()
                .and_then(|g| {
                    g.groups
                        .iter()
                        .find(|item| item.friendly_name == name_str)
                        .map(|item| item.pids.clone())
                })
                .unwrap_or_default();

            if pids.is_empty() {
                return;
            }

            if let Some(ui) = ui_weak.upgrade() {
                ui.set_status_notice(SharedString::from(format!(
                    "Meminta '{}' untuk menutup dengan aman...",
                    name_str
                )));
            }

            let ui_cb = ui_weak.clone();
            let state_clone = Arc::clone(&state_arc);
            rt_c.spawn(async move {
                if demo {
                    tokio::time::sleep(Duration::from_millis(600)).await;
                    if let Ok(mut guard) = state_clone.lock() {
                        guard.pending_kill_name = name_str.clone();
                        guard.pending_kill_pids = pids;
                    }
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(ui) = ui_cb.upgrade() {
                            ui.set_stuck_app_name(SharedString::from(name_str));
                            ui.set_show_force_kill_confirm(true);
                        }
                    });
                    return;
                }

                let pids_term = pids.clone();
                let _ = tokio::task::spawn_blocking(move || send_signal_to_pids(&pids_term, false))
                    .await;

                tokio::time::sleep(Duration::from_millis(2500)).await;

                let pids_check = pids.clone();
                let still_alive =
                    tokio::task::spawn_blocking(move || filter_still_running_pids(&pids_check))
                        .await
                        .unwrap_or_default();

                if still_alive.is_empty() {
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(ui) = ui_cb.upgrade() {
                            ui.set_status_notice(SharedString::from(format!(
                                "Aplikasi '{name_str}' berhasil ditutup."
                            )));
                        }
                    });
                } else {
                    if let Ok(mut guard) = state_clone.lock() {
                        guard.pending_kill_name = name_str.clone();
                        guard.pending_kill_pids = still_alive;
                    }
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(ui) = ui_cb.upgrade() {
                            ui.set_stuck_app_name(SharedString::from(name_str));
                            ui.set_show_force_kill_confirm(true);
                        }
                    });
                }
            });
        });
    }

    // Konfirmasi SIGKILL
    {
        let rt_c = rt.clone();
        let ui_weak = ui.as_weak();
        let state_arc = Arc::clone(&shared);
        ui.on_confirm_hard_kill(move || {
            let (name_str, pids) = state_arc
                .lock()
                .map(|mut g| {
                    let n = std::mem::take(&mut g.pending_kill_name);
                    let p = std::mem::take(&mut g.pending_kill_pids);
                    (n, p)
                })
                .unwrap_or_default();

            if let Some(ui) = ui_weak.upgrade() {
                ui.set_show_force_kill_confirm(false);
            }

            let ui_cb = ui_weak.clone();
            rt_c.spawn(async move {
                if !demo && !pids.is_empty() {
                    let _ =
                        tokio::task::spawn_blocking(move || send_signal_to_pids(&pids, true)).await;
                }
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ui) = ui_cb.upgrade() {
                        ui.set_status_notice(SharedString::from(format!(
                            "Aplikasi '{name_str}' telah dihentikan paksa."
                        )));
                    }
                });
            });
        });
    }

    {
        let ui_weak = ui.as_weak();
        let state_arc = Arc::clone(&shared);
        ui.on_cancel_hard_kill(move || {
            if let Ok(mut g) = state_arc.lock() {
                g.pending_kill_name.clear();
                g.pending_kill_pids.clear();
            }
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_show_force_kill_confirm(false);
                ui.set_status_notice(SharedString::from("Penutupan paksa dibatalkan."));
            }
        });
    }

    ui.run()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use allbase_core::error_ux::find_forbidden_ui_jargon;

    fn extract_quoted_strings(source: &str) -> Vec<String> {
        let mut results = Vec::new();
        let mut chars = source.chars().peekable();
        while let Some(ch) = chars.next() {
            if ch == '"' {
                let mut literal = String::new();
                while let Some(inner) = chars.next() {
                    if inner == '\\' {
                        if let Some(escaped) = chars.next() {
                            literal.push(escaped);
                        }
                    } else if inner == '"' {
                        break;
                    } else {
                        literal.push(inner);
                    }
                }
                results.push(literal);
            }
        }
        results
    }

    #[test]
    fn monitor_ui_contains_zero_forbidden_linux_jargon() {
        let src = include_str!("../ui/monitor.slint");
        for literal in extract_quoted_strings(src) {
            let hits = find_forbidden_ui_jargon(&literal);
            assert!(
                hits.is_empty(),
                "forbidden jargon {hits:?} found in monitor.slint: {literal}"
            );
        }
    }
}
