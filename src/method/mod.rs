//! メソッド名の名前空間と副作用属性。
//!
//! 名前空間は 2 つだけ持つ。`sf.*` は本体が定義する標準契約、`<拡張ID>.*` は
//! 拡張自身が生やす独自メソッドである。拡張が `sf.*` を名乗ると、本体の契約と
//! 拡張の実装を取り違えたまま接続が成立するため、起動時の宣言検証で拒否する。

use std::{collections::BTreeMap, error::Error, fmt};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{HOST_NAMESPACE_PREFIX, mcp::public_name};

/// メソッド名の最大 byte 数。
pub const MAX_METHOD_BYTES: usize = 128;
/// 拡張 ID の最大 byte 数。`crates/sf-host-extensions-entry` の配置規則と揃える。
const MAX_EXTENSION_ID_BYTES: usize = 64;

/// メソッドの副作用。OpenRPC へは `x-snowfairy-effect` として載せる。
///
/// `read` は状態を変えない参照、`write` は可逆な変更、`destructive` は
/// 利用者の資産を失わせ得る変更である。UI は `destructive` の実行前に確認を挟む。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MethodEffect {
    Read,
    Write,
    Destructive,
}

impl MethodEffect {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Write => "write",
            Self::Destructive => "destructive",
        }
    }

    /// 実行前に利用者への確認を要するか。
    pub fn requires_confirmation(self) -> bool {
        matches!(self, Self::Destructive)
    }
}

/// 名前空間の持ち主。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MethodScope {
    /// 本体標準契約。`sf.*` だけを定義できる。
    Host,
    /// 拡張 ID。`<拡張ID>.*` だけを定義でき、`sf.*` は定義できない。
    Extension(String),
}

impl MethodScope {
    /// 拡張 ID から名前空間を作る。ID 自体が予約プレフィックスを名乗る場合は拒否する。
    pub fn extension(id: impl Into<String>) -> Result<Self, InvalidMethodName> {
        let id = id.into();
        if id.is_empty()
            || id.len() > MAX_EXTENSION_ID_BYTES
            || !id
                .bytes()
                .all(|byte| matches!(byte, b'a'..=b'z' | b'0'..=b'9' | b'.' | b'-' | b'_'))
            || id.ends_with('.')
            || id == "sf"
            || id.starts_with(HOST_NAMESPACE_PREFIX)
        {
            return Err(InvalidMethodName::ExtensionId);
        }
        Ok(Self::Extension(id))
    }

    /// この名前空間の持ち主が `name` を定義してよいか。
    pub fn allows(&self, name: &str) -> Result<(), InvalidMethodName> {
        validate_method_name(name)?;
        match self {
            // 本体が定義できるのは標準契約だけ。拡張の名前空間を本体側の表へ
            // 紛れ込ませない。
            Self::Host => {
                if name.starts_with(HOST_NAMESPACE_PREFIX) {
                    Ok(())
                } else {
                    Err(InvalidMethodName::ReservedNamespace)
                }
            }
            Self::Extension(id) => {
                if name.starts_with(HOST_NAMESPACE_PREFIX) {
                    return Err(InvalidMethodName::ReservedNamespace);
                }
                if !name.starts_with(&format!("{id}.")) {
                    return Err(InvalidMethodName::OutsideScope);
                }
                Ok(())
            }
        }
    }

    /// 本体が拡張へ呼び出せる名前か。拡張は本体標準契約（`sf.*`）を実装し、
    /// 自分の名前空間（`<拡張ID>.*`）の独自メソッドも持つ。どちらでもない名前は
    /// 呼び出し先が存在しないため拒否する。
    pub fn accepts_host_call(&self, name: &str) -> Result<(), InvalidMethodName> {
        validate_method_name(name)?;
        let Self::Extension(id) = self else {
            return Ok(());
        };
        if name.starts_with(HOST_NAMESPACE_PREFIX) || name.starts_with(&format!("{id}.")) {
            Ok(())
        } else {
            Err(InvalidMethodName::OutsideScope)
        }
    }
}

/// MCP ツールとして公開する宣言。宣言したメソッドだけが公開され、
/// 宣言の無いメソッド（UI 用の内部メソッドなど）は公開されない。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct McpExposure {
    /// ツールの表示名。省略時は呼び出し側がメソッド名から作る。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// ツールの説明。省略時は `MethodSpec::summary` を使う。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// 1 メソッド分の契約。`params` と `result` は JSON Schema の object。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MethodSpec {
    pub name: String,
    pub effect: MethodEffect,
    pub params: Value,
    pub result: Value,
    pub summary: String,
    /// MCP ツールとして公開するときだけ宣言する。`sf.*` には付けられない。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mcp: Option<McpExposure>,
}

impl MethodSpec {
    pub fn new(
        name: impl Into<String>,
        effect: MethodEffect,
        params: Value,
        result: Value,
        summary: impl Into<String>,
    ) -> Self {
        Self {
            name: name.into(),
            effect,
            params,
            result,
            summary: summary.into(),
            mcp: None,
        }
    }

    /// MCP ツールとして公開する。
    pub fn with_mcp(mut self, mcp: McpExposure) -> Self {
        self.mcp = Some(mcp);
        self
    }
}

/// 1 通知分の契約。応答を持たないため `result` は無い。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NotificationSpec {
    pub name: String,
    pub params: Value,
    pub summary: String,
}

