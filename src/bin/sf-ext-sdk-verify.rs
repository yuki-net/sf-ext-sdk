//! OpenRPC 文書を契約と照合する CLI。拡張の CI（再利用 workflow）が呼ぶ。
//!
//! 使い方: `sf-ext-sdk-verify <openrpc.json>`。適合すれば 0、問題があれば 1、
//! 使い方や読み込みに失敗すれば 2 を返す。

use std::process::ExitCode;

use serde_json::Value;

fn main() -> ExitCode {
    let mut arguments = std::env::args().skip(1);
    let (Some(path), None) = (arguments.next(), arguments.next()) else {
        eprintln!("usage: sf-ext-sdk-verify <openrpc.json>");
        return ExitCode::from(2);
    };
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => {
            eprintln!("{path}: 読めない: {error}");
            return ExitCode::from(2);
        }
    };
    let document: Value = match serde_json::from_str(&text) {
        Ok(document) => document,
        Err(error) => {
            eprintln!("{path}: JSON として読めない: {error}");
            return ExitCode::from(2);
        }
    };
    let problems = sf_ext_sdk::verify::verify_document(&document);
    if problems.is_empty() {
        println!("OK: {path}");
        return ExitCode::SUCCESS;
    }
    for problem in &problems {
        eprintln!("{path}: {problem}");
    }
    ExitCode::FAILURE
}
