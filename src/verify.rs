//! OpenRPC 文書の契約検証。
//!
//! 拡張が出力した文書を、この SDK の契約と照合する。検証は次の 3 つ。
//!
//! 1. 形: OpenRPC の版、`info`、各メソッドの `name` / `params` / `result` と副作用属性。
//! 2. 名前空間: `sf.*` は本体標準のメソッドだけを名乗れる。それ以外は `<拡張ID>.*` の形。
//! 3. 標準との一致: `sf.*` の標準メソッドは、副作用属性・params・result を本体の標準契約と
//!    同じにする。拡張が標準の名前で別の意味を宣言すると、ここで落ちる。
//!
//! 戻り値は問題の一覧で、空なら合格である。

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::method::{MethodEffect, validate_method_name};
use crate::openrpc::{
    self, EFFECT_EXTENSION, MCP_EXTENSION, NOTIFICATIONS_EXTENSION, OPENRPC_VERSION,
};
use crate::{HOST_NAMESPACE_PREFIX, PROTOCOL_VERSION};

/// 文書を検証し、見つかった問題を返す。空なら契約に適合する。
pub fn verify_document(document: &Value) -> Vec<String> {
    let mut problems = Vec::new();
    let Some(root) = document.as_object() else {
        return vec!["文書がオブジェクトではない".to_owned()];
    };
    if root.get("openrpc").and_then(Value::as_str) != Some(OPENRPC_VERSION) {
        problems.push(format!("openrpc は {OPENRPC_VERSION} である必要がある"));
    }
    match document.get("info") {
        Some(info) => {
            if non_empty_string(&info["title"]).is_none() {
                problems.push("info.title が空、または文字列ではない".to_owned());
            }
            if info["version"].as_str() != Some(PROTOCOL_VERSION) {
                problems.push(format!(
                    "info.version は {PROTOCOL_VERSION} である必要がある"
                ));
            }
        }
        None => problems.push("info が無い".to_owned()),
    }

    let standard = openrpc::document();
    let mut seen = BTreeSet::new();
    match document.get("methods").and_then(Value::as_array) {
        Some(methods) => {
            for (index, method) in methods.iter().enumerate() {
                verify_method(index, method, &standard, &mut seen, &mut problems);
            }
        }
        None => problems.push("methods が配列ではない".to_owned()),
    }

    if let Some(notifications) = root.get(NOTIFICATIONS_EXTENSION) {
        match notifications.as_array() {
            Some(items) => {
                for (index, item) in items.iter().enumerate() {
                    let name = non_empty_string(&item["name"]);
                    match name {
                        Some(name) => check_name(name, &format!("通知[{index}]"), &mut problems),
                        None => {
                            problems.push(format!("通知[{index}].name が空、または文字列ではない"))
                        }
                    }
                    if item.get("params").and_then(Value::as_array).is_none() {
                        problems.push(format!("通知[{index}].params が配列ではない"));
                    }
                }
            }
            None => problems.push(format!("{NOTIFICATIONS_EXTENSION} が配列ではない")),
        }
    }
    problems
}

fn verify_method(
    index: usize,
    method: &Value,
    standard: &Value,
    seen: &mut BTreeSet<String>,
    problems: &mut Vec<String>,
) {
    let Some(name) = non_empty_string(&method["name"]) else {
        problems.push(format!("methods[{index}].name が空、または文字列ではない"));
        return;
    };
    let label = format!("methods[{index}] `{name}`");
    if !seen.insert(name.to_owned()) {
        problems.push(format!("{label}: メソッド名が重複している"));
    }
    check_name(name, &label, problems);

    let effect = method[EFFECT_EXTENSION].as_str().and_then(parse_effect);
    if effect.is_none() {
        problems.push(format!(
            "{label}: {EFFECT_EXTENSION} は read / write / destructive のいずれか"
        ));
    }
    verify_mcp(&label, name, method, problems);
    match method["params"].as_array() {
        Some(params) => {
            if !required_come_first(params) {
                problems.push(format!(
                    "{label}: 必須の params を任意より前に置く（OpenRPC 1.2.6）"
                ));
            }
        }
        None => problems.push(format!("{label}: params が配列ではない")),
    }
    if method["result"]["schema"].is_null() {
        problems.push(format!("{label}: result.schema が無い"));
    }

    if name.starts_with(HOST_NAMESPACE_PREFIX) {
        compare_with_standard(&label, name, method, standard, problems);
    }
}

