//! `extension.toml` の形と受理条件。
//!
//! 作者が書く source の manifest と、`.sfext` に入る package の manifest は別物である。
//! source は同梱する file を列挙せず、package は `path` と `sha256` を持つ。
//! id・version・path・版の条件の規則は本体（`sf-host-extensions-entry`）の parser に揃える。

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub const MANIFEST_NAME: &str = "extension.toml";
/// package の manifest の schema。source には書かない。
pub const SCHEMA: i64 = 3;
pub const KIND: &str = "extension";
pub const ENTRY: &str = "extension.wasm";
pub const NATIVE_DIRECTORY: &str = "native";

pub const MAX_MANIFEST_BYTES: u64 = 1024 * 1024;
pub const MAX_ID_BYTES: usize = 64;
pub const MAX_NAME_BYTES: usize = 128;
pub const MAX_PATH_BYTES: usize = 255;
pub const MAX_CONTRACTS: usize = 64;
pub const MAX_LOCALIZATIONS: usize = 64;
pub const MAX_CAPABILITIES: usize = 64;
pub const MAX_FILES: usize = 1024;
pub const CORE_TARGET: &str = "snowfairy.core";
const RESERVED_IDS: [&str; 4] = ["catalog.json", "data", "installed", CORE_TARGET];
const WINDOWS_DEVICE_NAMES: [&str; 22] = [
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
    "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

/// 作者が書く `extension.toml`。
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub id: String,
    pub version: String,
    pub name: String,
    pub requires: BTreeMap<String, String>,
    /// エントリポイント・言語パック以外に同梱する asset の path。
    #[serde(default)]
    pub assets: Vec<String>,
    #[serde(default)]
    pub localizations: Vec<Localization>,
    #[serde(default)]
    pub capabilities: Vec<Capability>,
    #[serde(default)]
    pub bundled: Option<bool>,
    /// 本体が読む宣言。形の検証は本体の parser に任せ、ここでは table であることだけを見る。
    #[serde(default)]
    pub dispatch: Option<toml::Value>,
}

/// `.sfext` に入る `extension.toml`。
///
/// TOML は scalar を table より前にしか置けないため、field の順がそのまま出力順になる。
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PackageManifest {
    pub schema: i64,
    pub kind: String,
    pub id: String,
    pub version: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub bundled: bool,
    /// 本体が付ける署名。SDK は付けないが、付いた package は受理する。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signature: Option<String>,
    pub requires: BTreeMap<String, String>,
    pub files: Vec<FileEntry>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub capabilities: Vec<Capability>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dispatch: Option<toml::Value>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub localizations: Vec<Localization>,
}

fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Localization {
    pub locale: String,
    /// 言語の表示名。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub path: String,
    /// 翻訳の適用先。省略時は本体。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Capability {
    pub id: String,
    pub version: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct FileEntry {
    pub path: String,
    pub sha256: String,
}

impl Source {
    pub fn parse(text: &str) -> Result<Self, String> {
        let source: Self =
            toml::from_str(text).map_err(|error| format!("{MANIFEST_NAME} を読めない: {error}"))?;
        source.validate()?;
        Ok(source)
    }

    /// package へ入れる path。エントリポイント・言語パック・asset・native を集め、重複を除く。
    pub fn declared_paths(&self, has_entry: bool) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        if has_entry {
            names.push(ENTRY.to_owned());
        }
        for localization in &self.localizations {
            names.push(localization.path.clone());
        }
        names.extend(self.assets.iter().cloned());
        let mut unique: Vec<String> = Vec::new();
        for name in names {
            if !unique.contains(&name) {
                unique.push(name);
            }
        }
        unique
    }

    fn validate(&self) -> Result<(), String> {
        if !valid_id(&self.id) {
            return Err(format!("id が使えない: {:?}", self.id));
        }
        if !valid_semver(&self.version) {
            return Err(format!("version は X.Y.Z 形式が必要: {:?}", self.version));
        }
        check_text("name", &self.name, MAX_NAME_BYTES)?;
        check_requirements(&self.requires)?;
        if self.assets.len() > MAX_FILES {
            return Err("assets が多すぎる".to_owned());
        }
        for path in &self.assets {
            if !valid_path(path) {
                return Err(format!("assets の path が不正: {path:?}"));
            }
        }
        check_localizations(&self.localizations)?;
        check_capabilities(&self.capabilities)?;
        if self.bundled == Some(false) {
            return Err("bundled は true だけが有効（省略時は false）".to_owned());
        }
        if let Some(dispatch) = &self.dispatch
            && !dispatch.is_table()
        {
            return Err("dispatch は table が必要".to_owned());
        }
        Ok(())
    }
}

impl PackageManifest {
    pub fn parse(text: &str) -> Result<Self, String> {
        let manifest: Self =
            toml::from_str(text).map_err(|error| format!("{MANIFEST_NAME} を読めない: {error}"))?;
        manifest.validate()?;
        Ok(manifest)
    }

