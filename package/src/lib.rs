//! SnowFairy 拡張の配布物を静的に検証し、`.sfext`（標準 ZIP）にまとめる。
//!
//! 拡張のコードは実行もビルドもしない。調べるのは `extension.toml` の形、同梱する
//! file の一致、翻訳 JSON の形、WASM component のバイナリとしての妥当性だけである。
//! 作者が書く source の manifest と、package に入る manifest は別物として扱う。

mod manifest;

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Cursor, Read, Write};
use std::path::{Component, Path};

pub use manifest::{
    Capability, ENTRY, FileEntry, KIND, Localization, MANIFEST_NAME, NATIVE_DIRECTORY,
    PackageManifest, SCHEMA, Source, valid_path,
};
use manifest::{MAX_FILES, MAX_MANIFEST_BYTES};
use sha2::{Digest, Sha256};
use wasmparser::{Encoding, Parser, Payload, Validator};

pub const MAX_PACKAGE_BYTES: u64 = 64 * 1024 * 1024;
pub const MAX_FILE_BYTES: u64 = 32 * 1024 * 1024;
pub const MAX_COMPONENT_BYTES: usize = 8 * 1024 * 1024;

/// 検証済みの配布物。`files` は `extension.toml` を含む。
#[derive(Debug)]
pub struct Package {
    pub manifest: PackageManifest,
    pub files: BTreeMap<String, Vec<u8>>,
}

/// directory なら作者の source、file なら `.sfext` として読む。
pub fn load(path: &Path) -> Result<Package, String> {
    if path.is_dir() {
        return load_directory(path);
    }
    let size = std::fs::metadata(path)
        .map_err(|error| format!("読めない: {error}"))?
        .len();
    if size > MAX_PACKAGE_BYTES {
        return Err("package が大きすぎる".to_owned());
    }
    let bytes = std::fs::read(path).map_err(|error| format!("読めない: {error}"))?;
    load_archive(&bytes)
}

/// 作者の directory から、manifest が指す file を集めて `.sfext` の中身を組み立てる。
pub fn load_directory(root: &Path) -> Result<Package, String> {
    let source_text = read_member(root, MANIFEST_NAME, MAX_MANIFEST_BYTES)?;
    let text = std::str::from_utf8(&source_text)
        .map_err(|_| format!("{MANIFEST_NAME} が UTF-8 でない"))?;
    let source = Source::parse(text)?;
    let mut paths = source.declared_paths(member_is_file(root, ENTRY));
    let native = root.join(NATIVE_DIRECTORY);
    if native.is_dir() {
        let mut names: Vec<String> = std::fs::read_dir(&native)
            .map_err(|error| format!("{NATIVE_DIRECTORY} を読めない: {error}"))?
            .filter_map(|entry| entry.ok())
            .filter(|entry| entry.path().is_file())
            .map(|entry| format!("{NATIVE_DIRECTORY}/{}", entry.file_name().to_string_lossy()))
            .collect();
        names.sort();
        paths.extend(names);
    }
    if paths.len() > MAX_FILES {
        return Err("file が多すぎる".to_owned());
    }
    let mut entries = BTreeMap::new();
    let mut total = 0u64;
    for path in &paths {
        if !valid_path(path) {
            return Err(format!("file path が不正: {path:?}"));
        }
        let data = read_member(root, path, MAX_FILE_BYTES)?;
        total += data.len() as u64;
        if total > MAX_PACKAGE_BYTES {
            return Err("package が大きすぎる".to_owned());
        }
        entries.insert(path.clone(), data);
    }
    let manifest = PackageManifest {
        schema: SCHEMA,
        kind: KIND.to_owned(),
        id: source.id,
        version: source.version,
        name: source.name,
        bundled: source.bundled.unwrap_or(false),
        key_id: None,
        signature: None,
        requires: source.requires,
        files: entries
            .iter()
            .map(|(path, data)| FileEntry {
                path: path.clone(),
                sha256: sha256_hex(data),
            })
            .collect(),
        capabilities: source.capabilities,
        dispatch: source.dispatch,
        localizations: source.localizations,
    };
    check_contents(&manifest, &entries)?;
    let manifest_bytes = manifest.to_bytes()?;
    if manifest_bytes.len() as u64 > MAX_MANIFEST_BYTES
        || total + manifest_bytes.len() as u64 > MAX_PACKAGE_BYTES
    {
        return Err("manifest を含む package が大きすぎる".to_owned());
    }
    entries.insert(MANIFEST_NAME.to_owned(), manifest_bytes);
    Ok(Package {
        manifest,
        files: entries,
    })
}