/// `x-snowfairy-mcp` の形を確かめる。本体標準（`sf.*`）には付けられない。
fn verify_mcp(label: &str, name: &str, method: &Value, problems: &mut Vec<String>) {
    let Some(mcp) = method.get(MCP_EXTENSION) else {
        return;
    };
    if name.starts_with(HOST_NAMESPACE_PREFIX) {
        problems.push(format!("{label}: `sf.*` は {MCP_EXTENSION} を宣言できない"));
    }
    let Some(object) = mcp.as_object() else {
        problems.push(format!("{label}: {MCP_EXTENSION} が object ではない"));
        return;
    };
    for (key, value) in object {
        if !matches!(key.as_str(), "title" | "description") || !value.is_string() {
            problems.push(format!(
                "{label}: {MCP_EXTENSION} は文字列の title / description だけを持てる（`{key}`）"
            ));
        }
    }
}

/// `sf.*` のメソッドを本体標準と照合する。標準に無い名前は拡張が名乗れない。
fn compare_with_standard(
    label: &str,
    name: &str,
    method: &Value,
    standard: &Value,
    problems: &mut Vec<String>,
) {
    let Some(expected) = openrpc::method(standard, name) else {
        problems.push(format!(
            "{label}: `sf.*` は本体標準のメソッドだけを名乗れる"
        ));
        return;
    };
    if expected[EFFECT_EXTENSION] != method[EFFECT_EXTENSION] {
        problems.push(format!(
            "{label}: 副作用属性が標準と違う（標準 {}、宣言 {}）",
            expected[EFFECT_EXTENSION], method[EFFECT_EXTENSION]
        ));
    }
    if params_by_name(&expected["params"]) != params_by_name(&method["params"]) {
        problems.push(format!("{label}: params が標準契約と一致しない"));
    }
    if normalize_schema(&expected["result"]) != normalize_schema(&method["result"]) {
        problems.push(format!("{label}: result が標準契約と一致しない"));
    }
}

/// 名前空間の形を確かめる。`sf.` は本体の予約（標準は `compare_with_standard` で見る）。
/// それ以外は `<拡張ID>.<メソッド>` の形で、文字種と区切りは本体と同じ規則に従う。
fn check_name(name: &str, label: &str, problems: &mut Vec<String>) {
    if name.starts_with(HOST_NAMESPACE_PREFIX) {
        return;
    }
    if let Err(error) = validate_method_name(name) {
        problems.push(format!("{label}: `{name}` は使えない名前（{error:?}）"));
        return;
    }
    if !name.contains('.') {
        problems.push(format!(
            "{label}: `{name}` は `<拡張ID>.<メソッド>` の形ではない"
        ));
    }
}

/// params の並びは名前で比べる。並びの規則（必須を先）は `required_come_first` で別に見る。
fn params_by_name(params: &Value) -> BTreeMap<String, (bool, Value)> {
    params
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|param| {
            let name = param["name"].as_str()?.to_owned();
            let required = param["required"].as_bool().unwrap_or(false);
            Some((name, (required, param["schema"].clone())))
        })
        .collect()
}

/// 必須の params が任意の params より前に並んでいるか。
fn required_come_first(params: &[Value]) -> bool {
    let mut seen_optional = false;
    for param in params {
        if param["required"].as_bool() == Some(true) {
            if seen_optional {
                return false;
            }
        } else {
            seen_optional = true;
        }
    }
    true
}

/// 意味を変えない書き方の差を消してから比べる。空の `required` 配列は無いのと同じ。
fn normalize_schema(value: &Value) -> Value {
    match value {
        Value::Object(map) => Value::Object(
            map.iter()
                .filter(|(key, item)| {
                    !(key.as_str() == "required" && item.as_array().is_some_and(Vec::is_empty))
                })
                .map(|(key, item)| (key.clone(), normalize_schema(item)))
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.iter().map(normalize_schema).collect()),
        other => other.clone(),
    }
}

fn parse_effect(text: &str) -> Option<MethodEffect> {
    match text {
        "read" => Some(MethodEffect::Read),
        "write" => Some(MethodEffect::Write),
        "destructive" => Some(MethodEffect::Destructive),
        _ => None,
    }
}

fn non_empty_string(value: &Value) -> Option<&str> {
    value.as_str().filter(|text| !text.trim().is_empty())
}
