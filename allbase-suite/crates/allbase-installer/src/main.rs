// ALLBASE OS Package & AppImage Installer (`allbase-installer`) — GPL-3.0-or-later

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod appimage;
mod installed;
mod package_meta;

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use allbase_core::apt_parser::parse_apt_event;
use allbase_core::error_translator::translate_error;
use allbase_core::hardware::{VisualMode, detect_hardware_profile};
use allbase_core::polkit::{PKEXEC_PATH, SANDBOXED_PATH_ENV};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;

use crate::appimage::install_appimage_async;
use crate::installed::{InstalledAppItem, load_installed_apps_async, remove_installed_app_async};
use crate::package_meta::{PackageKind, PackageMetadata, inspect_package_file_async};

#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod ui_generated {
    slint::include_modules!();
}

use ui_generated::{InstalledRowData, InstallerWindow, ThemeState};

fn parse_cli(args: &[String]) -> (Option<PathBuf>, bool, bool) {
    let mut file_path = None;
    let mut demo = false;
    let mut help = false;
    for arg in args {
        match arg.as_str() {
            "--demo" => demo = true,
            "-h" | "--help" => help = true,
            other if !other.starts_with('-') && file_path.is_none() => {
                file_path = Some(PathBuf::from(other));
            }
            _ => {}
        }
    }
    (file_path, demo, help)
}

