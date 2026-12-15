//! OpenRPC 文書。本体標準契約（`sf.*`）を JSON Schema と副作用属性つきで出力する。
//!
//! 拡張は接続後にこの文書を取得し、呼べるメソッドと各メソッドの副作用を
//! 機械可読に知る。副作用属性は OpenRPC 標準に無いため `x-snowfairy-effect`
//! として載せる（`read` / `write` / `destructive`）。文書はカタログから
//! 組み立て、メソッド名や効果の二重管理をしない。

use serde_json::{Value, json};

use crate::method::{MethodCatalog, MethodEffect, MethodScope, MethodSpec, NotificationSpec};
use crate::{PROTOCOL_VERSION, lifecycle, target, ui};

/// 出力する OpenRPC の版。
pub const OPENRPC_VERSION: &str = "1.2.6";
/// 副作用属性の拡張キー。
pub const EFFECT_EXTENSION: &str = "x-snowfairy-effect";
/// MCP ツールとしての公開宣言を載せる拡張キー。宣言したメソッドだけに付く。
pub const MCP_EXTENSION: &str = "x-snowfairy-mcp";
/// 通知一覧を載せる拡張キー。OpenRPC は通知を持たない。
pub const NOTIFICATIONS_EXTENSION: &str = "x-snowfairy-notifications";

/// 本体が定義する `sf.*` の全メソッド。名前空間の検証と重複検出をここで通す。
pub fn contract() -> MethodCatalog {
    let scope = MethodScope::Host;
    let mut catalog = MethodCatalog::new();
    for spec in lifecycle::lifecycle_methods()
        .into_iter()
        .chain(target::target_methods())
        .chain(ui::ui_methods())
    {
        catalog
            .insert(&scope, spec)
            .expect("the host contract declares valid method names");
    }
    catalog
}

/// 本体が送る `sf.*` の通知。
pub fn notifications() -> Vec<NotificationSpec> {
    target::target_notifications()
}

/// OpenRPC 文書。同じ入力からは同じ JSON を返す（key 順は BTreeMap 由来）。
pub fn document() -> Value {
    let methods: Vec<Value> = contract().iter().map(method_document).collect();
    let notifications: Vec<Value> = notifications()
        .into_iter()
        .map(|spec| {
            json!({
                "name": spec.name,
                "summary": spec.summary,
                "params": params(&spec.params),
            })
        })
        .collect();
    json!({
        "openrpc": OPENRPC_VERSION,
        "info": {
            "title": "Snowfairy Extension API",
            "version": PROTOCOL_VERSION,
            "description": "1 行 1 JSON-RPC 2.0 over stdio。'sf.*' は本体が定義する標準契約である。",
        },
        "methods": methods,
        NOTIFICATIONS_EXTENSION: notifications,
    })
}

fn method_document(spec: &MethodSpec) -> Value {
    let mut document = json!({
        "name": spec.name,
        "summary": spec.summary,
        "params": params(&spec.params),
        "result": {
            "name": "result",
            "schema": spec.result,
        },
        EFFECT_EXTENSION: spec.effect.as_str(),
    });
    if let Some(mcp) = &spec.mcp {
        document[MCP_EXTENSION] = serde_json::to_value(mcp).expect("McpExposure is plain data");
    }
    document
}

/// 拡張が宣言した独自メソッド（`<拡張ID>.*`）の OpenRPC 文書。
///
/// 標準契約の文書と形を揃えることで、Client は本体の機能と拡張の独自機能を
/// 同じ変換で UI へ落とせる。
pub fn extension_document(id: &str, methods: &MethodCatalog) -> Value {
    json!({
        "openrpc": OPENRPC_VERSION,
        "info": {
            "title": format!("Snowfairy Extension {id}"),
            "version": PROTOCOL_VERSION,
            "description": "拡張が宣言した独自メソッド。名前は '<拡張ID>.*' に限る。",
        },
        "methods": methods.iter().map(method_document).collect::<Vec<_>>(),
    })
}

/// object schema の `properties` / `required` を OpenRPC の params 配列へ開く。
///
/// params は配列で表すため、schema をそのまま渡さず property 単位へ分解する。
/// OpenRPC 1.2.6 は必須の位置引数を任意より前に置くことを求めるため、必須と任意を
/// 分けてから並べる。並びは名前順で固定し、`serde_json` の feature 統合
/// （`preserve_order`）で map の順が変わっても文書が変わらないようにする。
fn params(schema: &Value) -> Vec<Value> {
    let required: Vec<&str> = schema["required"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let Some(properties) = schema["properties"].as_object() else {
        return Vec::new();
    };
    let mut required_params = Vec::new();
    let mut optional_params = Vec::new();
    for (name, property) in properties {
        let is_required = required.contains(&name.as_str());
        let param = json!({
            "name": name,
            "schema": property,
            "required": is_required,
        });
        if is_required {
            required_params.push((name.as_str(), param));
        } else {
            optional_params.push((name.as_str(), param));
        }
    }
    required_params.sort_by(|left, right| left.0.cmp(right.0));
    optional_params.sort_by(|left, right| left.0.cmp(right.0));
    required_params
        .into_iter()
        .chain(optional_params)
        .map(|(_, param)| param)
        .collect()
}

/// 文書中の 1 メソッドを名前で引く。
pub fn method<'a>(document: &'a Value, name: &str) -> Option<&'a Value> {
    document["methods"]
        .as_array()?
        .iter()
        .find(|method| method["name"] == Value::String(name.to_owned()))
}

/// メソッドの副作用属性を文書から読む。属性が無い実装は受け付けない。
pub fn effect_of(document: &Value, name: &str) -> Option<MethodEffect> {
    match method(document, name)?[EFFECT_EXTENSION].as_str()? {
        "read" => Some(MethodEffect::Read),
        "write" => Some(MethodEffect::Write),
        "destructive" => Some(MethodEffect::Destructive),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
