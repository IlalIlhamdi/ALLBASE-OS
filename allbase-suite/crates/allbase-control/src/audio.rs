use tokio::process::Command;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioOutputKind {
    Speaker,
    Headset,
    Bluetooth,
    Other,
}

impl AudioOutputKind {
    #[must_use]
    pub const fn label_id(self) -> &'static str {
        match self {
            Self::Speaker => "Speaker",
            Self::Headset => "Headset",
            Self::Bluetooth => "Bluetooth",
            Self::Other => "Audio",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioSink {
    pub id: String,
    pub display_name: String,
    pub kind: AudioOutputKind,
    pub is_default: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioState {
    pub available: bool,
    pub volume_pct: u8,
    pub muted: bool,
    pub sinks: Vec<AudioSink>,
    pub backend_is_wpctl: bool,
    pub status_note: String,
}

impl Default for AudioState {
    fn default() -> Self {
        Self {
            available: false,
            volume_pct: 50,
            muted: false,
            sinks: Vec::new(),
            backend_is_wpctl: true,
            status_note: "Perangkat audio belum terdeteksi.".into(),
        }
    }
}

/// Mengklasifikasikan nama perangkat audio menjadi Speaker, Headset, atau Bluetooth.
#[must_use]
pub fn classify_audio_sink(name: &str) -> AudioOutputKind {
    let lower = name.to_ascii_lowercase();
    if lower.contains("bluez") || lower.contains("bluetooth") || lower.contains("buds") {
        AudioOutputKind::Bluetooth
    } else if lower.contains("headset")
        || lower.contains("headphone")
        || lower.contains("earphone")
        || lower.contains("usb audio")
    {
        AudioOutputKind::Headset
    } else if lower.contains("speaker")
        || lower.contains("analog")
        || lower.contains("built-in")
        || lower.contains("hdmi")
        || lower.contains("internal")
    {
        AudioOutputKind::Speaker
    } else {
        AudioOutputKind::Other
    }
}

/// Mem-parse output `wpctl get-volume @DEFAULT_AUDIO_SINK@`, misal:
/// `"Volume: 0.65"` -> `Some((65, false))`, `"Volume: 0.40 [MUTED]"` -> `Some((40, true))`.
#[must_use]
pub fn parse_wpctl_volume(output: &str) -> Option<(u8, bool)> {
    let line = output.lines().find(|l| l.contains("Volume:"))?;
    let muted = line.contains("[MUTED]");
    let after = line.split("Volume:").nth(1)?;
    let num_str = after.split_whitespace().next()?;
    let float_val: f64 = num_str.parse().ok()?;
    let pct = (float_val * 100.0).round().clamp(0.0, 100.0) as u8;
    Some((pct, muted))
}

/// Mem-parse bagian `Sinks:` dari output `wpctl status` untuk memilih output cepat.
#[must_use]
pub fn parse_wpctl_status_sinks(output: &str) -> Vec<AudioSink> {
    let mut sinks = Vec::new();
    let mut in_audio = false;
    let mut in_sinks = false;

    for raw_line in output.lines() {
        let trimmed = raw_line.trim();
        if trimmed == "Audio" {
            in_audio = true;
            continue;
        }
        if in_audio && (trimmed == "Video" || trimmed == "Settings") {
            break;
        }
        if !in_audio {
            continue;
        }

        let cleaned = trimmed
            .trim_start_matches(['├', '│', '└', '─', ' '])
            .trim();

        if cleaned.starts_with("Sinks:") {
            in_sinks = true;
            continue;
        }
        if in_sinks
            && (cleaned.is_empty()
                || cleaned.starts_with("Sources:")
                || cleaned.starts_with("Filters:")
                || cleaned.starts_with("Streams:")
                || cleaned.starts_with("Devices:"))
        {
            in_sinks = false;
            continue;
        }

        if in_sinks {
            let is_default = cleaned.starts_with('*');
            let body = cleaned.trim_start_matches('*').trim();
            if let Some((id_part, rest)) = body.split_once('.') {
                let id = id_part.trim();
                if !id.is_empty() && id.chars().all(|c| c.is_ascii_digit()) {
                    let name_part = rest.split("[vol:").next().unwrap_or(rest).trim();
                    let kind = classify_audio_sink(name_part);
                    sinks.push(AudioSink {
                        id: id.to_string(),
                        display_name: name_part.to_string(),
                        kind,
                        is_default,
                    });
                }
            }
        }
    }

    sinks
}

/// Mem-parse persentase volume dari `pactl get-sink-volume @DEFAULT_SINK@`, misal:
/// `"Volume: front-left: 42598 /  65% / -11.23 dB,   front-right: 42598 /  65% / -11.23 dB"`.
#[must_use]
pub fn parse_pactl_volume(output: &str) -> Option<u8> {
    for token in output.split_whitespace() {
        if let Some(num) = token.strip_suffix('%')
            && let Ok(val) = num.parse::<u16>()
        {
            return Some(val.min(100) as u8);
        }
    }
    None
}

/// Mem-parse status mute dari `pactl get-sink-mute @DEFAULT_SINK@` (`Mute: yes` / `Mute: no`).
#[must_use]
pub fn parse_pactl_mute(output: &str) -> Option<bool> {
    let lower = output.to_ascii_lowercase();
    if lower.contains("mute: yes") {
        Some(true)
    } else if lower.contains("mute: no") {
        Some(false)
    } else {
        None
    }
}

/// Mem-parse daftar sink dari `pactl list short sinks` (tab-separated).
#[must_use]
pub fn parse_pactl_sinks_short(output: &str, default_sink_name: Option<&str>) -> Vec<AudioSink> {
    let mut sinks = Vec::new();
    for line in output.lines() {
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.len() >= 2 {
            let id = cols[0].trim();
            let raw_name = cols[1].trim();
            if id.is_empty() || raw_name.is_empty() {
                continue;
            }
            let kind = classify_audio_sink(raw_name);
            let is_default = default_sink_name.is_some_and(|def| def.trim() == raw_name);
            let display_name = match kind {
                AudioOutputKind::Speaker => "Speaker Komputer".to_string(),
                AudioOutputKind::Headset => "Headset".to_string(),
                AudioOutputKind::Bluetooth => "Audio Bluetooth".to_string(),
                AudioOutputKind::Other => raw_name.to_string(),
            };
            sinks.push(AudioSink {
                id: raw_name.to_string(),
                display_name,
                kind,
                is_default,
            });
        }
    }
    sinks
}

/// Membaca status audio secara asinkron (prioritas `wpctl`, fallback `pactl`).
pub async fn read_audio_state() -> AudioState {
    if let Ok(out) = Command::new("wpctl")
        .args(["get-volume", "@DEFAULT_AUDIO_SINK@"])
        .output()
        .await
        && out.status.success()
        && let Some((volume_pct, muted)) = parse_wpctl_volume(&String::from_utf8_lossy(&out.stdout))
    {
        let sinks = Command::new("wpctl")
            .arg("status")
            .output()
            .await
            .ok()
            .filter(|o| o.status.success())
            .map(|o| parse_wpctl_status_sinks(&String::from_utf8_lossy(&o.stdout)))
            .unwrap_or_default();

        return AudioState {
            available: true,
            volume_pct,
            muted,
            sinks,
            backend_is_wpctl: true,
            status_note: "Audio siap digunakan".into(),
        };
    }

    if let Ok(vol_out) = Command::new("pactl")
        .args(["get-sink-volume", "@DEFAULT_SINK@"])
        .output()
        .await
        && vol_out.status.success()
        && let Some(volume_pct) = parse_pactl_volume(&String::from_utf8_lossy(&vol_out.stdout))
    {
        let muted = Command::new("pactl")
            .args(["get-sink-mute", "@DEFAULT_SINK@"])
            .output()
            .await
            .ok()
            .and_then(|o| parse_pactl_mute(&String::from_utf8_lossy(&o.stdout)))
            .unwrap_or(false);

        let default_sink = Command::new("pactl")
            .arg("get-default-sink")
            .output()
            .await
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());

        let sinks = Command::new("pactl")
            .args(["list", "short", "sinks"])
            .output()
            .await
            .ok()
            .filter(|o| o.status.success())
            .map(|o| {
                parse_pactl_sinks_short(
                    &String::from_utf8_lossy(&o.stdout),
                    default_sink.as_deref(),
                )
            })
            .unwrap_or_default();

        return AudioState {
            available: true,
            volume_pct,
            muted,
            sinks,
            backend_is_wpctl: false,
            status_note: "Audio siap digunakan".into(),
        };
    }

    AudioState::default()
}

/// Mengatur volume suara (0..=100) dengan argumen terpisah tanpa `sh -c`.
pub async fn set_volume(percent: u8, use_wpctl: bool) -> bool {
    let clamped = percent.min(100);
    if use_wpctl {
        let vol_arg = format!("{:.2}", f64::from(clamped) / 100.0);
        Command::new("wpctl")
            .args(["set-volume", "@DEFAULT_AUDIO_SINK@", &vol_arg])
            .status()
            .await
            .is_ok_and(|s| s.success())
    } else {
        let pct_arg = format!("{clamped}%");
        Command::new("pactl")
            .args(["set-sink-volume", "@DEFAULT_SINK@", &pct_arg])
            .status()
            .await
            .is_ok_and(|s| s.success())
    }
}

/// Menyalakan/mematikan bisu (mute) secara asinkron.
pub async fn set_mute(muted: bool, use_wpctl: bool) -> bool {
    if use_wpctl {
        let val = if muted { "1" } else { "0" };
        Command::new("wpctl")
            .args(["set-mute", "@DEFAULT_AUDIO_SINK@", val])
            .status()
            .await
            .is_ok_and(|s| s.success())
    } else {
        let val = if muted { "1" } else { "0" };
        Command::new("pactl")
            .args(["set-sink-mute", "@DEFAULT_SINK@", val])
            .status()
            .await
            .is_ok_and(|s| s.success())
    }
}

/// Memvalidasi ID perangkat output audio secara ketat (menolak leading `-` / option injection).
#[must_use]
pub fn is_valid_sink_id(sink_id: &str) -> bool {
    !sink_id.is_empty()
        && sink_id.len() <= 128
        && !sink_id.starts_with('-')
        && sink_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ':'))
}

