// ALLBASE OS First-Boot 1-Klik Profil Setup (`allbase-setup`) — GPL-3.0-or-later
// Seluruh operasi I/O, preflight, apt_runner, dan rollback berjalan di runtime Tokio
// lalu memperbarui antarmuka Slint 1.19 melalui `slint::invoke_from_event_loop`.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use allbase_core::apt_parser::{InstallStage, parse_apt_event};
use allbase_core::apt_runner::{
    AptStreamEvent, run_apt_remove_streaming, run_apt_update_and_install,
};
use allbase_core::error_translator::{
    FriendlyError, translate_preflight_disk_error, translate_preflight_offline_error,
};
use allbase_core::hardware::{VisualMode, detect_hardware_profile};
use allbase_core::preflight::{evaluate_disk_requirement, run_preflight_check};
use allbase_core::profiles::{
    PostInstallAction, ProfileSpec, load_embedded_profiles, load_profiles_from_dir,
};
use allbase_core::rollback::{
    InstalledProfileRecord, build_rollback_plan_from_path_async, diff_newly_installed,
    record_profile_install_async, remove_profile_from_ledger_async,
    snapshot_installed_packages_async,
};
use allbase_core::system_paths::{
    applications_dir, installed_profiles_ledger_path, is_onboarding_done,
    mark_onboarding_done_async, onboarding_done_flag_path,
};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use tokio::sync::mpsc;

#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod ui_generated {
    slint::include_modules!();
}

use ui_generated::{InstalledSummaryItem, ProfileCardData, SetupWindow, ThemeState};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CliOptions {
    force: bool,
    demo: bool,
    show_help: bool,
}

fn parse_cli_args(args: &[String]) -> CliOptions {
    let mut opts = CliOptions {
        force: false,
        demo: false,
        show_help: false,
    };

    for arg in args {
        match arg.as_str() {
            "--force" => opts.force = true,
            "--demo" => opts.demo = true,
            "-h" | "--help" => opts.show_help = true,
            _ => {}
        }
    }

    opts
}

struct SetupState {
    profiles: Vec<ProfileSpec>,
    selected_flags: Vec<bool>,
    recommended_ultra_lite: bool,
    available_disk_mb: u64,
    network_online: bool,
    installed_profile_ids: Vec<String>,
    demo_mode: bool,
    ledger_path: PathBuf,
    flag_path: PathBuf,
}

impl SetupState {
    fn selected_profiles(&self) -> Vec<ProfileSpec> {
        self.profiles
            .iter()
            .zip(self.selected_flags.iter())
            .filter(|(_, sel)| **sel)
            .map(|(p, _)| p.clone())
            .collect()
    }

    fn selected_estimate_mb(&self) -> u64 {
        self.profiles
            .iter()
            .zip(self.selected_flags.iter())
            .filter(|(_, sel)| **sel)
            .map(|(p, _)| p.estimasi_mb)
            .sum()
    }

    fn build_profile_cards(&self) -> Vec<ProfileCardData> {
        self.profiles
            .iter()
            .zip(self.selected_flags.iter())
            .map(|(p, &sel)| ProfileCardData {
                id: SharedString::from(p.id.as_str()),
                name: SharedString::from(p.nama.as_str()),
                description: SharedString::from(p.deskripsi.as_str()),
                icon_glyph: SharedString::from(p.ikon.as_str()),
                estimate_label: SharedString::from(format!("~{} MB", p.estimasi_mb)),
                selected: sel,
                recommended: self.recommended_ultra_lite && p.id == "ultra_lite",
            })
            .collect()
    }
}

