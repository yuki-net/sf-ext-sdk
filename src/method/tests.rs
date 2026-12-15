use super::*;
use serde_json::json;

fn spec(name: &str, effect: MethodEffect) -> MethodSpec {
    MethodSpec::new(name, effect, json!({ "type": "object" }), json!({}), "test")
}

#[test]
fn host_defines_only_the_sf_namespace() {
    let host = MethodScope::Host;
    assert!(host.allows("sf.lifecycle.init").is_ok());
    let mut catalog = MethodCatalog::new();
    catalog
        .insert(&host, spec("sf.target.list", MethodEffect::Read))
        .unwrap();
    assert_eq!(catalog.len(), 1);
    assert_eq!(catalog.effect("sf.target.list"), Some(MethodEffect::Read));
    // 本体の表でも名前の形は検証する。
    assert_eq!(
        catalog
            .insert(&host, spec("sf.Target", MethodEffect::Read))
            .unwrap_err(),
        InvalidMethodName::Malformed
    );
    // 本体は拡張の名前空間を自分の表へ入れられない。
    assert_eq!(
        host.allows("dev.example.run").unwrap_err(),
        InvalidMethodName::ReservedNamespace
    );
    assert_eq!(
        catalog
            .insert(&host, spec("dev.example.run", MethodEffect::Read))
            .unwrap_err(),
        InvalidMethodName::ReservedNamespace
    );
}

/// 拡張が `sf.*` を定義できると、本体の標準契約と取り違えたまま接続が成立する。
#[test]
fn extension_cannot_claim_the_reserved_prefix() {
    let scope = MethodScope::extension("dev.example").unwrap();
    assert_eq!(
        scope.allows("sf.target.list").unwrap_err(),
        InvalidMethodName::ReservedNamespace
    );
    let mut catalog = MethodCatalog::new();
    assert_eq!(
        catalog
            .insert(&scope, spec("sf.target.list", MethodEffect::Read))
            .unwrap_err(),
        InvalidMethodName::ReservedNamespace
    );
    assert!(catalog.is_empty());
}

#[test]
fn extension_defines_methods_inside_its_own_namespace() {
    let scope = MethodScope::extension("dev.example").unwrap();
    assert!(scope.allows("dev.example.run").is_ok());
    assert!(scope.allows("dev.example.").is_err());
    assert_eq!(
        scope.allows("dev.other.run").unwrap_err(),
        InvalidMethodName::OutsideScope
    );
    // 前方一致だけでは別 ID を通してしまう。
    assert_eq!(
        scope.allows("dev.examplex.run").unwrap_err(),
        InvalidMethodName::OutsideScope
    );
}

#[test]
fn extension_ids_cannot_be_the_reserved_namespace() {
    for id in ["", "sf", "sf.ext", "Dev.Example", "a.", "a/b", "a b"] {
        assert!(
            MethodScope::extension(id).is_err(),
            "must reject extension id {id:?}"
        );
    }
    assert!(MethodScope::extension("a".repeat(MAX_EXTENSION_ID_BYTES + 1)).is_err());
    assert!(MethodScope::extension("dev.example.git").is_ok());
    assert!(MethodScope::extension("snowfairy.git").is_ok());
}

/// 拡張は本体標準契約を実装し、自分の名前空間の独自メソッドも持つ。Host からの
/// 呼び出しはそのどちらかに限る。
#[test]
fn host_calls_reach_the_standard_contract_and_the_extension_namespace() {
    let scope = MethodScope::extension("dev.example").unwrap();
    assert!(scope.accepts_host_call("sf.target.list").is_ok());
    assert!(scope.accepts_host_call("dev.example.run").is_ok());
    assert_eq!(
        scope.accepts_host_call("dev.other.run").unwrap_err(),
        InvalidMethodName::OutsideScope
    );
    // 本体が自分自身を呼ぶ場合は `sf.*` だけを扱う。
    assert!(
        MethodScope::Host
            .accepts_host_call("sf.target.ports")
            .is_ok()
    );
    assert!(
        MethodScope::Host
            .accepts_host_call("dev.example.run")
            .is_ok()
    );
}

#[test]
fn duplicate_registration_is_rejected() {
    let scope = MethodScope::Host;
    let mut catalog = MethodCatalog::new();
    catalog
        .insert(&scope, spec("sf.target.list", MethodEffect::Read))
        .unwrap();
    assert_eq!(
        catalog
            .insert(&scope, spec("sf.target.list", MethodEffect::Write))
            .unwrap_err(),
        InvalidMethodName::Duplicate
    );
    assert_eq!(catalog.effect("sf.target.list"), Some(MethodEffect::Read));
}

