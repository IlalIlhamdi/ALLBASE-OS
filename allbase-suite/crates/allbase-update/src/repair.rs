use allbase_core::error_translator::{FriendlyError, translate_error};
use allbase_core::polkit::{PKEXEC_PATH, SANDBOXED_PATH_ENV};
use tokio::process::Command;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepairStep {
    pub friendly_label: &'static str,
    pub program: &'static str,
    pub args: &'static [&'static str],
    pub privileged_env: bool,
}

/// 5 langkah Perbaikan Sistem Otomatis (argumen terpisah aman, tanpa `sh -c`).
pub const REPAIR_STEPS: &[RepairStep] = &[
    RepairStep {
        friendly_label: "Menata ulang pemasangan aplikasi yang sempat terhenti...",
        program: PKEXEC_PATH,
        args: &["/usr/bin/dpkg", "--configure", "-a"],
        privileged_env: true,
    },
    RepairStep {
        friendly_label: "Memperbaiki komponen pendukung aplikasi...",
        program: PKEXEC_PATH,
        args: &["/usr/bin/apt-get", "install", "-f", "-y"],
        privileged_env: true,
    },
    RepairStep {
        friendly_label: "Membersihkan sisa berkas unduhan lama...",
        program: PKEXEC_PATH,
        args: &["/usr/bin/apt-get", "autoclean"],
        privileged_env: true,
    },
    RepairStep {
        friendly_label: "Menyegarkan layanan suara komputer...",
        program: "/usr/bin/systemctl",
        args: &["--user", "restart", "pipewire", "wireplumber"],
        privileged_env: false,
    },
    RepairStep {
        friendly_label: "Menyegarkan sambungan jaringan & Wi-Fi...",
        program: PKEXEC_PATH,
        args: &["/usr/bin/systemctl", "restart", "NetworkManager"],
        privileged_env: true,
    },
];

/// Menjalankan satu langkah perbaikan secara asinkron dengan terjemahan `FriendlyError` bila gagal.
pub async fn run_repair_step_async(step: &RepairStep) -> Result<(), FriendlyError> {
    let mut cmd = Command::new(step.program);
    cmd.args(step.args);
    if step.privileged_env {
        cmd.env_clear()
            .env("PATH", SANDBOXED_PATH_ENV)
            .env("LC_ALL", "C")
            .env("DEBIAN_FRONTEND", "noninteractive");
    }

    let out = cmd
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
    use allbase_core::error_ux::find_forbidden_ui_jargon;

    #[test]
    fn repair_steps_are_jargon_free_and_never_invoke_shell() {
        assert_eq!(REPAIR_STEPS.len(), 5);
        for step in REPAIR_STEPS {
            assert_ne!(step.program, "sh");
            assert_ne!(step.program, "/bin/sh");
            assert!(!step.args.contains(&"-c"));
            assert!(
                find_forbidden_ui_jargon(step.friendly_label).is_empty(),
                "jargon in repair label: {}",
                step.friendly_label
            );
        }
    }
}
