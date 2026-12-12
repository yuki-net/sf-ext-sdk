use super::*;
use serde_json::json;

#[test]
fn init_params_negotiate_the_protocol_version() {
    let params = LifecycleInitParams::new(PROTOCOL_VERSION);
    assert!(params.negotiate(&[PROTOCOL_VERSION]).is_ok());
    assert_eq!(
        LifecycleInitParams::new("1.0").negotiate(&[PROTOCOL_VERSION]),
        Err(LifecycleError::UnsupportedProtocol)
    );
    let parsed = parse_init_params(Some(&json!({ "protocolVersion": "2.0" }))).unwrap();
    assert_eq!(parsed, params);
    // camelCase 以外の綴りは受けない。
    assert_eq!(
        parse_init_params(Some(&json!({ "protocol_version": "2.0" }))).unwrap_err(),
        LifecycleError::Params
    );
    assert_eq!(parse_init_params(None).unwrap_err(), LifecycleError::Params);
}

#[test]
fn capabilities_declare_versions_per_feature() {
    let mut versions = CapabilityVersions::new();
    versions.insert("sf.target", "1.0").unwrap();
    versions.insert("sf.ui", "1.0").unwrap();
    assert!(versions.implements_target());
    assert_eq!(versions.get("sf.ui"), Some("1.0"));
    assert!(versions.require("sf.target", "1.0").is_ok());
    assert_eq!(
        versions.require("sf.target", "2.0"),
        Err(LifecycleError::CapabilityVersion)
    );
    assert_eq!(
        versions.require("sf.git", "1.0"),
        Err(LifecycleError::MissingCapability)
    );
    assert_eq!(
        versions.insert("sf.target", "1.1"),
        Err(LifecycleError::DuplicateCapability)
    );
}

/// Capability は本体の標準契約に限る。拡張固有の機能はメソッド名前空間で表す。
#[test]
fn capability_names_stay_in_the_host_namespace() {
    let mut versions = CapabilityVersions::new();
    for name in [
        "target",
        "dev.example.target",
        "sf",
        "sf.",
        "sf..target",
        "sf.Target",
    ] {
        assert_eq!(
            versions.insert(name, "1.0"),
            Err(LifecycleError::CapabilityName),
            "must reject capability name {name:?}"
        );
    }
    assert!(versions.is_empty());
}

#[test]
fn capability_versions_are_numeric() {
    let mut versions = CapabilityVersions::new();
    for version in ["", "1", "1.0.0.0", "1.x", "v1.0", "-1.0", "1.0-beta"] {
        assert_eq!(
            versions.insert("sf.target", version),
            Err(LifecycleError::CapabilityVersion),
            "must reject capability version {version:?}"
        );
    }
    assert!(versions.insert("sf.target", "1.0").is_ok());
    assert!(versions.insert("sf.ui", "1.2.3").is_ok());
}

#[test]
fn init_result_round_trips_and_rejects_a_wrong_protocol_version() {
    let mut capabilities = CapabilityVersions::new();
    capabilities.insert("sf.target", "1.0").unwrap();
    let result = LifecycleInitResult::new("dev.example.sandbox", capabilities);
    let value = serde_json::to_value(&result).unwrap();
    assert_eq!(value["protocolVersion"], json!("2.0"));
    assert_eq!(value["extensionId"], json!("dev.example.sandbox"));
    assert_eq!(value["capabilities"]["sf.target"], json!("1.0"));
    assert_eq!(parse_init_result(&value).unwrap(), result);

    let mut wrong = value.clone();
    wrong["protocolVersion"] = json!("3.0");
    assert_eq!(
        parse_init_result(&wrong).unwrap_err(),
        LifecycleError::UnsupportedProtocol
    );
    // 未知の Capability 名は deserialize の時点で落とす。
    let mut broken = value.clone();
    broken["capabilities"] = json!({ "dev.example.target": "1.0" });
    assert_eq!(
        parse_init_result(&broken).unwrap_err(),
        LifecycleError::Params
    );
}

#[test]
fn lifecycle_methods_are_declared_with_effects() {
    let methods = lifecycle_methods();
    assert_eq!(methods.len(), 2);
    let init = &methods[0];
    assert_eq!(init.name, INIT_METHOD);
    assert_eq!(init.effect, MethodEffect::Write);
    assert_eq!(init.params["required"], json!(["protocolVersion"]));
    assert_eq!(
        methods[1].effect,
        MethodEffect::Destructive,
        "shutdown discards running targets"
    );
}