fn sync_selection_ui(ui: &SetupWindow, state: &SetupState) {
    let cards = state.build_profile_cards();
    let selected_count = state.selected_flags.iter().filter(|s| **s).count();
    let est_mb = state.selected_estimate_mb();

    let model = Rc::new(VecModel::from(cards));
    ui.set_profile_items(ModelRc::from(model));
    ui.set_selected_count(i32::try_from(selected_count).unwrap_or(0));

    if selected_count == 0 {
        ui.set_selected_estimate_label(SharedString::from("Belum ada profil dipilih"));
        ui.set_disk_sufficient(true);
        ui.set_disk_warning_text(SharedString::from(""));
    } else {
        ui.set_selected_estimate_label(SharedString::from(format!(
            "{selected_count} profil dipilih (perkiraan unduhan ~{est_mb} MB)"
        )));

        match evaluate_disk_requirement(state.available_disk_mb, est_mb) {
            Ok(_) => {
                ui.set_disk_sufficient(true);
                ui.set_disk_warning_text(SharedString::from(""));
            }
            Err(_) => {
                let err = translate_preflight_disk_error(
                    state.available_disk_mb,
                    est_mb.saturating_mul(2),
                );
                ui.set_disk_sufficient(false);
                ui.set_disk_warning_text(SharedString::from(err.penjelasan));
            }
        }
    }
}

fn format_disk_gb(mb: u64) -> String {
    let gb = (mb as f64) / 1024.0;
    format!("Ruang penyimpanan tersedia: {gb:.1} GB")
}

fn resolve_profiles_disk_dir() -> PathBuf {
    let system_dir = PathBuf::from("/usr/share/allbase/profiles");
    if system_dir.is_dir() {
        return system_dir;
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../profiles")
}

fn sanitize_desktop_slug(name: &str) -> String {
    let mut slug = String::new();
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
        } else if !slug.ends_with('-') {
            slug.push('-');
        }
    }
    let trimmed = slug.trim_matches('-');
    if trimmed.is_empty() {
        "webapp".to_string()
    } else {
        trimmed.to_string()
    }
}

fn sanitize_webapp_name(input: &str) -> String {
    let cleaned: String = input
        .chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .to_string();
    if cleaned.is_empty() {
        "Aplikasi Web".to_string()
    } else {
        cleaned
    }
}

fn validate_and_escape_webapp_url(url: &str) -> Result<String, std::io::Error> {
    let valid = url.starts_with("https://")
        && url.len() > "https://".len()
        && !url.chars().any(|c| {
            c.is_whitespace()
                || c.is_control()
                || matches!(c, '"' | '\'' | ';' | '`' | '$' | '|' | '\\' | '<' | '>')
        });
    if !valid {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "invalid webapp url",
        ));
    }
    Ok(url.replace('%', "%%"))
}

/// Membuat berkas pintasan `.desktop` WebApp aman pada `~/.local/share/applications/` (tanpa `sh -c`)
/// dengan sanitasi baris baru, karakter kontrol, dan validasi URL HTTPS ketat.
async fn create_webapp_desktop_file(
    apps_dir: &Path,
    nama: &str,
    url: &str,
    kiosk_mode: bool,
) -> Result<String, std::io::Error> {
    let safe_name = sanitize_webapp_name(nama);
    let safe_url = validate_and_escape_webapp_url(url)?;

    tokio::fs::create_dir_all(apps_dir).await?;
    let slug = sanitize_desktop_slug(&safe_name);
    let file_name = format!("allbase-webapp-{slug}.desktop");
    let file_path = apps_dir.join(&file_name);

    let exec_line = if kiosk_mode {
        format!("firefox-esr --kiosk -- \"{safe_url}\"")
    } else {
        format!("firefox-esr --new-window -- \"{safe_url}\"")
    };

    let content = format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name={safe_name}\n\
         Comment=Pintasan aplikasi web ALLBASE OS\n\
         Exec={exec_line}\n\
         Icon=web-browser\n\
         Terminal=false\n\
         Categories=Network;WebBrowser;\n"
    );

    tokio::fs::write(&file_path, content).await?;
    Ok(file_name)
}

