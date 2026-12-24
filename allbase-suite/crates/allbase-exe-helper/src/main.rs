// ALLBASE OS Smart `.exe` Handler (`allbase-exe-helper`) — GPL-3.0-or-later
// Ringan tanpa membundel Wine di ISO; menyarankan alternatif native/web bawaan
// serta menawarkan pemasangan opsional Wine via `apt_runner` dengan estimasi ukuran jelas.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod matcher;

use std::path::{Path, PathBuf};
use std::time::Duration;

use allbase_core::apt_runner::{AptStreamEvent, run_apt_update_and_install};
use allbase_core::error_translator::{
    translate_preflight_disk_error, translate_preflight_offline_error,
};
use allbase_core::hardware::{VisualMode, detect_hardware_profile};
use allbase_core::preflight::run_preflight_check;
use slint::{ComponentHandle, SharedString};
use tokio::process::Command;
use tokio::sync::mpsc;

use crate::matcher::{WINE_ESTIMATE_DOWNLOAD_MB, detect_exe_alternative};

#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod ui_generated {
    slint::include_modules!();
}

use ui_generated::{ExeHelperWindow, ThemeState};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "-h" || a == "--help") {
        println!("allbase-exe-helper — Asisten Pintar Berkas Windows (.exe) (--demo | <berkas.exe>)");
        return Ok(());
    }

    let demo = args.iter().any(|a| a == "--demo");
    let target_name = args
        .iter()
        .find(|a| !a.starts_with('-'))
        .and_then(|p| Path::new(p).file_name())
        .and_then(|n| n.to_str())
        .map(str::to_string)
        .unwrap_or_else(|| "MicrosoftExcelSetup.exe".to_string());

    let suggestion = detect_exe_alternative(&target_name);

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;
    let rt = runtime.handle().clone();

    let ui = ExeHelperWindow::new()?;
    ui.set_exe_file_name(SharedString::from(target_name.as_str()));
    ui.set_alternative_title(SharedString::from(suggestion.app_title));
    ui.set_alternative_explanation(SharedString::from(suggestion.explanation));
    ui.set_alternative_button_label(SharedString::from(suggestion.primary_button_label));
    ui.set_has_web_alternative(suggestion.web_fallback_url.is_some());
    ui.set_wine_estimate_note(SharedString::from(format!(
        "Membutuhkan unduhan sekitar {WINE_ESTIMATE_DOWNLOAD_MB} MB (disarankan ruang bebas minimal {} MB).",
        WINE_ESTIMATE_DOWNLOAD_MB * 2
    )));

    // Deteksi mode visual adaptif asinkron
    {
        let ui_weak = ui.as_weak();
        rt.spawn(async move {
            let hw = tokio::task::spawn_blocking(detect_hardware_profile)
                .await
                .unwrap_or_else(|_| detect_hardware_profile());
            let is_aesthetic = hw.recommended_mode == VisualMode::Aesthetic;
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(ui) = ui_weak.upgrade() {
                    ui.global::<ThemeState>().set_aesthetic_mode(is_aesthetic);
                }
            });
        });
    }

    // Buka alternatif native
    {
        let rt_c = rt.clone();
        let ui_weak = ui.as_weak();
        let prog = suggestion.launch_program;
        let prog_args = suggestion.launch_args;
        ui.on_open_native_alternative(move || {
            if !demo {
                rt_c.spawn(async move {
                    let _ = Command::new(prog).args(prog_args).spawn();
                });
            }
            if let Some(ui) = ui_weak.upgrade() {
                let _ = ui.hide();
            }
        });
    }

    // Buka alternatif web di Firefox ESR
    {
        let rt_c = rt.clone();
        let ui_weak = ui.as_weak();
        let web_url = suggestion.web_fallback_url;
        ui.on_open_web_alternative(move || {
            if let Some(url) = web_url
                && !demo
            {
                rt_c.spawn(async move {
                    let _ = Command::new("firefox-esr").arg(url).spawn();
                });
            }
            if let Some(ui) = ui_weak.upgrade() {
                let _ = ui.hide();
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        ui.on_request_wine_install(move || {
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_has_error(false);
                ui.set_show_wine_confirm(true);
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        ui.on_cancel_wine_install(move || {
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_show_wine_confirm(false);
            }
        });
    }

    // Konfirmasi pasang Wine opsional lewat `apt_runner` + preflight ruang disk & jaringan
    {
        let rt_c = rt.clone();
        let ui_weak = ui.as_weak();
        ui.on_confirm_wine_install(move || {
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_show_wine_confirm(false);
                ui.set_has_error(false);
                ui.set_is_installing_wine(true);
                ui.set_install_progress(0.1);
                ui.set_install_status(SharedString::from(
                    "Memeriksa ruang penyimpanan dan sambungan internet...",
                ));
            }

            let ui_cb = ui_weak.clone();
            rt_c.spawn(async move {
                if demo {
                    for (p, msg) in [
                        (0.35f32, "Mengunduh dukungan aplikasi Windows (~450 MB)..."),
                        (0.75, "Memasang komponen kompatibilitas..."),
                        (1.0, "Dukungan aplikasi Windows berhasil dipasang (simulasi)."),
                    ] {
                        let ui_p = ui_cb.clone();
                        let m = msg.to_string();
                        let _ = slint::invoke_from_event_loop(move || {
                            if let Some(ui) = ui_p.upgrade() {
                                ui.set_install_progress(p);
                                ui.set_install_status(SharedString::from(m));
                            }
                        });
                        tokio::time::sleep(Duration::from_millis(320)).await;
                    }
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(ui) = ui_cb.upgrade() {
                            ui.set_is_installing_wine(false);
                        }
                    });
                    return;
                }

                let check_path = if Path::new("/").exists() {
                    PathBuf::from("/")
                } else {
                    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
                };
                let preflight = run_preflight_check(
                    WINE_ESTIMATE_DOWNLOAD_MB,
                    &check_path,
                    Duration::from_secs(3),
                )
                .await;

                if !preflight.disk_sufficient {
                    let err = translate_preflight_disk_error(
                        preflight.available_disk_mb,
                        preflight.required_disk_mb,
                    );
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(ui) = ui_cb.upgrade() {
                            ui.set_is_installing_wine(false);
                            ui.set_has_error(true);
                            ui.set_error_title(SharedString::from(err.judul));
                            ui.set_error_description(SharedString::from(err.penjelasan));
                            ui.set_error_suggestion(SharedString::from(err.solusi));
                        }
                    });
                    return;
                }

                if !preflight.network_online {
                    let err = translate_preflight_offline_error();
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(ui) = ui_cb.upgrade() {
                            ui.set_is_installing_wine(false);
                            ui.set_has_error(true);
                            ui.set_error_title(SharedString::from(err.judul));
                            ui.set_error_description(SharedString::from(err.penjelasan));
                            ui.set_error_suggestion(SharedString::from(err.solusi));
                        }
                    });
                    return;
                }

                let (tx, mut rx) = mpsc::channel::<AptStreamEvent>(32);
                let pkgs = vec!["wine".to_string()];
                let handle =
                    tokio::spawn(async move { run_apt_update_and_install(&pkgs, tx).await });

                while let Some(ev) = rx.recv().await {
                    match ev {
                        AptStreamEvent::Progress(p) => {
                            let ui_p = ui_cb.clone();
                            let pct = f32::from(p.percent) / 100.0;
                            let msg = p.friendly_message;
                            let _ = slint::invoke_from_event_loop(move || {
                                if let Some(ui) = ui_p.upgrade() {
                                    ui.set_install_progress(pct);
                                    ui.set_install_status(SharedString::from(msg));
                                }
                            });
                        }
                        AptStreamEvent::Failed(err) => {
                            let ui_e = ui_cb.clone();
                            let _ = slint::invoke_from_event_loop(move || {
                                if let Some(ui) = ui_e.upgrade() {
                                    ui.set_is_installing_wine(false);
                                    ui.set_has_error(true);
                                    ui.set_error_title(SharedString::from(err.judul));
                                    ui.set_error_description(SharedString::from(err.penjelasan));
                                    ui.set_error_suggestion(SharedString::from(err.solusi));
                                }
                            });
                        }
                        AptStreamEvent::Finished => {
                            let ui_d = ui_cb.clone();
                            let _ = slint::invoke_from_event_loop(move || {
                                if let Some(ui) = ui_d.upgrade() {
                                    ui.set_is_installing_wine(false);
                                    ui.set_install_progress(1.0);
                                    ui.set_install_status(SharedString::from(
                                        "Dukungan aplikasi Windows berhasil dipasang.",
                                    ));
                                }
                            });
                        }
                        AptStreamEvent::TechnicalLine(_) => {}
                    }
                }
                let _ = handle.await;
            });
        });
    }

    {
        let ui_weak = ui.as_weak();
        ui.on_close_dialog(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let _ = ui.hide();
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
    fn exe_helper_ui_contains_zero_forbidden_linux_jargon() {
        let src = include_str!("../ui/exe_helper.slint");
        for literal in extract_quoted_strings(src) {
            let hits = find_forbidden_ui_jargon(&literal);
            assert!(
                hits.is_empty(),
                "forbidden jargon {hits:?} found in exe_helper.slint: {literal}"
            );
        }
    }
}
