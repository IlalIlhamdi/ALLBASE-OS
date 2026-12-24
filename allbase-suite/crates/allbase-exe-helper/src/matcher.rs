/// Estimasi unduhan opsional untuk dukungan aplikasi Windows (`wine` + dependensi).
pub const WINE_ESTIMATE_DOWNLOAD_MB: u64 = 450;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExeAlternative {
    pub app_title: &'static str,
    pub explanation: &'static str,
    pub primary_button_label: &'static str,
    pub launch_program: &'static str,
    pub launch_args: &'static [&'static str],
    pub web_fallback_url: Option<&'static str>,
}

/// Mendeteksi nama berkas `.exe` umum dan menyarankan alternatif native/web bawaan ALLBASE OS.
#[must_use]
pub fn detect_exe_alternative(file_name: &str) -> ExeAlternative {
    let lower = file_name.to_ascii_lowercase();

    if lower.contains("excel") {
        return ExeAlternative {
            app_title: "LibreOffice Calc / Google Sheets",
            explanation: "ALLBASE OS sudah memiliki pengolah angka dan tabel LibreOffice Calc yang membuka berkas Excel secara langsung tanpa perlu memasang apa pun.",
            primary_button_label: "Buka LibreOffice Calc",
            launch_program: "libreoffice",
            launch_args: &["--calc"],
            web_fallback_url: Some("https://sheets.google.com"),
        };
    }

    if lower.contains("powerpoint") || lower.contains("powerpnt") {
        return ExeAlternative {
            app_title: "LibreOffice Impress / Google Slides",
            explanation: "Anda dapat langsung membuka dan menyunting berkas presentasi PowerPoint menggunakan LibreOffice Impress yang sudah terpasang.",
            primary_button_label: "Buka LibreOffice Impress",
            launch_program: "libreoffice",
            launch_args: &["--impress"],
            web_fallback_url: Some("https://slides.google.com"),
        };
    }

    if lower.contains("word") || lower.contains("winword") || lower.contains("office") {
        return ExeAlternative {
            app_title: "LibreOffice Writer / Google Docs",
            explanation: "ALLBASE OS sudah dilengkapi LibreOffice Writer yang kompatibel penuh dengan dokumen Word dan siap langsung dipakai.",
            primary_button_label: "Buka LibreOffice Writer",
            launch_program: "libreoffice",
            launch_args: &["--writer"],
            web_fallback_url: Some("https://docs.google.com"),
        };
    }

    if lower.contains("notepad++") || lower.contains("npp") || lower.contains("notepad") {
        return ExeAlternative {
            app_title: "Editor Teks Bawaan",
            explanation: "Untuk mencatat atau menyunting berkas teks dan kode ringan, Anda dapat langsung menggunakan Editor Teks bawaan yang jauh lebih cepat.",
            primary_button_label: "Buka Editor Teks",
            launch_program: "mousepad",
            launch_args: &[],
            web_fallback_url: None,
        };
    }

    if lower.contains("winrar") || lower.contains("7z") || lower.contains("winzip") {
        return ExeAlternative {
            app_title: "Pengelola Arsip (File Roller)",
            explanation: "Berkas ZIP, RAR, dan 7z sudah dapat dibuka serta diekstrak langsung dari File Saya tanpa perlu memasang WinRAR.",
            primary_button_label: "Buka Pengelola Arsip",
            launch_program: "file-roller",
            launch_args: &[],
            web_fallback_url: None,
        };
    }

    if lower.contains("vlc")
        || lower.contains("kmplayer")
        || lower.contains("potplayer")
        || lower.contains("mpc")
    {
        return ExeAlternative {
            app_title: "Pemutar Media Celluloid",
            explanation: "ALLBASE OS sudah menyertakan pemutar video dan musik Celluloid yang ringan serta mendukung hampir semua format media.",
            primary_button_label: "Buka Celluloid",
            launch_program: "celluloid",
            launch_args: &[],
            web_fallback_url: None,
        };
    }

    if lower.contains("chrome")
        || lower.contains("edge")
        || lower.contains("opera")
        || lower.contains("brave")
    {
        return ExeAlternative {
            app_title: "Peramban Web Firefox",
            explanation: "Peramban web Firefox dengan perlindungan iklan bawaan sudah siap digunakan dan lebih hemat memori di komputer Anda.",
            primary_button_label: "Buka Firefox",
            launch_program: "firefox-esr",
            launch_args: &[],
            web_fallback_url: None,
        };
    }

    if lower.contains("acrobat") || lower.contains("foxit") || lower.contains("pdf") {
        return ExeAlternative {
            app_title: "Pembaca PDF Atril",
            explanation: "Dokumen PDF dapat langsung dibuka cepat dan ringan dengan pembaca PDF Atril bawaan ALLBASE OS.",
            primary_button_label: "Buka Pembaca PDF",
            launch_program: "atril",
            launch_args: &[],
            web_fallback_url: None,
        };
    }

    ExeAlternative {
        app_title: "Katalog Aplikasi Resmi ALLBASE OS",
        explanation: "Berkas ini dibuat khusus untuk Windows. Sebagian besar aplikasi populer memiliki versi resmi atau alternatif ringan yang lebih lancar di ALLBASE OS.",
        primary_button_label: "Cari Aplikasi Serupa",
        launch_program: "allbase-installer",
        launch_args: &[],
        web_fallback_url: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use allbase_core::error_ux::find_forbidden_ui_jargon;

    #[test]
    fn matches_common_windows_installers_to_native_alternatives() {
        assert_eq!(
            detect_exe_alternative("MicrosoftExcelSetup.exe").launch_program,
            "libreoffice"
        );
        assert_eq!(
            detect_exe_alternative("Word2021.exe").launch_args,
            &["--writer"]
        );
        assert_eq!(
            detect_exe_alternative("PowerPointViewer.exe").launch_args,
            &["--impress"]
        );
        assert_eq!(
            detect_exe_alternative("npp.8.7.Installer.x64.exe").launch_program,
            "mousepad"
        );
        assert_eq!(
            detect_exe_alternative("winrar-x64-701.exe").launch_program,
            "file-roller"
        );
        assert_eq!(
            detect_exe_alternative("vlc-3.0.21-win64.exe").launch_program,
            "celluloid"
        );
        assert_eq!(
            detect_exe_alternative("ChromeSetup.exe").launch_program,
            "firefox-esr"
        );
        assert_eq!(
            detect_exe_alternative("UnknownApp.exe").launch_program,
            "allbase-installer"
        );
    }

    #[test]
    fn all_exe_suggestions_are_free_of_forbidden_linux_jargon() {
        for sample in [
            "excel.exe",
            "word.exe",
            "powerpoint.exe",
            "notepad++.exe",
            "winrar.exe",
            "vlc.exe",
            "chrome.exe",
            "acrobat.exe",
            "random.exe",
        ] {
            let alt = detect_exe_alternative(sample);
            assert!(find_forbidden_ui_jargon(alt.app_title).is_empty());
            assert!(find_forbidden_ui_jargon(alt.explanation).is_empty());
            assert!(find_forbidden_ui_jargon(alt.primary_button_label).is_empty());
        }
    }
}