fn filter_installed_rows(all: &[InstalledAppItem], query: &str) -> Vec<InstalledRowData> {
    let q = query.trim().to_ascii_lowercase();
    all.iter()
        .filter(|item| {
            q.is_empty()
                || item.name.to_ascii_lowercase().contains(&q)
                || item.subtitle.to_ascii_lowercase().contains(&q)
                || item.kind_badge.to_ascii_lowercase().contains(&q)
        })
        .map(|item| InstalledRowData {
            id: SharedString::from(item.id.as_str()),
            name: SharedString::from(item.name.as_str()),
            subtitle: SharedString::from(item.subtitle.as_str()),
            kind_badge: SharedString::from(item.kind_badge.as_str()),
            protected_core: item.protected_core,
        })
        .collect()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (file_arg, demo, help) = parse_cli(&args);

    if help {
        println!("allbase-installer — Pemasang Aplikasi ALLBASE OS (<berkas.deb|AppImage> | --demo)");
        return Ok(());
    }

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;
    let rt = runtime.handle().clone();

    let ui = InstallerWindow::new()?;
    ui.set_demo_mode(demo);

    let loaded_meta: Arc<Mutex<Option<PackageMetadata>>> = Arc::new(Mutex::new(None));
    let launched_exec: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let installed_list: Arc<Mutex<Vec<InstalledAppItem>>> = Arc::new(Mutex::new(Vec::new()));

    // Inisialisasi asinkron: deteksi RAM adaptif, muat metadata berkas (jika ada), & daftar terpasang.
    {
        let ui_weak = ui.as_weak();
        let meta_arc = Arc::clone(&loaded_meta);
        let list_arc = Arc::clone(&installed_list);

        rt.spawn(async move {
            let hw = tokio::task::spawn_blocking(detect_hardware_profile)
                .await
                .unwrap_or_else(|_| detect_hardware_profile());
            let is_aesthetic = hw.recommended_mode == VisualMode::Aesthetic;

            let apps = load_installed_apps_async().await;
            let initial_rows = filter_installed_rows(&apps, "");
            if let Ok(mut guard) = list_arc.lock() {
                *guard = apps;
            }

            let inspected: Option<Result<PackageMetadata, String>> = if demo && file_arg.is_none() {
                Some(Ok(PackageMetadata {
                    kind: PackageKind::AppImage,
                    name: "Catatan Modern".into(),
                    package_id: "catatan-modern".into(),
                    version: "1.7.7".into(),
                    size_label: "84.2 MB".into(),
                    description: "Aplikasi catatan pribadi modern yang akan disimpan rapi di folder Aplikasi Anda dan ditambahkan ke menu utama.".into(),
                    source_trusted: false,
                    file_path: PathBuf::from("CatatanModern-1.7.7.AppImage"),
                    launch_hint: String::new(),
                }))
            } else if let Some(path) = file_arg {
                Some(inspect_package_file_async(&path).await)
            } else {
                None
            };

            let _ = slint::invoke_from_event_loop(move || {
                if let Some(ui) = ui_weak.upgrade() {
                    ui.global::<ThemeState>().set_aesthetic_mode(is_aesthetic);
                    ui.set_installed_rows(ModelRc::from(Rc::new(VecModel::from(initial_rows))));

                    match inspected {
                        Some(Ok(meta)) => {
                            ui.set_active_tab(0);
                            ui.set_has_package_loaded(true);
                            ui.set_pkg_name(SharedString::from(meta.name.as_str()));
                            ui.set_pkg_version(SharedString::from(meta.version.as_str()));
                            ui.set_pkg_size(SharedString::from(meta.size_label.as_str()));
                            ui.set_pkg_kind_label(SharedString::from(meta.kind.label_id()));
                            ui.set_pkg_description(SharedString::from(meta.description.as_str()));
                            ui.set_pkg_source_trusted(meta.source_trusted);
                            if let Ok(mut guard) = meta_arc.lock() {
                                *guard = Some(meta);
                            }
                        }
                        Some(Err(err_msg)) => {
                            ui.set_active_tab(0);
                            ui.set_has_package_loaded(false);
                            ui.set_has_error(true);
                            ui.set_error_title(SharedString::from("Berkas Tidak Dapat Dibuka"));
                            ui.set_error_description(SharedString::from(err_msg));
                            ui.set_error_suggestion(SharedString::from(
                                "Pastikan berkas selesai diunduh dengan sempurna lalu coba lagi.",
                            ));
                        }
                        None => {
                            ui.set_active_tab(1);
                        }
                    }
                }
            });
        });
    }

    // Callback pasang berkas (.deb atau .AppImage)
    {
        let rt_c = rt.clone();
        let ui_weak = ui.as_weak();
        let meta_arc = Arc::clone(&loaded_meta);
        let exec_arc = Arc::clone(&launched_exec);

        ui.on_start_package_install(move || {
            let meta_opt = meta_arc.lock().ok().and_then(|g| g.clone());
            let Some(meta) = meta_opt else {
                return;
            };

            if let Some(ui) = ui_weak.upgrade() {
                ui.set_has_error(false);
                ui.set_is_busy(true);
                ui.set_wizard_step(1);
                ui.set_install_progress(0.12);
                ui.set_install_status(SharedString::from("Memeriksa berkas aplikasi..."));
                ui.set_detail_log(SharedString::from(""));
            }

            let ui_cb = ui_weak.clone();
            let exec_store = Arc::clone(&exec_arc);
            rt_c.spawn(async move {
                if demo {
                    for (pct, msg) in [
                        (0.35f32, "Menyalin aplikasi ke folder Aplikasi Anda..."),
                        (0.70, "Menyiapkan ikon dan pintasan menu utama..."),
                        (1.0, "Pemasangan selesai."),
                    ] {
                        let ui_p = ui_cb.clone();
                        let m = msg.to_string();
                        let _ = slint::invoke_from_event_loop(move || {
                            if let Some(ui) = ui_p.upgrade() {
                                ui.set_install_progress(pct);
                                ui.set_install_status(SharedString::from(m));
                            }
                        });
                        tokio::time::sleep(Duration::from_millis(280)).await;
                    }
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(ui) = ui_cb.upgrade() {
                            ui.set_is_busy(false);
                            ui.set_wizard_step(2);
                        }
                    });
                    return;
                }

                match meta.kind {
                    PackageKind::AppImage => match install_appimage_async(&meta).await {
                        Ok(done) => {
                            if let Ok(mut g) = exec_store.lock() {
                                *g = Some(done.binary_path.to_string_lossy().to_string());
                            }
                            let _ = slint::invoke_from_event_loop(move || {
                                if let Some(ui) = ui_cb.upgrade() {
                                    ui.set_is_busy(false);
                                    ui.set_install_progress(1.0);
                                    ui.set_wizard_step(2);
                                }
                            });
                        }
                        Err(err) => {
                            let _ = slint::invoke_from_event_loop(move || {
                                if let Some(ui) = ui_cb.upgrade() {
                                    ui.set_is_busy(false);
                                    ui.set_wizard_step(0);
                                    ui.set_has_error(true);
                                    ui.set_error_title(SharedString::from("Pemasangan Gagal"));
                                    ui.set_error_description(SharedString::from(err));
                                    ui.set_error_suggestion(SharedString::from(
                                        "Periksa ruang penyimpanan Anda lalu coba lagi.",
                                    ));
                                }
                            });
                        }
                    },
                    PackageKind::Deb => {
                        let spawn_res = Command::new(PKEXEC_PATH)
                            .args(["/usr/bin/apt-get", "install", "-y", "--"])
                            .arg(&meta.file_path)
                            .env_clear()
                            .env("PATH", SANDBOXED_PATH_ENV)
                            .env("LC_ALL", "C")
                            .env("LANG", "C.UTF-8")
                            .env("DEBIAN_FRONTEND", "noninteractive")
                            .stdin(std::process::Stdio::null())
                            .stdout(std::process::Stdio::piped())
                            .stderr(std::process::Stdio::piped())
                            .spawn();

                        let Ok(mut child) = spawn_res else {
                            let err = translate_error(None, "failed to launch installer");
                            let _ = slint::invoke_from_event_loop(move || {
                                if let Some(ui) = ui_cb.upgrade() {
                                    ui.set_is_busy(false);
                                    ui.set_wizard_step(0);
                                    ui.set_has_error(true);
                                    ui.set_error_title(SharedString::from(err.judul));
                                    ui.set_error_description(SharedString::from(err.penjelasan));
                                    ui.set_error_suggestion(SharedString::from(err.solusi));
                                }
                            });
                            return;
                        };

                        // Baca stdout dan stderr secara paralel agar pipa stderr tidak pernah deadlock
                        // dan seluruh pesan galat (mis. Polkit/dpkg lock) diteruskan ke `translate_error`.
                        let (log_tx, mut log_rx) = tokio::sync::mpsc::channel::<(bool, String)>(64);
                        let stdout_pipe = child.stdout.take();
                        let stderr_pipe = child.stderr.take();

                        let tx_out = log_tx.clone();
                        let stdout_task = tokio::spawn(async move {
                            let mut collected = String::new();
                            if let Some(out) = stdout_pipe {
                                let mut lines = BufReader::new(out).lines();
                                while let Ok(Some(line)) = lines.next_line().await {
                                    if collected.len() < 16_384 {
                                        collected.push_str(&line);
                                        collected.push('\n');
                                    }
                                    let _ = tx_out.send((true, line)).await;
                                }
                            }
                            collected
                        });

                        let tx_err = log_tx;
                        let stderr_task = tokio::spawn(async move {
                            let mut collected = String::new();
                            if let Some(err) = stderr_pipe {
                                let mut lines = BufReader::new(err).lines();
                                while let Ok(Some(line)) = lines.next_line().await {
                                    if collected.len() < 16_384 {
                                        collected.push_str(&line);
                                        collected.push('\n');
                                    }
                                    let _ = tx_err.send((false, line)).await;
                                }
                            }
                            collected
                        });

                        let mut log_buf = String::new();
                        while let Some((is_stdout, line)) = log_rx.recv().await {
                            let parsed = if is_stdout {
                                parse_apt_event(&line)
                            } else {
                                None
                            };
                            let updated_log = if log_buf.len() < 32_768 {
                                log_buf.push_str(&line);
                                log_buf.push('\n');
                                Some(log_buf.clone())
                            } else {
                                None
                            };
                            if updated_log.is_some() || parsed.is_some() {
                                let ui_p = ui_cb.clone();
                                let _ = slint::invoke_from_event_loop(move || {
                                    if let Some(ui) = ui_p.upgrade() {
                                        if let Some(log_copy) = updated_log {
                                            ui.set_detail_log(SharedString::from(log_copy));
                                        }
                                        if let Some(ev) = parsed {
                                            ui.set_install_progress(f32::from(ev.percent) / 100.0);
                                            ui.set_install_status(SharedString::from(
                                                ev.friendly_message,
                                            ));
                                        }
                                    }
                                });
                            }
                        }

                        let status = child.wait().await.ok();
                        let out_log = stdout_task.await.unwrap_or_default();
                        let err_log = stderr_task.await.unwrap_or_default();
                        if status.is_some_and(|s| s.success()) {
                            if let Ok(mut g) = exec_store.lock() {
                                *g = Some(meta.launch_hint.clone());
                            }
                            let _ = slint::invoke_from_event_loop(move || {
                                if let Some(ui) = ui_cb.upgrade() {
                                    ui.set_is_busy(false);
                                    ui.set_install_progress(1.0);
                                    ui.set_wizard_step(2);
                                }
                            });
                        } else {
                            let combined = format!("{err_log}\n{out_log}");
                            let err = translate_error(status.and_then(|s| s.code()), &combined);
                            let _ = slint::invoke_from_event_loop(move || {
                                if let Some(ui) = ui_cb.upgrade() {
                                    ui.set_is_busy(false);
                                    ui.set_wizard_step(0);
                                    ui.set_has_error(true);
                                    ui.set_error_title(SharedString::from(err.judul));
                                    ui.set_error_description(SharedString::from(err.penjelasan));
                                    ui.set_error_suggestion(SharedString::from(err.solusi));
                                }
                            });
                        }
                    }
                }
            });
        });
    }

    // Callback buka aplikasi setelah selesai
    {
        let exec_arc = Arc::clone(&launched_exec);
        let ui_weak = ui.as_weak();
        let rt_c = rt.clone();
        ui.on_open_installed_app(move || {
            let cmd_opt = exec_arc.lock().ok().and_then(|g| g.clone());
            if let Some(cmd) = cmd_opt
                && !cmd.is_empty()
                && !demo
            {
                rt_c.spawn(async move {
                    let _ = Command::new(cmd).spawn();
                });
            }
            if let Some(ui) = ui_weak.upgrade() {
                let _ = ui.hide();
            }
        });
    }

    {
        let ui_weak = ui.as_weak();
        ui.on_close_wizard(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let _ = ui.hide();
            }
        });
    }

    // Callback pencarian tab Aplikasi Terpasang
    {
        let ui_weak = ui.as_weak();
        let list_arc = Arc::clone(&installed_list);
        ui.on_search_changed(move |query| {
            let rows = list_arc
                .lock()
                .map(|g| filter_installed_rows(&g, query.as_str()))
                .unwrap_or_default();
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_installed_rows(ModelRc::from(Rc::new(VecModel::from(rows))));
            }
        });
    }

    // Callback hapus aplikasi 1-klik dengan guard proteksi paket inti
    {
        let rt_c = rt.clone();
        let ui_weak = ui.as_weak();
        let list_arc = Arc::clone(&installed_list);

        ui.on_remove_app(move |app_id| {
            let id_str = app_id.to_string();
            let target = list_arc
                .lock()
                .ok()
                .and_then(|g| g.iter().find(|i| i.id == id_str).cloned());
            let Some(item) = target else {
                return;
            };

            if let Some(ui) = ui_weak.upgrade() {
                ui.set_is_busy(true);
                ui.set_status_notice(SharedString::from(format!(
                    "Menghapus '{}'...",
                    item.name
                )));
            }

            let ui_cb = ui_weak.clone();
            let list_clone = Arc::clone(&list_arc);
            rt_c.spawn(async move {
                let result = if demo {
                    if item.protected_core {
                        Err("Aplikasi inti sistem dilindungi agar komputer tetap stabil.".into())
                    } else {
                        Ok(format!("Aplikasi '{}' dihapus (simulasi).", item.name))
                    }
                } else {
                    remove_installed_app_async(&item).await
                };

                let updated_rows = if result.is_ok() {
                    if let Ok(mut guard) = list_clone.lock() {
                        guard.retain(|i| i.id != id_str);
                        Some(filter_installed_rows(&guard, ""))
                    } else {
                        None
                    }
                } else {
                    None
                };

                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ui) = ui_cb.upgrade() {
                        ui.set_is_busy(false);
                        if let Some(rows) = updated_rows {
                            ui.set_installed_rows(ModelRc::from(Rc::new(VecModel::from(rows))));
                        }
                        match result {
                            Ok(msg) => {
                                ui.set_has_error(false);
                                ui.set_status_notice(SharedString::from(msg));
                            }
                            Err(err) => {
                                ui.set_has_error(true);
                                ui.set_error_title(SharedString::from("Tidak Dapat Dihapus"));
                                ui.set_error_description(SharedString::from(err));
                                ui.set_error_suggestion(SharedString::from(
                                    "Pilih aplikasi tambahan lain yang tidak dibutuhkan.",
                                ));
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
    fn installer_ui_contains_zero_forbidden_linux_jargon() {
        let src = include_str!("../ui/installer.slint");
        for literal in extract_quoted_strings(src) {
            let hits = find_forbidden_ui_jargon(&literal);
            assert!(
                hits.is_empty(),
                "forbidden jargon {hits:?} found in installer.slint: {literal}"
            );
        }
    }
}
