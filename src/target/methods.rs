//! `sf.target.*` の OpenRPC 定義。params / result の JSON Schema と副作用属性を持つ。

use serde_json::{Value, json};

use super::*;
use crate::method::{MethodEffect, MethodSpec, NotificationSpec};

fn object(properties: Value, required: &[&str]) -> Value {
    json!({
        "type": "object",
        "properties": properties,
        "required": required,
        "additionalProperties": false
    })
}

fn empty_object() -> Value {
    object(json!({}), &[])
}

fn target_id() -> Value {
    json!({ "type": "string", "maxLength": MAX_ID_BYTES })
}

fn relative_path() -> Value {
    json!({ "type": "string" })
}

fn columns() -> Value {
    json!({ "type": "integer", "minimum": 1, "maximum": 1000 })
}

fn rows() -> Value {
    json!({ "type": "integer", "minimum": 1, "maximum": 1000 })
}

fn target_descriptor() -> Value {
    object(
        json!({
            "targetId": target_id(),
            "label": { "type": "string" },
            "kind": { "type": "string" },
            "status": { "type": "string", "enum": ["starting", "ready", "stopped", "failed"] }
        }),
        &["targetId", "label", "kind", "status"],
    )
}

/// Target 契約の全メソッド。順序は一覧・作成・破棄を先に置く。
pub fn target_methods() -> Vec<MethodSpec> {
    vec![
        MethodSpec::new(
            LIST_METHOD,
            MethodEffect::Read,
            empty_object(),
            object(
                json!({ "targets": { "type": "array", "items": target_descriptor() } }),
                &["targets"],
            ),
            "拡張が提供する Target の一覧",
        ),
        MethodSpec::new(
            CREATE_METHOD,
            MethodEffect::Write,
            object(
                json!({
                    "kind": { "type": "string" },
                    "label": { "type": "string" }
                }),
                &["kind"],
            ),
            object(json!({ "target": target_descriptor() }), &["target"]),
            "Target を作る",
        ),
        MethodSpec::new(
            DESTROY_METHOD,
            MethodEffect::Destructive,
            object(json!({ "targetId": target_id() }), &["targetId"]),
            empty_object(),
            "Target を壊し、配下のプロセスと資源を回収する",
        ),
        MethodSpec::new(
            STATUS_METHOD,
            MethodEffect::Read,
            object(json!({ "targetId": target_id() }), &["targetId"]),
            object(
                json!({
                    "status": { "type": "string", "enum": ["starting", "ready", "stopped", "failed"] }
                }),
                &["status"],
            ),
            "Target の現在の状態",
        ),
        MethodSpec::new(
            PORTS_METHOD,
            MethodEffect::Read,
            object(json!({ "targetId": target_id() }), &["targetId"]),
            object(
                json!({
                    "ports": {
                        "type": "array",
                        "items": object(
                            json!({
                                "port": { "type": "integer", "minimum": 1, "maximum": 65535 },
                                "protocol": { "type": "string", "enum": ["tcp", "udp"] },
                                "address": { "type": "string" },
                                "label": { "type": "string" }
                            }),
                            &["port", "protocol", "address"],
                        )
                    }
                }),
                &["ports"],
            ),
            "Target が公開している port",
        ),
        MethodSpec::new(
            EXEC_START_METHOD,
            MethodEffect::Write,
            object(
                json!({
                    "targetId": target_id(),
                    "program": { "type": "string" },
                    "args": { "type": "array", "items": { "type": "string" } },
                    "cwd": relative_path()
                }),
                &["targetId", "program"],
            ),
            object(json!({ "execId": target_id() }), &["execId"]),
            "Target 内でコマンドを開始する",
        ),
        MethodSpec::new(
            EXEC_CANCEL_METHOD,
            MethodEffect::Destructive,
            object(
                json!({ "targetId": target_id(), "execId": target_id() }),
                &["targetId", "execId"],
            ),
            empty_object(),
            "Target 内のコマンドを取り消す",
        ),
        MethodSpec::new(
            TERM_OPEN_METHOD,
            MethodEffect::Write,
            object(
                json!({ "targetId": target_id(), "cwd": relative_path(), "columns": columns(), "rows": rows() }),
                &["targetId", "columns", "rows"],
            ),
            object(json!({ "terminalId": target_id() }), &["terminalId"]),
            "Target 内に PTY を開く",
        ),
        MethodSpec::new(
            TERM_INPUT_METHOD,
            MethodEffect::Write,
            object(
                json!({
                    "targetId": target_id(),
                    "terminalId": target_id(),
                    "data": { "type": "string" }
                }),
                &["targetId", "terminalId", "data"],
            ),
            empty_object(),
            "PTY へ入力する",
        ),
        MethodSpec::new(
            TERM_RESIZE_METHOD,
            MethodEffect::Write,
            object(
                json!({
                    "targetId": target_id(),
                    "terminalId": target_id(),
                    "columns": columns(),
                    "rows": rows()
                }),
                &["targetId", "terminalId", "columns", "rows"],
            ),
            empty_object(),
            "PTY をリサイズする",
        ),
        MethodSpec::new(
            TERM_CLOSE_METHOD,
            MethodEffect::Write,
            object(
                json!({ "targetId": target_id(), "terminalId": target_id() }),
                &["targetId", "terminalId"],
            ),
            empty_object(),
            "PTY を閉じる",
        ),
        MethodSpec::new(
            FS_READ_METHOD,
            MethodEffect::Read,
            object(
                json!({ "targetId": target_id(), "path": relative_path() }),
                &["targetId", "path"],
            ),
            object(
                json!({
                    "path": relative_path(),
                    "bytesBase64": { "type": "string", "contentEncoding": "base64" }
                }),
                &["path", "bytesBase64"],
            ),
            "Target 内のファイルを読む",
        ),
        MethodSpec::new(
            FS_WRITE_METHOD,
            MethodEffect::Write,
            object(
                json!({
                    "targetId": target_id(),
                    "path": relative_path(),
                    "bytesBase64": { "type": "string", "contentEncoding": "base64" }
                }),
                &["targetId", "path", "bytesBase64"],
            ),
            empty_object(),
            "Target 内のファイルを書く",
        ),
        MethodSpec::new(
            GIT_STATUS_METHOD,
            MethodEffect::Read,
            object(
                json!({ "targetId": target_id(), "path": relative_path() }),
                &["targetId"],
            ),
            object(
                json!({
                    "entries": {
                        "type": "array",
                        "items": object(
                            json!({
                                "path": relative_path(),
                                "index": { "type": "string" },
                                "worktree": { "type": "string" }
                            }),
                            &["path", "index", "worktree"],
                        )
                    }
                }),
                &["entries"],
            ),
            "Target の Git status",
        ),
        MethodSpec::new(
            GIT_DIFF_METHOD,
            MethodEffect::Read,
            object(
                json!({
                    "targetId": target_id(),
                    "path": relative_path(),
                    "staged": { "type": "boolean" }
                }),
                &["targetId"],
            ),
            object(json!({ "patch": { "type": "string" } }), &["patch"]),
            "Target の Git diff",
        ),
    ]
}

/// 拡張から Host へ流す通知。応答を持たない。
pub fn target_notifications() -> Vec<NotificationSpec> {
    vec![
        NotificationSpec::new(
            OUTPUT_NOTIFICATION,
            object(
                json!({
                    "targetId": target_id(),
                    "type": { "type": "string", "enum": ["terminal", "exec"] },
                    "terminalId": target_id(),
                    "execId": target_id(),
                    "data": { "type": "string" }
                }),
                &["targetId", "type", "data"],
            ),
            "PTY / コマンドの出力",
        ),
        NotificationSpec::new(
            CHANGED_NOTIFICATION,
            object(
                json!({
                    "targetId": target_id(),
                    "status": { "type": "string", "enum": ["starting", "ready", "stopped", "failed"] }
                }),
                &["targetId", "status"],
            ),
            "Target の状態変化",
        ),
        NotificationSpec::new(
            EXITED_NOTIFICATION,
            object(
                json!({
                    "targetId": target_id(),
                    "type": { "type": "string", "enum": ["terminal", "exec"] },
                    "terminalId": target_id(),
                    "execId": target_id(),
                    "code": { "type": "integer" }
                }),
                &["targetId", "type", "code"],
            ),
            "コマンド / PTY の終了",
        ),
    ]
}
