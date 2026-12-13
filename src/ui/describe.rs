//! `sf.ui.*`。v2 拡張の宣言 UI を既存 `PanelUi` へ接続する。
//!
//! 拡張はパネルの中身だけを JSON で宣言し、描画は Desktop / Web 共通の
//! `PanelUi` 描画器が行う。Host は `sf.ui.describe` で宣言を受け取り、
//! `PanelUi::validate(owner)` で提供元の名前空間に束縛してから配る。
//! ボタン押下などの操作は [`UiActionEvent`] として `<拡張ID>.*` の独自メソッドへ
//! 送り、効果が `destructive` の場合は実行前に確認を挟む。

use std::{error::Error, fmt};

use serde_json::Value;

use crate::method::{MethodEffect, MethodSpec};

/// `sf.ui` Capability の名前。
pub const UI_CAPABILITY: &str = "sf.ui";
/// `sf.ui` Capability の版。
pub const UI_VERSION: &str = "1.0";
/// 宣言パネルの取得。result は PanelUi 互換 JSON の配列。
///
/// params は任意の `workspaceRoot`（表示中の Workspace の絶対 path）を持つ。Workspace に
/// 依存するパネルはこれで対象を決め、無ければ指定が必要な旨を表示する。
pub const DESCRIBE_METHOD: &str = "sf.ui.describe";

/// `sf.ui.describe` の result。`panels` の各要素は宣言と初期状態を持つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UiDescribeResult {
    pub panels: Vec<UiPanelEntry>,
    /// 表示中の Client が宣言を取り直すまでの間隔。省略時は操作後だけ取り直す。
    pub refresh_after_ms: Option<u64>,
}

/// 1 件の宣言。`panel` は `PanelUi` 互換の object、`state` は省略可能。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UiPanelEntry {
    pub panel: Value,
    pub state: Value,
    /// 切り替え表示や入口に使う名前。
    pub title: Option<String>,
    /// `header` は上部バーの入口から開くパネル。省略時は通常のパネル。
    pub placement: UiPlacement,
}

/// パネルを置く場所。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiPlacement {
    #[default]
    Panel,
    Header,
}

/// 作業環境の場所を解決する任意メソッド。params は `id` と `workspaceRoot`、
/// result は `{ "path": "<絶対 path>" }`。
pub const ENVIRONMENT_RESOLVE_METHOD: &str = "sf.environment.resolve";
/// 作業環境を破棄する任意メソッド。params は `id` と `workspaceRoot`。
pub const ENVIRONMENT_DISCARD_METHOD: &str = "sf.environment.discard";

/// 操作の result が Client へ頼む作業環境の切り替え。result の `effects` に載せる。
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UiEffect {
    /// この ID の環境を会話の作業対象にする。
    OpenEnvironment(String),
    /// Workspace 本体へ戻す。
    CloseEnvironment,
    /// Client の安全確認の後、`sf.environment.discard` を呼ぶ。
    DiscardEnvironment(String),
}

/// 操作の result から effects を読む。形の違う要素は無視する。
pub fn parse_effects(result: &Value) -> Vec<UiEffect> {
    result
        .get("effects")
        .and_then(Value::as_array)
        .map(|effects| {
            effects
                .iter()
                .filter_map(|effect| serde_json::from_value(effect.clone()).ok())
                .collect()
        })
        .unwrap_or_default()
}

/// UI 宣言の読み取り失敗。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UiError {
    /// result の形が契約と違う。
    Params,
}

impl fmt::Display for UiError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Params => formatter.write_str("ui describe result is invalid"),
        }
    }
}

impl Error for UiError {}

/// `sf.ui.describe` の result を読む。各要素の `panel` は `PanelUi` 互換の object
/// であることだけをここで確かめ、名前空間や構造の検証は `PanelUi::validate` に任せる。
/// `state` は省略可能で、無い場合は空 object として扱う。
pub fn parse_describe_result(result: &Value) -> Result<UiDescribeResult, UiError> {
    let panels = result
        .get("panels")
        .and_then(Value::as_array)
        .ok_or(UiError::Params)?;
    let mut entries = Vec::with_capacity(panels.len());
    for entry in panels {
        let panel = entry.get("panel").ok_or(UiError::Params)?;
        if !panel.is_object() {
            return Err(UiError::Params);
        }
        let state = entry
            .get("state")
            .cloned()
            .unwrap_or_else(|| Value::Object(Default::default()));
        if !state.is_object() {
            return Err(UiError::Params);
        }
        let title = entry
            .get("title")
            .and_then(Value::as_str)
            .map(str::to_owned);
        let placement = entry
            .get("placement")
            .and_then(|value| serde_json::from_value(value.clone()).ok())
            .unwrap_or_default();
        entries.push(UiPanelEntry {
            panel: panel.clone(),
            state,
            title,
            placement,
        });
    }
    Ok(UiDescribeResult {
        panels: entries,
        refresh_after_ms: result.get("refreshAfterMs").and_then(Value::as_u64),
    })
}

