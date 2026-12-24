// ALLBASE OS Control Center (`allbase-control`) — GPL-3.0-or-later
// Pop-up bergaya iOS Control Center berbasis Slint 1.19 + Tokio non-blocking + zbus D-Bus.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod adaptive_client;
mod audio;
mod brightness;
mod network_bt;
mod single_instance;
mod system_quick;

use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use slint::{ComponentHandle, ModelRc, SharedString, VecModel};
use tokio::sync::mpsc;

use crate::adaptive_client::{
    index_to_override_str, override_str_to_index, read_adaptive_status, set_adaptive_override,
};
use crate::audio::{
    AudioOutputKind, AudioSink, AudioState, read_audio_state, select_output_sink, set_mute,
    set_volume,
};
use crate::brightness::{BrightnessState, read_brightness_state, set_brightness};
use crate::network_bt::{
    BluetoothState, WifiNetwork, WifiState, read_bluetooth_state, read_wifi_state,
    set_bluetooth_powered, set_wifi_enabled,
};
use crate::single_instance::{
    ToggleSignal, spawn_toggle_listener, try_signal_existing_instance,
};
use crate::system_quick::{
    BatteryInfo, apply_dark_mode_xfce, launch_monitor, launch_settings, read_battery_info,
    sample_ram_percent,
};

#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod ui_generated {
    slint::include_modules!();
}

use ui_generated::{AudioSinkData, ControlWindow, ThemeState, WifiItemData};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CliOptions {
    toggle: bool,
    demo: bool,
    show_help: bool,
}

fn parse_cli_args(args: &[String]) -> CliOptions {
    let mut opts = CliOptions {
        toggle: false,
        demo: false,
        show_help: false,
    };

    for arg in args {
        match arg.as_str() {
            "--toggle" => opts.toggle = true,
            "--demo" => opts.demo = true,
            "-h" | "--help" => opts.show_help = true,
            _ => {}
        }
    }

    opts
}

struct ControlSnapshot {
    wifi: WifiState,
    bt: BluetoothState,
    audio: AudioState,
    brightness: BrightnessState,
    battery: BatteryInfo,
    ram_pct: u8,
    aesthetic_mode: bool,
    adaptive_override_idx: i32,
}

fn demo_snapshot() -> ControlSnapshot {
    ControlSnapshot {
        wifi: WifiState {
            available: true,
            enabled: true,
            connected_ssid: "Wi-Fi Rumah".into(),
            networks: vec![
                WifiNetwork {
                    ssid: "Wi-Fi Rumah".into(),
                    strength: 92,
                    secured: true,
                    active: true,
                },
                WifiNetwork {
                    ssid: "Kantor Utama 5G".into(),
                    strength: 78,
                    secured: true,
                    active: false,
                },
                WifiNetwork {
                    ssid: "Hotspot Ponsel".into(),
                    strength: 64,
                    secured: true,
                    active: false,
                },
                WifiNetwork {
                    ssid: "Kafe Kopi".into(),
                    strength: 45,
                    secured: false,
                    active: false,
                },
                WifiNetwork {
                    ssid: "Perpustakaan Umum".into(),
                    strength: 31,
                    secured: false,
                    active: false,
                },
            ],
            status_note: "Tersambung: Wi-Fi Rumah".into(),
        },
        bt: BluetoothState {
            available: true,
            powered: true,
            connected_device: "Earbuds Harian".into(),
            status_note: "Tersambung: Earbuds Harian".into(),
        },
        audio: AudioState {
            available: true,
            volume_pct: 68,
            muted: false,
            sinks: vec![
                AudioSink {
                    id: "47".into(),
                    display_name: "Speaker".into(),
                    kind: AudioOutputKind::Speaker,
                    is_default: true,
                },
                AudioSink {
                    id: "53".into(),
                    display_name: "Headset".into(),
                    kind: AudioOutputKind::Headset,
                    is_default: false,
                },
                AudioSink {
                    id: "61".into(),
                    display_name: "Bluetooth".into(),
                    kind: AudioOutputKind::Bluetooth,
                    is_default: false,
                },
            ],
            backend_is_wpctl: true,
            status_note: "Audio siap digunakan".into(),
        },
        brightness: BrightnessState {
            available: true,
            percent: 76,
            note: "76%".into(),
        },
        battery: BatteryInfo {
            present: true,
            percent: 84,
            charging: false,
            label: "Baterai 84%".into(),
        },
        ram_pct: 42,
        aesthetic_mode: true,
        adaptive_override_idx: 0,
    }
}

