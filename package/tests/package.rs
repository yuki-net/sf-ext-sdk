use std::io::Write;
use std::path::PathBuf;

use sf_ext_package::{load_archive, load_directory, pack};

const MINIMAL: &str = r#"
schema = 1
id = "dev.example.hello"
version = "0.1.0"
name = "Hello"

[requires]
extension = "1.0.0"
"#;

/// 中身が空の component（header だけ）。
const EMPTY_COMPONENT: &[u8] = b"\0asm\x0d\0\x01\0";
/// 中身が空の core module。
const EMPTY_MODULE: &[u8] = b"\0asm\x01\0\0\0";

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

fn rejected(files: &[(&str, &[u8])], expected: &str) {
    let error = load_archive(&zip(files)).unwrap_err();
    assert!(error.contains(expected), "{error}");
}

fn source(name: &str, files: &[(&str, &[u8])]) -> PathBuf {
    let root = std::env::temp_dir().join(format!("sf-ext-package-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    for (path, data) in files {
        std::fs::write(root.join(path), data).unwrap();
    }
    root
}

#[test]
fn packs_a_manifest_only_extension_deterministically() {
    let root = source(
        "minimal",
        &[("extension.toml", MINIMAL.as_bytes()), ("README.md", b"x")],
    );
    let first = pack(&load_directory(&root).unwrap()).unwrap();
    let second = pack(&load_directory(&root).unwrap()).unwrap();
    assert_eq!(first, second);
    let package = load_archive(&first).unwrap();
    assert_eq!(package.manifest.id, "dev.example.hello");
    assert_eq!(package.files.keys().collect::<Vec<_>>(), ["extension.toml"]);
}

#[test]
fn includes_entry_localizations_and_extra_files() {
    let manifest = format!(
        "entry = \"extension.wasm\"\nfiles = [\"icon.svg\"]\n{MINIMAL}\n[[localizations]]\nlocale = \"ja-JP\"\npath = \"ja-JP.json\"\n"
    );
    let root = source(
        "full",
        &[
            ("extension.toml", manifest.as_bytes()),
            ("extension.wasm", EMPTY_COMPONENT),
            ("ja-JP.json", br#"{"a":"b"}"#),
            ("icon.svg", b"<svg/>"),
        ],
    );
    let bytes = pack(&load_directory(&root).unwrap()).unwrap();
    assert_eq!(load_archive(&bytes).unwrap().files.len(), 4);
}

#[test]
fn rejects_broken_packages() {
    let manifest = MINIMAL.as_bytes();
    rejected(&[("README.md", b"x")], "extension.toml が無い");
    rejected(
        &[("extension.toml", manifest), ("secret.txt", b"x")],
        "宣言されていない",
    );
    rejected(
        &[("extension.toml", manifest), ("../evil", b"x")],
        "含められない",
    );
    let entry = format!("entry = \"extension.wasm\"\n{MINIMAL}");
    rejected(
        &[("extension.toml", entry.as_bytes())],
        "宣言された file が無い",
    );
    for broken in [EMPTY_MODULE, b"not wasm".as_slice()] {
        rejected(
            &[
                ("extension.toml", entry.as_bytes()),
                ("extension.wasm", broken),
            ],
            "component でない",
        );
    }
    let localized =
        format!("{MINIMAL}\n[[localizations]]\nlocale = \"ja-JP\"\npath = \"ja.json\"\n");
    rejected(
        &[
            ("extension.toml", localized.as_bytes()),
            ("ja.json", br#"{"a":1}"#),
        ],
        "JSON object",
    );
}

#[test]
fn rejects_broken_manifests() {
    for (from, to, expected) in [
        ("schema = 1", "schema = 2", "schema"),
        ("dev.example.hello", "Dev.Example", "id が使えない"),
        ("dev.example.hello", "snowfairy.core", "id が使えない"),
        ("0.1.0", "0.1", "version"),
        ("name = \"Hello\"", "name = \" \"", "name"),
        ("extension = \"1.0.0\"", "extension = \">=1\"", "requires"),
        (
            "name = \"Hello\"",
            "name = \"Hello\"\nunknown = 1",
            "unknown",
        ),
        (
            "name = \"Hello\"",
            "name = \"Hello\"\nfiles = [\"../a\"]",
            "path が不正",
        ),
        (
            "name = \"Hello\"",
            "name = \"Hello\"\nfiles = [\"Extension.TOML\"]",
            "重複",
        ),
    ] {
        let text = MINIMAL.replace(from, to);
        rejected(&[("extension.toml", text.as_bytes())], expected);
    }
}
