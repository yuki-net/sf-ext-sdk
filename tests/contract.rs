//! 契約の整合性と OpenRPC 検証の統合テスト。

use std::path::PathBuf;
use std::process::Command;

use serde_json::{Value, json};

use sf_ext_sdk::target;
use sf_ext_sdk::verify::verify_document;
use sf_ext_sdk::{lifecycle, openrpc};

fn standard() -> Value {
    openrpc::document()
}

fn methods_mut(document: &mut Value) -> &mut Vec<Value> {
    document["methods"].as_array_mut().expect("methods は配列")
}

fn extension_method(name: &str, effect: &str) -> Value {
    json!({
        "name": name,
        "summary": "テスト用の独自メソッド",
        "params": [],
        "result": {"name": "result", "schema": {"type": "object"}},
        "x-snowfairy-effect": effect,
    })
}

fn method_named<'a>(document: &'a mut Value, name: &str) -> &'a mut Value {
    methods_mut(document)
        .iter_mut()
        .find(|method| method["name"] == name)
        .expect("標準文書に含まれるメソッド")
}

#[test]
fn standard_document_verifies_against_itself() {
    assert_eq!(verify_document(&standard()), Vec::<String>::new());
}

#[test]
fn every_named_target_method_is_in_the_host_catalog() {
    // 定数とカタログのずれ（片方だけ直した）を検出する。
    let names = [
        target::LIST_METHOD,
        target::CREATE_METHOD,
        target::DESTROY_METHOD,
        target::STATUS_METHOD,
        target::PORTS_METHOD,
        target::EXEC_START_METHOD,
        target::EXEC_CANCEL_METHOD,
        target::TERM_OPEN_METHOD,
        target::TERM_INPUT_METHOD,
        target::TERM_RESIZE_METHOD,
        target::TERM_CLOSE_METHOD,
        target::FS_READ_METHOD,
        target::FS_WRITE_METHOD,
        target::GIT_STATUS_METHOD,
        target::GIT_DIFF_METHOD,
    ];
    let catalog = openrpc::contract();
    for name in names {
        assert!(catalog.get(name).is_some(), "{name} がカタログに無い");
    }
    assert_eq!(
        standard()["methods"].as_array().map(Vec::len),
        Some(catalog.len())
    );
}

#[test]
fn accepts_an_extension_method_in_its_own_namespace() {
    let mut document = standard();
    methods_mut(&mut document).push(extension_method("sf-ext-demo.ping", "read"));
    assert_eq!(verify_document(&document), Vec::<String>::new());
}

#[test]
fn rejects_an_unknown_host_method() {
    let mut document = standard();
    methods_mut(&mut document).push(extension_method("sf.target.nope", "read"));
    let problems = verify_document(&document);
    assert!(
        problems.iter().any(|problem| problem.contains("本体標準")),
        "{problems:?}"
    );
}

#[test]
fn rejects_a_standard_method_with_a_different_side_effect() {
    let mut document = standard();
    method_named(&mut document, target::LIST_METHOD)["x-snowfairy-effect"] = json!("destructive");
    let problems = verify_document(&document);
    assert!(
        problems
            .iter()
            .any(|problem| problem.contains("副作用属性")),
        "{problems:?}"
    );
}

#[test]
fn rejects_a_standard_method_with_a_different_params_schema() {
    let mut document = standard();
    method_named(&mut document, target::CREATE_METHOD)["params"] = json!([]);
    let problems = verify_document(&document);
    assert!(
        problems.iter().any(|problem| problem.contains("params")),
        "{problems:?}"
    );
}

#[test]
fn rejects_a_method_without_a_known_side_effect() {
    let mut document = standard();
    methods_mut(&mut document).push(extension_method("sf-ext-demo.ping", "maybe"));
    let problems = verify_document(&document);
    assert!(
        problems
            .iter()
            .any(|problem| problem.contains("read / write / destructive")),
        "{problems:?}"
    );
}

#[test]
fn accepts_underscores_in_an_extension_method_name() {
    let mut document = standard();
    methods_mut(&mut document).push(extension_method("sf-ext-demo.prune_stray", "destructive"));
    assert_eq!(verify_document(&document), Vec::<String>::new());
}

#[test]
fn compares_standard_params_by_name_not_by_position() {
    // 必須どうしの並びを入れ替えても、名前と schema が同じなら標準との不一致にはならない。
    let mut document = standard();
    let params = method_named(&mut document, target::TERM_OPEN_METHOD)["params"]
        .as_array_mut()
        .expect("配列");
    params.swap(0, 1);
    let problems = verify_document(&document);
    assert!(
        problems
            .iter()
            .all(|problem| !problem.contains("params が標準契約と一致しない")),
        "{problems:?}"
    );
    assert!(problems.is_empty(), "{problems:?}");
}

#[test]
fn rejects_an_optional_param_placed_before_a_required_one() {
    let mut document = standard();
    let params = method_named(&mut document, target::EXEC_START_METHOD)["params"]
        .as_array_mut()
        .expect("配列");
    // 標準は [program, targetId, args, cwd]。任意の args を必須より前へ出す。
    let args = params.remove(2);
    params.insert(0, args);
    let problems = verify_document(&document);
    assert!(
        problems
            .iter()
            .any(|problem| problem.contains("必須の params")),
        "{problems:?}"
    );
}

