use tokio::process::Command;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrinterInfo {
    pub name: String,
    pub status_id: String,
    pub is_default: bool,
    pub ready: bool,
}

#[must_use]
pub fn is_valid_printer_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 127
        && !name.starts_with('-')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
}

/// Mem-parse output `lpstat -p` dan `lpstat -d` (CUPS) menjadi daftar printer ramah Bahasa Indonesia.
#[must_use]
pub fn parse_lpstat_output(lpstat_p: &str, lpstat_d: &str) -> Vec<PrinterInfo> {
    let default_name = lpstat_d
        .lines()
        .find_map(|line| {
            let trimmed = line.trim();
            trimmed
                .split_once(':')
                .map(|(_, rhs)| rhs.trim().to_string())
        })
        .unwrap_or_default();

    let mut printers = Vec::new();
    for line in lpstat_p.lines() {
        let trimmed = line.trim();
        let Some(rest) = trimmed.strip_prefix("printer ") else {
            continue;
        };
        let Some(name) = rest.split_whitespace().next() else {
            continue;
        };
        if !is_valid_printer_name(name) {
            continue;
        }

        let lower = rest.to_ascii_lowercase();
        let (ready, status_id) = if lower.contains("now printing") {
            (true, "Sedang mencetak".to_string())
        } else if lower.contains("is idle") && lower.contains("enabled") {
            (true, "Siap digunakan".to_string())
        } else if lower.contains("disabled") {
            (false, "Terjeda atau tidak aktif".to_string())
        } else {
            (true, "Terhubung".to_string())
        };

        printers.push(PrinterInfo {
            name: name.to_string(),
            status_id,
            is_default: name == default_name,
            ready,
        });
    }

    printers
}

pub async fn list_printers_async() -> Vec<PrinterInfo> {
    let p_out = Command::new("lpstat")
        .arg("-p")
        .env("LC_ALL", "C")
        .output()
        .await;
    let Ok(p_out) = p_out else {
        return Vec::new();
    };
    if !p_out.status.success() {
        return Vec::new();
    }

    let d_raw = Command::new("lpstat")
        .arg("-d")
        .env("LC_ALL", "C")
        .output()
        .await
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).to_string())
        .unwrap_or_default();

    parse_lpstat_output(&String::from_utf8_lossy(&p_out.stdout), &d_raw)
}

/// Mengirim halaman uji cetak melalui `lp -d <printer>` dengan argumen terpisah.
pub async fn print_test_page_async(printer_name: &str) -> Result<String, String> {
    if !is_valid_printer_name(printer_name) {
        return Err("Nama printer tidak valid.".into());
    }

    let test_file = "/usr/share/cups/data/testprint";
    let status = Command::new("lp")
        .args(["-d", printer_name, "--", test_file])
        .status()
        .await
        .map_err(|_| "Layanan printer belum tersedia pada perangkat ini.".to_string())?;

    if status.success() {
        Ok(format!("Halaman uji dikirim ke printer {printer_name}."))
    } else {
        Err("Gagal mengirim halaman uji. Pastikan printer menyala dan kertas tersedia.".into())
    }
}

/// Membuka jendela deteksi otomatis printer (`system-config-printer`).
pub async fn open_add_printer_async() -> Result<(), String> {
    Command::new("system-config-printer")
        .spawn()
        .map(|_| ())
        .map_err(|_| "Alat penambahan printer belum terpasang pada sistem ini.".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_lpstat_printers_status_and_default_destination() {
        let lp_p = "\
printer EPSON_L3110 is idle.  enabled since Thu Dec 24 10:00:00 2026
printer Canon_G2010 now printing Canon_G2010-12.  enabled since Thu Dec 24 10:05:00 2026
printer Thermal_POS disabled since Thu Dec 24 09:00:00 2026 -
\tPaused
";
        let lp_d = "system default destination: EPSON_L3110\n";

        let printers = parse_lpstat_output(lp_p, lp_d);
        assert_eq!(printers.len(), 3);

        assert_eq!(printers[0].name, "EPSON_L3110");
        assert!(printers[0].is_default);
        assert!(printers[0].ready);
        assert_eq!(printers[0].status_id, "Siap digunakan");

        assert_eq!(printers[1].name, "Canon_G2010");
        assert!(!printers[1].is_default);
        assert_eq!(printers[1].status_id, "Sedang mencetak");

        assert_eq!(printers[2].name, "Thermal_POS");
        assert!(!printers[2].ready);
        assert_eq!(printers[2].status_id, "Terjeda atau tidak aktif");
    }

    #[test]
    fn rejects_invalid_printer_names() {
        assert!(is_valid_printer_name("EPSON_L3110"));
        assert!(!is_valid_printer_name("-bad"));
        assert!(!is_valid_printer_name("printer; rm -rf /"));
    }
}