    pub fn to_bytes(&self) -> Result<Vec<u8>, String> {
        toml::to_string(self)
            .map(String::into_bytes)
            .map_err(|error| format!("{MANIFEST_NAME} を書けない: {error}"))
    }

    pub fn declared_paths(&self) -> Vec<&str> {
        self.files.iter().map(|file| file.path.as_str()).collect()
    }

    fn validate(&self) -> Result<(), String> {
        if self.schema != SCHEMA {
            return Err(format!("schema は {SCHEMA} が必要: {}", self.schema));
        }
        if self.kind != KIND {
            return Err(format!("kind は {KIND:?} が必要: {:?}", self.kind));
        }
        if !valid_id(&self.id) {
            return Err(format!("id が使えない: {:?}", self.id));
        }
        if !valid_semver(&self.version) {
            return Err(format!("version は X.Y.Z 形式が必要: {:?}", self.version));
        }
        check_text("name", &self.name, MAX_NAME_BYTES)?;
        check_requirements(&self.requires)?;
        if self.files.is_empty() || self.files.len() > MAX_FILES {
            return Err(format!("files は 1〜{MAX_FILES} 件が必要"));
        }
        let mut folded: Vec<String> = vec![MANIFEST_NAME.to_owned()];
        for file in &self.files {
            if !valid_path(&file.path) {
                return Err(format!("file path が不正: {:?}", file.path));
            }
            let lower = file.path.to_lowercase();
            if folded.contains(&lower) {
                return Err(format!("file path が重複している: {:?}", file.path));
            }
            folded.push(lower);
            if !valid_sha256(&file.sha256) {
                return Err(format!("sha256 が不正: {:?}", file.path));
            }
        }
        check_localizations(&self.localizations)?;
        check_capabilities(&self.capabilities)?;
        if let Some(dispatch) = &self.dispatch
            && !dispatch.is_table()
        {
            return Err("dispatch は table が必要".to_owned());
        }
        Ok(())
    }
}

fn check_requirements(requires: &BTreeMap<String, String>) -> Result<(), String> {
    if requires.is_empty() || requires.len() > MAX_CONTRACTS {
        return Err(format!("requires は 1〜{MAX_CONTRACTS} 件の table が必要"));
    }
    for (contract, requirement) in requires {
        if contract.is_empty() || contract.len() > MAX_ID_BYTES || !valid_contract(contract) {
            return Err(format!("requires の契約名が使えない: {contract:?}"));
        }
        semver::VersionReq::parse(requirement)
            .map_err(|_| format!("requires.{contract} の版の条件が不正: {requirement:?}"))?;
    }
    Ok(())
}

fn check_localizations(localizations: &[Localization]) -> Result<(), String> {
    if localizations.len() > MAX_LOCALIZATIONS {
        return Err(format!("localizations は {MAX_LOCALIZATIONS} 件まで"));
    }
    let mut seen: Vec<(String, String)> = Vec::new();
    for localization in localizations {
        if !valid_locale(&localization.locale) {
            return Err(format!(
                "localizations の locale が不正: {:?}",
                localization.locale
            ));
        }
        if !valid_path(&localization.path) {
            return Err(format!(
                "localizations の path が不正: {:?}",
                localization.path
            ));
        }
        if let Some(name) = &localization.name {
            check_text("localizations.name", name, MAX_NAME_BYTES)?;
        }
        if let Some(target) = &localization.target
            && target != CORE_TARGET
            && !valid_id(target)
        {
            return Err(format!("localizations の target が不正: {target:?}"));
        }
        // 本体の既定言語は置き換えられない。
        if localization.target.as_deref().unwrap_or(CORE_TARGET) == CORE_TARGET
            && localization.locale.eq_ignore_ascii_case("en-US")
        {
            return Err("本体の en-US は置き換えられない".to_owned());
        }
        let key = (
            localization.target.clone().unwrap_or_default(),
            localization.locale.clone(),
        );
        if seen.contains(&key) {
            return Err(format!(
                "localizations の target と言語が重複している: {}",
                localization.locale
            ));
        }
        seen.push(key);
    }
    Ok(())
}

fn check_capabilities(capabilities: &[Capability]) -> Result<(), String> {
    if capabilities.len() > MAX_CAPABILITIES {
        return Err(format!("capabilities は {MAX_CAPABILITIES} 件まで"));
    }
    let mut seen: Vec<(String, String)> = Vec::new();
    for capability in capabilities {
        if !valid_contract(&capability.id) || !valid_semver(&capability.version) {
            return Err("capability の ID または version が不正".to_owned());
        }
        let key = (capability.id.clone(), capability.version.clone());
        if seen.contains(&key) {
            return Err(format!("capability が重複している: {}", capability.id));
        }
        seen.push(key);
    }
    Ok(())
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

fn valid_sha256(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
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
