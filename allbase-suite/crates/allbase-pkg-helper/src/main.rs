#![forbid(unsafe_code)]

// ALLBASE OS Privileged Helper (`allbase-pkg-helper`) — GPL-3.0-only
// Dipasang pada `/usr/libexec/allbase/allbase-pkg-helper` (root:root, 0755)
// dan dipanggil secara granular melalui `pkexec` sesuai `org.allbase.os.policy`.

use std::process::ExitCode;

use allbase_core::security::{
    SecurityError, check_removal_safety, parse_apt_simulate_removals, validate_debian_package_name,
};

#[cfg(target_os = "linux")]
use tokio::process::Command;

#[cfg(target_os = "linux")]
const SANDBOXED_PATH: &str = "/usr/sbin:/usr/bin:/sbin:/bin";

#[derive(Debug, Clone, PartialEq, Eq)]
enum HelperCommand {
    Install(String),
    Remove(String),
    SystemUpdate,
    Firewall(FirewallState),
    PerformanceMode(PerformanceProfile),
    Help,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FirewallState {
    Enable,
    Disable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PerformanceProfile {
    Aesthetic,
    Performance,
}

fn parse_args(args: &[String]) -> Result<HelperCommand, SecurityError> {
    let Some(subcommand) = args.first().map(String::as_str) else {
        return Ok(HelperCommand::Help);
    };

    match subcommand {
        "-h" | "--help" => Ok(HelperCommand::Help),
        "install" => {
            let pkg = require_double_dash_target(args)?;
            validate_debian_package_name(pkg)?;
            Ok(HelperCommand::Install(pkg.to_string()))
        }
        "remove" => {
            let pkg = require_double_dash_target(args)?;
            check_removal_safety(pkg, &[])?;
            Ok(HelperCommand::Remove(pkg.to_string()))
        }
        "system-update" => {
            if args.len() != 1 {
                return Err(SecurityError::InvalidActionArgument);
            }
            Ok(HelperCommand::SystemUpdate)
        }
        "firewall" => {
            let mode = require_double_dash_target(args)?;
            match mode {
                "enable" => Ok(HelperCommand::Firewall(FirewallState::Enable)),
                "disable" => Ok(HelperCommand::Firewall(FirewallState::Disable)),
                _ => Err(SecurityError::InvalidActionArgument),
            }
        }
        "performance-mode" => {
            let mode = require_double_dash_target(args)?;
            match mode {
                "aesthetic" => Ok(HelperCommand::PerformanceMode(
                    PerformanceProfile::Aesthetic,
                )),
                "performance" => Ok(HelperCommand::PerformanceMode(
                    PerformanceProfile::Performance,
                )),
                _ => Err(SecurityError::InvalidActionArgument),
            }
        }
        _ => Err(SecurityError::InvalidActionArgument),
    }
}

fn require_double_dash_target(args: &[String]) -> Result<&str, SecurityError> {
    if args.len() != 3 || args[1] != "--" {
        return Err(SecurityError::InvalidActionArgument);
    }
    Ok(args[2].as_str())
}

#[cfg(target_os = "linux")]
fn sanitized_command(program: &str) -> Command {
    let mut cmd = Command::new(program);
    cmd.env_clear()
        .env("PATH", SANDBOXED_PATH)
        .env("LANG", "C.UTF-8")
        .env("DEBIAN_FRONTEND", "noninteractive");
    cmd
}

#[cfg(target_os = "linux")]
async fn execute(cmd: HelperCommand) -> Result<(), String> {
    match cmd {
        HelperCommand::Help => {
            print_usage();
            Ok(())
        }
        HelperCommand::Install(pkg) => {
            let status = sanitized_command("/usr/bin/apt-get")
                .args(["install", "-y", "--no-install-recommends", "--", &pkg])
                .status()
                .await
                .map_err(|e| format!("failed to launch installer: {e}"))?;
            if status.success() {
                Ok(())
            } else {
                Err(format!("install failed with status {:?}", status.code()))
            }
        }
        HelperCommand::Remove(pkg) => {
            // Defense in depth: simulasi penghapusan untuk mendeteksi cascade paket inti.
            let sim = sanitized_command("/usr/bin/apt-get")
                .args(["--simulate", "remove", "--", &pkg])
                .output()
                .await
                .map_err(|e| format!("failed to simulate removal: {e}"))?;

            if !sim.status.success() {
                return Err("removal simulation failed".into());
            }

            let stdout = String::from_utf8_lossy(&sim.stdout);
            let removals = parse_apt_simulate_removals(&stdout);
            check_removal_safety(&pkg, &removals)
                .map_err(|_| "blocked: protected core package would be removed".to_string())?;

            let status = sanitized_command("/usr/bin/apt-get")
                .args(["remove", "-y", "--", &pkg])
                .status()
                .await
                .map_err(|e| format!("failed to launch removal: {e}"))?;

            if status.success() {
                Ok(())
            } else {
                Err(format!("remove failed with status {:?}", status.code()))
            }
        }
        HelperCommand::SystemUpdate => {
            let update_status = sanitized_command("/usr/bin/apt-get")
                .arg("update")
                .status()
                .await
                .map_err(|e| format!("failed to refresh catalog: {e}"))?;
            if !update_status.success() {
                return Err("catalog refresh failed".into());
            }

            let upgrade_status = sanitized_command("/usr/bin/apt-get")
                .args(["upgrade", "-y"])
                .status()
                .await
                .map_err(|e| format!("failed to apply updates: {e}"))?;
            if upgrade_status.success() {
                Ok(())
            } else {
                Err("system upgrade failed".into())
            }
        }
        HelperCommand::Firewall(state) => {
            let args: &[&str] = match state {
                FirewallState::Enable => &["--force", "enable"],
                FirewallState::Disable => &["disable"],
            };
            let status = sanitized_command("/usr/sbin/ufw")
                .args(args)
                .status()
                .await
                .map_err(|e| format!("failed to toggle firewall: {e}"))?;
            if status.success() {
                Ok(())
            } else {
                Err("firewall toggle failed".into())
            }
        }
        HelperCommand::PerformanceMode(profile) => {
            let label = match profile {
                PerformanceProfile::Aesthetic => "aesthetic",
                PerformanceProfile::Performance => "performance",
            };
            println!("profile={label}");
            Ok(())
        }
    }
}

#[cfg(not(target_os = "linux"))]
async fn execute(cmd: HelperCommand) -> Result<(), String> {
    match cmd {
        HelperCommand::Help => {
            print_usage();
            Ok(())
        }
        HelperCommand::Install(pkg) => {
            Err(format!("privileged package install for '{pkg}' requires ALLBASE OS Linux"))
        }
        HelperCommand::Remove(pkg) => {
            // Memastikan parser simulasi tetap digunakan lintas platform tanpa warning dead_code.
            let _ = parse_apt_simulate_removals("");
            Err(format!("privileged package removal for '{pkg}' requires ALLBASE OS Linux"))
        }
        HelperCommand::SystemUpdate => {
            Err("privileged system update requires ALLBASE OS Linux".into())
        }
        HelperCommand::Firewall(_) => {
            Err("privileged firewall toggle requires ALLBASE OS Linux".into())
        }
        HelperCommand::PerformanceMode(profile) => {
            let label = match profile {
                PerformanceProfile::Aesthetic => "aesthetic",
                PerformanceProfile::Performance => "performance",
            };
            println!("profile={label}");
            Ok(())
        }
    }
}

fn print_usage() {
    println!(
        "allbase-pkg-helper — internal privileged helper\n\
         Usage:\n\
         \tallbase-pkg-helper install -- <package>\n\
         \tallbase-pkg-helper remove -- <package>\n\
         \tallbase-pkg-helper system-update\n\
         \tallbase-pkg-helper firewall -- <enable|disable>\n\
         \tallbase-pkg-helper performance-mode -- <aesthetic|performance>"
    );
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let parsed = match parse_args(&args) {
        Ok(cmd) => cmd,
        Err(err) => {
            let ui_err = allbase_core::map_security_error(&err);
            eprintln!("{}: {}", ui_err.title, ui_err.description);
            return ExitCode::from(2);
        }
    };

    match execute(parsed).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("{msg}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vec_str(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn parses_valid_helper_commands() {
        assert_eq!(
            parse_args(&vec_str(&["install", "--", "gimp"])),
            Ok(HelperCommand::Install("gimp".into()))
        );
        assert_eq!(
            parse_args(&vec_str(&["remove", "--", "inkscape"])),
            Ok(HelperCommand::Remove("inkscape".into()))
        );
        assert_eq!(
            parse_args(&vec_str(&["system-update"])),
            Ok(HelperCommand::SystemUpdate)
        );
        assert_eq!(
            parse_args(&vec_str(&["firewall", "--", "enable"])),
            Ok(HelperCommand::Firewall(FirewallState::Enable))
        );
        assert_eq!(
            parse_args(&vec_str(&["performance-mode", "--", "performance"])),
            Ok(HelperCommand::PerformanceMode(
                PerformanceProfile::Performance
            ))
        );
    }

    #[test]
    fn rejects_missing_separator_injection_and_core_package_removal() {
        assert_eq!(
            parse_args(&vec_str(&["install", "gimp"])),
            Err(SecurityError::InvalidActionArgument)
        );
        assert_eq!(
            parse_args(&vec_str(&["install", "--", "gimp; sh"])),
            Err(SecurityError::InvalidPackageName)
        );
        assert!(matches!(
            parse_args(&vec_str(&["remove", "--", "xfce4-whiskermenu-plugin"])),
            Err(SecurityError::ProtectedCorePackage { .. })
        ));
        assert!(matches!(
            parse_args(&vec_str(&["remove", "--", "linux-image-6.12-amd64"])),
            Err(SecurityError::ProtectedCorePackage { .. })
        ));
    }
}
