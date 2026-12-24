#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WifiNetwork {
    pub ssid: String,
    pub strength: u8,
    pub secured: bool,
    pub active: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WifiState {
    pub available: bool,
    pub enabled: bool,
    pub connected_ssid: String,
    pub networks: Vec<WifiNetwork>,
    pub status_note: String,
}

impl Default for WifiState {
    fn default() -> Self {
        Self {
            available: false,
            enabled: false,
            connected_ssid: String::new(),
            networks: Vec::new(),
            status_note: "Perangkat Wi-Fi tidak tersedia".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BluetoothState {
    pub available: bool,
    pub powered: bool,
    pub connected_device: String,
    pub status_note: String,
}

impl Default for BluetoothState {
    fn default() -> Self {
        Self {
            available: false,
            powered: false,
            connected_device: String::new(),
            status_note: "Adaptor Bluetooth tidak ditemukan".into(),
        }
    }
}

/// Membaca status Wi-Fi dan maksimal 5 jaringan terdekat via NetworkManager D-Bus (`zbus`).
#[cfg(target_os = "linux")]
pub async fn read_wifi_state() -> WifiState {
    use std::collections::HashMap;
    use zbus::zvariant::OwnedObjectPath;

    let Ok(conn) = zbus::Connection::system().await else {
        return WifiState::default();
    };

    let Ok(nm) = zbus::Proxy::new(
        &conn,
        "org.freedesktop.NetworkManager",
        "/org/freedesktop/NetworkManager",
        "org.freedesktop.NetworkManager",
    )
    .await
    else {
        return WifiState::default();
    };

    let Ok(enabled) = nm.get_property::<bool>("WirelessEnabled").await else {
        return WifiState::default();
    };

    let devices: Vec<OwnedObjectPath> = nm.call("GetDevices", &()).await.unwrap_or_default();
    let mut wifi_device_path: Option<OwnedObjectPath> = None;

    for dev_path in devices {
        if let Ok(dev_proxy) = zbus::Proxy::new(
            &conn,
            "org.freedesktop.NetworkManager",
            dev_path.as_str(),
            "org.freedesktop.NetworkManager.Device",
        )
        .await
            && dev_proxy.get_property::<u32>("DeviceType").await.ok() == Some(2)
        {
            wifi_device_path = Some(dev_path);
            break;
        }
    }

    let Some(wifi_path) = wifi_device_path else {
        return WifiState::default();
    };

    let Ok(wireless) = zbus::Proxy::new(
        &conn,
        "org.freedesktop.NetworkManager",
        wifi_path.as_str(),
        "org.freedesktop.NetworkManager.Device.Wireless",
    )
    .await
    else {
        return WifiState {
            available: true,
            enabled,
            connected_ssid: String::new(),
            networks: Vec::new(),
            status_note: if enabled {
                "Wi-Fi Aktif".into()
            } else {
                "Wi-Fi Nonaktif".into()
            },
        };
    };

    let active_ap_path: Option<OwnedObjectPath> = wireless.get_property("ActiveAccessPoint").await.ok();
    let ap_paths: Vec<OwnedObjectPath> = wireless
        .call("GetAllAccessPoints", &())
        .await
        .unwrap_or_default();

    let mut best_by_ssid: HashMap<String, WifiNetwork> = HashMap::new();
    let mut connected_ssid = String::new();

    for ap_path in ap_paths {
        let Ok(ap) = zbus::Proxy::new(
            &conn,
            "org.freedesktop.NetworkManager",
            ap_path.as_str(),
            "org.freedesktop.NetworkManager.AccessPoint",
        )
        .await
        else {
            continue;
        };

        let ssid_bytes: Vec<u8> = ap.get_property("Ssid").await.unwrap_or_default();
        let ssid = String::from_utf8_lossy(&ssid_bytes).trim().to_string();
        if ssid.is_empty() {
            continue;
        }

        let strength: u8 = ap.get_property("Strength").await.unwrap_or(0);
        let flags: u32 = ap.get_property("Flags").await.unwrap_or(0);
        let wpa: u32 = ap.get_property("WpaFlags").await.unwrap_or(0);
        let rsn: u32 = ap.get_property("RsnFlags").await.unwrap_or(0);
        let secured = (flags | wpa | rsn) != 0;
        let active = active_ap_path
            .as_ref()
            .is_some_and(|act| act.as_str() == ap_path.as_str());

        if active {
            connected_ssid = ssid.clone();
        }

        let candidate = WifiNetwork {
            ssid: ssid.clone(),
            strength,
            secured,
            active,
        };

        best_by_ssid
            .entry(ssid)
            .and_modify(|existing| {
                if candidate.active || (!existing.active && candidate.strength > existing.strength) {
                    *existing = candidate.clone();
                }
            })
            .or_insert(candidate);
    }

    let mut networks: Vec<WifiNetwork> = best_by_ssid.into_values().collect();
    networks.sort_by(|a, b| b.active.cmp(&a.active).then_with(|| b.strength.cmp(&a.strength)));
    networks.truncate(5);

    let status_note = if !enabled {
        "Wi-Fi Nonaktif".into()
    } else if !connected_ssid.is_empty() {
        format!("Tersambung: {connected_ssid}")
    } else {
        "Belum tersambung".into()
    };

    WifiState {
        available: true,
        enabled,
        connected_ssid,
        networks,
        status_note,
    }
}

#[cfg(not(target_os = "linux"))]
pub async fn read_wifi_state() -> WifiState {
    let _bus = zbus::names::WellKnownName::try_from("org.freedesktop.NetworkManager");
    WifiState::default()
}

/// Menyalakan/mematikan Wi-Fi via NetworkManager D-Bus (`WirelessEnabled`).
#[cfg(target_os = "linux")]
pub async fn set_wifi_enabled(enabled: bool) -> bool {
    let Ok(conn) = zbus::Connection::system().await else {
        return false;
    };
    let Ok(nm) = zbus::Proxy::new(
        &conn,
        "org.freedesktop.NetworkManager",
        "/org/freedesktop/NetworkManager",
        "org.freedesktop.NetworkManager",
    )
    .await
    else {
        return false;
    };
    nm.set_property("WirelessEnabled", enabled).await.is_ok()
}

#[cfg(not(target_os = "linux"))]
pub async fn set_wifi_enabled(_enabled: bool) -> bool {
    false
}

/// Membaca status adaptor dan perangkat Bluetooth terhubung via BlueZ D-Bus (`org.bluez`).
#[cfg(target_os = "linux")]
pub async fn read_bluetooth_state() -> BluetoothState {
    use std::collections::HashMap;
    use zbus::zvariant::{OwnedObjectPath, OwnedValue};

    type ManagedObjects = HashMap<OwnedObjectPath, HashMap<String, HashMap<String, OwnedValue>>>;

    let Ok(conn) = zbus::Connection::system().await else {
        return BluetoothState::default();
    };
    let Ok(om) = zbus::Proxy::new(
        &conn,
        "org.bluez",
        "/",
        "org.freedesktop.DBus.ObjectManager",
    )
    .await
    else {
        return BluetoothState::default();
    };

    let Ok(objects) = om.call::<_, _, ManagedObjects>("GetManagedObjects", &()).await else {
        return BluetoothState::default();
    };

    let mut found_adapter = false;
    let mut powered = false;
    let mut connected_device = String::new();

    for ifaces in objects.values() {
        if let Some(adapter) = ifaces.get("org.bluez.Adapter1") {
            found_adapter = true;
            if let Some(val) = adapter.get("Powered")
                && let Ok(p) = bool::try_from(val)
            {
                powered = p;
            }
        }
        if let Some(dev) = ifaces.get("org.bluez.Device1")
            && let Some(conn_val) = dev.get("Connected")
            && matches!(bool::try_from(conn_val), Ok(true))
            && let Some(name_val) = dev.get("Alias").or_else(|| dev.get("Name"))
            && let Ok(name) = String::try_from(name_val.clone())
        {
            connected_device = name;
        }
    }

    if !found_adapter {
        return BluetoothState::default();
    }

    let status_note = if !powered {
        "Bluetooth Nonaktif".into()
    } else if !connected_device.is_empty() {
        format!("Tersambung: {connected_device}")
    } else {
        "Siap menyambungkan perangkat".into()
    };

    BluetoothState {
        available: true,
        powered,
        connected_device,
        status_note,
    }
}

#[cfg(not(target_os = "linux"))]
pub async fn read_bluetooth_state() -> BluetoothState {
    let _bus = zbus::names::WellKnownName::try_from("org.bluez");
    BluetoothState::default()
}

/// Menyalakan/mematikan adaptor Bluetooth utama (`/org/bluez/hci0`) via BlueZ D-Bus.
#[cfg(target_os = "linux")]
pub async fn set_bluetooth_powered(powered: bool) -> bool {
    let Ok(conn) = zbus::Connection::system().await else {
        return false;
    };
    let Ok(adapter) = zbus::Proxy::new(
        &conn,
        "org.bluez",
        "/org/bluez/hci0",
        "org.bluez.Adapter1",
    )
    .await
    else {
        return false;
    };
    adapter.set_property("Powered", powered).await.is_ok()
}

#[cfg(not(target_os = "linux"))]
pub async fn set_bluetooth_powered(_powered: bool) -> bool {
    false
}
