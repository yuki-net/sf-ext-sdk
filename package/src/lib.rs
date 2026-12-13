//! SnowFairy 拡張の配布物を静的に検証し、`.sfext`（標準 ZIP）にまとめる。
//!
//! 拡張のコードは実行もビルドもしない。調べるのは `extension.toml` の形、宣言した
//! file の同梱、翻訳 JSON の形、WASM component のバイナリとしての妥当性だけである。

mod manifest;

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Cursor, Read, Write};
use std::path::Path;

pub use manifest::{Localization, MANIFEST_NAME, Manifest, SCHEMA};
use manifest::{MAX_MANIFEST_BYTES, valid_path};
use wasmparser::{Encoding, Parser, Payload, Validator};

pub const MAX_PACKAGE_BYTES: u64 = 64 * 1024 * 1024;
pub const MAX_FILE_BYTES: u64 = 32 * 1024 * 1024;
pub const MAX_COMPONENT_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_FILES: usize = 1024;

/// 検証済みの配布物。`files` は `extension.toml` を含む。
#[derive(Debug)]
pub struct Package {
    pub manifest: Manifest,
    pub files: BTreeMap<String, Vec<u8>>,
}

/// directory なら拡張のソース、file なら `.sfext` として検証する。
pub fn load(path: &Path) -> Result<Package, String> {
    if path.is_dir() {
        load_directory(path)
    } else {
        let size = std::fs::metadata(path)
            .map_err(|error| format!("読めない: {error}"))?
            .len();
        if size > MAX_PACKAGE_BYTES {
            return Err("package が大きすぎる".to_owned());
        }
        let bytes = std::fs::read(path).map_err(|error| format!("読めない: {error}"))?;
        load_archive(&bytes)
    }
}

/// 拡張の directory から、宣言された file だけを読む。
pub fn load_directory(root: &Path) -> Result<Package, String> {
    let manifest_bytes = read_member(root, MANIFEST_NAME, MAX_MANIFEST_BYTES)?;
    let manifest = parse_manifest(&manifest_bytes)?;
    let paths = manifest.declared_paths();
    if paths.len() >= MAX_FILES {
        return Err("file が多すぎる".to_owned());
    }
    let mut files = BTreeMap::new();
    let mut total = manifest_bytes.len() as u64;
    for path in paths {
        let data = read_member(root, path, MAX_FILE_BYTES)?;
        total += data.len() as u64;
        if total > MAX_PACKAGE_BYTES {
            return Err("package が大きすぎる".to_owned());
        }
        files.insert(path.to_owned(), data);
    }
    files.insert(MANIFEST_NAME.to_owned(), manifest_bytes);
    check_contents(&manifest, &files)?;
    Ok(Package { manifest, files })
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
    let manifest = parse_manifest(manifest_bytes)?;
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
    for (name, data) in &package.files {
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

fn parse_manifest(bytes: &[u8]) -> Result<Manifest, String> {
    if bytes.len() as u64 > MAX_MANIFEST_BYTES {
        return Err(format!("{MANIFEST_NAME} が大きすぎる"));
    }
    let text =
        std::str::from_utf8(bytes).map_err(|_| format!("{MANIFEST_NAME} が UTF-8 でない"))?;
    Manifest::parse(text)
}

fn read_member(root: &Path, name: &str, limit: u64) -> Result<Vec<u8>, String> {
    let mut current = root.to_path_buf();
    for part in name.split('/') {
        current.push(part);
        let metadata =
            std::fs::symlink_metadata(&current).map_err(|_| format!("file が無い: {name:?}"))?;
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

fn check_contents(manifest: &Manifest, files: &BTreeMap<String, Vec<u8>>) -> Result<(), String> {
    for localization in &manifest.localizations {
        let path = &localization.path;
        serde_json::from_slice::<BTreeMap<String, String>>(&files[path])
            .map_err(|error| format!("{path:?} は文字列値だけの JSON object が必要: {error}"))?;
    }
    if let Some(entry) = &manifest.entry {
        check_component(entry, &files[entry])?;
    }
    for (name, data) in files {
        if name.ends_with(".wasm") && manifest.entry.as_deref() != Some(name) {
            check_wasm(name, data)?;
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
