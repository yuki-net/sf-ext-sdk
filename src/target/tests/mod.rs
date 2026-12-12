use super::*;
use crate::method::{MethodEffect, MethodSpec, NotificationSpec};
use serde_json::{Value, json};

fn properties(schema: &Value) -> Vec<String> {
    schema["properties"]
        .as_object()
        .map(|object| object.keys().cloned().collect())
        .unwrap_or_default()
}

/// payload の値が schema の `type` と合うか。`integer` は `number` の部分集合。
fn type_matches(schema_type: &str, value: &Value) -> bool {
    let actual = match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
        Value::Number(number) => {
            if schema_type == "integer" && number.is_i64() {
                "integer"
            } else {
                "number"
            }
        }
    };
    actual == schema_type
}

/// サンプル payload と schema の突き合わせ。型へ field を足して schema を忘れると落ちるし、
/// schema が要求する field をサンプルが持たなければ落ちる。値の型が schema と違う場合も
/// 落とす（`columns` を integer から string へ変えた、など）。
///
/// 入れ子の object / array の中身までは見ない。トップレベルの property の存在・必須・
/// 型だけを対象にする。
fn assert_matches(schema: &Value, payload: &Value, label: &str) {
    let declared = properties(schema);
    let Value::Object(map) = payload else {
        panic!("{label}: payload must be a JSON object");
    };
    for (key, value) in map {
        assert!(
            declared.contains(key),
            "{label}: schema lacks property {key:?} (declared: {declared:?})"
        );
        if let Some(schema_type) = schema["properties"][key]["type"].as_str() {
            assert!(
                type_matches(schema_type, value),
                "{label}: {key} is {value} but schema says {schema_type}"
            );
        }
    }
    for key in schema["required"].as_array().into_iter().flatten() {
        let key = key.as_str().unwrap_or_default();
        assert!(
            map.contains_key(key),
            "{label}: sample payload lacks required {key:?}"
        );
    }
}

fn spec(name: &str) -> MethodSpec {
    target_methods()
        .into_iter()
        .find(|spec| spec.name == name)
        .expect("method must be declared")
}

fn notification(name: &str) -> NotificationSpec {
    target_notifications()
        .into_iter()
        .find(|spec| spec.name == name)
        .expect("notification must be declared")
}

#[test]
fn every_target_method_has_params_result_and_effect() {
    let methods = target_methods();
    assert_eq!(methods.len(), 15);
    for method in &methods {
        assert!(method.name.starts_with("sf.target."));
        assert_eq!(method.params["type"], json!("object"), "{}", method.name);
        assert_eq!(method.result["type"], json!("object"), "{}", method.name);
        assert!(!method.summary.is_empty());
        // params が空でも一覧性のため properties を必ず持つ。
        assert!(method.params["properties"].is_object(), "{}", method.name);
        assert!(method.result["properties"].is_object(), "{}", method.name);
    }
}

#[test]
fn effects_mark_the_destructive_operations() {
    let methods = target_methods();
    let destructive: Vec<&str> = methods
        .iter()
        .filter(|method| method.effect.requires_confirmation())
        .map(|method| method.name.as_str())
        .collect();
    assert_eq!(destructive, vec![DESTROY_METHOD, EXEC_CANCEL_METHOD]);
    assert_eq!(spec(LIST_METHOD).effect, MethodEffect::Read);
    assert_eq!(spec(FS_WRITE_METHOD).effect, MethodEffect::Write);
    assert_eq!(spec(PORTS_METHOD).effect, MethodEffect::Read);
}

#[test]
fn git_methods_live_inside_the_target_contract() {
    for name in [GIT_STATUS_METHOD, GIT_DIFF_METHOD] {
        assert_eq!(spec(name).effect, MethodEffect::Read);
    }
    let status = TargetGitStatusResult {
        entries: vec![TargetGitEntry {
            path: "src/lib.rs".into(),
            index: "M".into(),
            worktree: " ".into(),
        }],
    };
    assert_matches(
        &spec(GIT_STATUS_METHOD).result,
        &serde_json::to_value(&status).unwrap(),
        "git.status result",
    );
}