#[test]
fn destructive_methods_require_confirmation() {
    assert!(MethodEffect::Destructive.requires_confirmation());
    assert!(!MethodEffect::Write.requires_confirmation());
    assert!(!MethodEffect::Read.requires_confirmation());
    assert_eq!(MethodEffect::Read.as_str(), "read");
    assert_eq!(
        serde_json::to_string(&MethodEffect::Destructive).unwrap(),
        "\"destructive\""
    );
}

#[test]
fn mcp_exposure_is_opt_in_and_extension_only() {
    let scope = MethodScope::extension("dev.example").unwrap();
    let exposed = spec("dev.example.run", MethodEffect::Write).with_mcp(McpExposure {
        title: Some("Run".into()),
        description: None,
    });
    let mut catalog = MethodCatalog::new();
    catalog.insert(&scope, exposed.clone()).unwrap();
    catalog
        .insert(&scope, spec("dev.example.internal", MethodEffect::Read))
        .unwrap();
    assert!(catalog.get("dev.example.run").unwrap().mcp.is_some());
    assert!(catalog.get("dev.example.internal").unwrap().mcp.is_none());

    let wire = serde_json::to_value(&exposed).unwrap();
    assert_eq!(wire["mcp"], json!({ "title": "Run" }));
    let plain = serde_json::to_value(spec("dev.example.x", MethodEffect::Read)).unwrap();
    assert!(plain.get("mcp").is_none());
    let old: MethodSpec = serde_json::from_value(plain).unwrap();
    assert!(old.mcp.is_none());

    let host_exposed = spec("sf.target.list", MethodEffect::Read).with_mcp(McpExposure::default());
    assert_eq!(
        MethodCatalog::new()
            .insert(&MethodScope::Host, host_exposed)
            .unwrap_err(),
        InvalidMethodName::McpOnHostMethod
    );
}

fn exposed(name: &str, params: serde_json::Value, summary: &str) -> MethodSpec {
    MethodSpec::new(name, MethodEffect::Write, params, json!({}), summary)
        .with_mcp(McpExposure::default())
}

#[test]
fn mcp_exposure_requires_object_params() {
    let scope = MethodScope::extension("dev.example").unwrap();
    let mut catalog = MethodCatalog::new();
    assert_eq!(
        catalog
            .insert(&scope, exposed("dev.example.run", json!({}), "run"))
            .unwrap_err(),
        InvalidMethodName::McpParamsNotObject
    );
    assert_eq!(
        catalog
            .insert(
                &scope,
                exposed("dev.example.run", json!({ "type": "array" }), "run")
            )
            .unwrap_err(),
        InvalidMethodName::McpParamsNotObject
    );
    // 公開しないメソッドは params の形を問わない。
    catalog
        .insert(
            &scope,
            MethodSpec::new(
                "dev.example.raw",
                MethodEffect::Read,
                json!({}),
                json!({}),
                "x",
            ),
        )
        .unwrap();
}

#[test]
fn mcp_exposure_requires_a_description() {
    let scope = MethodScope::extension("dev.example").unwrap();
    let object = json!({ "type": "object" });
    let mut catalog = MethodCatalog::new();
    assert_eq!(
        catalog
            .insert(&scope, exposed("dev.example.run", object.clone(), "  "))
            .unwrap_err(),
        InvalidMethodName::McpDescriptionEmpty
    );
    // mcp.description があれば summary が空でもよい。
    let described = MethodSpec::new(
        "dev.example.run",
        MethodEffect::Write,
        object,
        json!({}),
        "",
    )
    .with_mcp(McpExposure {
        title: None,
        description: Some("Run it".into()),
    });
    catalog.insert(&scope, described).unwrap();
}

#[test]
fn mcp_exposure_limits_the_public_name() {
    let scope = MethodScope::extension("dev.example").unwrap();
    let name = format!("dev.example.{}", "a".repeat(60));
    let mut catalog = MethodCatalog::new();
    assert_eq!(
        catalog
            .insert(&scope, exposed(&name, json!({ "type": "object" }), "run"))
            .unwrap_err(),
        InvalidMethodName::McpPublicNameTooLong
    );
}
