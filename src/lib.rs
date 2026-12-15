//! Extension API v2 の共通契約（SDK）。1 行 1 JSON-RPC 2.0 over stdio。
//!
//! 拡張プロセスは stdin/stdout を JSON-RPC 2.0 のメッセージ列として使い、[`lifecycle`]
//! の `sf.lifecycle.init` でプロトコル版を交渉してから Capability ごとの版を宣言する。
//! 本体（snowfairy）と拡張（sf-ext-sandbox など）が同じ型・同じ文書を参照するための
//! 正本で、[`verify`] は拡張が出力した OpenRPC 文書をこの契約と照合する。
//!
//! 名前空間は 2 つだけ。`sf.*` は本体が定義する標準契約、`<拡張ID>.*` は拡張自身が
//! 生やす独自メソッドである。予約プレフィックス `sf.` を拡張側が使うことは
//! [`method::MethodScope`] の検証で拒否する。

pub mod jsonrpc;
pub mod lifecycle;
pub mod mcp;
pub mod method;
pub mod openrpc;
pub mod target;
pub mod ui;
pub mod verify;

/// Extension API v2 のプロトコル版。`sf.lifecycle.init` で交換する。
pub const PROTOCOL_VERSION: &str = "2.0";

/// 本体が予約する名前空間のプレフィックス。この下は本体だけが定義する。
pub const HOST_NAMESPACE: &str = "sf";

/// 本体が予約する名前空間の区切りまで含めた形。
pub const HOST_NAMESPACE_PREFIX: &str = "sf.";

pub use jsonrpc::{
    INTERNAL_ERROR, INVALID_PARAMS, INVALID_REQUEST, JSONRPC_VERSION, MAX_LINE_BYTES,
    METHOD_NOT_FOUND, PARSE_ERROR, RpcError, RpcId, RpcMessage, RpcNotification, RpcRequest,
    RpcResponse,
};
pub use lifecycle::{
    CapabilityVersions, INIT_METHOD, LifecycleInitParams, LifecycleInitResult, SHUTDOWN_METHOD,
};
pub use method::{
    InvalidMethodName, McpExposure, MethodCatalog, MethodEffect, MethodScope, MethodSpec,
    NotificationSpec,
};