/// Memilih perangkat output audio cepat dengan validasi ID sink ketat.
pub async fn select_output_sink(sink_id: &str, use_wpctl: bool) -> bool {
    if !is_valid_sink_id(sink_id) {
        return false;
    }

    if use_wpctl {
        Command::new("wpctl")
            .args(["set-default", "--", sink_id])
            .status()
            .await
            .is_ok_and(|s| s.success())
    } else {
        Command::new("pactl")
            .args(["set-default-sink", "--", sink_id])
            .status()
            .await
            .is_ok_and(|s| s.success())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_wpctl_volume_and_muted_states() {
        assert_eq!(parse_wpctl_volume("Volume: 0.65\n"), Some((65, false)));
        assert_eq!(
            parse_wpctl_volume("Volume: 0.40 [MUTED]\n"),
            Some((40, true))
        );
        assert_eq!(parse_wpctl_volume("Volume: 1.25\n"), Some((100, false)));
        assert_eq!(parse_wpctl_volume("Volume: 0.00 [MUTED]"), Some((0, true)));
        assert_eq!(parse_wpctl_volume("tidak valid"), None);
    }

    #[test]
    fn parses_wpctl_status_sinks_and_classifies_outputs() {
        let sample = "\
PipeWire 'pipewire-0' [1.4.0]
Audio
 ├─ Devices:
 │      42. Built-in Audio [alsa]
 ├─ Sinks:
 │  *   47. Built-in Audio Analog Stereo        [vol: 0.65]
 │      53. USB Headset Audio                   [vol: 0.80]
 │      61. Galaxy Buds Bluetooth Stereo        [vol: 0.50]
 ├─ Sources:
 │  *   48. Built-in Audio Microphone           [vol: 1.00]
Video
";
        let sinks = parse_wpctl_status_sinks(sample);
        assert_eq!(sinks.len(), 3);
        assert_eq!(sinks[0].id, "47");
        assert!(sinks[0].is_default);
        assert_eq!(sinks[0].kind, AudioOutputKind::Speaker);
        assert_eq!(sinks[1].id, "53");
        assert!(!sinks[1].is_default);
        assert_eq!(sinks[1].kind, AudioOutputKind::Headset);
        assert_eq!(sinks[2].id, "61");
        assert_eq!(sinks[2].kind, AudioOutputKind::Bluetooth);
    }

    #[test]
    fn parses_pactl_volume_mute_and_short_sinks() {
        let vol =
            "Volume: front-left: 42598 /  65% / -11.23 dB,   front-right: 42598 /  65% / -11.23 dB";
        assert_eq!(parse_pactl_volume(vol), Some(65));
        assert_eq!(parse_pactl_volume("Volume: mono: 78643 / 120%"), Some(100));

        assert_eq!(parse_pactl_mute("Mute: yes\n"), Some(true));
        assert_eq!(parse_pactl_mute("Mute: no\n"), Some(false));
        assert_eq!(parse_pactl_mute("invalid"), None);

        let short = "\
0\talsa_output.pci-0000_00_1f.3.analog-stereo\tPipeWire\ts32le 2ch 48000Hz\tRUNNING
1\tbluez_output.AA_BB_CC_DD_EE_FF.1\tPipeWire\ts16le 2ch 48000Hz\tSUSPENDED
2\talsa_output.usb-Logitech_Headset-00.analog-stereo\tPipeWire\ts16le 2ch 48000Hz\tIDLE
";
        let sinks = parse_pactl_sinks_short(
            short,
            Some("alsa_output.pci-0000_00_1f.3.analog-stereo"),
        );
        assert_eq!(sinks.len(), 3);
        assert!(sinks[0].is_default);
        assert_eq!(sinks[0].kind, AudioOutputKind::Speaker);
        assert_eq!(sinks[1].kind, AudioOutputKind::Bluetooth);
        assert_eq!(sinks[2].kind, AudioOutputKind::Headset);
    }

    #[test]
    fn rejects_leading_dash_and_shell_chars_in_sink_id() {
        assert!(is_valid_sink_id("47"));
        assert!(is_valid_sink_id("alsa_output.pci-0000_00_1f.3.analog-stereo"));
        assert!(!is_valid_sink_id("-h"));
        assert!(!is_valid_sink_id("--version"));
        assert!(!is_valid_sink_id("47; id"));
        assert!(!is_valid_sink_id(""));
    }
}
