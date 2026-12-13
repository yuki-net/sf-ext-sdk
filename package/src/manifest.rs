//! `extension.toml` の形と受理条件。
//!
//! id・version・path の規則は本体（`sf-host-extensions-entry`）の parser に揃える。
//! ここで通して本体が拒否すると、配布できても導入できない。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub const MANIFEST_NAME: &str = "extension.toml";
pub const SCHEMA: i64 = 1;
pub const MAX_MANIFEST_BYTES: u64 = 1024 * 1024;

const MAX_ID_BYTES: usize = 64;
const MAX_VERSION_BYTES: usize = 64;
const MAX_NAME_BYTES: usize = 128;
const MAX_DESCRIPTION_BYTES: usize = 1024;
const MAX_PATH_BYTES: usize = 255;
const RESERVED_IDS: [&str; 4] = ["catalog.json", "data", "installed", "snowfairy.core"];
const WINDOWS_DEVICE_NAMES: [&str; 22] = [
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
    "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub schema: i64,
    pub id: String,
    pub version: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// WebAssembly component の path。データ専用拡張は省略する。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry: Option<String>,
    /// `entry` と `localizations` 以外に同梱する任意の asset。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
    /// 契約名（`snowfairy.` を省略）と版。
    pub requires: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub localizations: Vec<Localization>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Localization {
    pub locale: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub path: String,
    /// 翻訳の適用先。省略時は本体。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
}

impl Manifest {
    pub fn parse(text: &str) -> Result<Self, String> {
        let manifest: Self = toml::from_str(text)
            .map_err(|error| format!("{MANIFEST_NAME} を読めない: {}", error.message()))?;
        manifest.validate()?;
        Ok(manifest)
    }

    /// 配布物に入る path（`extension.toml` 自身を除く）。宣言の順で、重複は許さない。
    pub fn declared_paths(&self) -> Vec<&str> {
        let mut paths: Vec<&str> = self.entry.as_deref().into_iter().collect();
        for localization in &self.localizations {
            // 同じ翻訳ファイルを複数の宣言から指すのは重複として扱わない。
            if !paths.contains(&localization.path.as_str()) {
                paths.push(&localization.path);
            }
        }
        paths.extend(self.files.iter().map(String::as_str));
        paths
    }

    fn validate(&self) -> Result<(), String> {
        if self.schema != SCHEMA {
            return Err(format!("schema は {SCHEMA} が必要: {}", self.schema));
        }
        if !valid_id(&self.id) {
            return Err(format!("id が使えない: {:?}", self.id));
        }
        if self.version.len() > MAX_VERSION_BYTES || !valid_semver(&self.version) {
            return Err(format!("version は X.Y.Z 形式が必要: {:?}", self.version));
        }
        check_text("name", &self.name, MAX_NAME_BYTES)?;
        if let Some(description) = &self.description {
            check_text("description", description, MAX_DESCRIPTION_BYTES)?;
        }
        if self.requires.is_empty() {
            return Err("requires が空".to_owned());
        }
        for (contract, version) in &self.requires {
            if !valid_contract(contract) {
                return Err(format!("requires の契約名が使えない: {contract:?}"));
            }
            if !valid_semver(version) {
                return Err(format!(
                    "requires.{contract} は X.Y.Z 形式が必要: {version:?}"
                ));
            }
        }
        for localization in &self.localizations {
            if !valid_locale(&localization.locale) {
                return Err(format!(
                    "localizations の locale が不正: {:?}",
                    localization.locale
                ));
            }
            if let Some(label) = &localization.label {
                check_text("localizations.label", label, MAX_NAME_BYTES)?;
            }
            if let Some(target) = &localization.target
                && !valid_id(target)
                && target != "snowfairy.core"
            {
                return Err(format!("localizations の target が不正: {target:?}"));
            }
        }
        let mut folded = vec![MANIFEST_NAME.to_owned()];
        for path in self.declared_paths() {
            if !valid_path(path) {
                return Err(format!("file path が不正: {path:?}"));
            }
            let lower = path.to_lowercase();
            if folded.contains(&lower) {
                return Err(format!("file path が重複している: {path:?}"));
            }
            folded.push(lower);
        }
        Ok(())
    }
}

fn valid_id(id: &str) -> bool {
    let stem = id.split('.').next().unwrap_or_default();
    !id.is_empty()
        && id.len() <= MAX_ID_BYTES
        && valid_contract_bytes(id)
        && !id.ends_with('.')
        && !id.starts_with(".staging-")
        && !RESERVED_IDS.contains(&id)
        && !WINDOWS_DEVICE_NAMES.contains(&stem)
}

fn valid_contract(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_ID_BYTES
        && valid_contract_bytes(name)
        && !name.starts_with('.')
        && !name.ends_with('.')
}

fn valid_contract_bytes(value: &str) -> bool {
    value
        .bytes()
        .all(|byte| matches!(byte, b'a'..=b'z' | b'0'..=b'9' | b'.' | b'-' | b'_'))
}

/// pre-release と build metadata を持たない正式な版。
fn valid_semver(version: &str) -> bool {
    let parts: Vec<&str> = version.split('.').collect();
    parts.len() == 3
        && parts.iter().all(|part| {
            part.parse::<u64>()
                .is_ok_and(|number| number.to_string() == *part)
        })
}

fn valid_locale(locale: &str) -> bool {
    !locale.is_empty()
        && locale.len() <= 35
        && locale
            .split('-')
            .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_alphanumeric()))
}

fn check_text(field: &str, value: &str, max: usize) -> Result<(), String> {
    if value.trim().is_empty() || value.len() > max || value.chars().any(char::is_control) {
        return Err(format!(
            "{field} は空でない 1 行の文字列（{max} byte 以下）が必要"
        ));
    }
    Ok(())
}

/// 展開先の外へ出る path や、Windows で別の名前に化ける path を拒否する。
pub fn valid_path(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= MAX_PATH_BYTES
        && !path.contains(['\\', ':'])
        && !path.chars().any(char::is_control)
        && path.split('/').all(|part| {
            !part.is_empty()
                && part != "."
                && part != ".."
                && !part.ends_with(['.', ' '])
                && !WINDOWS_DEVICE_NAMES.contains(
                    &part
                        .split('.')
                        .next()
                        .unwrap_or_default()
                        .to_lowercase()
                        .as_str(),
                )
        })
}