#[test]
fn list_and_create_payloads_match_their_schemas() {
    let listed = TargetListResult {
        targets: vec![TargetDescriptor {
            target_id: "target-1".into(),
            label: "sandbox".into(),
            kind: "sandbox".into(),
            status: TargetStatus::Ready,
        }],
    };
    assert_matches(
        &spec(LIST_METHOD).result,
        &serde_json::to_value(&listed).unwrap(),
        "list result",
    );
    let created = TargetCreateResult {
        target: listed.targets[0].clone(),
    };
    assert_matches(
        &spec(CREATE_METHOD).result,
        &serde_json::to_value(&created).unwrap(),
        "create result",
    );
    let params = TargetCreateParams {
        kind: "sandbox".into(),
        label: Some("sandbox".into()),
    };
    assert_matches(
        &spec(CREATE_METHOD).params,
        &serde_json::to_value(&params).unwrap(),
        "create params",
    );
}

#[test]
fn target_params_carry_the_target_id() {
    let params = TargetParams {
        target_id: "target-1".into(),
    };
    let value = serde_json::to_value(&params).unwrap();
    assert_eq!(value["targetId"], json!("target-1"));
    for method in [DESTROY_METHOD, STATUS_METHOD, PORTS_METHOD] {
        assert_matches(&spec(method).params, &value, method);
    }
    assert_matches(
        &spec(STATUS_METHOD).result,
        &serde_json::to_value(TargetStatusResult {
            status: TargetStatus::Starting,
        })
        .unwrap(),
        "status result",
    );
    assert_matches(
        &spec(PORTS_METHOD).result,
        &serde_json::to_value(TargetPortsResult {
            ports: vec![TargetPort {
                port: 3000,
                protocol: "tcp".into(),
                address: "127.0.0.1".into(),
                label: Some("dev server".into()),
            }],
        })
        .unwrap(),
        "ports result",
    );
}

#[test]
fn exec_payloads_match_their_schemas() {
    let start = TargetExecStartParams {
        target_id: "target-1".into(),
        program: "cargo".into(),
        args: vec!["test".into()],
        cwd: Some("crates/app".into()),
    };
    assert_matches(
        &spec(EXEC_START_METHOD).params,
        &serde_json::to_value(&start).unwrap(),
        "exec.start params",
    );
    assert_matches(
        &spec(EXEC_START_METHOD).result,
        &serde_json::to_value(TargetExecStartResult {
            exec_id: "exec-1".into(),
        })
        .unwrap(),
        "exec.start result",
    );
    let cancel = TargetExecCancelParams {
        target_id: "target-1".into(),
        exec_id: "exec-1".into(),
    };
    assert_matches(
        &spec(EXEC_CANCEL_METHOD).params,
        &serde_json::to_value(&cancel).unwrap(),
        "exec.cancel params",
    );
}

#[test]
fn terminal_payloads_match_their_schemas() {
    let open = TargetTermOpenParams {
        target_id: "target-1".into(),
        cwd: None,
        columns: 80,
        rows: 24,
    };
    assert_matches(
        &spec(TERM_OPEN_METHOD).params,
        &serde_json::to_value(&open).unwrap(),
        "term.open params",
    );
    assert_matches(
        &spec(TERM_OPEN_METHOD).result,
        &serde_json::to_value(TargetTermOpenResult {
            terminal_id: "term-1".into(),
        })
        .unwrap(),
        "term.open result",
    );
    let input = TargetTermInputParams {
        target_id: "target-1".into(),
        terminal_id: "term-1".into(),
        data: "ls\r".into(),
    };
    assert_matches(
        &spec(TERM_INPUT_METHOD).params,
        &serde_json::to_value(&input).unwrap(),
        "term.input params",
    );
    let resize = TargetTermResizeParams {
        target_id: "target-1".into(),
        terminal_id: "term-1".into(),
        columns: 120,
        rows: 40,
    };
    assert_matches(
        &spec(TERM_RESIZE_METHOD).params,
        &serde_json::to_value(&resize).unwrap(),
        "term.resize params",
    );
    let close = TargetTermCloseParams {
        target_id: "target-1".into(),
        terminal_id: "term-1".into(),
    };
    assert_matches(
        &spec(TERM_CLOSE_METHOD).params,
        &serde_json::to_value(&close).unwrap(),
        "term.close params",
    );
}

mod payloads;
