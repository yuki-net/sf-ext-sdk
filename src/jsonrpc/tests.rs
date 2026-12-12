use serde_json::json;

use super::*;

#[test]
fn request_and_response_round_trip_through_one_line() {
    let request = RpcMessage::request(RpcRequest::new(
        RpcId::Number(1),
        "sf.target.list",
        Some(json!({})),
    ));
    let line = request.encode_line().unwrap();
    assert_eq!(line.iter().filter(|byte| **byte == b'\n').count(), 1);
    assert_eq!(RpcMessage::parse_line(&line).unwrap(), request);
    assert_eq!(request.method(), Some("sf.target.list"));
    assert_eq!(request.request_id(), Some(&RpcId::Number(1)));

    let response = RpcMessage::ok(RpcId::String("call-1".into()), json!({ "targets": [] }));
    let line = response.encode_line().unwrap();
    assert_eq!(RpcMessage::parse_line(&line).unwrap(), response);
}

#[test]
fn notifications_have_no_request_id() {
    let notification = RpcMessage::Notification(RpcNotification::new("sf.target.output", None));
    let line = notification.encode_line().unwrap();
    let parsed = RpcMessage::parse_line(&line).unwrap();
    assert_eq!(parsed, notification);
    assert!(parsed.request_id().is_none());
    assert_eq!(parsed.method(), Some("sf.target.output"));
}

/// 1 行 1 メッセージが v2 の前提。行中に改行を残したまま通すと、
/// 読み手は 2 つのメッセージのうち片方を捨てることになる。
#[test]
fn a_line_with_an_inner_newline_is_rejected() {
    let bytes = b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"sf.target.list\"}\n{\"jsonrpc\":\"2.0\",\"method\":\"x\"}\n";
    let error = RpcMessage::parse_line(bytes).unwrap_err();
    assert_eq!(error.code, PARSE_ERROR);
}

#[test]
fn jsonrpc_version_must_be_two() {
    let bytes = br#"{"jsonrpc":"1.0","id":1,"method":"sf.target.list"}"#;
    assert_eq!(
        RpcMessage::parse_line(bytes).unwrap_err().code,
        INVALID_REQUEST
    );
}

#[test]
fn responses_must_carry_exactly_one_of_result_and_error() {
    let both = br#"{"jsonrpc":"2.0","id":1,"result":{},"error":{"code":-32601,"message":"x"}}"#;
    assert_eq!(
        RpcMessage::parse_line(both).unwrap_err().code,
        INVALID_REQUEST
    );
    let neither = br#"{"jsonrpc":"2.0","id":1}"#;
    assert_eq!(
        RpcMessage::parse_line(neither).unwrap_err().code,
        INVALID_REQUEST
    );
}

#[test]
fn null_and_empty_ids_are_rejected() {
    let null_id = br#"{"jsonrpc":"2.0","id":null,"method":"sf.target.list"}"#;
    assert!(RpcMessage::parse_line(null_id).is_err());
    let empty_id = br#"{"jsonrpc":"2.0","id":"","method":"sf.target.list"}"#;
    assert!(RpcMessage::parse_line(empty_id).is_err());
    assert!(
        RpcId::String("x".repeat(RpcId::MAX_BYTES + 1))
            .validate()
            .is_err()
    );
}

/// 拡張が printf などで標準出力へ書いた行は JSON-RPC ではない。読み飛ばすと
/// 対応付けがずれるため、明示的に parse error として扱う。
/// `result: null` は正常な空応答であり、`result` の欠落とは別物。
#[test]
fn a_null_result_is_distinguished_from_a_missing_result() {
    let empty = RpcMessage::ok(RpcId::Number(1), Value::Null);
    let line = empty.encode_line().unwrap();
    assert!(String::from_utf8_lossy(&line).contains("\"result\":null"));
    assert_eq!(RpcMessage::parse_line(&line).unwrap(), empty);

    // result が無く error も無い応答は不正のまま。
    let missing = br#"{"jsonrpc":"2.0","id":1}"#;
    assert_eq!(
        RpcMessage::parse_line(missing).unwrap_err().code,
        INVALID_REQUEST
    );
    // result:null と error の併記も不正。
    let both = br#"{"jsonrpc":"2.0","id":1,"result":null,"error":{"code":-32601,"message":"x"}}"#;
    assert_eq!(
        RpcMessage::parse_line(both).unwrap_err().code,
        INVALID_REQUEST
    );
}

/// JSON-RPC 2.0 の params は object か array だけ。
#[test]
fn params_must_be_an_object_or_an_array() {
    for line in [
        br#"{"jsonrpc":"2.0","id":1,"method":"sf.target.list","params":42}"#.as_slice(),
        br#"{"jsonrpc":"2.0","id":1,"method":"sf.target.list","params":"x"}"#.as_slice(),
        br#"{"jsonrpc":"2.0","method":"sf.target.changed","params":true}"#.as_slice(),
    ] {
        assert_eq!(
            RpcMessage::parse_line(line).unwrap_err().code,
            INVALID_PARAMS,
            "{}",
            String::from_utf8_lossy(line)
        );
    }
    // 省略・object・array は通る。
    assert!(
        RpcMessage::parse_line(br#"{"jsonrpc":"2.0","id":1,"method":"sf.target.list"}"#).is_ok()
    );
    assert!(
        RpcMessage::parse_line(br#"{"jsonrpc":"2.0","id":1,"method":"m","params":[1,2]}"#).is_ok()
    );
}

/// 読み取りと符号化で同じ境界を使う。改行は上限に含めない。
#[test]
fn the_line_limit_is_the_same_on_read_and_write() {
    let base = RpcMessage::request(RpcRequest::new(
        RpcId::Number(1),
        "sf.target.list",
        Some(json!({ "x": "" })),
    ));
    let base_len = base.encode_line().unwrap().len() - 1;
    let pad = MAX_LINE_BYTES - base_len;
    let at_limit = |pad: usize| {
        RpcMessage::request(RpcRequest::new(
            RpcId::Number(1),
            "sf.target.list",
            Some(json!({ "x": "a".repeat(pad) })),
        ))
    };
    let line = at_limit(pad).encode_line().unwrap();
    assert_eq!(line.len(), MAX_LINE_BYTES + 1);
    assert!(RpcMessage::parse_line(&line).is_ok(), "上限ちょうどは通る");
    assert_eq!(
        at_limit(pad + 1).encode_line().unwrap_err().code,
        INTERNAL_ERROR
    );
}

#[test]
fn non_json_output_is_a_parse_error() {
    assert_eq!(
        RpcMessage::parse_line(b"loading extension...\n")
            .unwrap_err()
            .code,
        PARSE_ERROR
    );
    assert_eq!(RpcMessage::parse_line(b"\n").unwrap_err().code, PARSE_ERROR);
    assert_eq!(
        RpcMessage::parse_line(b"[]").unwrap_err().code,
        INVALID_REQUEST
    );
}

#[test]
fn oversized_lines_are_rejected_before_parsing() {
    let mut bytes = vec![b' '; MAX_LINE_BYTES + 1];
    bytes.push(b'\n');
    assert_eq!(
        RpcMessage::parse_line(&bytes).unwrap_err().code,
        PARSE_ERROR
    );
}

#[test]
fn crlf_terminated_lines_are_accepted() {
    let bytes = b"{\"jsonrpc\":\"2.0\",\"method\":\"sf.target.changed\"}\r\n";
    assert!(RpcMessage::parse_line(bytes).is_ok());
}
