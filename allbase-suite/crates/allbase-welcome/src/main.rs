// ALLBASE OS Welcome Application (`allbase-welcome`) — GPL-3.0-only
// Seluruh operasi I/O, pembacaan perangkat keras, dan pemuatan katalog dijalankan di runtime Tokio
// lalu dikirim kembali ke UI thread melalui `slint::invoke_from_event_loop`.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use allbase_core::catalog::{AppCatalog, load_catalog_async, parse_catalog_toml};
use allbase_core::config::{
    UserPreferences, default_config_path, load_preferences_async, save_preferences_async,
};
use allbase_core::hardware::{
    HardwareProfile, VisualMode, VisualModePreference, detect_hardware_profile,
    mode_description_id, mode_label_id, resolve_visual_mode,
};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod ui_generated {
    slint::include_modules!();
}

use ui_generated::{CatalogCardItem, Theme, WelcomeWindow};

const EMBEDDED_CATALOG_TOML: &str = include_str!("../../../data/catalog.toml");

struct AppState {
    profile: HardwareProfile,
    prefs: UserPreferences,
    catalog: Option<AppCatalog>,
    filter_index: i32,
    config_path: PathBuf,
}

fn preference_to_index(pref: VisualModePreference) -> i32 {
    match pref {
        VisualModePreference::Auto => 0,
        VisualModePreference::Aesthetic => 1,
        VisualModePreference::Performance => 2,
    }
}

fn index_to_preference(index: i32) -> VisualModePreference {
    match index {
        1 => VisualModePreference::Aesthetic,
        2 => VisualModePreference::Performance,
        _ => VisualModePreference::Auto,
    }
}

fn build_catalog_cards(catalog: &AppCatalog, filter_index: i32) -> (Vec<CatalogCardItem>, String) {
    let show_preinstalled = filter_index == 0;
    let cards: Vec<CatalogCardItem> = catalog
        .apps
        .iter()
        .filter(|app| app.preinstalled == show_preinstalled)
        .map(|app| {
            let badge_letter = app
                .name
                .chars()
                .next()
                .map(|c| c.to_ascii_uppercase().to_string())
                .unwrap_or_else(|| "A".to_string());
            CatalogCardItem {
                name: SharedString::from(app.name.as_str()),
                category: SharedString::from(app.category.as_str()),
                summary: SharedString::from(app.summary.as_str()),
                badge_letter: SharedString::from(badge_letter),
                preinstalled: app.preinstalled,
            }
        })
        .collect();

    let count_label = if show_preinstalled {
        format!("{} aplikasi bawaan siap langsung digunakan", cards.len())
    } else {
        format!(
            "{} aplikasi tambahan pilihan siap dipasang dengan satu klik",
            cards.len()
        )
    };

    (cards, count_label)
}

fn apply_visual_mode_to_ui(
    ui: &WelcomeWindow,
    pref: VisualModePreference,
    total_ram_mib: u64,
) {
    let resolved = resolve_visual_mode(pref, total_ram_mib);
    let is_aesthetic = resolved == VisualMode::Aesthetic;
    ui.global::<Theme>().set_aesthetic_mode(is_aesthetic);
    ui.set_selected_mode_index(preference_to_index(pref));
    ui.set_active_mode_label(SharedString::from(mode_label_id(resolved)));
    ui.set_active_mode_description(SharedString::from(mode_description_id(resolved)));
}

