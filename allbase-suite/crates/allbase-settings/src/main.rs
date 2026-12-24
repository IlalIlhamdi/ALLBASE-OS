// ALLBASE OS Settings (`allbase-settings`, Shortcut Super+I) — GPL-3.0-or-later

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod backends;
mod display;
mod printer;

use std::rc::Rc;
use std::sync::{Arc, Mutex};

use allbase_core::hardware::{VisualMode, detect_hardware_profile};
use slint::{ComponentHandle, ModelRc, SharedString, VecModel};

use crate::backends::{
    apply_appearance_async, connect_or_forget_wifi_async, launch_app_binary,
    list_bluetooth_devices_async, list_wifi_networks_async, load_installed_profiles_async,
    read_about_device, read_last_update_check_async, read_simple_ip_summary,
    rollback_profile_async, set_adaptive_mode_async, set_volume_and_mute_async,
    set_wifi_radio_async, toggle_bluetooth_device_async,
};
use crate::display::{
    DisplayOutput, ProjectorMode, apply_projector_mode_async, apply_resolution_async,
    read_displays_async,
};
use crate::printer::{list_printers_async, open_add_printer_async, print_test_page_async};

#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod ui_generated {
    slint::include_modules!();
}

use ui_generated::{
    BluetoothRowItem, PrinterRowItem, ProfileLedgerItem, SettingsWindow, ThemeState, WifiRowItem,
};

fn parse_cli(args: &[String]) -> (bool, i32, bool) {
    let mut demo = false;
    let mut page = 0i32;
    let mut help = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--demo" => demo = true,
            "--page" => {
                if let Some(v) = args.get(i + 1)
                    && let Ok(n) = v.parse::<i32>()
                {
                    page = n.clamp(0, 8);
                    i += 1;
                }
            }
            "-h" | "--help" => help = true,
            _ => {}
        }
        i += 1;
    }
    (demo, page, help)
}

