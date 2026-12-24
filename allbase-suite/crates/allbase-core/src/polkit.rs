use tokio::process::Command;

use crate::security::{SecurityError, check_removal_safety, validate_debian_package_name};

pub const PKEXEC_PATH: &str = "/usr/bin/pkexec";
pub const PKG_HELPER_PATH: &str = "/usr/libexec/allbase/allbase-pkg-helper";
pub const SANDBOXED_PATH_ENV: &str = "/usr/sbin:/usr/bin:/sbin:/bin";

/// Daftar aksi Polkit granular sesuai `/usr/share/polkit-1/actions/org.allbase.os.policy`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PolkitAction {
    PackageInstall,
    PackageRemove,
    SystemUpdate,
    FirewallToggle,
    PerformanceMode,
}

impl PolkitAction {
    #[must_use]
    pub const fn action_id(self) -> &'static str {
        match self {
            Self::PackageInstall => "org.allbase.os.package-install",
            Self::PackageRemove => "org.allbase.os.package-remove",
            Self::SystemUpdate => "org.allbase.os.system-update",
            Self::FirewallToggle => "org.allbase.os.firewall-toggle",
            Self::PerformanceMode => "org.allbase.os.performance-mode",
        }
    }

    #[must_use]
    pub const fn helper_subcommand(self) -> &'static str {
        match self {
            Self::PackageInstall => "install",
            Self::PackageRemove => "remove",
            Self::SystemUpdate => "system-update",
            Self::FirewallToggle => "firewall",
            Self::PerformanceMode => "performance-mode",
        }
    }
}

/// Spesifikasi perintah terverifikasi dengan argumen terpisah (anti command injection).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrivilegedCommandSpec {
    pub program: String,
    pub args: Vec<String>,
    pub env: Vec<(&'static str, &'static str)>,
}

impl PrivilegedCommandSpec {
    /// Mengonversi spesifikasi menjadi `tokio::process::Command` dengan environment bersih.
    #[must_use]
    pub fn to_tokio_command(&self) -> Command {
        let mut cmd = Command::new(&self.program);
        cmd.args(&self.args).env_clear();
        for (key, value) in &self.env {
            cmd.env(key, value);
        }
        cmd
    }
}

/// Menyusun perintah `pkexec` menuju helper `/usr/libexec/allbase/allbase-pkg-helper`
/// dengan argumen terpisah, separator `--`, dan validasi input ketat.
pub fn build_privileged_command(
    action: PolkitAction,
    target: Option<&str>,
) -> Result<PrivilegedCommandSpec, SecurityError> {
    let mut args = vec![
        PKG_HELPER_PATH.to_string(),
        action.helper_subcommand().to_string(),
    ];

    match action {
        PolkitAction::PackageInstall => {
            let pkg = target.ok_or(SecurityError::InvalidPackageName)?;
            validate_debian_package_name(pkg)?;
            args.push("--".to_string());
            args.push(pkg.to_string());
        }
        PolkitAction::PackageRemove => {
            let pkg = target.ok_or(SecurityError::InvalidPackageName)?;
            check_removal_safety(pkg, &[])?;
            args.push("--".to_string());
            args.push(pkg.to_string());
        }
        PolkitAction::SystemUpdate => {
            if target.is_some() {
                return Err(SecurityError::InvalidActionArgument);
            }
        }
        PolkitAction::FirewallToggle => match target {
            Some("enable" | "disable") => {
                if let Some(mode) = target {
                    args.push("--".to_string());
                    args.push(mode.to_string());
                }
            }
            _ => return Err(SecurityError::InvalidActionArgument),
        },
        PolkitAction::PerformanceMode => match target {
            Some("aesthetic" | "performance") => {
                if let Some(mode) = target {
                    args.push("--".to_string());
                    args.push(mode.to_string());
                }
            }
            _ => return Err(SecurityError::InvalidActionArgument),
        },
    }

    Ok(PrivilegedCommandSpec {
        program: PKEXEC_PATH.to_string(),
        args,
        env: vec![
            ("PATH", SANDBOXED_PATH_ENV),
            ("LANG", "C.UTF-8"),
            ("DEBIAN_FRONTEND", "noninteractive"),
        ],
    })
}