fn resolve_catalog_disk_path() -> PathBuf {
    let system_path = PathBuf::from("/usr/share/allbase-os/catalog.toml");
    if system_path.is_file() {
        return system_path;
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/catalog.toml")
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Runtime Tokio hemat memori (maksimal 2 worker thread untuk perangkat RAM 2-4 GB).
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;
    let rt_handle = runtime.handle().clone();

    let ui = WelcomeWindow::new()?;

    let initial_state = Arc::new(Mutex::new(AppState {
        profile: HardwareProfile {
            total_ram_mib: 2048,
            available_ram_mib: 1024,
            cpu_cores: 2,
            recommended_mode: VisualMode::Performance,
        },
        prefs: UserPreferences::default(),
        catalog: None,
        filter_index: 0,
        config_path: default_config_path(),
    }));

    // Muat profil perangkat keras, preferensi pengguna, dan katalog secara asinkron di Tokio.
    {
        let ui_weak = ui.as_weak();
        let state = Arc::clone(&initial_state);
        rt_handle.spawn(async move {
            let profile = tokio::task::spawn_blocking(detect_hardware_profile)
                .await
                .unwrap_or(HardwareProfile {
                    total_ram_mib: 2048,
                    available_ram_mib: 1024,
                    cpu_cores: 2,
                    recommended_mode: VisualMode::Performance,
                });

            let config_path = default_config_path();
            let prefs = load_preferences_async(&config_path).await;

            let catalog_path = resolve_catalog_disk_path();
            let catalog = match load_catalog_async(&catalog_path).await {
                Ok(c) => Some(c),
                Err(_) => parse_catalog_toml(EMBEDDED_CATALOG_TOML).ok(),
            };

            let ram_text = profile.ram_summary_id();
            let cpu_text = profile.cpu_summary_id();
            let rec_text = profile.recommendation_note_id();
            let total_ram = profile.total_ram_mib;
            let show_startup = prefs.show_welcome_on_startup;
            let pref_mode = prefs.visual_mode;

            let cards_and_label = catalog.as_ref().map(|c| build_catalog_cards(c, 0));

            if let Ok(mut guard) = state.lock() {
                guard.profile = profile;
                guard.prefs = prefs;
                guard.catalog = catalog;
                guard.config_path = config_path;
            }

            let _ = slint::invoke_from_event_loop(move || {
                if let Some(ui) = ui_weak.upgrade() {
                    ui.set_ram_summary(SharedString::from(ram_text));
                    ui.set_cpu_summary(SharedString::from(cpu_text));
                    ui.set_recommendation_note(SharedString::from(rec_text));
                    ui.set_show_on_startup(show_startup);
                    apply_visual_mode_to_ui(&ui, pref_mode, total_ram);

                    if let Some((cards, label)) = cards_and_label {
                        let model = Rc::new(VecModel::from(cards));
                        ui.set_catalog_items(ModelRc::from(model));
                        ui.set_catalog_count_label(SharedString::from(label));
                    } else {
                        ui.set_catalog_count_label(SharedString::from(
                            "Katalog aplikasi belum tersedia saat ini.",
                        ));
                    }
                }
            });
        });
    }

    // Callback: ganti mode tampilan adaptif (Otomatis / Estetik / Performa)
    {
        let ui_weak = ui.as_weak();
        let state = Arc::clone(&initial_state);
        let rt = rt_handle.clone();

        ui.on_select_visual_mode(move |mode_index| {
            let new_pref = index_to_preference(mode_index);
            let (total_ram, prefs_snapshot, config_path) = {
                let Ok(mut guard) = state.lock() else {
                    return;
                };
                guard.prefs.visual_mode = new_pref;
                (
                    guard.profile.total_ram_mib,
                    guard.prefs.clone(),
                    guard.config_path.clone(),
                )
            };

            if let Some(ui) = ui_weak.upgrade() {
                apply_visual_mode_to_ui(&ui, new_pref, total_ram);
                ui.set_status_notice(SharedString::from("Menyimpan pilihan tampilan..."));
            }

            let ui_save = ui_weak.clone();
            rt.spawn(async move {
                let save_result = save_preferences_async(&config_path, &prefs_snapshot).await;
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ui) = ui_save.upgrade() {
                        match save_result {
                            Ok(()) => {
                                ui.set_has_error(false);
                                ui.set_status_notice(SharedString::from(
                                    "Pilihan tampilan Anda berhasil disimpan.",
                                ));
                            }
                            Err(err) => {
                                ui.set_has_error(true);
                                ui.set_error_title(SharedString::from(err.title));
                                ui.set_error_description(SharedString::from(err.description));
                                ui.set_error_suggestion(SharedString::from(err.suggestion));
                                ui.set_status_notice(SharedString::from(
                                    "Pengaturan belum tersimpan.",
                                ));
                            }
                        }
                    }
                });
            });
        });
    }

    // Callback: ubah visibilitas saat startup
    {
        let ui_weak = ui.as_weak();
        let state = Arc::clone(&initial_state);
        let rt = rt_handle.clone();

        ui.on_toggle_startup_visibility(move |visible| {
            let (prefs_snapshot, config_path) = {
                let Ok(mut guard) = state.lock() else {
                    return;
                };
                guard.prefs.show_welcome_on_startup = visible;
                (guard.prefs.clone(), guard.config_path.clone())
            };

            let ui_save = ui_weak.clone();
            rt.spawn(async move {
                let save_result = save_preferences_async(&config_path, &prefs_snapshot).await;
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ui) = ui_save.upgrade()
                        && save_result.is_ok()
                    {
                        ui.set_status_notice(SharedString::from(
                            "Pengaturan mulai otomatis diperbarui.",
                        ));
                    }
                });
            });
        });
    }

    // Callback: saring daftar aplikasi (Bawaan vs Tambahan)
    {
        let ui_weak = ui.as_weak();
        let state = Arc::clone(&initial_state);

        ui.on_select_catalog_filter(move |filter_index| {
            let cards_and_label = {
                let Ok(mut guard) = state.lock() else {
                    return;
                };
                guard.filter_index = filter_index;
                guard
                    .catalog
                    .as_ref()
                    .map(|c| build_catalog_cards(c, filter_index))
            };

            if let Some(ui) = ui_weak.upgrade() {
                ui.set_catalog_filter_index(filter_index);
                if let Some((cards, label)) = cards_and_label {
                    let model = Rc::new(VecModel::from(cards));
                    ui.set_catalog_items(ModelRc::from(model));
                    ui.set_catalog_count_label(SharedString::from(label));
                }
            }
        });
    }

    // Callback: periksa ulang kondisi perangkat secara non-blocking
    {
        let ui_weak = ui.as_weak();
        let state = Arc::clone(&initial_state);
        let rt = rt_handle.clone();

        ui.on_refresh_device_info(move || {
            let ui_refresh = ui_weak.clone();
            let state_clone = Arc::clone(&state);
            rt.spawn(async move {
                let Ok(profile) = tokio::task::spawn_blocking(detect_hardware_profile).await else {
                    return;
                };

                let pref_mode = {
                    let Ok(mut guard) = state_clone.lock() else {
                        return;
                    };
                    guard.profile = profile.clone();
                    guard.prefs.visual_mode
                };

                let ram_text = profile.ram_summary_id();
                let cpu_text = profile.cpu_summary_id();
                let rec_text = profile.recommendation_note_id();
                let total_ram = profile.total_ram_mib;

                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ui) = ui_refresh.upgrade() {
                        ui.set_ram_summary(SharedString::from(ram_text));
                        ui.set_cpu_summary(SharedString::from(cpu_text));
                        ui.set_recommendation_note(SharedString::from(rec_text));
                        apply_visual_mode_to_ui(&ui, pref_mode, total_ram);
                        ui.set_status_notice(SharedString::from(
                            "Informasi komputer berhasil diperbarui.",
                        ));
                    }
                });
            });
        });
    }

    // Callback: tutup banner galat
    {
        let ui_weak = ui.as_weak();
        ui.on_dismiss_error(move || {
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_has_error(false);
            }
        });
    }

    // Callback: selesai & tutup jendela
    {
        let ui_weak = ui.as_weak();
        ui.on_finish_welcome(move || {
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
    fn slint_ui_files_contain_zero_forbidden_linux_jargon_in_string_literals() {
        let ui_sources = [
            ("theme.slint", include_str!("../ui/theme.slint")),
            ("main.slint", include_str!("../ui/main.slint")),
        ];

        for (file_name, src) in ui_sources {
            for literal in extract_quoted_strings(src) {
                let hits = find_forbidden_ui_jargon(&literal);
                assert!(
                    hits.is_empty(),
                    "jargon {hits:?} found in {file_name} string literal: {literal}"
                );
            }
        }
    }

    #[test]
    fn backdrop_blur_is_strictly_gated_by_aesthetic_mode() {
        let theme_src = include_str!("../ui/theme.slint");
        let main_src = include_str!("../ui/main.slint");

        assert!(
            theme_src.contains("glass-blur: aesthetic-mode ? 14px : 0px;"),
            "Theme.glass-blur must default to 0px in Performance Mode"
        );
        assert!(
            theme_src.contains("backdrop-blur: Theme.glass-blur;"),
            "AdaptiveCard backdrop-blur must bind to Theme.glass-blur"
        );
        assert!(
            !main_src.contains("backdrop-blur:"),
            "main.slint should not hardcode unconditional backdrop-blur"
        );
    }

    #[test]
    fn embedded_catalog_builds_both_preinstalled_and_optional_views()
    -> Result<(), Box<dyn std::error::Error>> {
        let catalog = super::parse_catalog_toml(super::EMBEDDED_CATALOG_TOML)
            .map_err(|e| format!("{e:?}"))?;
        let (preinstalled, pre_label) = super::build_catalog_cards(&catalog, 0);
        let (optional, opt_label) = super::build_catalog_cards(&catalog, 1);

        assert!(!preinstalled.is_empty());
        assert!(!optional.is_empty());
        assert!(find_forbidden_ui_jargon(&pre_label).is_empty());
        assert!(find_forbidden_ui_jargon(&opt_label).is_empty());
        Ok(())
    }
}
