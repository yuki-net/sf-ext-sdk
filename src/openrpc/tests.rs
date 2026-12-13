use super::*;

#[test]
fn document_describes_every_host_method_with_an_effect() {
    let document = document();
    assert_eq!(document["openrpc"], json!(OPENRPC_VERSION));
    assert_eq!(document["info"]["version"], json!(PROTOCOL_VERSION));
    let methods = document["methods"].as_array().unwrap();
    assert_eq!(methods.len(), contract().len());
    assert_eq!(methods.len(), 18, "2 lifecycle + 15 target + 1 ui");
    for method in methods {
        let name = method["name"].as_str().unwrap();
        assert!(name.starts_with("sf."), "{name}");
        let effect = method[EFFECT_EXTENSION].as_str().unwrap();
        assert!(
            matches!(effect, "read" | "write" | "destructive"),
            "{name}: {effect}"
        );
        assert!(!method["summary"].as_str().unwrap_or_default().is_empty());
        assert_eq!(
            method["result"]["schema"]["type"],
            json!("object"),
            "{name}"
        );
    }
}

/// params は OpenRPC の配列形式へ開く。schema の properties と required が
/// そのまま対応していないと、拡張が組み立てる payload と食い違う。
#[test]
fn params_are_expanded_from_the_object_schema() {
    let document = document();
    let open = method(&document, target::TERM_OPEN_METHOD).unwrap();
    let params = open["params"].as_array().unwrap();
    let names: Vec<&str> = params
        .iter()
        .map(|param| param["name"].as_str().unwrap())
        .collect();
    let required: Vec<&str> = params
        .iter()
        .filter(|param| param["required"] == json!(true))
        .map(|param| param["name"].as_str().unwrap())
        .collect();

    // 名前の集合は schema の property と一致する。並びは OpenRPC の規則で決まるため
    // 集合として比べ、`serde_json` の feature 統合に依存させない。
    let mut sorted = names.clone();
    sorted.sort_unstable();
    assert_eq!(sorted, vec!["columns", "cwd", "rows", "targetId"]);
    assert_eq!(required, vec!["columns", "rows", "targetId"]);
    assert_eq!(
        open["result"]["schema"]["properties"]["terminalId"]["type"],
        json!("string")
    );
}

/// OpenRPC 1.2.6 は必須の位置引数を任意より前に置くことを求める。
#[test]
fn required_params_come_before_optional_ones() {
    let document = document();
    for method in document["methods"].as_array().unwrap() {
        let mut seen_optional = false;
        for param in method["params"].as_array().unwrap() {
            let required = param["required"] == json!(true);
            // 任意を 1 つでも見た後ろに必須が来てはいけない。
            assert!(
                !(seen_optional && required),
                "{}: 必須の引数が任意の後ろにある",
                method["name"]
            );
            seen_optional |= !required;
        }
    }
}

#[test]
fn effects_survive_the_round_trip_through_the_document() {
    let document = document();
    assert_eq!(
        effect_of(&document, target::LIST_METHOD),
        Some(MethodEffect::Read)
    );
    assert_eq!(
        effect_of(&document, target::FS_WRITE_METHOD),
        Some(MethodEffect::Write)
    );
    assert_eq!(
        effect_of(&document, lifecycle::SHUTDOWN_METHOD),
        Some(MethodEffect::Destructive)
    );
    assert_eq!(effect_of(&document, "dev.example.run"), None);
    assert_eq!(effect_of(&document, target::OUTPUT_NOTIFICATION), None);
}

#[test]
fn destructive_operations_are_explicit() {
    let document = document();
    let mut destructive: Vec<String> = document["methods"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|method| method[EFFECT_EXTENSION] == json!("destructive"))
        .map(|method| method["name"].as_str().unwrap().to_owned())
        .collect();
    destructive.sort();
    assert_eq!(
        destructive,
        vec![
            lifecycle::SHUTDOWN_METHOD.to_owned(),
            target::DESTROY_METHOD.to_owned(),
            target::EXEC_CANCEL_METHOD.to_owned(),
        ]
    );
}

#[test]
fn notifications_carry_the_target_id() {
    let document = document();
    let notifications = document[NOTIFICATIONS_EXTENSION].as_array().unwrap();
    assert_eq!(notifications.len(), super::notifications().len());
    assert_eq!(notifications.len(), 3);
    for notification in notifications {
        let name = notification["name"].as_str().unwrap();
        assert!(name.starts_with("sf.target."), "{name}");
        let has_target = notification["params"]
            .as_array()
            .unwrap()
            .iter()
            .any(|param| param["name"] == json!("targetId"));
        assert!(has_target, "{name} must carry targetId");
    }
    // 通知は応答を持たないため result を載せない。
    assert!(
        notifications
            .iter()
            .all(|notification| notification.get("result").is_none())
    );
}

#[test]
fn document_is_stable_across_calls() {
    assert_eq!(document(), document());
    let value = document();
    let text = serde_json::to_string(&value).unwrap();
    assert!(!text.contains('\n'));
    assert_eq!(serde_json::from_str::<Value>(&text).unwrap(), value);
}

#[test]
fn lifecycle_entry_points_are_in_the_document() {
    let document = document();
    for name in [lifecycle::INIT_METHOD, lifecycle::SHUTDOWN_METHOD] {
        let method = method(&document, name).expect("lifecycle method must be declared");
        assert_eq!(method[EFFECT_EXTENSION].as_str().unwrap(), {
            if name == lifecycle::INIT_METHOD {
                "write"
            } else {
                "destructive"
            }
        });
    }
    assert!(method(&document, "sf.target.unknown").is_none());
}