fn build_summary_items(profiles: &[ProfileSpec]) -> Vec<InstalledSummaryItem> {
    let mut items = Vec::new();
    for profile in profiles {
        items.push(InstalledSummaryItem {
            title: SharedString::from(profile.nama.as_str()),
            subtitle: SharedString::from(format!(
                "{} aplikasi & optimasi telah disiapkan.",
                profile.packages.len()
            )),
            kind_label: SharedString::from("Profil"),
            badge_glyph: SharedString::from(profile.ikon.as_str()),
        });

        for web in &profile.webapps {
            items.push(InstalledSummaryItem {
                title: SharedString::from(web.nama.as_str()),
                subtitle: SharedString::from(format!("Pintasan cepat siap dibuka ({})", web.url)),
                kind_label: SharedString::from("Aplikasi Web"),
                badge_glyph: SharedString::from(web.ikon.as_str()),
            });
        }
    }
    items
}

fn push_error_to_ui(ui_weak: &slint::Weak<SetupWindow>, err: FriendlyError) {
    let ui_clone = ui_weak.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(ui) = ui_clone.upgrade() {
            ui.set_is_busy(false);
            ui.set_has_error(true);
            ui.set_error_title(SharedString::from(err.judul));
            ui.set_error_description(SharedString::from(err.penjelasan));
            ui.set_error_suggestion(SharedString::from(err.solusi));
            ui.set_error_retryable(err.dapat_diulang);
            ui.set_install_status_text(SharedString::from(
                "Proses berhenti sementara karena terjadi kendala.",
            ));
        }
    });
}

/// Menjalankan simulasi realistis alur pemasangan profil untuk `--demo` tanpa memanggil `pkexec`/`apt`.
async fn run_demo_installation(
    selected: Vec<ProfileSpec>,
    ledger_path: PathBuf,
    ui_weak: slint::Weak<SetupWindow>,
    state: Arc<Mutex<SetupState>>,
) {
    let total = selected.len().max(1);
    let mut technical_buffer = String::new();
    let mut installed_ids = Vec::new();

    for (idx, profile) in selected.iter().enumerate() {
        let header = format!(
            "Menyiapkan {} ({} dari {})...",
            profile.nama,
            idx + 1,
            total
        );
        let ui_h = ui_weak.clone();
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(ui) = ui_h.upgrade() {
                ui.set_active_profile_label(SharedString::from(header));
            }
        });

        let first_pkg = profile
            .packages
            .first()
            .map(String::as_str)
            .unwrap_or("libreoffice-writer");
        let simulated_lines = [
            "Hit:1 http://deb.debian.org/debian trixie InRelease".to_string(),
            "Reading package lists... Done".to_string(),
            format!(
                "Get:2 http://deb.debian.org/debian trixie/main amd64 {first_pkg} amd64 1.0 [12 MB]"
            ),
            "Fetched 12.0 MB in 1s (12.0 MB/s)".to_string(),
            format!("Unpacking {first_pkg} (1.0) ..."),
            format!("Setting up {first_pkg} (1.0) ..."),
            "Processing triggers for desktop-file-utils (0.28-1) ...".to_string(),
        ];

        for raw_line in simulated_lines {
            technical_buffer.push_str("[simulasi] ");
            technical_buffer.push_str(&raw_line);
            technical_buffer.push('\n');

            if let Some(ev) = parse_apt_event(&raw_line) {
                let overall = ((idx as f32 + f32::from(ev.percent) / 100.0) / total as f32)
                    .clamp(0.0, 1.0);
                let pct_num = (overall * 100.0).round() as u32;
                let stage_idx = ev.stage.index();
                let msg = ev.friendly_message;
                let log_copy = technical_buffer.clone();
                let ui_p = ui_weak.clone();

                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ui) = ui_p.upgrade() {
                        ui.set_current_stage_index(stage_idx);
                        ui.set_install_progress(overall);
                        ui.set_install_percent_label(SharedString::from(format!("{pct_num}%")));
                        ui.set_install_status_text(SharedString::from(msg));
                        ui.set_technical_log_text(SharedString::from(log_copy));
                    }
                });
            }

            tokio::time::sleep(Duration::from_millis(220)).await;
        }

        let unix_now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let record = InstalledProfileRecord {
            profile_id: profile.id.clone(),
            profile_name: profile.nama.clone(),
            installed_at_unix: unix_now,
            newly_installed_packages: profile.packages.clone(),
            created_webapp_files: profile
                .webapps
                .iter()
                .map(|w| format!("allbase-webapp-{}.desktop", sanitize_desktop_slug(&w.nama)))
                .collect(),
        };
        let _ = record_profile_install_async(&ledger_path, record).await;
        installed_ids.push(profile.id.clone());
    }

    if let Ok(mut guard) = state.lock() {
        guard.installed_profile_ids = installed_ids;
    }

    let summary = build_summary_items(&selected);
    let ui_done = ui_weak.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(ui) = ui_done.upgrade() {
            ui.set_is_busy(false);
            ui.set_install_progress(1.0);
            ui.set_install_percent_label(SharedString::from("100%"));
            ui.set_current_stage_index(InstallStage::Finalizing.index());
            ui.set_summary_items(ModelRc::from(Rc::new(VecModel::from(summary))));
            ui.set_can_rollback(true);
            ui.set_rollback_notice(SharedString::from(""));
            ui.set_completion_headline(SharedString::from("Simulasi Penyiapan Selesai"));
            ui.set_completion_subtitle(SharedString::from(
                "Mode simulasi selesai tanpa mengubah paket sistem. Ledger pembatalan uji juga telah dicatat.",
            ));
            ui.set_active_screen(2);
        }
    });
}