/// `.sfext` を展開せずに読み、宣言と中身が一致することを確かめる。
pub fn load_archive(bytes: &[u8]) -> Result<Package, String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes))
        .map_err(|error| format!("ZIP として読めない: {error}"))?;
    if archive.len() > MAX_FILES {
        return Err("file が多すぎる".to_owned());
    }
    let mut files = BTreeMap::new();
    let mut folded = BTreeSet::new();
    let mut total = 0u64;
    for index in 0..archive.len() {
        let entry = archive
            .by_index(index)
            .map_err(|error| format!("ZIP の項目を読めない: {error}"))?;
        let name = entry.name().to_owned();
        if entry.is_dir() || entry.is_symlink() || !valid_path(&name) {
            return Err(format!("含められない項目がある: {name:?}"));
        }
        if !folded.insert(name.to_lowercase()) {
            return Err(format!("path が重複している: {name:?}"));
        }
        // header の size は信用せず、上限を超えて読まない。
        let mut data = Vec::new();
        entry
            .take(MAX_FILE_BYTES + 1)
            .read_to_end(&mut data)
            .map_err(|error| format!("{name:?} を展開できない: {error}"))?;
        total += data.len() as u64;
        if data.len() as u64 > MAX_FILE_BYTES || total > MAX_PACKAGE_BYTES {
            return Err(format!("展開後の大きさが上限を超える: {name:?}"));
        }
        files.insert(name, data);
    }
    let manifest_bytes = files
        .get(MANIFEST_NAME)
        .ok_or_else(|| format!("直下に {MANIFEST_NAME} が無い"))?;
    if manifest_bytes.len() as u64 > MAX_MANIFEST_BYTES {
        return Err(format!("{MANIFEST_NAME} が大きすぎる"));
    }
    let text = std::str::from_utf8(manifest_bytes)
        .map_err(|_| format!("{MANIFEST_NAME} が UTF-8 でない"))?;
    let manifest = PackageManifest::parse(text)?;
    let declared: BTreeSet<&str> = manifest.declared_paths().into_iter().collect();
    if let Some(missing) = declared.iter().find(|path| !files.contains_key(**path)) {
        return Err(format!("宣言された file が無い: {missing:?}"));
    }
    if let Some(extra) = files
        .keys()
        .find(|name| *name != MANIFEST_NAME && !declared.contains(name.as_str()))
    {
        return Err(format!("宣言されていない file がある: {extra:?}"));
    }
    for file in &manifest.files {
        let data = &files[file.path.as_str()];
        if sha256_hex(data) != file.sha256 {
            return Err(format!("sha256 が一致しない: {:?}", file.path));
        }
    }
    check_contents(&manifest, &files)?;
    Ok(Package { manifest, files })
}

