#![forbid(unsafe_code)]

// ALLBASE OS Core Library (GPL-3.0-or-later)
// Modul inti bersama untuk profil perangkat keras, manajemen profil 1-klik,
// preflight, apt runner/parser, penerjemah galat ramah, rollback ledger, Polkit, dan path XDG.

pub mod apt_parser;
pub mod apt_runner;
pub mod catalog;
pub mod config;
pub mod error_translator;
pub mod error_ux;
pub mod hardware;
pub mod polkit;
pub mod preflight;
pub mod profiles;
pub mod rollback;
pub mod security;
pub mod system_paths;

pub use apt_parser::{AptProgressEvent, InstallStage, parse_apt_event, parse_apt_line};
pub use apt_runner::{
    AptRunnerError, AptStreamEvent, build_apt_install_args, build_apt_remove_args,
    build_apt_update_args, run_apt_remove_streaming, run_apt_update_and_install,
};
pub use catalog::{AppCatalog, CatalogApp, CatalogError};
pub use config::{
    UserPreferences, default_config_path, load_preferences_async, save_preferences_async,
};
pub use error_translator::{
    FriendlyError, translate_error, translate_preflight_disk_error,
    translate_preflight_offline_error,
};
pub use error_ux::{
    UiErrorMessage, find_forbidden_ui_jargon, map_io_error, map_package_error, map_security_error,
};
pub use hardware::{
    AESTHETIC_RAM_THRESHOLD_MIB, HardwareProfile, VisualMode, VisualModePreference,
    detect_hardware_profile, mode_description_id, mode_label_id, resolve_visual_mode,
};
pub use polkit::{
    PKG_HELPER_PATH, PKEXEC_PATH, PolkitAction, PrivilegedCommandSpec, build_privileged_command,
    check_polkit_bus_available,
};
pub use preflight::{
    DISK_SAFETY_MARGIN_MULTIPLIER, PreflightError, PreflightReport, available_disk_mb_for_path,
    check_network_connectivity, evaluate_disk_requirement, run_preflight_check,
};
pub use profiles::{
    AllowedService, PostInstallAction, ProfileError, ProfileSpec, VsCodeChannel, WebAppSpec,
    ZramAlgo, load_embedded_profiles, load_profiles_from_dir, parse_profile_toml,
    validate_package_token,
};
pub use rollback::{
    InstalledProfileRecord, InstalledProfilesLedger, RollbackError, RollbackPlan,
    build_rollback_plan, build_rollback_plan_from_path_async, diff_newly_installed,
    load_ledger_async, parse_dpkg_query_output, record_profile_install_async,
    remove_profile_from_ledger_async, save_ledger_atomic_async, snapshot_installed_packages_async,
};
pub use security::{
    SecurityError, check_removal_safety, is_protected_core_package, parse_apt_simulate_removals,
    validate_deb_architecture, validate_debian_package_name, validate_local_deb_file,
};
pub use system_paths::{
    SystemPathsError, applications_dir, clear_onboarding_done_async, config_dir, data_dir,
    installed_profiles_ledger_path, is_onboarding_done, mark_onboarding_done_async,
    onboarding_done_flag_path,
};