/// Menjalankan pemasangan profil nyata di Linux ALLBASE OS melalui `pkexec` + `apt_runner` + `rollback`.
async fn run_live_installation(
    selected: Vec<ProfileSpec>,
    ledger_path: PathBuf,
    ui_weak: slint::Weak<SetupWindow>,
    state: Arc<Mutex<SetupState>>,
) {
    let est_mb: u64 = selected.iter().map(|p| p.estimasi_mb).sum();
    let check_path = if Path::new("/").exists() {
        PathBuf::from("/")
    } else {
        std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
    };

    let preflight = run_preflight_check(est_mb, &check_path, Duration::from_secs(3)).await;
    if !preflight.disk_sufficient {
        push_error_to_ui(
            &ui_weak,
            translate_preflight_disk_error(preflight.available_disk_mb, preflight.required_disk_mb),
        );
        return;
    }
    if !preflight.network_online {
        push_error_to_ui(&ui_weak, translate_preflight_offline_error());
        return;
    }

    let total = selected.len().max(1);
    let mut installed_ids = Vec::new();
    let mut technical_buffer = String::new();
    let apps_dir = applications_dir();

    for (idx, profile) in selected.iter().enumerate() {
        let header = format!(
            "Menyiapkan {} ({} dari {})...",
            profile.nama,
            idx + 1,
            total
        );
        let ui_h = ui_weak.clone();
        let _ = slint::invoke_from_event_loop(move || {
            if let Some(ui) = ui_h.upgrade() {
                ui.set_active_profile_label(SharedString::from(header));
                ui.set_current_stage_index(InstallStage::Preparing.index());
            }
        });

        let before_snapshot = snapshot_installed_packages_async().await.unwrap_or_default();

        let (tx, mut rx) = mpsc::channel::<AptStreamEvent>(64);
        let pkgs = profile.packages.clone();
        let runner_handle = tokio::spawn(async move { run_apt_update_and_install(&pkgs, tx).await });

        let mut failed_err: Option<FriendlyError> = None;
        while let Some(event) = rx.recv().await {
            match event {
                AptStreamEvent::Progress(ev) => {
                    let overall = ((idx as f32 + f32::from(ev.percent) / 100.0) / total as f32)
                        .clamp(0.0, 1.0);
                    let pct_num = (overall * 100.0).round() as u32;
                    let stage_idx = ev.stage.index();
                    let msg = ev.friendly_message;
                    let ui_p = ui_weak.clone();
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(ui) = ui_p.upgrade() {
                            ui.set_current_stage_index(stage_idx);
                            ui.set_install_progress(overall);
                            ui.set_install_percent_label(SharedString::from(format!("{pct_num}%")));
                            ui.set_install_status_text(SharedString::from(msg));
                        }
                    });
                }
                AptStreamEvent::TechnicalLine(line) => {
                    if technical_buffer.len() < 32_768 {
                        technical_buffer.push_str(&line);
                        technical_buffer.push('\n');
                    }
                    let log_copy = technical_buffer.clone();
                    let ui_l = ui_weak.clone();
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(ui) = ui_l.upgrade() {
                            ui.set_technical_log_text(SharedString::from(log_copy));
                        }
                    });
                }
                AptStreamEvent::Failed(err) => {
                    failed_err = Some(err);
                }
                AptStreamEvent::Finished => {}
            }
        }

        let runner_res = runner_handle.await.unwrap_or_else(|_| {
            Err(FriendlyError {
                judul: "Proses Terhenti".into(),
                penjelasan: "Layanan pemasangan aplikasi berhenti sebelum selesai.".into(),
                solusi: "Tekan Coba Lagi untuk melanjutkan pemasangan.".into(),
                dapat_diulang: true,
            })
        });

        if let Some(err) = failed_err.or_else(|| runner_res.err()) {
            push_error_to_ui(&ui_weak, err);
            return;
        }

        // Buat pintasan WebApp dari post_install_actions secara aman (non-root)
        let mut created_webapps = Vec::new();
        for action in &profile.post_install_actions {
            if let PostInstallAction::CreateWebApp {
                nama,
                url,
                kiosk_mode,
                ..
            } = action
                && let Ok(fname) =
                    create_webapp_desktop_file(&apps_dir, nama, url, *kiosk_mode).await
            {
                created_webapps.push(fname);
            }
        }

        let after_snapshot = snapshot_installed_packages_async().await.unwrap_or_default();
        let newly_installed = diff_newly_installed(&before_snapshot, &after_snapshot);

        let unix_now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let record = InstalledProfileRecord {
            profile_id: profile.id.clone(),
            profile_name: profile.nama.clone(),
            installed_at_unix: unix_now,
            newly_installed_packages: newly_installed,
            created_webapp_files: created_webapps,
        };
        let _ = record_profile_install_async(&ledger_path, record).await;
        installed_ids.push(profile.id.clone());
    }

    if let Ok(mut guard) = state.lock() {
        guard.installed_profile_ids = installed_ids;
    }

    let summary = build_summary_items(&selected);
    let ui_done = ui_weak.clone();
    let _ = slint::invoke_from_event_loop(move || {
        if let Some(ui) = ui_done.upgrade() {
            ui.set_is_busy(false);
            ui.set_install_progress(1.0);
            ui.set_install_percent_label(SharedString::from("100%"));
            ui.set_current_stage_index(InstallStage::Finalizing.index());
            ui.set_summary_items(ModelRc::from(Rc::new(VecModel::from(summary))));
            ui.set_can_rollback(true);
            ui.set_rollback_notice(SharedString::from(""));
            ui.set_active_screen(2);
        }
    });
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let raw_args: Vec<String> = std::env::args().skip(1).collect();
    let cli = parse_cli_args(&raw_args);

    if cli.show_help {
        println!(
            "allbase-setup — Asisten Penyiapan Awal 1-Klik Profil ALLBASE OS\n\
             Opsi:\n\
             \t--force    Jalankan ulang meski penyiapan awal sudah pernah selesai\n\
             \t--demo     Jalankan mode simulasi antarmuka tanpa mengubah paket sistem"
        );
        return Ok(());
    }

    let flag_path = onboarding_done_flag_path();
    if !cli.force && !cli.demo && is_onboarding_done(&flag_path) {
        return Ok(());
    }

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;
    let rt_handle = runtime.handle().clone();

    let ui = SetupWindow::new()?;
    ui.set_demo_mode(cli.demo);

    let ledger_path = if cli.demo {
        std::env::temp_dir()
            .join("allbase-setup-demo")
            .join("installed_profiles.json")
    } else {
        installed_profiles_ledger_path()
    };

    let shared_state = Arc::new(Mutex::new(SetupState {
        profiles: Vec::new(),
        selected_flags: Vec::new(),
        recommended_ultra_lite: false,
        available_disk_mb: 10_240,
        network_online: true,
        installed_profile_ids: Vec::new(),
        demo_mode: cli.demo,
        ledger_path,
        flag_path,
    }));

    // Inisialisasi asinkron: deteksi RAM adaptif, muat 4 profil TOML, dan jalankan preflight disk/jaringan.
    {
        let ui_weak = ui.as_weak();
        let state = Arc::clone(&shared_state);
        let is_demo = cli.demo;

        rt_handle.spawn(async move {
            let hw = tokio::task::spawn_blocking(detect_hardware_profile)
                .await
                .unwrap_or_else(|_| detect_hardware_profile());

            let profiles_dir = resolve_profiles_disk_dir();
            let loaded_profiles = match load_profiles_from_dir(&profiles_dir).await {
                Ok(list) if !list.is_empty() => list,
                _ => load_embedded_profiles().unwrap_or_default(),
            };

            let check_path = if Path::new("/").exists() {
                PathBuf::from("/")
            } else {
                std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
            };
            let preflight = run_preflight_check(0, &check_path, Duration::from_secs(2)).await;

            let is_aesthetic = hw.recommended_mode == VisualMode::Aesthetic;
            let low_ram = hw.total_ram_mib < 3584;
            let mut selected_flags = vec![false; loaded_profiles.len()];
            for (i, p) in loaded_profiles.iter().enumerate() {
                if (low_ram && p.id == "ultra_lite") || (!low_ram && p.id == "kantor") {
                    selected_flags[i] = true;
                }
            }

            let net_online = if is_demo { true } else { preflight.network_online };
            let disk_mb = preflight.available_disk_mb;

            if let Ok(mut guard) = state.lock() {
                guard.profiles = loaded_profiles;
                guard.selected_flags = selected_flags;
                guard.recommended_ultra_lite = low_ram;
                guard.available_disk_mb = disk_mb;
                guard.network_online = net_online;
            }

            let state_ui = Arc::clone(&state);
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(ui) = ui_weak.upgrade() {
                    ui.global::<ThemeState>().set_aesthetic_mode(is_aesthetic);
                    ui.set_disk_summary_label(SharedString::from(format_disk_gb(disk_mb)));
                    ui.set_network_online(net_online);
                    ui.set_network_badge_label(SharedString::from(if net_online {
                        "Internet Tersambung"
                    } else {
                        "Internet Belum Tersambung"
                    }));
                    if let Ok(guard) = state_ui.lock() {
                        sync_selection_ui(&ui, &guard);
                    }
                }
            });
        });
    }

    // Callback: pilih / batal pilih kartu profil
    {
        let ui_weak = ui.as_weak();
        let state = Arc::clone(&shared_state);

        ui.on_toggle_profile(move |index| {
            let Ok(idx) = usize::try_from(index) else {
                return;
            };
            if let Ok(mut guard) = state.lock()
                && let Some(flag) = guard.selected_flags.get_mut(idx)
            {
                *flag = !*flag;
                if let Some(ui) = ui_weak.upgrade() {
                    sync_selection_ui(&ui, &guard);
                }
            }
        });
    }

    // Helper closure pembuka proses pemasangan
    let launch_install = {
        let ui_weak = ui.as_weak();
        let state = Arc::clone(&shared_state);
        let rt = rt_handle.clone();

        move || {
            let (selected, is_demo, ledger_path) = {
                let Ok(guard) = state.lock() else {
                    return;
                };
                (
                    guard.selected_profiles(),
                    guard.demo_mode,
                    guard.ledger_path.clone(),
                )
            };

            if selected.is_empty() {
                return;
            }

            if let Some(ui) = ui_weak.upgrade() {
                ui.set_active_screen(1);
                ui.set_is_busy(true);
                ui.set_has_error(false);
                ui.set_current_stage_index(0);
                ui.set_install_progress(0.05);
                ui.set_install_percent_label(SharedString::from("5%"));
                ui.set_technical_log_text(SharedString::from(""));
                ui.set_install_status_text(SharedString::from(
                    "Memulai pemeriksaan awal dan persiapan pemasangan...",
                ));
            }

            let ui_task = ui_weak.clone();
            let state_task = Arc::clone(&state);
            rt.spawn(async move {
                if is_demo {
                    run_demo_installation(selected, ledger_path, ui_task, state_task).await;
                } else {
                    run_live_installation(selected, ledger_path, ui_task, state_task).await;
                }
            });
        }
    };

    {
        let start_fn = launch_install.clone();
        ui.on_start_installation(start_fn);
    }

    {
        let retry_fn = launch_install;
        ui.on_retry_installation(retry_fn);
    }

    // Callback: kembali ke layar pilihan profil
    {
        let ui_weak = ui.as_weak();
        ui.on_back_to_selection(move || {
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_has_error(false);
                ui.set_active_screen(0);
            }
        });
    }

    // Callback: lewati dulu -> tulis flag onboarding_done (kecuali demo) lalu tutup
    {
        let ui_weak = ui.as_weak();
        let state = Arc::clone(&shared_state);
        let rt = rt_handle.clone();

        ui.on_skip_setup(move || {
            let (is_demo, flag_path) = {
                let Ok(guard) = state.lock() else {
                    return;
                };
                (guard.demo_mode, guard.flag_path.clone())
            };

            let ui_close = ui_weak.clone();
            rt.spawn(async move {
                if !is_demo {
                    let _ = mark_onboarding_done_async(&flag_path).await;
                }
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ui) = ui_close.upgrade() {
                        let _ = ui.hide();
                    }
                });
            });
        });
    }

    // Callback: selesai -> tulis flag onboarding_done lalu tutup jendela
    {
        let ui_weak = ui.as_weak();
        let state = Arc::clone(&shared_state);
        let rt = rt_handle.clone();

        ui.on_finish_and_start(move || {
            let (is_demo, flag_path) = {
                let Ok(guard) = state.lock() else {
                    return;
                };
                (guard.demo_mode, guard.flag_path.clone())
            };

            let ui_close = ui_weak.clone();
            rt.spawn(async move {
                if !is_demo {
                    let _ = mark_onboarding_done_async(&flag_path).await;
                }
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ui) = ui_close.upgrade() {
                        let _ = ui.hide();
                    }
                });
            });
        });
    }

    // Callback: Batalkan Profil (memanggil rollback ledger `build_rollback_plan`)
    {
        let ui_weak = ui.as_weak();
        let state = Arc::clone(&shared_state);
        let rt = rt_handle.clone();

        ui.on_rollback_installed_profiles(move || {
            let (profile_ids, ledger_path, is_demo) = {
                let Ok(guard) = state.lock() else {
                    return;
                };
                (
                    guard.installed_profile_ids.clone(),
                    guard.ledger_path.clone(),
                    guard.demo_mode,
                )
            };

            if profile_ids.is_empty() {
                return;
            }

            if let Some(ui) = ui_weak.upgrade() {
                ui.set_is_busy(true);
                ui.set_rollback_notice(SharedString::from(
                    "Menyusun rencana pembatalan profil dengan aman...",
                ));
            }

            let ui_rb = ui_weak.clone();
            let state_rb = Arc::clone(&state);
            rt.spawn(async move {
                let mut total_removed_pkgs = 0usize;
                let mut total_protected = 0usize;
                let apps_dir = applications_dir();

                for pid in &profile_ids {
                    let Ok(plan) = build_rollback_plan_from_path_async(&ledger_path, pid).await
                    else {
                        continue;
                    };
                    total_protected += plan.protected_skipped.len();

                    if !is_demo {
                        if !plan.packages_to_remove.is_empty() {
                            let (tx, mut rx) = mpsc::channel::<AptStreamEvent>(32);
                            let pkgs = plan.packages_to_remove.clone();
                            let handle =
                                tokio::spawn(async move { run_apt_remove_streaming(&pkgs, tx).await });
                            while rx.recv().await.is_some() {}
                            let _ = handle.await;
                        }
                        for desktop_file in &plan.webapps_to_remove {
                            let _ = tokio::fs::remove_file(apps_dir.join(desktop_file)).await;
                        }
                    }

                    total_removed_pkgs += plan.packages_to_remove.len();
                    let _ = remove_profile_from_ledger_async(&ledger_path, pid).await;
                }

                if let Ok(mut guard) = state_rb.lock() {
                    guard.installed_profile_ids.clear();
                }

                let notice = if is_demo {
                    format!(
                        "Simulasi pembatalan selesai: {total_removed_pkgs} komponen siap dilepas dan {total_protected} komponen inti tetap dilindungi."
                    )
                } else {
                    format!(
                        "Pembatalan profil selesai: {total_removed_pkgs} komponen tambahan dilepas dengan aman, dan {total_protected} komponen inti sistem tetap dilindungi."
                    )
                };

                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ui) = ui_rb.upgrade() {
                        ui.set_is_busy(false);
                        ui.set_can_rollback(false);
                        ui.set_rollback_notice(SharedString::from(notice));
                    }
                });
            });
        });
    }

    ui.on_toggle_dark_mode(|_| {});
    ui.on_toggle_aesthetic_mode(|_| {});

    ui.run()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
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
    fn parses_cli_flags_force_and_demo() {
        let opts = parse_cli_args(&["--force".into(), "--demo".into()]);
        assert!(opts.force);
        assert!(opts.demo);
        assert!(!opts.show_help);

        let default_opts = parse_cli_args(&[]);
        assert!(!default_opts.force);
        assert!(!default_opts.demo);
    }

    #[test]
    fn shared_theme_and_setup_ui_contain_zero_forbidden_linux_jargon() {
        let files = [
            ("theme.slint", include_str!("../../allbase-core/ui/theme.slint")),
            ("setup.slint", include_str!("../ui/setup.slint")),
        ];

        for (name, src) in files {
            for literal in extract_quoted_strings(src) {
                let hits = find_forbidden_ui_jargon(&literal);
                assert!(
                    hits.is_empty(),
                    "forbidden jargon {hits:?} in {name} string literal: {literal}"
                );
            }
        }
    }

    #[test]
    fn shared_theme_gates_backdrop_blur_strictly_by_aesthetic_mode() {
        let theme_src = include_str!("../../allbase-core/ui/theme.slint");
        let setup_src = include_str!("../ui/setup.slint");

        assert!(theme_src.contains("glass-blur: aesthetic-mode ? 14px : 0px;"));
        assert!(theme_src.contains("backdrop-blur: ThemeState.glass-blur;"));
        assert!(!setup_src.contains("backdrop-blur:"));
    }

    #[tokio::test]
    async fn webapp_desktop_generator_sanitizes_newlines_and_rejects_bad_urls()
    -> Result<(), Box<dyn std::error::Error>> {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let dir = std::env::temp_dir().join(format!("allbase_webapp_sec_{stamp}"));

        let fname = create_webapp_desktop_file(
            &dir,
            "Kasir\nExec=/bin/sh -c evil",
            "https://kasir.example.com/app?q=100%20ok",
            true,
        )
        .await?;
        let content = tokio::fs::read_to_string(dir.join(fname)).await?;
        let exec_lines: Vec<&str> = content.lines().filter(|l| l.starts_with("Exec=")).collect();
        assert_eq!(exec_lines.len(), 1);
        assert!(exec_lines[0].contains("--kiosk -- \"https://kasir.example.com/app?q=100%%20ok\""));

        let bad = create_webapp_desktop_file(&dir, "Bad", "http://evil.example; sh", false).await;
        assert!(bad.is_err());

        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }
}
