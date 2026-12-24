// ALLBASE OS Updater & System Recovery (`allbase-update`) — GPL-3.0-or-later

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod repair;
mod timeshift;
mod updates;

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use allbase_core::hardware::{VisualMode, detect_hardware_profile};
use allbase_core::preflight::{available_disk_mb_for_path, evaluate_disk_requirement};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use crate::repair::{REPAIR_STEPS, run_repair_step_async};
use crate::timeshift::{
    TimeshiftSnapshot, create_pre_update_snapshot_async, list_snapshots_async,
    restore_snapshot_async,
};
use crate::updates::{
    SNAPSHOT_ESTIMATE_MB, apply_system_upgrade_async, check_updates_async, request_reboot_async,
};

#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod ui_generated {
    slint::include_modules!();
}

use ui_generated::{SnapshotRowItem, ThemeState, UpdateWindow};

fn snapshots_to_rows(snaps: Vec<TimeshiftSnapshot>) -> Vec<SnapshotRowItem> {
    snaps
        .into_iter()
        .map(|s| SnapshotRowItem {
            name: SharedString::from(s.name),
            date_label: SharedString::from(s.date_label),
            description: SharedString::from(s.description),
        })
        .collect()
}

fn demo_snapshots() -> Vec<TimeshiftSnapshot> {
    vec![
        TimeshiftSnapshot {
            name: "2026-12-24_10-30-00".into(),
            date_label: "24 Des 2026, 10:30".into(),
            description: "Sebelum pembaruan ALLBASE".into(),
        },
        TimeshiftSnapshot {
            name: "2026-12-20_08-15-00".into(),
            date_label: "20 Des 2026, 08:15".into(),
            description: "Cadangan mingguan otomatis".into(),
        },
    ]
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "-h" || a == "--help") {
        println!("allbase-update — Pembaruan & Pemulihan Sistem ALLBASE OS (--demo)");
        return Ok(());
    }
    let demo = args.iter().any(|a| a == "--demo");

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;
    let rt = runtime.handle().clone();

    let ui = UpdateWindow::new()?;
    ui.set_demo_mode(demo);

    // Inisialisasi asinkron
    {
        let ui_weak = ui.as_weak();
        rt.spawn(async move {
            let hw = tokio::task::spawn_blocking(detect_hardware_profile)
                .await
                .unwrap_or_else(|_| detect_hardware_profile());
            let is_aesthetic = hw.recommended_mode == VisualMode::Aesthetic;
            let snaps = if demo {
                demo_snapshots()
            } else {
                list_snapshots_async().await
            };
            let rows = snapshots_to_rows(snaps);

            let _ = slint::invoke_from_event_loop(move || {
                if let Some(ui) = ui_weak.upgrade() {
                    ui.global::<ThemeState>().set_aesthetic_mode(is_aesthetic);
                    ui.set_snapshots(ModelRc::from(Rc::new(VecModel::from(rows))));
                    if demo {
                        ui.set_security_updates(3);
                        ui.set_app_updates(5);
                        ui.set_status_text(SharedString::from(
                            "Ditemukan 3 pembaruan keamanan dan 5 pembaruan aplikasi (simulasi).",
                        ));
                    }
                }
            });
        });
    }

    // Callback: Cek Pembaruan
    {
        let rt_c = rt.clone();
        let ui_weak = ui.as_weak();
        ui.on_check_updates(move || {
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_is_busy(true);
                ui.set_has_error(false);
                ui.set_progress_value(0.2);
                ui.set_status_text(SharedString::from("Memeriksa pembaruan terbaru..."));
            }

            let ui_cb = ui_weak.clone();
            rt_c.spawn(async move {
                if demo {
                    tokio::time::sleep(Duration::from_millis(500)).await;
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(ui) = ui_cb.upgrade() {
                            ui.set_is_busy(false);
                            ui.set_progress_value(1.0);
                            ui.set_security_updates(3);
                            ui.set_app_updates(5);
                            ui.set_status_text(SharedString::from(
                                "Tersedia 3 pembaruan keamanan dan 5 pembaruan aplikasi siap dipasang.",
                            ));
                        }
                    });
                    return;
                }

                let res = check_updates_async().await;
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ui) = ui_cb.upgrade() {
                        ui.set_is_busy(false);
                        match res {
                            Ok(sum) => {
                                ui.set_progress_value(1.0);
                                ui.set_security_updates(i32::try_from(sum.security_count).unwrap_or(0));
                                ui.set_app_updates(i32::try_from(sum.app_count).unwrap_or(0));
                                ui.set_status_text(SharedString::from(if sum.total() == 0 {
                                    "Komputer Anda sudah dalam kondisi paling mutakhir.".to_string()
                                } else {
                                    format!(
                                        "Tersedia {} pembaruan keamanan dan {} pembaruan aplikasi.",
                                        sum.security_count, sum.app_count
                                    )
                                }));
                            }
                            Err(err) => {
                                ui.set_progress_value(0.0);
                                ui.set_has_error(true);
                                ui.set_error_title(SharedString::from(err.judul));
                                ui.set_error_description(SharedString::from(err.penjelasan));
                                ui.set_error_suggestion(SharedString::from(err.solusi));
                            }
                        }
                    }
                });
            });
        });
    }

    // Callback: Perbarui Sekarang (dengan preflight ruang disk + Timeshift snapshot otomatis)
    {
        let rt_c = rt.clone();
        let ui_weak = ui.as_weak();
        ui.on_start_updates(move |with_snapshot| {
            let auto_reboot = ui_weak
                .upgrade()
                .map(|u| {
                    u.set_show_low_disk_warning(false);
                    u.set_has_error(false);
                    u.set_is_busy(true);
                    u.set_progress_value(0.1);
                    u.set_status_text(SharedString::from("Memeriksa ruang penyimpanan..."));
                    u.get_auto_restart()
                })
                .unwrap_or(false);

            let ui_cb = ui_weak.clone();
            rt_c.spawn(async move {
                let target_path = if Path::new("/").exists() {
                    PathBuf::from("/")
                } else {
                    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
                };

                if with_snapshot {
                    let avail_mb =
                        tokio::task::spawn_blocking(move || available_disk_mb_for_path(&target_path))
                            .await
                            .unwrap_or(0);
                    if evaluate_disk_requirement(avail_mb, SNAPSHOT_ESTIMATE_MB).is_err() {
                        let msg = format!(
                            "Ruang bebas saat ini sekitar {avail_mb} MB (disarankan minimal {} MB untuk membuat titik pemulihan otomatis). Anda tetap dapat memilih lanjut tanpa titik pemulihan atau membersihkan ruang terlebih dahulu.",
                            SNAPSHOT_ESTIMATE_MB * 2
                        );
                        let _ = slint::invoke_from_event_loop(move || {
                            if let Some(ui) = ui_cb.upgrade() {
                                ui.set_is_busy(false);
                                ui.set_show_low_disk_warning(true);
                                ui.set_low_disk_message(SharedString::from(msg));
                            }
                        });
                        return;
                    }
                }

                if demo {
                    let steps = [
                        (0.35f32, "Membuat titik pemulihan otomatis sebelum pembaruan..."),
                        (0.75, "Memasang pembaruan keamanan dan aplikasi..."),
                        (1.0, "Seluruh pembaruan berhasil dipasang (simulasi)."),
                    ];
                    for (p, txt) in steps {
                        let ui_p = ui_cb.clone();
                        let t = txt.to_string();
                        let _ = slint::invoke_from_event_loop(move || {
                            if let Some(ui) = ui_p.upgrade() {
                                ui.set_progress_value(p);
                                ui.set_status_text(SharedString::from(t));
                            }
                        });
                        tokio::time::sleep(Duration::from_millis(350)).await;
                    }
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(ui) = ui_cb.upgrade() {
                            ui.set_is_busy(false);
                            ui.set_security_updates(0);
                            ui.set_app_updates(0);
                        }
                    });
                    return;
                }

                if with_snapshot {
                    let ui_s = ui_cb.clone();
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(ui) = ui_s.upgrade() {
                            ui.set_progress_value(0.28);
                            ui.set_status_text(SharedString::from(
                                "Membuat titik pemulihan otomatis sebelum pembaruan...",
                            ));
                        }
                    });
                    if let Err(err) = create_pre_update_snapshot_async().await {
                        let _ = slint::invoke_from_event_loop(move || {
                            if let Some(ui) = ui_cb.upgrade() {
                                ui.set_is_busy(false);
                                ui.set_has_error(true);
                                ui.set_error_title(SharedString::from(err.judul));
                                ui.set_error_description(SharedString::from(err.penjelasan));
                                ui.set_error_suggestion(SharedString::from(err.solusi));
                            }
                        });
                        return;
                    }
                }

                let ui_u = ui_cb.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ui) = ui_u.upgrade() {
                        ui.set_progress_value(0.62);
                        ui.set_status_text(SharedString::from(
                            "Memasang pembaruan keamanan dan aplikasi...",
                        ));
                    }
                });

                match apply_system_upgrade_async().await {
                    Ok(()) => {
                        let _ = slint::invoke_from_event_loop(move || {
                            if let Some(ui) = ui_cb.upgrade() {
                                ui.set_is_busy(false);
                                ui.set_progress_value(1.0);
                                ui.set_security_updates(0);
                                ui.set_app_updates(0);
                                ui.set_status_text(SharedString::from(
                                    "Semua pembaruan berhasil dipasang dengan aman.",
                                ));
                            }
                        });
                        if auto_reboot {
                            request_reboot_async().await;
                        }
                    }
                    Err(err) => {
                        let _ = slint::invoke_from_event_loop(move || {
                            if let Some(ui) = ui_cb.upgrade() {
                                ui.set_is_busy(false);
                                ui.set_has_error(true);
                                ui.set_error_title(SharedString::from(err.judul));
                                ui.set_error_description(SharedString::from(err.penjelasan));
                                ui.set_error_suggestion(SharedString::from(err.solusi));
                            }
                        });
                    }
                }
            });
        });
    }

    {
        let ui_weak = ui.as_weak();
        ui.on_dismiss_low_disk(move || {
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_show_low_disk_warning(false);
            }
        });
    }

    // Callback: Perbaiki Sistem Otomatis (5 tahap bertahap)
    {
        let rt_c = rt.clone();
        let ui_weak = ui.as_weak();
        ui.on_start_auto_repair(move || {
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_is_busy(true);
                ui.set_has_error(false);
                ui.set_progress_value(0.05);
            }

            let ui_cb = ui_weak.clone();
            rt_c.spawn(async move {
                let total = REPAIR_STEPS.len();
                for (i, step) in REPAIR_STEPS.iter().enumerate() {
                    let pct = ((i as f32) + 0.5) / (total as f32);
                    let label = step.friendly_label;
                    let ui_p = ui_cb.clone();
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(ui) = ui_p.upgrade() {
                            ui.set_progress_value(pct);
                            ui.set_status_text(SharedString::from(label));
                        }
                    });

                    if demo {
                        tokio::time::sleep(Duration::from_millis(260)).await;
                    } else if let Err(err) = run_repair_step_async(step).await {
                        let _ = slint::invoke_from_event_loop(move || {
                            if let Some(ui) = ui_cb.upgrade() {
                                ui.set_is_busy(false);
                                ui.set_has_error(true);
                                ui.set_error_title(SharedString::from(err.judul));
                                ui.set_error_description(SharedString::from(err.penjelasan));
                                ui.set_error_suggestion(SharedString::from(err.solusi));
                            }
                        });
                        return;
                    }
                }

                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ui) = ui_cb.upgrade() {
                        ui.set_is_busy(false);
                        ui.set_progress_value(1.0);
                        ui.set_status_text(SharedString::from(
                            "Perbaikan sistem otomatis selesai. Layanan suara, jaringan, dan aplikasi telah disegarkan.",
                        ));
                    }
                });
            });
        });
    }

    // Callbacks Tab Kembalikan Sistem (Timeshift)
    {
        let rt_c = rt.clone();
        let ui_weak = ui.as_weak();
        ui.on_refresh_snapshots(move || {
            let ui_cb = ui_weak.clone();
            rt_c.spawn(async move {
                let snaps = if demo {
                    demo_snapshots()
                } else {
                    list_snapshots_async().await
                };
                let rows = snapshots_to_rows(snaps);
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ui) = ui_cb.upgrade() {
                        ui.set_snapshots(ModelRc::from(Rc::new(VecModel::from(rows))));
                    }
                });
            });
        });
    }

    {
        let rt_c = rt.clone();
        let ui_weak = ui.as_weak();
        ui.on_create_snapshot_now(move || {
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_is_busy(true);
                ui.set_has_error(false);
            }
            let ui_cb = ui_weak.clone();
            rt_c.spawn(async move {
                let res = if demo {
                    tokio::time::sleep(Duration::from_millis(350)).await;
                    Ok(())
                } else {
                    create_pre_update_snapshot_async().await
                };
                let snaps = if demo {
                    demo_snapshots()
                } else {
                    list_snapshots_async().await
                };
                let rows = snapshots_to_rows(snaps);
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ui) = ui_cb.upgrade() {
                        ui.set_is_busy(false);
                        ui.set_snapshots(ModelRc::from(Rc::new(VecModel::from(rows))));
                        if let Err(err) = res {
                            ui.set_has_error(true);
                            ui.set_error_title(SharedString::from(err.judul));
                            ui.set_error_description(SharedString::from(err.penjelasan));
                            ui.set_error_suggestion(SharedString::from(err.solusi));
                        }
                    }
                });
            });
        });
    }

    {
        let rt_c = rt.clone();
        let ui_weak = ui.as_weak();
        ui.on_restore_snapshot(move |snap_name| {
            let name = snap_name.to_string();
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_is_busy(true);
                ui.set_has_error(false);
            }
            let ui_cb = ui_weak.clone();
            rt_c.spawn(async move {
                let res = if demo {
                    tokio::time::sleep(Duration::from_millis(400)).await;
                    Ok(())
                } else {
                    restore_snapshot_async(&name).await
                };
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ui) = ui_cb.upgrade() {
                        ui.set_is_busy(false);
                        match res {
                            Ok(()) => {
                                ui.set_status_text(SharedString::from(
                                    "Titik pemulihan berhasil diterapkan. Mulai ulang komputer untuk melihat hasilnya.",
                                ));
                            }
                            Err(err) => {
                                ui.set_has_error(true);
                                ui.set_error_title(SharedString::from(err.judul));
                                ui.set_error_description(SharedString::from(err.penjelasan));
                                ui.set_error_suggestion(SharedString::from(err.solusi));
                            }
                        }
                    }
                });
            });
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
    fn update_ui_contains_zero_forbidden_linux_jargon() {
        let src = include_str!("../ui/update.slint");
        for literal in extract_quoted_strings(src) {
            let hits = find_forbidden_ui_jargon(&literal);
            assert!(
                hits.is_empty(),
                "forbidden jargon {hits:?} found in update.slint: {literal}"
            );
        }
    }
}
