use allbase_core::error_translator::{FriendlyError, translate_error};
use allbase_core::polkit::{PKEXEC_PATH, SANDBOXED_PATH_ENV};
use tokio::process::Command;

pub const TIMESHIFT_PATH: &str = "/usr/bin/timeshift";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TimeshiftSnapshot {
    pub name: String,
    pub date_label: String,
    pub description: String,
}

#[must_use]
pub fn is_valid_snapshot_name(name: &str) -> bool {
    name.len() >= 10
        && name.len() <= 32
        && !name.starts_with('-')
        && name
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, '-' | '_'))
}

/// Mengubah nama snapshot `YYYY-MM-DD_HH-MM-SS` menjadi label tanggal Bahasa Indonesia yang rapi.
#[must_use]
pub fn format_snapshot_date_id(snapshot_name: &str) -> String {
    let Some((date_part, time_part)) = snapshot_name.split_once('_') else {
        return snapshot_name.to_string();
    };
    let d_parts: Vec<&str> = date_part.split('-').collect();
    let t_parts: Vec<&str> = time_part.split('-').collect();
    if d_parts.len() != 3 || t_parts.len() < 2 {
        return snapshot_name.to_string();
    }

    let month = match d_parts[1] {
        "01" => "Jan",
        "02" => "Feb",
        "03" => "Mar",
        "04" => "Apr",
        "05" => "Mei",
        "06" => "Jun",
        "07" => "Jul",
        "08" => "Agu",
        "09" => "Sep",
        "10" => "Okt",
        "11" => "Nov",
        "12" => "Des",
        other => other,
    };

    format!(
        "{} {} {}, {}:{}",
        d_parts[2], month, d_parts[0], t_parts[0], t_parts[1]
    )
}

/// Mem-parse tabel keluaran `timeshift --list` secara aman.
#[must_use]
pub fn parse_timeshift_list(stdout: &str) -> Vec<TimeshiftSnapshot> {
    let mut snapshots = Vec::new();
    for line in stdout.lines() {
        let trimmed = line.trim();
        if !trimmed.contains('>') {
            continue;
        }
        let Some((_, rhs)) = trimmed.split_once('>') else {
            continue;
        };
        let tokens: Vec<&str> = rhs.split_whitespace().collect();
        if tokens.is_empty() {
            continue;
        }
        let name = tokens[0];
        if !is_valid_snapshot_name(name) {
            continue;
        }

        // Format standar Timeshift: `<name>  <tags>  <comments...>`
        let description = if tokens.len() >= 3 {
            tokens[2..].join(" ")
        } else {
            "Titik pemulihan otomatis ALLBASE OS".into()
        };

        snapshots.push(TimeshiftSnapshot {
            name: name.to_string(),
            date_label: format_snapshot_date_id(name),
            description,
        });
    }
    snapshots
}

/// Membuat snapshot Timeshift sebelum pembaruan sistem inti.
pub async fn create_pre_update_snapshot_async() -> Result<(), FriendlyError> {
    let out = Command::new(PKEXEC_PATH)
        .args([
            TIMESHIFT_PATH,
            "--create",
            "--comments",
            "Sebelum pembaruan ALLBASE",
        ])
        .env_clear()
        .env("PATH", SANDBOXED_PATH_ENV)
        .env("LC_ALL", "C")
        .output()
        .await
        .map_err(|e| translate_error(None, &e.to_string()))?;

    if out.status.success() {
        Ok(())
    } else {
        let combined = format!(
            "{}\n{}",
            String::from_utf8_lossy(&out.stderr),
            String::from_utf8_lossy(&out.stdout)
        );
        Err(translate_error(out.status.code(), &combined))
    }
}

/// Membaca daftar snapshot Timeshift secara asinkron.
pub async fn list_snapshots_async() -> Vec<TimeshiftSnapshot> {
    let Ok(out) = Command::new(PKEXEC_PATH)
        .args([TIMESHIFT_PATH, "--list"])
        .env_clear()
        .env("PATH", SANDBOXED_PATH_ENV)
        .env("LC_ALL", "C")
        .output()
        .await
    else {
        return Vec::new();
    };

    if !out.status.success() {
        return Vec::new();
    }

    parse_timeshift_list(&String::from_utf8_lossy(&out.stdout))
}

/// Memulihkan sistem ke snapshot Timeshift tervalidasi.
pub async fn restore_snapshot_async(snapshot_name: &str) -> Result<(), FriendlyError> {
    if !is_valid_snapshot_name(snapshot_name) {
        return Err(FriendlyError {
            judul: "Titik Pemulihan Tidak Valid".into(),
            penjelasan: "Nama titik pemulihan yang dipilih tidak sesuai format standar.".into(),
            solusi: "Segarkan daftar titik pemulihan lalu pilih salah satu entri yang tersedia."
                .into(),
            dapat_diulang: false,
        });
    }

    let out = Command::new(PKEXEC_PATH)
        .args([
            TIMESHIFT_PATH,
            "--restore",
            "--snapshot",
            snapshot_name,
            "--yes",
        ])
        .env_clear()
        .env("PATH", SANDBOXED_PATH_ENV)
        .env("LC_ALL", "C")
        .output()
        .await
        .map_err(|e| translate_error(None, &e.to_string()))?;

    if out.status.success() {
        Ok(())
    } else {
        let combined = format!(
            "{}\n{}",
            String::from_utf8_lossy(&out.stderr),
            String::from_utf8_lossy(&out.stdout)
        );
        Err(translate_error(out.status.code(), &combined))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_timeshift_list_and_formats_indonesian_dates() {
        let sample = "\
Device : /dev/vda1
Num     Name                 Tags  Description
------------------------------------------------------------------------------
0    >  2026-12-24_10-30-00  O     Sebelum pembaruan ALLBASE
1    >  2026-12-20_08-15-00  D     Cadangan harian otomatis
";
        let snaps = parse_timeshift_list(sample);
        assert_eq!(snaps.len(), 2);
        assert_eq!(snaps[0].name, "2026-12-24_10-30-00");
        assert_eq!(snaps[0].date_label, "24 Des 2026, 10:30");
        assert_eq!(snaps[0].description, "Sebelum pembaruan ALLBASE");
        assert_eq!(snaps[1].date_label, "20 Des 2026, 08:15");
    }

    #[test]
    fn rejects_invalid_snapshot_names() {
        assert!(is_valid_snapshot_name("2026-12-24_10-30-00"));
        assert!(!is_valid_snapshot_name("../evil"));
        assert!(!is_valid_snapshot_name("snap; rm -rf /"));
    }
}