#[test]
fn treats_an_empty_required_list_as_no_required_list() {
    let mut document = standard();
    // `shutdown` の result は required を持たない。空の required を足しても意味は同じ。
    method_named(&mut document, lifecycle::SHUTDOWN_METHOD)["result"]["schema"]["required"] =
        json!([]);
    assert_eq!(verify_document(&document), Vec::<String>::new());
}

#[test]
fn rejects_dropping_a_required_field_from_a_standard_result() {
    let mut document = standard();
    method_named(&mut document, target::FS_READ_METHOD)["result"]["schema"]["required"] = json!([]);
    let problems = verify_document(&document);
    assert!(
        problems.iter().any(|problem| problem.contains("result")),
        "{problems:?}"
    );
}

#[test]
fn rejects_a_duplicate_method_name() {
    let mut document = standard();
    methods_mut(&mut document).push(extension_method("sf-ext-demo.ping", "read"));
    methods_mut(&mut document).push(extension_method("sf-ext-demo.ping", "read"));
    let problems = verify_document(&document);
    assert!(
        problems.iter().any(|problem| problem.contains("重複")),
        "{problems:?}"
    );
}

#[test]
fn rejects_an_extension_name_without_a_namespace() {
    let mut document = standard();
    methods_mut(&mut document).push(extension_method("ping", "read"));
    let problems = verify_document(&document);
    assert!(
        problems.iter().any(|problem| problem.contains("拡張ID")),
        "{problems:?}"
    );
}

#[test]
fn rejects_a_wrong_openrpc_version_and_protocol_version() {
    let mut document = standard();
    document["openrpc"] = json!("1.0.0");
    document["info"]["version"] = json!("1.0");
    let problems = verify_document(&document);
    assert!(
        problems.iter().any(|problem| problem.contains("openrpc")),
        "{problems:?}"
    );
    assert!(
        problems
            .iter()
            .any(|problem| problem.contains("info.version")),
        "{problems:?}"
    );
}

fn write_document(name: &str, document: &Value) -> PathBuf {
    let path = std::env::temp_dir().join(format!("sf-ext-sdk-{}-{name}.json", std::process::id()));
    std::fs::write(&path, serde_json::to_vec(document).expect("JSON にできる")).expect("書ける");
    path
}

#[test]
fn cli_exits_zero_for_a_conforming_document() {
    let path = write_document("ok", &standard());
    let status = Command::new(env!("CARGO_BIN_EXE_sf-ext-sdk-verify"))
        .arg(&path)
        .status()
        .expect("CLI が動く");
    std::fs::remove_file(&path).ok();
    assert_eq!(status.code(), Some(0));
}

#[test]
fn cli_exits_one_for_a_document_that_drifted() {
    let mut document = standard();
    method_named(&mut document, target::LIST_METHOD)["x-snowfairy-effect"] = json!("write");
    let path = write_document("drift", &document);
    let status = Command::new(env!("CARGO_BIN_EXE_sf-ext-sdk-verify"))
        .arg(&path)
        .status()
        .expect("CLI が動く");
    std::fs::remove_file(&path).ok();
    assert_eq!(status.code(), Some(1));
}

#[test]
fn cli_exits_two_on_usage_error() {
    let status = Command::new(env!("CARGO_BIN_EXE_sf-ext-sdk-verify"))
        .status()
        .expect("CLI が動く");
    assert_eq!(status.code(), Some(2));
}

#[test]
fn mcp_exposure_is_verified_and_round_trips_through_the_document() {
    let mut document = standard();
    let mut method = extension_method("dev.example.run", "write");
    method["x-snowfairy-mcp"] = json!({"title": "Run"});
    methods_mut(&mut document).push(method);
    assert_eq!(verify_document(&document), Vec::<String>::new());

    let mut bad = standard();
    let mut method = extension_method("dev.example.run", "write");
    method["x-snowfairy-mcp"] = json!({"title": 1, "tool": "x"});
    methods_mut(&mut bad).push(method);
    assert_eq!(verify_document(&bad).len(), 2);

    let mut host = standard();
    method_named(&mut host, "sf.target.list")["x-snowfairy-mcp"] = json!({});
    assert!(
        verify_document(&host)
            .iter()
            .any(|problem| problem.contains("x-snowfairy-mcp"))
    );

    let scope = sf_ext_sdk::MethodScope::extension("dev.example").unwrap();
    let mut catalog = sf_ext_sdk::MethodCatalog::new();
    catalog
        .insert(
            &scope,
            sf_ext_sdk::MethodSpec::new(
                "dev.example.run",
                sf_ext_sdk::MethodEffect::Write,
                json!({"type": "object"}),
                json!({"type": "object"}),
                "run",
            )
            .with_mcp(sf_ext_sdk::McpExposure::default()),
        )
        .unwrap();
    let document = openrpc::extension_document("dev.example", &catalog);
    assert_eq!(document["methods"][0]["x-snowfairy-mcp"], json!({}));
}