/// 同じ入力から同じ bytes になる `.sfext` を作る（時刻と権限を固定し、path 順に並べる）。
pub fn pack(package: &Package) -> Result<Vec<u8>, String> {
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .last_modified_time(zip::DateTime::default())
        .unix_permissions(0o644);
    let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
    // manifest を先頭に置き、残りは path 順にする。
    let manifest = package
        .files
        .get(MANIFEST_NAME)
        .ok_or_else(|| format!("{MANIFEST_NAME} が無い"))?;
    writer
        .start_file(MANIFEST_NAME, options)
        .and_then(|()| writer.write_all(manifest).map_err(Into::into))
        .map_err(|error| format!("{MANIFEST_NAME} を書けない: {error}"))?;
    for (name, data) in &package.files {
        if name == MANIFEST_NAME {
            continue;
        }
        writer
            .start_file(name.as_str(), options)
            .and_then(|()| writer.write_all(data).map_err(Into::into))
            .map_err(|error| format!("{name:?} を書けない: {error}"))?;
    }
    let bytes = writer
        .finish()
        .map_err(|error| format!("ZIP を閉じられない: {error}"))?
        .into_inner();
    if bytes.len() as u64 > MAX_PACKAGE_BYTES {
        return Err("圧縮後の package が大きすぎる".to_owned());
    }
    Ok(bytes)
}

fn sha256_hex(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    let mut text = String::with_capacity(64);
    for byte in digest {
        text.push_str(&format!("{byte:02x}"));
    }
    text
}

fn member_is_file(root: &Path, name: &str) -> bool {
    let mut current = root.to_path_buf();
    for part in name.split('/') {
        current.push(part);
    }
    std::fs::symlink_metadata(&current).is_ok_and(|metadata| metadata.is_file())
}

fn read_member(root: &Path, name: &str, limit: u64) -> Result<Vec<u8>, String> {
    let mut current = root.to_path_buf();
    for part in name.split('/') {
        current.push(part);
    }
    for component in current.components() {
        if matches!(component, Component::ParentDir) {
            return Err(format!("{name:?} は展開先の外を指す"));
        }
    }
    let mut walked = root.to_path_buf();
    for part in name.split('/') {
        walked.push(part);
        let metadata =
            std::fs::symlink_metadata(&walked).map_err(|_| format!("file が無い: {name:?}"))?;
        if metadata.file_type().is_symlink() {
            return Err(format!("symlink は含められない: {name:?}"));
        }
    }
    let metadata = std::fs::metadata(&current).map_err(|error| format!("{name:?}: {error}"))?;
    if !metadata.is_file() || metadata.len() > limit {
        return Err(format!("file でないか大きすぎる: {name:?}"));
    }
    std::fs::read(&current).map_err(|error| format!("{name:?} を読めない: {error}"))
}

fn check_contents(
    manifest: &PackageManifest,
    files: &BTreeMap<String, Vec<u8>>,
) -> Result<(), String> {
    for localization in &manifest.localizations {
        let path = &localization.path;
        let data = files
            .get(path)
            .ok_or_else(|| format!("言語パックの file が無い: {path:?}"))?;
        serde_json::from_slice::<BTreeMap<String, String>>(data)
            .map_err(|error| format!("{path:?} は文字列値だけの JSON object が必要: {error}"))?;
    }
    for file in &manifest.files {
        if !file.path.ends_with(".wasm") {
            continue;
        }
        let data = files
            .get(&file.path)
            .ok_or_else(|| format!("file が無い: {:?}", file.path))?;
        if file.path == ENTRY {
            check_component(&file.path, data)?;
        } else {
            check_wasm(&file.path, data)?;
        }
    }
    Ok(())
}

fn check_component(name: &str, data: &[u8]) -> Result<(), String> {
    if data.len() > MAX_COMPONENT_BYTES {
        return Err(format!("{name:?} が大きすぎる"));
    }
    let component = matches!(
        Parser::new(0).parse_all(data).next(),
        Some(Ok(Payload::Version {
            encoding: Encoding::Component,
            ..
        }))
    );
    if !component {
        return Err(format!("{name:?} は WebAssembly component でない"));
    }
    check_wasm(name, data)
}

fn check_wasm(name: &str, data: &[u8]) -> Result<(), String> {
    Validator::new()
        .validate_all(data)
        .map(|_| ())
        .map_err(|error| format!("{name:?} は不正な WebAssembly: {error}"))
}
