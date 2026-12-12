use super::*;

#[test]
fn filesystem_payloads_match_their_schemas() {
    let read = TargetFsReadParams {
        target_id: "target-1".into(),
        path: "src/lib.rs".into(),
    };
    assert_matches(
        &spec(FS_READ_METHOD).params,
        &serde_json::to_value(&read).unwrap(),
        "fs.read params",
    );
    let read_result = TargetFsReadResult {
        path: "src/lib.rs".into(),
        bytes_base64: "aGVsbG8=".into(),
    };
    let value = serde_json::to_value(&read_result).unwrap();
    assert_eq!(value["bytesBase64"], json!("aGVsbG8="));
    assert_matches(&spec(FS_READ_METHOD).result, &value, "fs.read result");
    let write = TargetFsWriteParams {
        target_id: "target-1".into(),
        path: "src/lib.rs".into(),
        bytes_base64: "aGVsbG8=".into(),
    };
    assert_matches(
        &spec(FS_WRITE_METHOD).params,
        &serde_json::to_value(&write).unwrap(),
        "fs.write params",
    );
    assert_matches(
        &spec(GIT_DIFF_METHOD).params,
        &serde_json::to_value(TargetGitDiffParams {
            target_id: "target-1".into(),
            path: None,
            staged: true,
        })
        .unwrap(),
        "git.diff params",
    );
    assert_matches(
        &spec(GIT_DIFF_METHOD).result,
        &serde_json::to_value(TargetGitDiffResult {
            patch: "diff --git a/x b/x\n".into(),
        })
        .unwrap(),
        "git.diff result",
    );
}

#[test]
fn notifications_match_their_schemas() {
    let output = TargetOutputNotification {
        target_id: "target-1".into(),
        stream: TargetStream::Terminal {
            terminal_id: "term-1".into(),
        },
        data: "$ ".into(),
    };
    let value = serde_json::to_value(&output).unwrap();
    assert_eq!(value["type"], json!("terminal"));
    assert_eq!(value["terminalId"], json!("term-1"));
    assert_matches(
        &notification(OUTPUT_NOTIFICATION).params,
        &value,
        "target.output",
    );
    let exited = TargetExitedNotification {
        target_id: "target-1".into(),
        stream: TargetStream::Exec {
            exec_id: "exec-1".into(),
        },
        code: 0,
    };
    let value = serde_json::to_value(&exited).unwrap();
    assert_eq!(value["type"], json!("exec"));
    assert_eq!(value["execId"], json!("exec-1"));
    assert_matches(
        &notification(EXITED_NOTIFICATION).params,
        &value,
        "target.exited",
    );
    assert_matches(
        &notification(CHANGED_NOTIFICATION).params,
        &serde_json::to_value(TargetChangedNotification {
            target_id: "target-1".into(),
            status: TargetStatus::Failed,
        })
        .unwrap(),
        "target.changed",
    );
    for notification_spec in target_notifications() {
        assert!(notification_spec.name.starts_with("sf.target."));
        assert!(
            notification_spec.params["required"]
                .as_array()
                .is_some_and(|required| required.iter().any(|key| key == "targetId")),
            "{} must carry targetId",
            notification_spec.name
        );
    }
}

#[test]
fn target_status_reports_usable_and_terminal_states() {
    assert!(TargetStatus::Ready.is_usable());
    assert!(!TargetStatus::Starting.is_usable());
    assert!(TargetStatus::Stopped.is_terminal());
    assert!(TargetStatus::Failed.is_terminal());
    assert!(!TargetStatus::Ready.is_terminal());
    assert_eq!(
        serde_json::to_string(&TargetStatus::Failed).unwrap(),
        "\"failed\""
    );
}
