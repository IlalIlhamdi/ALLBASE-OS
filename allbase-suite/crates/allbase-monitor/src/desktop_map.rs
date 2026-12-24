use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Pemeta nama proses ke nama ramah pengguna dari berkas `.desktop`.
#[derive(Debug, Clone, Default)]
pub struct DesktopNameResolver {
    exec_to_name: HashMap<String, String>,
}

/// Mem-parse satu isi berkas `.desktop` (hanya blok `[Desktop Entry]`),
/// mengembalikan `(exec_basename_lowercase, friendly_name)` dengan prioritas `Name[id]=`.
#[must_use]
pub fn parse_desktop_entry(content: &str) -> Option<(String, String)> {
    let mut in_main_section = false;
    let mut name_default: Option<String> = None;
    let mut name_id: Option<String> = None;
    let mut exec_raw: Option<String> = None;

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            in_main_section = trimmed == "[Desktop Entry]";
            continue;
        }
        if !in_main_section {
            continue;
        }

        if let Some(val) = trimmed.strip_prefix("Name[id]=") {
            let v = val.trim();
            if !v.is_empty() {
                name_id = Some(v.to_string());
            }
        } else if let Some(val) = trimmed.strip_prefix("Name=") {
            let v = val.trim();
            if !v.is_empty() {
                name_default = Some(v.to_string());
            }
        } else if let Some(val) = trimmed.strip_prefix("Exec=") {
            let v = val.trim();
            if !v.is_empty() {
                exec_raw = Some(v.to_string());
            }
        }
    }

    let friendly_name = name_id.or(name_default)?;
    let exec_bin = extract_exec_basename(&exec_raw?)?;
    Some((exec_bin, friendly_name))
}

fn extract_exec_basename(exec_line: &str) -> Option<String> {
    let mut tokens = exec_line.split_whitespace();
    let mut candidate = tokens.next()?;

    // Lewati awalan `env KEY=VAL ...` bila ada
    if candidate == "env" || candidate.ends_with("/env") {
        for next in tokens {
            if !next.contains('=') {
                candidate = next;
                break;
            }
        }
    }

    let unquoted = candidate.trim_matches(['"', '\'']);
    let base = Path::new(unquoted)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(unquoted);
    let cleaned = base.trim_end_matches(".exe").to_ascii_lowercase();
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned)
    }
}

impl DesktopNameResolver {
    /// Memindai `/usr/share/applications` dan `~/.local/share/applications` untuk mapping nama ramah.
    #[must_use]
    pub fn load_from_standard_dirs() -> Self {
        let mut dirs = vec![PathBuf::from("/usr/share/applications")];
        if let Some(xdg) = std::env::var_os("XDG_DATA_HOME")
            && !xdg.is_empty()
        {
            dirs.push(PathBuf::from(xdg).join("applications"));
        } else if let Some(home) = std::env::var_os("HOME")
            && !home.is_empty()
        {
            dirs.push(
                PathBuf::from(home)
                    .join(".local")
                    .join("share")
                    .join("applications"),
            );
        }

        Self::load_from_dirs(&dirs)
    }

    #[must_use]
    pub fn load_from_dirs(dirs: &[PathBuf]) -> Self {
        let mut resolver = Self::default();
        for dir in dirs {
            let Ok(entries) = std::fs::read_dir(dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("desktop"))
                    && let Ok(content) = std::fs::read_to_string(&path)
                    && let Some((exec_key, friendly)) = parse_desktop_entry(&content)
                {
                    resolver.exec_to_name.insert(exec_key, friendly);
                }
            }
        }
        resolver
    }

    #[must_use]
    pub fn resolve(&self, raw_process_name: &str) -> String {
        let clean = raw_process_name
            .trim()
            .trim_end_matches(".exe")
            .to_ascii_lowercase();

        if let Some(mapped) = self.exec_to_name.get(&clean) {
            return mapped.clone();
        }

        match clean.as_str() {
            "firefox" | "firefox-esr" | "firefox-bin" => "Peramban Firefox".into(),
            "soffice.bin" | "soffice" => "LibreOffice".into(),
            "thunar" => "File Saya".into(),
            "celluloid" => "Pemutar Media Celluloid".into(),
            "atril" => "Pembaca PDF Atril".into(),
            "allbase-settings" => "Pengaturan ALLBASE".into(),
            "allbase-installer" => "Pemasang Aplikasi ALLBASE".into(),
            "allbase-control" => "Pusat Kontrol ALLBASE".into(),
            "allbase-setup" => "Penyiapan Awal ALLBASE".into(),
            "allbase-monitor" => "Pemantau Sistem ALLBASE".into(),
            _ => {
                let mut chars = clean.chars();
                match chars.next() {
                    Some(first) => format!("{}{}", first.to_ascii_uppercase(), chars.as_str()),
                    None => "Aplikasi".into(),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_desktop_entry_preferring_indonesian_name_and_ignoring_actions() {
        let desktop = "\
[Desktop Entry]
Type=Application
Name=Web Browser
Name[id]=Peramban Web Firefox
Exec=env MOZ_ENABLE_WAYLAND=0 /usr/bin/firefox-esr %u

[Desktop Action new-window]
Name=New Window
Exec=/usr/bin/firefox-esr --new-window
";
        let parsed = parse_desktop_entry(desktop);
        assert_eq!(
            parsed,
            Some((
                "firefox-esr".to_string(),
                "Peramban Web Firefox".to_string()
            ))
        );
    }

    #[test]
    fn resolves_friendly_names_from_desktop_directory_and_fallbacks()
    -> Result<(), Box<dyn std::error::Error>> {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("allbase_deskmap_{stamp}"));
        std::fs::create_dir_all(&dir)?;

        std::fs::write(
            dir.join("catatan.desktop"),
            "[Desktop Entry]\nName=Catatan Harian\nExec=\"/opt/catatan/catatan-bin\" %F\n",
        )?;

        let resolver = DesktopNameResolver::load_from_dirs(std::slice::from_ref(&dir));
        assert_eq!(resolver.resolve("catatan-bin"), "Catatan Harian");
        assert_eq!(resolver.resolve("soffice.bin"), "LibreOffice");
        assert_eq!(resolver.resolve("thunar"), "File Saya");

        std::fs::remove_dir_all(&dir)?;
        Ok(())
    }
}
