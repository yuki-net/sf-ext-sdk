//! JSON-RPC 2.0 のエンベロープ。
//!
//! 拡張プロセスとは stdin/stdout を 1 行 1 メッセージとして使う。1 行に 2 つ以上の
//! メッセージを詰めると行の切り出しと順序の双方が曖昧になるため受け付けない。
//! また、行の先頭が `{` でないもの（拡張の標準出力への printf など）も
//! [`RpcMessage::parse_line`] が拒否し、無言の取りこぼしを作らない。

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// 1 行の上限。読み手はここで切ってから deserialize する。
pub const MAX_LINE_BYTES: usize = 1024 * 1024;

/// JSON-RPC 2.0 の版。
pub const JSONRPC_VERSION: &str = "2.0";

/// JSON-RPC 標準のエラーコード。
pub const PARSE_ERROR: i32 = -32700;
pub const INVALID_REQUEST: i32 = -32600;
pub const METHOD_NOT_FOUND: i32 = -32601;
pub const INVALID_PARAMS: i32 = -32602;
pub const INTERNAL_ERROR: i32 = -32603;

/// 1 つのメッセージを識別する値。JSON-RPC は null を許すが、応答の対応付けが
/// できなくなるため null は受け付けない。
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(untagged)]
pub enum RpcId {
    Number(i64),
    String(String),
}

impl RpcId {
    /// 文字列 ID の長さ上限。Host 側の対応表の key にそのまま使える範囲に限る。
    pub const MAX_BYTES: usize = 128;

    fn validate(&self) -> Result<(), RpcError> {
        match self {
            Self::Number(_) => Ok(()),
            Self::String(value) if !value.is_empty() && value.len() <= Self::MAX_BYTES => Ok(()),
            Self::String(_) => Err(RpcError::new(INVALID_REQUEST, "invalid request id")),
        }
    }
}

/// エラー応答。`data` は利用者向けの説明ではなく、機械可読な詳細だけを運ぶ。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RpcError {
    pub code: i32,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

impl RpcError {
    pub fn new(code: i32, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            data: None,
        }
    }

    pub fn with_data(code: i32, message: impl Into<String>, data: Value) -> Self {
        Self {
            code,
            message: message.into(),
            data: Some(data),
        }
    }
}

/// 応答を要求する呼び出し。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RpcRequest {
    pub jsonrpc: String,
    pub id: RpcId,
    pub method: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub params: Option<Value>,
}

impl RpcRequest {
    pub fn new(id: RpcId, method: impl Into<String>, params: Option<Value>) -> Self {
        Self {
            jsonrpc: JSONRPC_VERSION.to_owned(),
            id,
            method: method.into(),
            params,
        }
    }
}

/// 応答を要求しない通知。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RpcNotification {
    pub jsonrpc: String,
    pub method: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub params: Option<Value>,
}

impl RpcNotification {
    pub fn new(method: impl Into<String>, params: Option<Value>) -> Self {
        Self {
            jsonrpc: JSONRPC_VERSION.to_owned(),
            method: method.into(),
            params,
        }
    }
}

/// `result` と `error` のどちらか一方だけを持つ応答。両方も両方無しも不正。
///
/// `result` が `null` の応答（正常な空応答）と、`result` を欠いた応答は別物である。
/// 派生の Deserialize は `null` を `None` に潰して区別を失うため、key の有無を
/// そのまま読む実装を持つ。
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct RpcResponse {
    pub jsonrpc: String,
    pub id: RpcId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<RpcError>,
}

impl RpcResponse {
    fn validate_id(&self) -> Result<(), RpcError> {
        self.id.validate()
    }

    pub fn ok(id: RpcId, result: Value) -> Self {
        Self {
            jsonrpc: JSONRPC_VERSION.to_owned(),
            id,
            result: Some(result),
            error: None,
        }
    }

    pub fn err(id: RpcId, error: RpcError) -> Self {
        Self {
            jsonrpc: JSONRPC_VERSION.to_owned(),
            id,
            result: None,
            error: Some(error),
        }
    }

    fn validate(&self) -> Result<(), RpcError> {
        self.validate_id()?;
        if self.result.is_some() == self.error.is_some() {
            return Err(RpcError::new(
                INVALID_REQUEST,
                "response must carry exactly one of result or error",
            ));
        }
        Ok(())
    }
}

impl<'de> Deserialize<'de> for RpcResponse {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        use serde::de::Error as _;

        let mut fields = serde_json::Map::<String, Value>::deserialize(deserializer)?;
        let jsonrpc = fields
            .remove("jsonrpc")
            .and_then(|value| value.as_str().map(str::to_owned))
            .ok_or_else(|| D::Error::custom("jsonrpc must be a string"))?;
        let id = fields
            .remove("id")
            .map(serde_json::from_value)
            .transpose()
            .map_err(D::Error::custom)?
            .ok_or_else(|| D::Error::custom("id is required"))?;
        let result = fields.remove("result");
        let error = fields
            .remove("error")
            .map(serde_json::from_value)
            .transpose()
            .map_err(D::Error::custom)?;
        if let Some(unknown) = fields.keys().next() {
            return Err(D::Error::custom(format!("unknown field `{unknown}`")));
        }
        Ok(Self {
            jsonrpc,
            id,
            result,
            error,
        })
    }
}

