use std::path::Path;

use tokio::process::Command;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BrightnessState {
    pub available: bool,
    pub percent: u8,
    pub note: String,
}

impl Default for BrightnessState {
    fn default() -> Self {
        Self {
            available: false,
            percent: 100,
            note: "Layar Eksternal".into(),
        }
    }
}

/// Mem-parse output `brightnessctl -m`, misal: `"intel_backlight,backlight,480,60%,800"` -> `Some(60)`.
#[must_use]
pub fn parse_brightnessctl_machine(output: &str) -> Option<u8> {
    let line = output.lines().next()?.trim();
    let cols: Vec<&str> = line.split(',').collect();
    if cols.len() >= 4
        && let Some(num) = cols[3].trim().strip_suffix('%')
        && let Ok(val) = num.parse::<u8>()
    {
        return Some(val.min(100));
    }
    None
}

/// Membaca kecerahan layar dari `brightnessctl` atau `/sys/class/backlight/*`.
/// Jika komputer desktop tanpa backlight, mengembalikan `available = false` dengan keterangan `"Layar Eksternal"`.
pub async fn read_brightness_state() -> BrightnessState {
    if let Ok(out) = Command::new("brightnessctl").arg("-m").output().await
        && out.status.success()
        && let Some(pct) = parse_brightnessctl_machine(&String::from_utf8_lossy(&out.stdout))
    {
        return BrightnessState {
            available: true,
            percent: pct,
            note: format!("{pct}%"),
        };
    }

    if let Some(pct) = read_sysfs_backlight_async().await {
        return BrightnessState {
            available: true,
            percent: pct,
            note: format!("{pct}%"),
        };
    }

    BrightnessState::default()
}

async fn read_sysfs_backlight_async() -> Option<u8> {
    let root = Path::new("/sys/class/backlight");
    let mut entries = tokio::fs::read_dir(root).await.ok()?;
    while let Ok(Some(entry)) = entries.next_entry().await {
        let dir = entry.path();
        let cur_raw = tokio::fs::read_to_string(dir.join("brightness")).await.ok()?;
        let max_raw = tokio::fs::read_to_string(dir.join("max_brightness"))
            .await
            .ok()?;
        let cur: u64 = cur_raw.trim().parse().ok()?;
        let max: u64 = max_raw.trim().parse().ok()?;
        if max > 0 {
            let pct = ((cur as f64 / max as f64) * 100.0).round().clamp(5.0, 100.0) as u8;
            return Some(pct);
        }
    }
    None
}

/// Mengatur kecerahan layar (batas bawah aman 5% agar layar tidak gelap total).
pub async fn set_brightness(percent: u8) -> bool {
    let safe_pct = percent.clamp(5, 100);
    let arg = format!("{safe_pct}%");
    Command::new("brightnessctl")
        .args(["set", &arg])
        .status()
        .await
        .is_ok_and(|s| s.success())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_brightnessctl_machine_output() {
        assert_eq!(
            parse_brightnessctl_machine("intel_backlight,backlight,480,60%,800\n"),
            Some(60)
        );
        assert_eq!(
            parse_brightnessctl_machine("amdgpu_bl0,backlight,255,100%,255"),
            Some(100)
        );
        assert_eq!(parse_brightnessctl_machine(""), None);
    }
}
