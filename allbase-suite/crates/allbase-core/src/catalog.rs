use std::collections::HashSet;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::security::validate_debian_package_name;

/// Paket yang secara eksplisit dilarang masuk katalog resmi ALLBASE Lite v1.0 sesuai `AGENTS.md`.
const FORBIDDEN_CATALOG_PACKAGES: &[&str] = &["abiword", "gnumeric", "mpv"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppCatalog {
    pub schema_version: u32,
    pub edition: String,
    pub apps: Vec<CatalogApp>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CatalogApp {
    pub id: String,
    pub name: String,
    pub package_name: String,
    pub category: String,
    pub summary: String,
    pub preinstalled: bool,
    pub removable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CatalogError {
    ReadFailed(std::io::ErrorKind),
    ParseFailed(String),
    UnsupportedSchemaVersion(u32),
    InvalidPackageEntry(String),
    ForbiddenPackageEntry(String),
    DuplicateEntry(String),
}

impl AppCatalog {
    /// Mencari aplikasi pada allowlist katalog resmi berdasarkan nama paket Debian.
    #[must_use]
    pub fn find_by_package(&self, package_name: &str) -> Option<&CatalogApp> {
        self.apps
            .iter()
            .find(|app| app.package_name == package_name)
    }

    /// Mengembalikan aplikasi yang belum terpasang secara bawaan (siap dipasang dari katalog).
    #[must_use]
    pub fn optional_apps(&self) -> Vec<&CatalogApp> {
        self.apps.iter().filter(|app| !app.preinstalled).collect()
    }
}

/// Mem-parse dan memvalidasi isi TOML katalog aplikasi resmi secara ketat.
pub fn parse_catalog_toml(content: &str) -> Result<AppCatalog, CatalogError> {
    let catalog: AppCatalog =
        toml::from_str(content).map_err(|e| CatalogError::ParseFailed(e.to_string()))?;

    if catalog.schema_version != 1 {
        return Err(CatalogError::UnsupportedSchemaVersion(
            catalog.schema_version,
        ));
    }

    let mut seen_ids = HashSet::new();
    let mut seen_pkgs = HashSet::new();

    for app in &catalog.apps {
        validate_debian_package_name(&app.package_name)
            .map_err(|_| CatalogError::InvalidPackageEntry(app.package_name.clone()))?;

        if FORBIDDEN_CATALOG_PACKAGES.contains(&app.package_name.as_str()) {
            return Err(CatalogError::ForbiddenPackageEntry(
                app.package_name.clone(),
            ));
        }

        if !seen_ids.insert(app.id.as_str()) {
            return Err(CatalogError::DuplicateEntry(app.id.clone()));
        }

        if !seen_pkgs.insert(app.package_name.as_str()) {
            return Err(CatalogError::DuplicateEntry(app.package_name.clone()));
        }
    }

    Ok(catalog)
}

/// Memuat katalog aplikasi secara asinkron (non-blocking) melalui runtime Tokio.
pub async fn load_catalog_async(path: &Path) -> Result<AppCatalog, CatalogError> {
    let content = tokio::fs::read_to_string(path)
        .await
        .map_err(|e| CatalogError::ReadFailed(e.kind()))?;
    parse_catalog_toml(&content)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error_ux::find_forbidden_ui_jargon;

    #[test]
    fn official_workspace_catalog_parses_and_has_no_ui_jargon() -> Result<(), Box<dyn std::error::Error>> {
        let catalog_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/catalog.toml");
        let raw = std::fs::read_to_string(&catalog_path)?;
        let catalog = parse_catalog_toml(&raw).map_err(|e| format!("{e:?}"))?;

        assert_eq!(catalog.schema_version, 1);
        assert!(catalog.find_by_package("firefox-esr").is_some());
        assert!(catalog.find_by_package("libreoffice-writer").is_some());
        assert!(catalog.find_by_package("celluloid").is_some());
        assert!(catalog.find_by_package("atril").is_some());
        assert!(catalog.find_by_package("abiword").is_none());

        for app in &catalog.apps {
            assert!(
                find_forbidden_ui_jargon(&app.name).is_empty(),
                "jargon in app name: {}",
                app.name
            );
            assert!(
                find_forbidden_ui_jargon(&app.summary).is_empty(),
                "jargon in app summary: {}",
                app.summary
            );
            assert!(
                find_forbidden_ui_jargon(&app.category).is_empty(),
                "jargon in app category: {}",
                app.category
            );
        }

        Ok(())
    }

    #[test]
    fn rejects_forbidden_packages_in_catalog() {
        let bad_toml = r#"
schema_version = 1
edition = "ALLBASE Lite v1.0"

[[apps]]
id = "abiword"
name = "AbiWord"
package_name = "abiword"
category = "Perkantoran"
summary = "Pengolah dokumen."
preinstalled = false
removable = true
"#;

        assert_eq!(
            parse_catalog_toml(bad_toml),
            Err(CatalogError::ForbiddenPackageEntry("abiword".into()))
        );
    }
}