async fn load_live_snapshot() -> ControlSnapshot {
    let (wifi, bt, audio, brightness, battery, adaptive, ram_pct) = tokio::join!(
        read_wifi_state(),
        read_bluetooth_state(),
        read_audio_state(),
        read_brightness_state(),
        read_battery_info(),
        read_adaptive_status(),
        async {
            tokio::task::spawn_blocking(sample_ram_percent)
                .await
                .unwrap_or(0)
        }
    );

    let aesthetic_mode = if adaptive.daemon_connected {
        adaptive.current_mode == "aesthetic"
    } else {
        ram_pct < 75
    };

    let adaptive_override_idx = override_str_to_index(&adaptive.override_mode);
    let effective_ram = if adaptive.daemon_connected && adaptive.ram_pct > 0.0 {
        adaptive.ram_pct.round().clamp(0.0, 100.0) as u8
    } else {
        ram_pct
    };

    ControlSnapshot {
        wifi,
        bt,
        audio,
        brightness,
        battery,
        ram_pct: effective_ram,
        aesthetic_mode,
        adaptive_override_idx,
    }
}

fn apply_snapshot_to_ui(ui: &ControlWindow, snap: ControlSnapshot) {
    ui.global::<ThemeState>()
        .set_aesthetic_mode(snap.aesthetic_mode);
    ui.set_adaptive_override_index(snap.adaptive_override_idx);
    ui.set_adaptive_mode_badge(SharedString::from(if snap.aesthetic_mode {
        "Mode Estetik"
    } else {
        "Mode Performa"
    }));

    ui.set_wifi_available(snap.wifi.available);
    ui.set_wifi_enabled(snap.wifi.enabled);
    ui.set_wifi_status(SharedString::from(snap.wifi.status_note));
    let wifi_models: Vec<WifiItemData> = snap
        .wifi
        .networks
        .into_iter()
        .map(|n| WifiItemData {
            ssid: SharedString::from(n.ssid),
            strength_label: SharedString::from(format!("{}%", n.strength)),
            secured: n.secured,
            active: n.active,
        })
        .collect();
    ui.set_wifi_networks(ModelRc::from(Rc::new(VecModel::from(wifi_models))));

    ui.set_bt_available(snap.bt.available);
    ui.set_bt_powered(snap.bt.powered);
    ui.set_bt_status(SharedString::from(snap.bt.status_note));

    ui.set_audio_available(snap.audio.available);
    ui.set_audio_volume(i32::from(snap.audio.volume_pct));
    ui.set_audio_muted(snap.audio.muted);
    ui.set_audio_note(SharedString::from(snap.audio.status_note));
    let sink_models: Vec<AudioSinkData> = snap
        .audio
        .sinks
        .into_iter()
        .take(3)
        .map(|s| AudioSinkData {
            id: SharedString::from(s.id),
            label: SharedString::from(s.kind.label_id()),
            selected: s.is_default,
        })
        .collect();
    ui.set_audio_sinks(ModelRc::from(Rc::new(VecModel::from(sink_models))));

    ui.set_brightness_available(snap.brightness.available);
    ui.set_brightness_percent(i32::from(snap.brightness.percent));
    ui.set_brightness_note(SharedString::from(snap.brightness.note));

    ui.set_ram_percent(i32::from(snap.ram_pct));
    ui.set_ram_label(SharedString::from(format!("Memori: {}%", snap.ram_pct)));
    ui.set_battery_label(SharedString::from(snap.battery.label));
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let raw_args: Vec<String> = std::env::args().skip(1).collect();
    let cli = parse_cli_args(&raw_args);

    if cli.show_help {
        println!(
            "allbase-control — Pusat Kontrol Cepat ALLBASE OS\n\
             Opsi:\n\
             \t--toggle   Tampilkan atau sembunyikan pop-up secara instan (single-instance)\n\
             \t--demo     Jalankan pratinjau antarmuka dengan data simulasi lengkap"
        );
        return Ok(());
    }

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;
    let rt_handle = runtime.handle().clone();

    // Jika dipanggil dengan `--toggle` dan instance lama sudah berjalan, cukup kirim sinyal toggle lalu keluar.
    if cli.toggle && rt_handle.block_on(try_signal_existing_instance()) {
        return Ok(());
    }

    let ui = ControlWindow::new()?;
    ui.set_demo_mode(cli.demo);

    let audio_uses_wpctl = Arc::new(AtomicBool::new(true));
    let window_visible = Arc::new(AtomicBool::new(true));
    let demo_sinks_state = Arc::new(Mutex::new(demo_snapshot().audio.sinks));

    // Listener single-instance untuk `--toggle`
    {
        let ui_weak = ui.as_weak();
        let vis = Arc::clone(&window_visible);
        rt_handle.spawn(async move {
            let (tx, mut rx) = mpsc::channel::<ToggleSignal>(8);
            spawn_toggle_listener(tx).await;
            while let Some(ToggleSignal::ToggleVisibility) = rx.recv().await {
                let currently_visible = vis.load(Ordering::Relaxed);
                let next = !currently_visible;
                vis.store(next, Ordering::Relaxed);
                let ui_toggle = ui_weak.clone();
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ui) = ui_toggle.upgrade() {
                        if next {
                            let _ = ui.show();
                        } else {
                            let _ = ui.hide();
                        }
                    }
                });
            }
        });
    }

    // Muat status awal secara asinkron
    let trigger_refresh = {
        let ui_weak = ui.as_weak();
        let rt = rt_handle.clone();
        let wpctl_flag = Arc::clone(&audio_uses_wpctl);
        let is_demo = cli.demo;

        move || {
            let ui_ref = ui_weak.clone();
            let flag_clone = Arc::clone(&wpctl_flag);
            rt.spawn(async move {
                let snap = if is_demo {
                    demo_snapshot()
                } else {
                    load_live_snapshot().await
                };
                flag_clone.store(snap.audio.backend_is_wpctl, Ordering::Relaxed);
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ui) = ui_ref.upgrade() {
                        apply_snapshot_to_ui(&ui, snap);
                    }
                });
            });
        }
    };

    trigger_refresh();
    ui.on_refresh_all(trigger_refresh);

    // Callback Wi-Fi toggle
    {
        let ui_weak = ui.as_weak();
        let rt = rt_handle.clone();
        let is_demo = cli.demo;

        ui.on_toggle_wifi(move || {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            if !ui.get_wifi_available() {
                ui.set_status_toast(SharedString::from("Perangkat Wi-Fi tidak ditemukan."));
                return;
            }
            let target = !ui.get_wifi_enabled();
            ui.set_wifi_enabled(target);
            ui.set_wifi_status(SharedString::from(if target {
                "Wi-Fi Aktif"
            } else {
                "Wi-Fi Nonaktif"
            }));

            if !is_demo {
                let ui_cb = ui_weak.clone();
                rt.spawn(async move {
                    let ok = set_wifi_enabled(target).await;
                    let fresh = read_wifi_state().await;
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(ui) = ui_cb.upgrade() {
                            ui.set_wifi_enabled(fresh.enabled);
                            ui.set_wifi_status(SharedString::from(fresh.status_note));
                            if !ok {
                                ui.set_status_toast(SharedString::from(
                                    "Perubahan Wi-Fi belum dapat diterapkan.",
                                ));
                            }
                        }
                    });
                });
            }
        });
    }

    // Callback Bluetooth toggle
    {
        let ui_weak = ui.as_weak();
        let rt = rt_handle.clone();
        let is_demo = cli.demo;

        ui.on_toggle_bluetooth(move || {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            if !ui.get_bt_available() {
                return;
            }
            let target = !ui.get_bt_powered();
            ui.set_bt_powered(target);
            ui.set_bt_status(SharedString::from(if target {
                "Siap menyambungkan perangkat"
            } else {
                "Bluetooth Nonaktif"
            }));

            if !is_demo {
                let ui_cb = ui_weak.clone();
                rt.spawn(async move {
                    let _ = set_bluetooth_powered(target).await;
                    let fresh = read_bluetooth_state().await;
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(ui) = ui_cb.upgrade() {
                            ui.set_bt_powered(fresh.powered);
                            ui.set_bt_status(SharedString::from(fresh.status_note));
                        }
                    });
                });
            }
        });
    }

    // Callback Mode Gelap / Terang
    {
        let ui_weak = ui.as_weak();
        let rt = rt_handle.clone();
        let is_demo = cli.demo;

        ui.on_toggle_dark_mode(move || {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            let next_dark = !ui.global::<ThemeState>().get_dark_mode();
            ui.global::<ThemeState>().set_dark_mode(next_dark);

            if !is_demo {
                rt.spawn(async move {
                    apply_dark_mode_xfce(next_dark).await;
                });
            }
        });
    }

    // Callback Volume Slider
    {
        let rt = rt_handle.clone();
        let wpctl_flag = Arc::clone(&audio_uses_wpctl);
        let is_demo = cli.demo;

        ui.on_set_audio_volume(move |val| {
            if is_demo {
                return;
            }
            let pct = u8::try_from(val.clamp(0, 100)).unwrap_or(50);
            let use_wpctl = wpctl_flag.load(Ordering::Relaxed);
            rt.spawn(async move {
                let _ = set_volume(pct, use_wpctl).await;
            });
        });
    }

    // Callback Mute Toggle
    {
        let ui_weak = ui.as_weak();
        let rt = rt_handle.clone();
        let wpctl_flag = Arc::clone(&audio_uses_wpctl);
        let is_demo = cli.demo;

        ui.on_toggle_audio_mute(move || {
            let Some(ui) = ui_weak.upgrade() else {
                return;
            };
            let next_muted = !ui.get_audio_muted();
            ui.set_audio_muted(next_muted);

            if !is_demo {
                let use_wpctl = wpctl_flag.load(Ordering::Relaxed);
                rt.spawn(async move {
                    let _ = set_mute(next_muted, use_wpctl).await;
                });
            }
        });
    }

    // Callback Pilih Output Audio Cepat (Speaker / Headset / Bluetooth)
    {
        let ui_weak = ui.as_weak();
        let rt = rt_handle.clone();
        let wpctl_flag = Arc::clone(&audio_uses_wpctl);
        let is_demo = cli.demo;
        let demo_sinks = Arc::clone(&demo_sinks_state);

        ui.on_select_audio_sink(move |sink_id| {
            let sink_str = sink_id.to_string();
            if is_demo {
                if let Ok(mut guard) = demo_sinks.lock() {
                    for s in guard.iter_mut() {
                        s.is_default = s.id == sink_str;
                    }
                    let models: Vec<AudioSinkData> = guard
                        .iter()
                        .map(|s| AudioSinkData {
                            id: SharedString::from(s.id.as_str()),
                            label: SharedString::from(s.kind.label_id()),
                            selected: s.is_default,
                        })
                        .collect();
                    if let Some(ui) = ui_weak.upgrade() {
                        ui.set_audio_sinks(ModelRc::from(Rc::new(VecModel::from(models))));
                    }
                }
                return;
            }

            let use_wpctl = wpctl_flag.load(Ordering::Relaxed);
            let ui_cb = ui_weak.clone();
            rt.spawn(async move {
                let _ = select_output_sink(&sink_str, use_wpctl).await;
                let fresh = read_audio_state().await;
                let _ = slint::invoke_from_event_loop(move || {
                    if let Some(ui) = ui_cb.upgrade() {
                        let models: Vec<AudioSinkData> = fresh
                            .sinks
                            .into_iter()
                            .take(3)
                            .map(|s| AudioSinkData {
                                id: SharedString::from(s.id),
                                label: SharedString::from(s.kind.label_id()),
                                selected: s.is_default,
                            })
                            .collect();
                        ui.set_audio_sinks(ModelRc::from(Rc::new(VecModel::from(models))));
                    }
                });
            });
        });
    }

    // Callback Kecerahan Layar
    {
        let rt = rt_handle.clone();
        let is_demo = cli.demo;

        ui.on_set_brightness(move |val| {
            if is_demo {
                return;
            }
            let pct = u8::try_from(val.clamp(5, 100)).unwrap_or(50);
            rt.spawn(async move {
                let _ = set_brightness(pct).await;
            });
        });
    }

    // Callback Segmented Toggle Adaptive Mode (Otomatis / Estetik / Performa)
    {
        let ui_weak = ui.as_weak();
        let rt = rt_handle.clone();
        let is_demo = cli.demo;

        ui.on_select_adaptive_override(move |idx| {
            if let Some(ui) = ui_weak.upgrade() {
                ui.set_adaptive_override_index(idx);
                let preview_aesthetic = match idx {
                    1 => true,
                    2 => false,
                    _ => ui.get_ram_percent() < 75,
                };
                ui.global::<ThemeState>()
                    .set_aesthetic_mode(preview_aesthetic);
                ui.set_adaptive_mode_badge(SharedString::from(if preview_aesthetic {
                    "Mode Estetik"
                } else {
                    "Mode Performa"
                }));
            }

            if !is_demo {
                let mode_str = index_to_override_str(idx);
                let ui_cb = ui_weak.clone();
                rt.spawn(async move {
                    let result = set_adaptive_override(mode_str).await;
                    let _ = slint::invoke_from_event_loop(move || {
                        if let Some(ui) = ui_cb.upgrade() {
                            match result {
                                Ok(active_mode) => {
                                    let is_aes = active_mode == "aesthetic";
                                    ui.global::<ThemeState>().set_aesthetic_mode(is_aes);
                                    ui.set_adaptive_mode_badge(SharedString::from(if is_aes {
                                        "Mode Estetik"
                                    } else {
                                        "Mode Performa"
                                    }));
                                    ui.set_status_toast(SharedString::from(
                                        "Mode tampilan adaptif diperbarui.",
                                    ));
                                }
                                Err(note) => {
                                    ui.set_status_toast(SharedString::from(note));
                                }
                            }
                        }
                    });
                });
            }
        });
    }

    // Callback Pintasan Cepat Pengaturan & Pemantau Sistem
    {
        let rt = rt_handle.clone();
        let is_demo = cli.demo;
        let ui_weak = ui.as_weak();
        ui.on_open_settings(move || {
            if is_demo {
                if let Some(ui) = ui_weak.upgrade() {
                    ui.set_status_toast(SharedString::from("Membuka jendela Pengaturan (simulasi)."));
                }
                return;
            }
            rt.spawn(async move {
                launch_settings().await;
            });
        });
    }

    {
        let rt = rt_handle.clone();
        let is_demo = cli.demo;
        let ui_weak = ui.as_weak();
        ui.on_open_monitor(move || {
            if is_demo {
                if let Some(ui) = ui_weak.upgrade() {
                    ui.set_status_toast(SharedString::from(
                        "Membuka Pemantau Sistem (simulasi).",
                    ));
                }
                return;
            }
            rt.spawn(async move {
                launch_monitor().await;
            });
        });
    }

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
    fn parses_toggle_and_demo_flags() {
        let opts = parse_cli_args(&["--toggle".into(), "--demo".into()]);
        assert!(opts.toggle);
        assert!(opts.demo);
        assert!(!opts.show_help);
    }

    #[test]
    fn control_center_ui_contains_zero_forbidden_linux_jargon() {
        let src = include_str!("../ui/control.slint");
        for literal in extract_quoted_strings(src) {
            let hits = find_forbidden_ui_jargon(&literal);
            assert!(
                hits.is_empty(),
                "forbidden jargon {hits:?} found in control.slint: {literal}"
            );
        }
    }

    #[test]
    fn control_center_uses_shared_adaptive_theme_without_hardcoded_blur() {
        let src = include_str!("../ui/control.slint");
        assert!(src.contains("ThemeState"));
        assert!(!src.contains("backdrop-blur:"));
    }
}
