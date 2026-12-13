//! `PanelUi` が使う周辺の型。本体の `sf-protocol` と同じ JSON 形を持つ。

use serde::{Deserialize, Serialize};

use super::MenuCondition;

/// 本体が使う提供元 ID。この ID だけは名前空間の制約を受けない。
pub const CORE_OWNER: &str = "snowfairy.core";

/// スクロール方向。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScrollAxis {
    #[default]
    Vertical,
    Horizontal,
    Both,
}

macro_rules! string_id {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(String);

        impl $name {
            pub fn new(value: impl Into<String>) -> Self {
                Self(value.into())
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl From<&str> for $name {
            fn from(value: &str) -> Self {
                Self::new(value)
            }
        }

        impl From<String> for $name {
            fn from(value: String) -> Self {
                Self::new(value)
            }
        }
    };
}

string_id!(
    /// 翻訳メッセージの ID。
    MessageId
);
string_id!(
    /// コマンドの ID。
    CommandId
);
string_id!(
    /// アイコンの ID。
    IconId
);

/// メニュー項目。コマンド参照が無い項目は無効項目として表示する。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MenuItemDeclaration {
    pub id: String,
    pub menu: String,
    pub label: MessageId,
    #[serde(default)]
    pub command: Option<CommandId>,
    pub order: i32,
    #[serde(default)]
    pub separator_before: bool,
    /// Keymap に Binding が無い場合の表示専用ショートカット。
    #[serde(default)]
    pub shortcut_hint: Option<String>,
    /// 項目のアイコン。パネル内メニューの動的項目などで使う。
    #[serde(default)]
    pub icon: Option<IconId>,
    /// 行の字下げ段数。動的な階層項目の表示に使う。
    #[serde(default)]
    pub indent: u32,
    /// 選択中として強調するか。
    #[serde(default)]
    pub selected: bool,
    #[serde(default)]
    pub visibility: MenuCondition,
    #[serde(default)]
    pub enabled: MenuCondition,
}