/// 1 行で運ぶメッセージ。
#[derive(Clone, Debug, PartialEq)]
pub enum RpcMessage {
    Request(RpcRequest),
    Notification(RpcNotification),
    Response(RpcResponse),
}

impl RpcMessage {
    pub fn request(request: RpcRequest) -> Self {
        Self::Request(request)
    }

    pub fn ok(id: RpcId, result: Value) -> Self {
        Self::Response(RpcResponse::ok(id, result))
    }

    pub fn err(id: RpcId, error: RpcError) -> Self {
        Self::Response(RpcResponse::err(id, error))
    }

    /// 応答を待つメッセージの ID。通知と応答は `None`。
    pub fn request_id(&self) -> Option<&RpcId> {
        match self {
            Self::Request(request) => Some(&request.id),
            Self::Response(response) => Some(&response.id),
            Self::Notification(_) => None,
        }
    }

    /// メソッド名。応答は `None`。
    pub fn method(&self) -> Option<&str> {
        match self {
            Self::Request(request) => Some(&request.method),
            Self::Notification(notification) => Some(&notification.method),
            Self::Response(_) => None,
        }
    }

    /// 1 行を読む。改行は末尾の 1 つだけ許し、行中には含めない。
    pub fn parse_line(line: &[u8]) -> Result<Self, RpcError> {
        let line = line.strip_suffix(b"\n").unwrap_or(line);
        let line = line.strip_suffix(b"\r").unwrap_or(line);
        if line.is_empty() || line.len() > MAX_LINE_BYTES {
            return Err(RpcError::new(PARSE_ERROR, "invalid message length"));
        }
        if line.contains(&b'\n') || line.contains(&b'\r') {
            return Err(RpcError::new(
                PARSE_ERROR,
                "one line must carry exactly one message",
            ));
        }
        Self::parse(line)
    }

    fn parse(line: &[u8]) -> Result<Self, RpcError> {
        let value: Value = serde_json::from_slice(line)
            .map_err(|_| RpcError::new(PARSE_ERROR, "message is not valid JSON"))?;
        let Value::Object(object) = &value else {
            return Err(RpcError::new(
                INVALID_REQUEST,
                "message must be a JSON object",
            ));
        };
        if object.get("jsonrpc").and_then(Value::as_str) != Some(JSONRPC_VERSION) {
            return Err(RpcError::new(INVALID_REQUEST, "jsonrpc must be \"2.0\""));
        }
        // JSON-RPC 2.0 の params は object か array。数値などを通すと、契約側の
        // schema と食い違ったまま呼び出しだけが成立する。
        if let Some(params) = object.get("params")
            && !matches!(params, Value::Object(_) | Value::Array(_))
        {
            return Err(RpcError::new(
                INVALID_PARAMS,
                "params must be an object or an array",
            ));
        }
        let message = match (object.contains_key("method"), object.contains_key("id")) {
            (true, true) => {
                let request: RpcRequest = serde_json::from_value(value)
                    .map_err(|_| RpcError::new(INVALID_REQUEST, "invalid request"))?;
                request.id.validate()?;
                Self::Request(request)
            }
            (true, false) => Self::Notification(
                serde_json::from_value(value)
                    .map_err(|_| RpcError::new(INVALID_REQUEST, "invalid notification"))?,
            ),
            (false, _) => {
                let response: RpcResponse = serde_json::from_value(value)
                    .map_err(|_| RpcError::new(INVALID_REQUEST, "invalid response"))?;
                response.validate()?;
                Self::Response(response)
            }
        };
        Ok(message)
    }

    /// 1 行に符号化する。改行を含む payload は serde が escape するため、
    /// 結果が複数行になることはない。
    pub fn encode_line(&self) -> Result<Vec<u8>, RpcError> {
        let mut bytes = match self {
            Self::Request(request) => serde_json::to_vec(request),
            Self::Notification(notification) => serde_json::to_vec(notification),
            Self::Response(response) => serde_json::to_vec(response),
        }
        .map_err(|_| RpcError::new(INTERNAL_ERROR, "message cannot be encoded"))?;
        // 読み取り側は改行を除いた長さを `MAX_LINE_BYTES` と比べる。改行は上限に
        // 含めないため、符号化も同じ境界を使う。
        if bytes.len() > MAX_LINE_BYTES {
            return Err(RpcError::new(INTERNAL_ERROR, "message is too large"));
        }
        bytes.push(b'\n');
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests;
