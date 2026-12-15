//! MCP ツールの公開名。
//!
//! クライアントへ見せる名前は `<サーバー>__<ツール>` で、`[A-Za-z0-9_-]` 以外は `_` へ写す。
//! 拡張メソッドの場合、サーバーは拡張 ID、ツールはメソッド名になる。
//! Host の登録表と拡張の宣言検査が同じ関数を使い、名前の食い違いを防ぐ。

use std::{error::Error, fmt};

/// 公開名の最大文字数。多くの MCP クライアントが課す上限に合わせる。
pub const MAX_PUBLIC_NAME: usize = 64;

/// サーバーとツールの区切り。
pub const SEPARATOR: &str = "__";

/// 公開名が [`MAX_PUBLIC_NAME`] を超えた。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublicNameTooLong(pub String);

impl fmt::Display for PublicNameTooLong {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "MCP public name '{}' exceeds {MAX_PUBLIC_NAME} characters; shorten the extension id or the method name",
            self.0
        )
    }
}

impl Error for PublicNameTooLong {}

/// クライアントへ見せる名前を作る。
pub fn public_name(server: &str, tool: &str) -> Result<String, PublicNameTooLong> {
    let name = format!("{}{SEPARATOR}{}", map(server), map(tool));
    if name.len() > MAX_PUBLIC_NAME {
        return Err(PublicNameTooLong(name));
    }
    Ok(name)
}

fn map(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_unsafe_characters_and_joins() {
        assert_eq!(
            public_name("dev.example", "dev.example.run").unwrap(),
            "dev_example__dev_example_run"
        );
    }

    #[test]
    fn rejects_over_limit() {
        let long = "a".repeat(MAX_PUBLIC_NAME);
        assert!(public_name("x", &long).is_err());
        let fit = "a".repeat(MAX_PUBLIC_NAME - 3);
        assert_eq!(public_name("x", &fit).unwrap().len(), MAX_PUBLIC_NAME);
    }
}