impl NotificationSpec {
    pub fn new(name: impl Into<String>, params: Value, summary: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            params,
            summary: summary.into(),
        }
    }
}

/// 名前空間ごとに検証しながらメソッドを集める表。同名の再登録は拒否する。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MethodCatalog {
    methods: BTreeMap<String, MethodSpec>,
}

impl MethodCatalog {
    pub fn new() -> Self {
        Self::default()
    }

    /// 名前空間の持ち主を検証してから登録する。
    pub fn insert(
        &mut self,
        scope: &MethodScope,
        spec: MethodSpec,
    ) -> Result<(), InvalidMethodName> {
        scope.allows(&spec.name)?;
        if spec.mcp.is_some() && matches!(scope, MethodScope::Host) {
            return Err(InvalidMethodName::McpOnHostMethod);
        }
        if let (Some(mcp), MethodScope::Extension(id)) = (&spec.mcp, scope) {
            validate_mcp_exposure(id, &spec, mcp)?;
        }
        if self.methods.contains_key(&spec.name) {
            return Err(InvalidMethodName::Duplicate);
        }
        self.methods.insert(spec.name.clone(), spec);
        Ok(())
    }

    pub fn get(&self, name: &str) -> Option<&MethodSpec> {
        self.methods.get(name)
    }

    pub fn effect(&self, name: &str) -> Option<MethodEffect> {
        self.methods.get(name).map(|spec| spec.effect)
    }

    pub fn iter(&self) -> impl Iterator<Item = &MethodSpec> {
        self.methods.values()
    }

    pub fn len(&self) -> usize {
        self.methods.len()
    }

    pub fn is_empty(&self) -> bool {
        self.methods.is_empty()
    }
}

/// MCP ツールとして公開できる形か。クライアントが入力スキーマと説明を要求するため。
fn validate_mcp_exposure(
    extension_id: &str,
    spec: &MethodSpec,
    mcp: &McpExposure,
) -> Result<(), InvalidMethodName> {
    if spec.params.get("type").and_then(Value::as_str) != Some("object") {
        return Err(InvalidMethodName::McpParamsNotObject);
    }
    let description = mcp.description.as_deref().unwrap_or(&spec.summary);
    if description.trim().is_empty() {
        return Err(InvalidMethodName::McpDescriptionEmpty);
    }
    public_name(extension_id, &spec.name).map_err(|_| InvalidMethodName::McpPublicNameTooLong)?;
    Ok(())
}

/// メソッド名の文字種と区切りの規則（本体と同じ）。
pub fn validate_method_name(name: &str) -> Result<(), InvalidMethodName> {
    if name.is_empty() {
        return Err(InvalidMethodName::Empty);
    }
    if name.len() > MAX_METHOD_BYTES {
        return Err(InvalidMethodName::TooLong);
    }
    if !name
        .bytes()
        .all(|byte| matches!(byte, b'a'..=b'z' | b'0'..=b'9' | b'.' | b'-' | b'_'))
        || name.starts_with('.')
        || name.ends_with('.')
        || name.contains("..")
    {
        return Err(InvalidMethodName::Malformed);
    }
    Ok(())
}

/// メソッド名・名前空間の検証結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InvalidMethodName {
    /// 空。
    Empty,
    /// 長すぎる。
    TooLong,
    /// 使用できない文字、または区切りの位置が不正。
    Malformed,
    /// 拡張 ID が `sf` または `sf.` 配下で、本体の名前空間を名乗っている。
    ExtensionId,
    /// 拡張が予約プレフィックス `sf.*` のメソッドを定義しようとした。
    ReservedNamespace,
    /// 自分の名前空間（`<拡張ID>.`）の外を定義しようとした。
    OutsideScope,
    /// 同じ名前を二重に登録した。
    Duplicate,
    /// 本体標準（`sf.*`）のメソッドに MCP 公開を宣言した。
    McpOnHostMethod,
    /// MCP 公開メソッドの `params` が `type: object` ではない。
    McpParamsNotObject,
    /// MCP 公開メソッドに説明がない（`mcp.description` も `summary` も空）。
    McpDescriptionEmpty,
    /// MCP の公開名が上限を超える。
    McpPublicNameTooLong,
}

impl fmt::Display for InvalidMethodName {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::Empty => "method name must not be empty",
            Self::TooLong => "method name is too long",
            Self::Malformed => {
                "method name must be lowercase ASCII (a-z, 0-9, '.', '-', '_') with no empty segment"
            }
            Self::ExtensionId => {
                "extension id must be lowercase ASCII without a trailing '.', and must not claim the reserved 'sf' namespace"
            }
            Self::ReservedNamespace => "the 'sf.' prefix is reserved for host-defined methods",
            Self::OutsideScope => {
                "an extension may only define methods inside its own '<id>.' namespace"
            }
            Self::Duplicate => "method is already declared",
            Self::McpOnHostMethod => "host-defined methods cannot declare an MCP exposure",
            Self::McpParamsNotObject => {
                "an MCP-exposed method must declare params as a JSON Schema with \"type\": \"object\""
            }
            Self::McpDescriptionEmpty => {
                "an MCP-exposed method needs a non-empty summary or mcp.description"
            }
            Self::McpPublicNameTooLong => {
                "the MCP public name '<extension id>__<method>' exceeds the length limit; shorten the method name"
            }
        };
        formatter.write_str(message)
    }
}

impl Error for InvalidMethodName {}

#[cfg(test)]
mod tests;
