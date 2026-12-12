//! The scenario manifest: named, replayable fixtures.
//!
//! A manifest lists fixtures relative to its own directory so a checkout can
//! replay every captured scenario by name, one process per scenario.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// The manifest schema this tool understands.
pub const SCENARIO_SCHEMA_VERSION: u32 = 1;

/// The on-disk manifest document.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScenarioManifest {
    pub schema_version: u32,
    pub scenarios: Vec<ScenarioEntry>,
}

/// One named fixture as written in the manifest.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScenarioEntry {
    pub name: String,
    pub fixture: PathBuf,
}

/// A validated scenario with its fixture path resolved against the manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scenario {
    pub name: String,
    pub fixture: PathBuf,
}

/// Read, validate, and resolve every scenario in a manifest.
pub fn load(path: &Path) -> Result<Vec<Scenario>, String> {
    let text =
        std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    let manifest: ScenarioManifest =
        serde_json::from_str(&text).map_err(|error| format!("{}: {error}", path.display()))?;
    let directory = path.parent().unwrap_or_else(|| Path::new("."));
    validate(path, &manifest, directory)
}

/// Resolve one scenario by name, or report the names the manifest defines.
pub fn resolve(path: &Path, name: &str) -> Result<PathBuf, String> {
    let scenarios = load(path)?;
    let names: Vec<String> = scenarios
        .iter()
        .map(|scenario| scenario.name.clone())
        .collect();
    scenarios
        .into_iter()
        .find(|scenario| scenario.name == name)
        .map(|scenario| scenario.fixture)
        .ok_or_else(|| {
            format!(
                "{}: no scenario named '{name}'; known scenarios: {}",
                path.display(),
                names.join(", ")
            )
        })
}

fn validate(
    path: &Path,
    manifest: &ScenarioManifest,
    directory: &Path,
) -> Result<Vec<Scenario>, String> {
    if manifest.schema_version != SCENARIO_SCHEMA_VERSION {
        return Err(format!(
            "{}: unsupported schemaVersion {}; expected {SCENARIO_SCHEMA_VERSION}",
            path.display(),
            manifest.schema_version
        ));
    }
    if manifest.scenarios.is_empty() {
        return Err(format!("{}: no scenarios", path.display()));
    }

    let mut names = BTreeSet::new();
    let mut scenarios = Vec::with_capacity(manifest.scenarios.len());
    for entry in &manifest.scenarios {
        if entry.name.trim().is_empty() {
            return Err(format!("{}: a scenario has an empty name", path.display()));
        }
        if !names.insert(entry.name.as_str()) {
            return Err(format!(
                "{}: duplicate scenario name '{}'",
                path.display(),
                entry.name
            ));
        }
        if entry.fixture.as_os_str().is_empty() {
            return Err(format!(
                "{}: scenario '{}' has an empty fixture",
                path.display(),
                entry.name
            ));
        }
        let fixture = if entry.fixture.is_absolute() {
            entry.fixture.clone()
        } else {
            directory.join(&entry.fixture)
        };
        if !fixture.is_file() {
            return Err(format!(
                "{}: scenario '{}' fixture {} does not exist",
                path.display(),
                entry.name,
                fixture.display()
            ));
        }
        scenarios.push(Scenario {
            name: entry.name.clone(),
            fixture,
        });
    }
    Ok(scenarios)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let directory = std::env::temp_dir().join(format!(
            "flex-odbc-client-simulator-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&directory);
        std::fs::create_dir_all(&directory).expect("create temp dir");
        directory
    }

    fn write_manifest(directory: &Path, text: &str) -> PathBuf {
        let path = directory.join("scenarios.json");
        std::fs::write(&path, text).expect("write manifest");
        path
    }

    fn touch(directory: &Path, name: &str) -> PathBuf {
        let path = directory.join(name);
        std::fs::write(&path, "{}").expect("write fixture");
        path
    }

    #[test]
    fn multiple_entries_resolve_relative_to_the_manifest() {
        let directory = temp_dir("multi");
        touch(&directory, "first.json");
        touch(&directory, "separate.json");
        let manifest = write_manifest(
            &directory,
            r#"{"schemaVersion": 1, "scenarios": [
                {"name": "first", "fixture": "first.json"},
                {"name": "second", "fixture": "separate.json"}
            ]}"#,
        );
        let scenarios = load(&manifest).expect("manifest loads");
        assert_eq!(scenarios.len(), 2);
        assert_eq!(scenarios[0].name, "first");
        assert_eq!(scenarios[0].fixture, directory.join("first.json"));
        assert_eq!(scenarios[1].fixture, directory.join("separate.json"));
        assert_eq!(
            resolve(&manifest, "second").expect("named scenario"),
            directory.join("separate.json")
        );
    }

    #[test]
    fn a_missing_fixture_names_the_manifest_and_entry() {
        let directory = temp_dir("missing");
        let manifest = write_manifest(
            &directory,
            r#"{"schemaVersion": 1, "scenarios": [
                {"name": "gone", "fixture": "gone.json"}
            ]}"#,
        );
        let error = load(&manifest).expect_err("missing fixture should fail");
        assert!(error.contains("scenarios.json"), "{error}");
        assert!(error.contains("gone"), "{error}");
        assert!(error.contains("does not exist"), "{error}");
    }

    #[test]
    fn duplicate_names_are_rejected() {
        let directory = temp_dir("duplicate");
        touch(&directory, "first.json");
        let manifest = write_manifest(
            &directory,
            r#"{"schemaVersion": 1, "scenarios": [
                {"name": "same", "fixture": "first.json"},
                {"name": "same", "fixture": "first.json"}
            ]}"#,
        );
        let error = load(&manifest).expect_err("duplicate name should fail");
        assert!(error.contains("duplicate scenario name"), "{error}");
    }

    #[test]
    fn unsupported_schema_and_empty_manifests_are_rejected() {
        let directory = temp_dir("schema");
        let manifest = write_manifest(
            &directory,
            r#"{"schemaVersion": 2, "scenarios": [
                {"name": "one", "fixture": "one.json"}
            ]}"#,
        );
        let error = load(&manifest).expect_err("wrong schema should fail");
        assert!(error.contains("schemaVersion"), "{error}");

        let manifest = write_manifest(&directory, r#"{"schemaVersion": 1, "scenarios": []}"#);
        let error = load(&manifest).expect_err("empty manifest should fail");
        assert!(error.contains("no scenarios"), "{error}");
    }

    #[test]
    fn unknown_names_list_the_known_scenarios() {
        let directory = temp_dir("unknown");
        touch(&directory, "first.json");
        let manifest = write_manifest(
            &directory,
            r#"{"schemaVersion": 1, "scenarios": [
                {"name": "first", "fixture": "first.json"}
            ]}"#,
        );
        let error = resolve(&manifest, "second").expect_err("unknown scenario");
        assert!(error.contains("no scenario named 'second'"), "{error}");
        assert!(error.contains("first"), "{error}");
    }

    #[test]
    fn the_checked_in_manifest_lists_the_import_scenario() {
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("test-data")
            .join("power-bi")
            .join("scenarios.json");
        let scenarios = load(&manifest).expect("checked-in manifest loads");
        let import = scenarios
            .iter()
            .find(|scenario| scenario.name == "power-bi-import")
            .expect("power-bi-import scenario");
        assert!(import.fixture.is_file(), "{}", import.fixture.display());
        assert!(
            import.fixture.ends_with(
                Path::new("test-data")
                    .join("power-bi")
                    .join("import")
                    .join("power-bi-import.json")
            )
        );
    }
}
