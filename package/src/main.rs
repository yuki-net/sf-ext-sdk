//! 拡張の配布物を検証・生成する CLI。拡張の CI とカタログが呼ぶ。
//!
//! - `sf-ext-package check <directory|file.sfext>`: 検証し、manifest を JSON で出力する
//! - `sf-ext-package pack <directory> <出力 directory>`: 検証して `<id>.sfext` を書き、path を出力する
//!
//! 適合すれば 0、不適合なら 1、使い方の誤りは 2 を返す。

use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let result = match arguments[..] {
        ["check", source] => check(Path::new(source)),
        ["pack", source, output] => pack(Path::new(source), Path::new(output)),
        _ => {
            eprintln!("usage: sf-ext-package check <path> | pack <directory> <output directory>");
            return ExitCode::from(2);
        }
    };
    match result {
        Ok(line) => {
            println!("{line}");
            ExitCode::SUCCESS
        }
        Err(problem) => {
            eprintln!("{problem}");
            ExitCode::FAILURE
        }
    }
}

fn check(source: &Path) -> Result<String, String> {
    let package = sf_ext_package::load(source)?;
    serde_json::to_string(&package.manifest).map_err(|error| error.to_string())
}

fn pack(source: &Path, output: &Path) -> Result<String, String> {
    let package = sf_ext_package::load_directory(source)?;
    let bytes = sf_ext_package::pack(&package)?;
    let path = output.join(format!("{}.sfext", package.manifest.id));
    std::fs::create_dir_all(output)
        .and_then(|()| std::fs::write(&path, bytes))
        .map_err(|error| format!("{}: 書けない: {error}", path.display()))?;
    Ok(path.display().to_string())
}
