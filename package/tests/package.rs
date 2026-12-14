use std::io::Write;
use std::path::PathBuf;

use sf_ext_package::{load_archive, load_directory, pack};

/// データ専用拡張（コードを持たず、言語パックだけを持つ）。
const DATA_ONLY: &str = r#"
id = "snowfairy.language.ja"
version = "1.0.0"
name = "Japanese"

[requires]
extension = "1.0.0"
"extension.contributions" = "1.0.0"

[[localizations]]
locale = "ja-JP"
name = "日本語"
path = "ja-JP.json"
"#;

/// WASM 拡張。エントリポイントは自動で入るので `assets` に書かない。
const WITH_CODE: &str = r#"
id = "dev.example.hello"
version = "0.1.0"
name = "Hello"
assets = ["icon.svg"]

[requires]
extension = "1.0.0"

[[capabilities]]
id = "process.pty"
version = "1.0.0"
"#;

/// 中身が空の component（header だけ）。
const EMPTY_COMPONENT: &[u8] = b"\0asm\x0d\0\x01\0";
/// 中身が空の core module。component ではない。
const EMPTY_MODULE: &[u8] = b"\0asm\x01\0\0\0";

/// 同じ名前で複数回作れるよう、呼び出しごとに連番を足す。
fn source(name: &str, files: &[(&str, &[u8])]) -> PathBuf {
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let serial = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!(
        "sf-ext-package-{name}-{}-{serial}",
        std::process::id()
    ));
    std::fs::create_dir_all(&root).unwrap();
    for (path, data) in files {
        let target = root.join(path);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(target, data).unwrap();
    }
    root
}

fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut writer = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, data) in files {
        writer
            .start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        writer.write_all(data).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

fn rejected_archive(files: &[(&str, &[u8])], expected: &str) {
    let error = load_archive(&zip(files)).unwrap_err();
    assert!(error.contains(expected), "{error}");
}

fn rejected_source(files: &[(&str, &[u8])], expected: &str) {
    let root = source("rejected", files);
    let error = load_directory(&root).unwrap_err();
    assert!(error.contains(expected), "{error}");
}

#[test]
fn a_data_only_extension_needs_no_code() {
    let root = source(
        "data",
        &[
            ("extension.toml", DATA_ONLY.as_bytes()),
            ("ja-JP.json", "{\"title\":\"タイトル\"}".as_bytes()),
            // source の隣に置いただけの file は package へ入らない。
            ("notes.txt", b"memorandum"),
        ],
    );
    let package = load_directory(&root).unwrap();
    assert_eq!(package.manifest.schema, 3);
    assert_eq!(package.manifest.kind, "extension");
    assert_eq!(package.manifest.id, "snowfairy.language.ja");
    assert_eq!(package.manifest.localizations.len(), 1);
    assert_eq!(
        package.manifest.localizations[0].name.as_deref(),
        Some("日本語")
    );
    assert_eq!(package.manifest.declared_paths(), ["ja-JP.json"]);
    assert!(!package.files.contains_key("notes.txt"));

    let first = pack(&package).unwrap();
    let second = pack(&load_directory(&root).unwrap()).unwrap();
    assert_eq!(first, second, "同じ入力から同じ bytes になる");
    let reloaded = load_archive(&first).unwrap();
    assert_eq!(reloaded.files.len(), 2, "manifest と言語パックだけ");
    assert_eq!(
        reloaded.manifest.requires["extension.contributions"],
        "1.0.0"
    );
}

#[test]
fn a_wasm_extension_collects_the_entry_point_assets_and_native_files() {
    let root = source(
        "code",
        &[
            ("extension.toml", WITH_CODE.as_bytes()),
            ("extension.wasm", EMPTY_COMPONENT),
            ("icon.svg", b"<svg/>"),
            ("native/payload.bin", b"payload"),
        ],
    );
    let package = load_directory(&root).unwrap();
    assert_eq!(
        package.manifest.declared_paths(),
        ["extension.wasm", "icon.svg", "native/payload.bin"]
    );
    assert_eq!(package.manifest.capabilities[0].id, "process.pty");
    let bytes = pack(&package).unwrap();
    assert_eq!(load_archive(&bytes).unwrap().files.len(), 4);
}

#[test]
fn an_archive_must_match_its_manifest() {
    rejected_archive(&[("README.md", b"x")], "extension.toml が無い");

    let declared = "path = \"ja-JP.json\", sha256 = \"00\"";
    let broken = format!("{DATA_ONLY}\n[[files]]\n{declared}\n");
    let _ = broken;
    // `files` は package の manifest にしか無いので、source の形で書くと拒否される。
    rejected_source(
        &[
            (
                "extension.toml",
                format!("{DATA_ONLY}\n[[files]]\npath = \"a\"\nsha256 = \"00\"").as_bytes(),
            ),
            ("ja-JP.json", br#"{"a":"b"}"#),
        ],
        "unknown field",
    );

    // sha256 が中身と一致しない package。
    let manifest = format!(
        "schema = 3\nkind = \"extension\"\nid = \"dev.example.hello\"\nversion = \"0.1.0\"\nname = \"Hello\"\n\n[requires]\nextension = \"1.0.0\"\n\n[[files]]\npath = \"a.json\"\nsha256 = \"{}\"\n",
        "0".repeat(64)
    );
    rejected_archive(
        &[
            ("extension.toml", manifest.as_bytes()),
            ("a.json", br#"{"a":"b"}"#),
        ],
        "sha256 が一致しない",
    );

    // 宣言されていない file を混ぜた package。
    let empty_sha = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
    let manifest = format!(
        "schema = 3\nkind = \"extension\"\nid = \"dev.example.hello\"\nversion = \"0.1.0\"\nname = \"Hello\"\n\n[requires]\nextension = \"1.0.0\"\n\n[[files]]\npath = \"a.json\"\nsha256 = \"{empty_sha}\"\n"
    );
    rejected_archive(
        &[
            ("extension.toml", manifest.as_bytes()),
            ("a.json", b""),
            ("extra.bin", b"x"),
        ],
        "宣言されていない",
    );

    // schema の古い package。
    let old = format!(
        "schema = 2\nkind = \"extension\"\nid = \"dev.example.hello\"\nversion = \"0.1.0\"\nname = \"Hello\"\n\n[requires]\nextension = \"1.0.0\"\n\n[[files]]\npath = \"a.json\"\nsha256 = \"{empty_sha}\"\n"
    );
    rejected_archive(
        &[("extension.toml", old.as_bytes()), ("a.json", b"")],
        "schema",
    );
}

#[test]
fn a_signed_archive_is_accepted() {
    let empty_sha = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
    let manifest = format!(
        "schema = 3\nkind = \"extension\"\nid = \"dev.example.hello\"\nversion = \"0.1.0\"\nname = \"Hello\"\nkey_id = \"release\"\nsignature = \"c2ln\"\n\n[requires]\nextension = \"1.0.0\"\n\n[[files]]\npath = \"a.json\"\nsha256 = \"{empty_sha}\"\n"
    );
    let package = load_archive(&zip(&[
        ("extension.toml", manifest.as_bytes()),
        ("a.json", b""),
    ]))
    .unwrap();
    assert_eq!(package.manifest.key_id.as_deref(), Some("release"));
}

#[test]
fn a_broken_source_manifest_is_rejected() {
    for (from, to, expected) in [
        // source に schema は書かない。package の manifest だけが持つ。
        (
            "version = \"1.0.0\"",
            "version = \"1.0.0\"\nschema = 1",
            "unknown field",
        ),
        // 表示名は label ではなく name。
        ("name = \"日本語\"", "label = \"日本語\"", "unknown field"),
        ("1.0.0", "1.0", "version"),
        ("name = \"Japanese\"", "name = \" \"", "name"),
        (
            "extension = \"1.0.0\"",
            "extension = \"not a version\"",
            "版の条件",
        ),
        (
            "path = \"ja-JP.json\"",
            "path = \"../ja-JP.json\"",
            "path が不正",
        ),
    ] {
        let text = DATA_ONLY.replace(from, to);
        rejected_source(
            &[
                ("extension.toml", text.as_bytes()),
                ("ja-JP.json", br#"{"a":"b"}"#),
            ],
            expected,
        );
    }

    let missing = DATA_ONLY.replace("ja-JP.json", "missing.json");
    rejected_source(
        &[
            ("extension.toml", missing.as_bytes()),
            ("ja-JP.json", br#"{"a":"b"}"#),
        ],
        "file が無い",
    );

    let root = source(
        "json",
        &[
            ("extension.toml", DATA_ONLY.as_bytes()),
            ("ja-JP.json", br#"{"a":1}"#),
        ],
    );
    let error = load_directory(&root).unwrap_err();
    assert!(error.contains("JSON object"), "{error}");
}

#[test]
fn the_entry_point_must_be_a_component() {
    for broken in [EMPTY_MODULE, b"not wasm".as_slice()] {
        let root = source(
            "component",
            &[
                ("extension.toml", WITH_CODE.as_bytes()),
                ("extension.wasm", broken),
                ("icon.svg", b"<svg/>"),
            ],
        );
        let error = load_directory(&root).unwrap_err();
        assert!(error.contains("component でない"), "{error}");
    }
}