/// Memeriksa ketersediaan layanan D-Bus Polkit secara asinkron melalui `zbus`.
/// Pada host non-Linux (mis. pengembangan di Windows), fungsi mengembalikan `false` tanpa panic.
#[cfg(target_os = "linux")]
pub async fn check_polkit_bus_available() -> bool {
    let Ok(connection) = zbus::Connection::system().await else {
        return false;
    };

    zbus::Proxy::new(
        &connection,
        "org.freedesktop.PolicyKit1",
        "/org/freedesktop/PolicyKit1/Authority",
        "org.freedesktop.PolicyKit1.Authority",
    )
    .await
    .is_ok()
}

/// Fallback aman pada platform non-Linux (Windows/macOS saat pengembangan lokal).
#[cfg(not(target_os = "linux"))]
pub async fn check_polkit_bus_available() -> bool {
    // Memastikan crate `zbus` terhubung ke tipe standar walau D-Bus sistem hanya aktif di Linux.
    let _bus_name = zbus::names::WellKnownName::try_from("org.freedesktop.PolicyKit1");
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_safe_separated_install_command() -> Result<(), SecurityError> {
        let spec = build_privileged_command(PolkitAction::PackageInstall, Some("gimp"))?;
        assert_eq!(spec.program, PKEXEC_PATH);
        assert_eq!(
            spec.args,
            vec![
                PKG_HELPER_PATH.to_string(),
                "install".to_string(),
                "--".to_string(),
                "gimp".to_string(),
            ]
        );
        assert!(spec.env.iter().any(|(k, _)| *k == "DEBIAN_FRONTEND"));
        Ok(())
    }

    #[test]
    fn rejects_shell_injection_and_protected_removal() {
        assert_eq!(
            build_privileged_command(PolkitAction::PackageInstall, Some("gimp; id")),
            Err(SecurityError::InvalidPackageName)
        );
        assert!(matches!(
            build_privileged_command(PolkitAction::PackageRemove, Some("zram-tools")),
            Err(SecurityError::ProtectedCorePackage { .. })
        ));
        assert_eq!(
            build_privileged_command(PolkitAction::FirewallToggle, Some("flush")),
            Err(SecurityError::InvalidActionArgument)
        );
    }

    #[test]
    fn polkit_policy_file_declares_all_actions_without_linux_jargon_in_indonesian_messages()
    -> Result<(), Box<dyn std::error::Error>> {
        let policy_path =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../polkit/org.allbase.os.policy");
        let xml = std::fs::read_to_string(&policy_path)?;

        for action in [
            PolkitAction::PackageInstall,
            PolkitAction::PackageRemove,
            PolkitAction::SystemUpdate,
            PolkitAction::FirewallToggle,
            PolkitAction::PerformanceMode,
        ] {
            assert!(
                xml.contains(action.action_id()),
                "missing action ID in policy file: {}",
                action.action_id()
            );
        }

        for line in xml.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("<message xml:lang=\"id\">")
                && let Some(msg) = rest.strip_suffix("</message>")
            {
                let jargon = crate::error_ux::find_forbidden_ui_jargon(msg);
                assert!(
                    jargon.is_empty(),
                    "jargon {jargon:?} found in Polkit Indonesian message: {msg}"
                );
            }
        }

        Ok(())
    }

    #[test]
    fn deployed_id_my_allbase_policy_has_unique_exec_paths_and_zero_jargon()
    -> Result<(), Box<dyn std::error::Error>> {
        let policy_path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../polkit/id.my.allbase.policy");
        let xml = std::fs::read_to_string(&policy_path)?;

        let mut seen_paths = std::collections::HashSet::new();
        for line in xml.lines() {
            let trimmed = line.trim();
            if let Some(rest) =
                trimmed.strip_prefix("<annotate key=\"org.freedesktop.policykit.exec.path\">")
                && let Some(exec_path) = rest.strip_suffix("</annotate>")
            {
                assert!(
                    exec_path.starts_with('/'),
                    "exec.path must be absolute: {exec_path}"
                );
                assert!(
                    seen_paths.insert(exec_path.to_string()),
                    "duplicate org.freedesktop.policykit.exec.path in id.my.allbase.policy: {exec_path}"
                );
            }
            if let Some(rest) = trimmed.strip_prefix("<message xml:lang=\"id\">")
                && let Some(msg) = rest.strip_suffix("</message>")
            {
                let jargon = crate::error_ux::find_forbidden_ui_jargon(msg);
                assert!(
                    jargon.is_empty(),
                    "jargon {jargon:?} found in id.my.allbase.policy message: {msg}"
                );
            }
        }
        assert!(
            seen_paths.len() >= 4,
            "expected at least 4 unique Polkit exec.path entries"
        );
        Ok(())
    }
}