/// `sf.ui.*` の OpenRPC 定義。宣言の取得は読み取り操作として載せる。
pub fn ui_methods() -> Vec<MethodSpec> {
    vec![MethodSpec::new(
        DESCRIBE_METHOD,
        MethodEffect::Read,
        serde_json::json!({
            "type": "object",
            "properties": { "workspaceRoot": { "type": "string" } },
            "additionalProperties": false
        }),
        serde_json::json!({
            "type": "object",
            "properties": {
                "panels": {
                    "type": "array",
                    "items": {
                        "type": "object",
                        "properties": {
                            "panel": { "type": "object" },
                            "state": { "type": "object" },
                            "title": { "type": "string" },
                            "placement": { "enum": ["panel", "header"] }
                        },
                        "required": ["panel"],
                        "additionalProperties": true
                    }
                },
                "refreshAfterMs": { "type": "integer" }
            },
            "required": ["panels"],
            "additionalProperties": false
        }),
        "宣言パネルの取得。描画は PanelUi 描画器が行う",
    )]
}

/// 操作イベントを拡張の独自メソッドへ送る params。
/// `action` は `PanelUi::validate` を通った `<拡張ID>.*` の名前である。
pub fn action_params(
    action: &str,
    node: &str,
    item: Option<&str>,
    value: Option<&str>,
    workspace_root: Option<&str>,
) -> Value {
    let mut params = serde_json::json!({
        "action": action,
        "node": node,
    });
    if let Some(item) = item {
        params["item"] = Value::String(item.to_owned());
    }
    if let Some(value) = value {
        params["value"] = Value::String(value.to_owned());
    }
    if let Some(root) = workspace_root {
        params["workspaceRoot"] = Value::String(root.to_owned());
    }
    params
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample_panel() -> Value {
        json!({
            "schema": 1,
            "root": {
                "id": "dev.example.ui.root",
                "kind": "column",
                "children": [
                    {
                        "id": "dev.example.ui.run",
                        "kind": "button",
                        "label": { "source": "literal", "value": { "type": "text", "value": "Run" } },
                        "action": "dev.example.ui.run"
                    }
                ]
            }
        })
    }

    fn sample_state() -> Value {
        json!({
            "values": {
                "name": { "type": "text", "value": "" },
                "jobs": {
                    "type": "items",
                    "value": [
                        {
                            "key": "job-1",
                            "values": { "title": { "type": "text", "value": "nightly backup" } }
                        }
                    ]
                }
            }
        })
    }

    #[test]
    fn describe_result_keeps_panel_json_for_panel_ui_validation() {
        let result = json!({ "panels": [{ "panel": sample_panel(), "state": sample_state() }] });
        let parsed = parse_describe_result(&result).unwrap();
        assert_eq!(parsed.panels.len(), 1);
        assert_eq!(parsed.panels[0].panel["schema"], json!(1));
        assert!(parsed.panels[0].state.is_object());
    }

    #[test]
    fn describe_result_accepts_entries_without_state() {
        let result = json!({ "panels": [{ "panel": sample_panel() }] });
        let parsed = parse_describe_result(&result).unwrap();
        assert_eq!(parsed.panels[0].state, json!({}));
    }

    #[test]
    fn describe_result_rejects_non_object_panels() {
        assert_eq!(
            parse_describe_result(&json!({ "panels": ["dev.example.ui.root"] })),
            Err(UiError::Params)
        );
        assert_eq!(
            parse_describe_result(&json!({ "panels": [{ "state": sample_state() }] })),
            Err(UiError::Params)
        );
        assert_eq!(parse_describe_result(&json!({})), Err(UiError::Params));
    }

    #[test]
    fn ui_describe_is_a_read_method() {
        let methods = ui_methods();
        assert_eq!(methods.len(), 1);
        assert_eq!(methods[0].name, DESCRIBE_METHOD);
        assert_eq!(methods[0].effect, MethodEffect::Read);
        assert!(!methods[0].effect.requires_confirmation());
        assert_eq!(methods[0].params["additionalProperties"], json!(false));
        assert_eq!(methods[0].result["required"], json!(["panels"]));
    }

    #[test]
    fn action_params_carry_the_event_without_extra_keys() {
        let params = action_params(
            "dev.example.ui.run",
            "dev.example.ui.run",
            Some("row-1"),
            None,
            Some("/work/repo"),
        );
        assert_eq!(
            params,
            json!({
                "action": "dev.example.ui.run",
                "node": "dev.example.ui.run",
                "item": "row-1",
                "workspaceRoot": "/work/repo",
            })
        );
    }
}