fn populate_demo_data(ui: &SettingsWindow) {
    ui.set_ip_summary(SharedString::from("Alamat jaringan aktif: 192.168.1.24"));
    ui.set_wifi_rows(ModelRc::from(Rc::new(VecModel::from(vec![
        WifiRowItem {
            ssid: SharedString::from("Wi-Fi Rumah"),
            signal: SharedString::from("92%"),
            connected: true,
        },
        WifiRowItem {
            ssid: SharedString::from("Kantor Utama"),
            signal: SharedString::from("74%"),
            connected: false,
        },
    ]))));
    ui.set_bt_enabled(true);
    ui.set_bt_rows(ModelRc::from(Rc::new(VecModel::from(vec![
        BluetoothRowItem {
            address: SharedString::from("AA:BB:CC:11:22:33"),
            name: SharedString::from("Earbuds Harian"),
            connected: true,
        },
        BluetoothRowItem {
            address: SharedString::from("DD:EE:FF:44:55:66"),
            name: SharedString::from("Mouse Nirkabel"),
            connected: false,
        },
    ]))));
    ui.set_printers(ModelRc::from(Rc::new(VecModel::from(vec![
        PrinterRowItem {
            name: SharedString::from("EPSON_L3110"),
            status: SharedString::from("Siap digunakan"),
            is_default: true,
            ready: true,
        },
        PrinterRowItem {
            name: SharedString::from("Thermal_Kasir_58mm"),
            status: SharedString::from("Siap digunakan"),
            is_default: false,
            ready: true,
        },
    ]))));
    ui.set_installed_profiles(ModelRc::from(Rc::new(VecModel::from(vec![
        ProfileLedgerItem {
            id: SharedString::from("kantor"),
            name: SharedString::from("Kantor & Pelajar"),
            detail: SharedString::from("9 aplikasi & 3 pintasan web terpasang"),
        },
    ]))));
    ui.set_last_update_check(SharedString::from("Hari ini, sistem dalam kondisi terbaru"));
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (demo, initial_page, help) = parse_cli(&args);
    if help {
        println!("allbase-settings — Pengaturan Terpadu ALLBASE OS (--demo, --page 0..8)");
        return Ok(());
    }

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;
    let rt = runtime.handle().clone();

    let ui = SettingsWindow::new()?;
    ui.set_demo_mode(demo);
    ui.set_active_category(initial_page);

    let displays_state: Arc<Mutex<Vec<DisplayOutput>>> = Arc::new(Mutex::new(Vec::new()));

    // Inisialisasi data asinkron tanpa blocking UI thread
    {
        let ui_weak = ui.as_weak();
        let displays_arc = Arc::clone(&displays_state);
        rt.spawn(async move {
            let hw = tokio::task::spawn_blocking(detect_hardware_profile)
                .await
                .unwrap_or_else(|_| detect_hardware_profile());
            let about = tokio::task::spawn_blocking(read_about_device)
                .await
                .unwrap_or_else(|_| read_about_device());

            let is_aesthetic = hw.recommended_mode == VisualMode::Aesthetic;

            if demo {
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ui) = ui_weak.upgrade() {
                        ui.global::<ThemeState>().set_aesthetic_mode(is_aesthetic);
                        ui.set_about_hostname(SharedString::from(about.hostname));
                        ui.set_about_processor(SharedString::from(about.processor));
                        ui.set_about_ram(SharedString::from(about.ram_total));
                        ui.set_about_disk(SharedString::from(about.disk_summary));
                        ui.set_about_version(SharedString::from(about.os_version));
                        populate_demo_data(&ui);
                    }
                });
                return;
            }

            let (ip, wifi, bt_devices, displays, printers, profiles, last_upd) = tokio::join!(
                read_simple_ip_summary(),
                list_wifi_networks_async(),
                list_bluetooth_devices_async(),
                read_displays_async(),
                list_printers_async(),
                load_installed_profiles_async(),
                read_last_update_check_async(),
            );

            let primary_disp = displays.iter().find(|d| d.connected).cloned();
            if let Ok(mut guard) = displays_arc.lock() {
                *guard = displays;
            }

            let _ = slint::invoke_from_event_loop(move || {
                if let Some(ui) = ui_weak.upgrade() {
                    ui.global::<ThemeState>().set_aesthetic_mode(is_aesthetic);
                    ui.set_ip_summary(SharedString::from(ip));
                    ui.set_wifi_rows(ModelRc::from(Rc::new(VecModel::from(
                        wifi.into_iter()
                            .map(|w| WifiRowItem {
                                ssid: SharedString::from(w.ssid),
                                signal: SharedString::from(w.signal),
                                connected: w.connected,
                            })
                            .collect::<Vec<_>>(),
                    ))));

                    ui.set_bt_rows(ModelRc::from(Rc::new(VecModel::from(
                        bt_devices
                            .into_iter()
                            .map(|b| BluetoothRowItem {
                                address: SharedString::from(b.address),
                                name: SharedString::from(b.name),
                                connected: b.connected,
                            })
                            .collect::<Vec<_>>(),
                    ))));

                    if let Some(disp) = primary_disp {
                        ui.set_primary_display_name(SharedString::from(disp.name));
                        if let Some(mode) = disp.active_mode {
                            ui.set_active_resolution(SharedString::from(mode));
                        }
                        if !disp.resolutions.is_empty() {
                            let opts: Vec<SharedString> = disp
                                .resolutions
                                .into_iter()
                                .take(4)
                                .map(SharedString::from)
                                .collect();
                            ui.set_resolution_options(ModelRc::from(Rc::new(VecModel::from(opts))));
                        }
                    }

                    ui.set_printers(ModelRc::from(Rc::new(VecModel::from(
                        printers
                            .into_iter()
                            .map(|p| PrinterRowItem {
                                name: SharedString::from(p.name),
                                status: SharedString::from(p.status_id),
                                is_default: p.is_default,
                                ready: p.ready,
                            })
                            .collect::<Vec<_>>(),
                    ))));

                    ui.set_installed_profiles(ModelRc::from(Rc::new(VecModel::from(
                        profiles
                            .into_iter()
                            .map(|p| ProfileLedgerItem {
                                id: SharedString::from(p.profile_id),
                                name: SharedString::from(p.profile_name),
                                detail: SharedString::from(format!(
                                    "{} komponen tambahan tercatat",
                                    p.newly_installed_packages.len()
                                )),
                            })
                            .collect::<Vec<_>>(),
                    ))));

                    ui.set_last_update_check(SharedString::from(last_upd));
                    ui.set_about_hostname(SharedString::from(about.hostname));
                    ui.set_about_processor(SharedString::from(about.processor));
                    ui.set_about_ram(SharedString::from(about.ram_total));
                    ui.set_about_disk(SharedString::from(about.disk_summary));
                    ui.set_about_version(SharedString::from(about.os_version));
                }
            });
        });
    }

    // Callbacks Jaringan
    {
        let rt_c = rt.clone();
        let ui_weak = ui.as_weak();
        ui.on_toggle_wifi(move |on| {
            if demo {
                if let Some(ui) = ui_weak.upgrade() {
                    ui.set_notice_text(SharedString::from(if on {
                        "Wi-Fi diaktifkan (simulasi)."
                    } else {
                        "Wi-Fi dinonaktifkan (simulasi)."
                    }));
                }
                return;
            }
            rt_c.spawn(async move {
                let _ = set_wifi_radio_async(on).await;
            });
        });
    }
    {
        let rt_c = rt.clone();
        let ui_weak = ui.as_weak();
        ui.on_connect_wifi(move |ssid| {
            let s = ssid.to_string();
            let ui_cb = ui_weak.clone();
            rt_c.spawn(async move {
                let msg = if demo {
                    format!("Tersambung ke '{s}' (simulasi).")
                } else {
                    match connect_or_forget_wifi_async(&s, false).await {
                        Ok(m) | Err(m) => m,
                    }
                };
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ui) = ui_cb.upgrade() {
                        ui.set_notice_text(SharedString::from(msg));
                    }
                });
            });
        });
    }
    {
        let rt_c = rt.clone();
        let ui_weak = ui.as_weak();
        ui.on_forget_wifi(move |ssid| {
            let s = ssid.to_string();
            let ui_cb = ui_weak.clone();
            rt_c.spawn(async move {
                let msg = if demo {
                    format!("Jaringan '{s}' dilupakan (simulasi).")
                } else {
                    match connect_or_forget_wifi_async(&s, true).await {
                        Ok(m) | Err(m) => m,
                    }
                };
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ui) = ui_cb.upgrade() {
                        ui.set_notice_text(SharedString::from(msg));
                    }
                });
            });
        });
    }

    // Callbacks Bluetooth
    {
        let ui_weak = ui.as_weak();
        ui.on_toggle_bluetooth(move |on| {
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_bt_status_text(SharedString::from(if on {
                    "Bluetooth aktif dan siap dipasangkan"
                } else {
                    "Bluetooth nonaktif"
                }));
            }
        });
    }
    {
        let rt_c = rt.clone();
        let ui_weak = ui.as_weak();
        ui.on_toggle_bt_device(move |addr, connect| {
            let mac = addr.to_string();
            let ui_cb = ui_weak.clone();
            rt_c.spawn(async move {
                let msg = if demo {
                    if connect {
                        "Perangkat Bluetooth tersambung (simulasi).".into()
                    } else {
                        "Perangkat Bluetooth diputus (simulasi).".into()
                    }
                } else {
                    match toggle_bluetooth_device_async(&mac, connect).await {
                        Ok(m) | Err(m) => m,
                    }
                };
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ui) = ui_cb.upgrade() {
                        ui.set_notice_text(SharedString::from(msg));
                    }
                });
            });
        });
    }

    // Callbacks Layar & Proyektor (Win + P)
    {
        let rt_c = rt.clone();
        let ui_weak = ui.as_weak();
        let disp_arc = Arc::clone(&displays_state);
        ui.on_select_projector_mode(move |idx| {
            let mode = ProjectorMode::from_index(idx);
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_projector_mode_index(idx);
            }
            let ui_cb = ui_weak.clone();
            let outputs = disp_arc
                .lock()
                .map(|g| g.clone())
                .unwrap_or_default();
            rt_c.spawn(async move {
                let msg = if demo {
                    format!("Mode tampilan '{}' diterapkan (simulasi).", mode.label_id())
                } else {
                    match apply_projector_mode_async(&outputs, mode).await {
                        Ok(()) => format!("Mode tampilan '{}' berhasil diterapkan.", mode.label_id()),
                        Err(e) => e,
                    }
                };
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ui) = ui_cb.upgrade() {
                        ui.set_notice_text(SharedString::from(msg));
                    }
                });
            });
        });
    }
    {
        let rt_c = rt.clone();
        let ui_weak = ui.as_weak();
        ui.on_select_resolution(move |res| {
            let res_str = res.to_string();
            let output_name = ui_weak
                .upgrade()
                .map(|u| {
                    u.set_active_resolution(res.clone());
                    u.get_primary_display_name().to_string()
                })
                .unwrap_or_default();
            let ui_cb = ui_weak.clone();
            rt_c.spawn(async move {
                let msg = if demo {
                    format!("Resolusi {res_str} diterapkan (simulasi).")
                } else {
                    match apply_resolution_async(&output_name, &res_str).await {
                        Ok(()) => format!("Resolusi layar diubah ke {res_str}."),
                        Err(e) => e,
                    }
                };
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ui) = ui_cb.upgrade() {
                        ui.set_notice_text(SharedString::from(msg));
                    }
                });
            });
        });
    }

    // Callbacks Suara
    {
        let rt_c = rt.clone();
        let ui_weak = ui.as_weak();
        ui.on_change_volume(move |v| {
            let muted = ui_weak
                .upgrade()
                .map(|u| {
                    u.set_volume_percent(v);
                    u.get_audio_muted()
                })
                .unwrap_or(false);
            if !demo {
                let pct = u8::try_from(v.clamp(0, 100)).unwrap_or(50);
                rt_c.spawn(async move {
                    set_volume_and_mute_async(pct, muted).await;
                });
            }
        });
    }
    {
        let rt_c = rt.clone();
        let ui_weak = ui.as_weak();
        ui.on_toggle_mute(move |m| {
            let vol = ui_weak.upgrade().map(|u| u.get_volume_percent()).unwrap_or(50);
            if !demo {
                let pct = u8::try_from(vol.clamp(0, 100)).unwrap_or(50);
                rt_c.spawn(async move {
                    set_volume_and_mute_async(pct, m).await;
                });
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        ui.on_select_audio_output(move |idx| {
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_audio_output_index(idx);
            }
        });
    }
    {
        let ui_weak = ui.as_weak();
        ui.on_toggle_mic_test(move || {
            if let Some(ui) = ui_weak.upgrade() {
                let next = !ui.get_mic_testing();
                ui.set_mic_testing(next);
                ui.set_mic_test_level(if next { 62 } else { 18 });
            }
        });
    }

    // Callbacks Printer
    {
        let rt_c = rt.clone();
        let ui_weak = ui.as_weak();
        ui.on_print_test_page(move |name| {
            let p = name.to_string();
            let ui_cb = ui_weak.clone();
            rt_c.spawn(async move {
                let msg = if demo {
                    format!("Halaman uji dikirim ke printer {p} (simulasi).")
                } else {
                    match print_test_page_async(&p).await {
                        Ok(m) | Err(m) => m,
                    }
                };
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ui) = ui_cb.upgrade() {
                        ui.set_notice_text(SharedString::from(msg));
                    }
                });
            });
        });
    }
    {
        let rt_c = rt.clone();
        let ui_weak = ui.as_weak();
        ui.on_add_printer(move || {
            let ui_cb = ui_weak.clone();
            rt_c.spawn(async move {
                let msg = if demo {
                    "Membuka pendeteksi printer otomatis (simulasi).".to_string()
                } else {
                    match open_add_printer_async().await {
                        Ok(()) => "Jendela tambah printer telah dibuka.".into(),
                        Err(e) => e,
                    }
                };
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ui) = ui_cb.upgrade() {
                        ui.set_notice_text(SharedString::from(msg));
                    }
                });
            });
        });
    }

    // Callbacks Tampilan
    {
        let rt_c = rt.clone();
        let ui_weak = ui.as_weak();
        ui.on_toggle_dark_mode(move |dark| {
            let (wp, scale) = ui_weak
                .upgrade()
                .map(|u| (u.get_wallpaper_index(), u.get_text_scale_index()))
                .unwrap_or((0, 1));
            if !demo {
                rt_c.spawn(async move {
                    apply_appearance_async(dark, wp, scale).await;
                });
            }
        });
    }
    {
        let rt_c = rt.clone();
        let ui_weak = ui.as_weak();
        ui.on_select_wallpaper(move |wp| {
            let (dark, scale) = ui_weak
                .upgrade()
                .map(|u| {
                    u.set_wallpaper_index(wp);
                    (u.global::<ThemeState>().get_dark_mode(), u.get_text_scale_index())
                })
                .unwrap_or((false, 1));
            if !demo {
                rt_c.spawn(async move {
                    apply_appearance_async(dark, wp, scale).await;
                });
            }
        });
    }
    {
        let rt_c = rt.clone();
        let ui_weak = ui.as_weak();
        ui.on_select_text_scale(move |scale| {
            let (dark, wp) = ui_weak
                .upgrade()
                .map(|u| {
                    u.set_text_scale_index(scale);
                    (u.global::<ThemeState>().get_dark_mode(), u.get_wallpaper_index())
                })
                .unwrap_or((false, 0));
            if !demo {
                rt_c.spawn(async move {
                    apply_appearance_async(dark, wp, scale).await;
                });
            }
        });
    }
    {
        let rt_c = rt.clone();
        let ui_weak = ui.as_weak();
        ui.on_select_visual_mode(move |idx| {
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_visual_mode_index(idx);
                ui.global::<ThemeState>().set_aesthetic_mode(idx != 2);
            }
            if !demo {
                let ui_cb = ui_weak.clone();
                rt_c.spawn(async move {
                    let msg = match set_adaptive_mode_async(idx).await {
                        Ok(_) => "Mode visual adaptif diperbarui.".to_string(),
                        Err(e) => e,
                    };
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(ui) = ui_cb.upgrade() {
                            ui.set_notice_text(SharedString::from(msg));
                        }
                    });
                });
            }
        });
    }

    // Callbacks Aplikasi, Profil, Pembaruan & Pemulihan
    for (kind, bin) in [
        (0, "allbase-setup"),
        (1, "allbase-installer"),
        (2, "allbase-update"),
        (3, "timeshift-launcher"),
    ] {
        let rt_c = rt.clone();
        let ui_weak = ui.as_weak();
        let handler = move || {
            let ui_cb = ui_weak.clone();
            rt_c.spawn(async move {
                let msg = if demo {
                    format!("Membuka {bin} (simulasi).")
                } else {
                    match launch_app_binary(bin).await {
                        Ok(()) => format!("Aplikasi {bin} telah dibuka."),
                        Err(e) => e,
                    }
                };
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ui) = ui_cb.upgrade() {
                        ui.set_notice_text(SharedString::from(msg));
                    }
                });
            });
        };
        match kind {
            0 => ui.on_open_setup(handler),
            1 => ui.on_open_installer(handler),
            2 => ui.on_open_updater(handler),
            _ => ui.on_open_timeshift(handler),
        }
    }

    {
        let rt_c = rt.clone();
        let ui_weak = ui.as_weak();
        ui.on_rollback_profile(move |id| {
            let pid = id.to_string();
            let ui_cb = ui_weak.clone();
            rt_c.spawn(async move {
                let msg = if demo {
                    format!("Pembatalan profil '{pid}' disimulasikan dengan aman.")
                } else {
                    match rollback_profile_async(&pid).await {
                        Ok(m) | Err(m) => m,
                    }
                };
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ui) = ui_cb.upgrade() {
                        ui.set_notice_text(SharedString::from(msg));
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
    fn settings_ui_contains_zero_forbidden_linux_jargon() {
        let src = include_str!("../ui/settings.slint");
        for literal in extract_quoted_strings(src) {
            let hits = find_forbidden_ui_jargon(&literal);
            assert!(
                hits.is_empty(),
                "forbidden jargon {hits:?} found in settings.slint: {literal}"
            );
        }
    }
}
