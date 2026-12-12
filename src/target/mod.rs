//! `sf.target.*`。v2 拡張が提供する実行ターゲットの標準契約。
//!
//! 拡張は Host から見て 1 つ以上の Target を所有する。Host と Client は
//! `sf.target.*` だけを呼び、実装の詳細は `<拡張ID>.*` のメソッドに閉じる。
//! これにより `sf-ext-agents` のような別の拡張は、Target を提供する拡張
//! （`sf-ext-sandbox` など）へ直接依存せずに実行環境を使える。
//!
//! 送る値の約束:
//! - `targetId` / `terminalId` / `execId` は拡張が発行する安定 ID（最大 128 byte）
//! - `path` は Target の Workspace root からの相対 path。絶対 path を載せない
//! - ファイルの中身は base64。テキスト前提の同居を避ける
//!
//! 副作用は OpenRPC へ `x-snowfairy-effect` として載せる。`destroy` と
//! `exec.cancel` は `destructive` で、Client は実行前に確認を挟む。

mod methods;

pub use methods::{target_methods, target_notifications};

/// Target 一覧。
pub const LIST_METHOD: &str = "sf.target.list";
/// Target を作る。
pub const CREATE_METHOD: &str = "sf.target.create";
/// Target を壊して資源を回収する。
pub const DESTROY_METHOD: &str = "sf.target.destroy";
/// Target の状態を返す。
pub const STATUS_METHOD: &str = "sf.target.status";
/// Target が公開している port を返す。
pub const PORTS_METHOD: &str = "sf.target.ports";
/// Target 内でコマンドを開始する。
pub const EXEC_START_METHOD: &str = "sf.target.exec.start";
/// Target 内のコマンドを取り消す。
pub const EXEC_CANCEL_METHOD: &str = "sf.target.exec.cancel";
/// Target 内に PTY を開く。
pub const TERM_OPEN_METHOD: &str = "sf.target.term.open";
/// PTY へ入力する。
pub const TERM_INPUT_METHOD: &str = "sf.target.term.input";
/// PTY をリサイズする。
pub const TERM_RESIZE_METHOD: &str = "sf.target.term.resize";
/// PTY を閉じる。
pub const TERM_CLOSE_METHOD: &str = "sf.target.term.close";
/// Target 内のファイルを読む。
pub const FS_READ_METHOD: &str = "sf.target.fs.read";
/// Target 内のファイルを書く。
pub const FS_WRITE_METHOD: &str = "sf.target.fs.write";
/// Target の Git status を返す。
pub const GIT_STATUS_METHOD: &str = "sf.target.git.status";
/// Target の Git diff を返す。
pub const GIT_DIFF_METHOD: &str = "sf.target.git.diff";

/// PTY / コマンドの出力チャンク。
pub const OUTPUT_NOTIFICATION: &str = "sf.target.output";
/// Target の状態が変わった。
pub const CHANGED_NOTIFICATION: &str = "sf.target.changed";
/// コマンドまたは PTY が終了した。
pub const EXITED_NOTIFICATION: &str = "sf.target.exited";

/// ID の最大 byte 数。Host 側の対応表の key にそのまま使える範囲に限る。
pub const MAX_ID_BYTES: usize = 128;

use serde::{Deserialize, Serialize};

/// Target の状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TargetStatus {
    Starting,
    Ready,
    Stopped,
    Failed,
}

impl TargetStatus {
    /// 実行を受け付けられる状態か。
    pub fn is_usable(self) -> bool {
        matches!(self, Self::Ready)
    }

    /// 資源を回収すべき状態か。
    pub fn is_terminal(self) -> bool {
        matches!(self, Self::Stopped | Self::Failed)
    }
}

/// 1 つの実行環境。`kind` は拡張が決める種別名（例: `"sandbox"`）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TargetDescriptor {
    pub target_id: String,
    pub label: String,
    pub kind: String,
    pub status: TargetStatus,
}

/// `sf.target.list` の result。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TargetListResult {
    #[serde(default)]
    pub targets: Vec<TargetDescriptor>,
}

/// `sf.target.create` の params。`label` は表示名の初期値。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TargetCreateParams {
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

/// `sf.target.create` の result。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TargetCreateResult {
    pub target: TargetDescriptor,
}

/// `sf.target.destroy` / `sf.target.status` / `sf.target.ports` の params。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TargetParams {
    pub target_id: String,
}

/// `sf.target.status` の result。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TargetStatusResult {
    pub status: TargetStatus,
}

/// 拡張が公開する port。`address` は Target 内から見た待ち受け先。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TargetPort {
    pub port: u16,
    pub protocol: String,
    pub address: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

/// `sf.target.ports` の result。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TargetPortsResult {
    #[serde(default)]
    pub ports: Vec<TargetPort>,
}

/// `sf.target.exec.start` の params。`cwd` は Workspace root からの相対 path。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TargetExecStartParams {
    pub target_id: String,
    pub program: String,
    #[serde(default)]
    pub args: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
}

/// `sf.target.exec.start` の result。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TargetExecStartResult {
    pub exec_id: String,
}

/// `sf.target.exec.cancel` の params。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TargetExecCancelParams {
    pub target_id: String,
    pub exec_id: String,
}

/// `sf.target.term.open` の params。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TargetTermOpenParams {
    pub target_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    pub columns: u16,
    pub rows: u16,
}

/// `sf.target.term.open` の result。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TargetTermOpenResult {
    pub terminal_id: String,
}

/// `sf.target.term.input` の params。`data` は UTF-8 の入力列。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TargetTermInputParams {
    pub target_id: String,
    pub terminal_id: String,
    pub data: String,
}

/// `sf.target.term.resize` の params。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TargetTermResizeParams {
    pub target_id: String,
    pub terminal_id: String,
    pub columns: u16,
    pub rows: u16,
}

/// `sf.target.term.close` の params。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TargetTermCloseParams {
    pub target_id: String,
    pub terminal_id: String,
}

/// `sf.target.fs.read` の params。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TargetFsReadParams {
    pub target_id: String,
    pub path: String,
}

/// `sf.target.fs.read` の result。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TargetFsReadResult {
    pub path: String,
    pub bytes_base64: String,
}

/// `sf.target.fs.write` の params。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TargetFsWriteParams {
    pub target_id: String,
    pub path: String,
    pub bytes_base64: String,
}

/// Git status の 1 entry。`index` / `worktree` は porcelain の状態文字。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TargetGitEntry {
    pub path: String,
    pub index: String,
    pub worktree: String,
}

/// `sf.target.git.status` の params。`path` を省くと Workspace root 全体。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TargetGitStatusParams {
    pub target_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}

/// `sf.target.git.status` の result。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TargetGitStatusResult {
    #[serde(default)]
    pub entries: Vec<TargetGitEntry>,
}

/// `sf.target.git.diff` の params。`staged` が真なら index との差分。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TargetGitDiffParams {
    pub target_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default)]
    pub staged: bool,
}

/// `sf.target.git.diff` の result。`patch` は unified diff の本文。
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TargetGitDiffResult {
    #[serde(default)]
    pub patch: String,
}

/// 出力の発生元。PTY とコマンドで ID の体系が違うため、種別を明示する。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum TargetStream {
    Terminal { terminal_id: String },
    Exec { exec_id: String },
}

/// `sf.target.output` の params。`data` はそのまま端末へ流せる文字列。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetOutputNotification {
    pub target_id: String,
    #[serde(flatten)]
    pub stream: TargetStream,
    pub data: String,
}

/// `sf.target.changed` の params。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TargetChangedNotification {
    pub target_id: String,
    pub status: TargetStatus,
}

/// `sf.target.exited` の params。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TargetExitedNotification {
    pub target_id: String,
    #[serde(flatten)]
    pub stream: TargetStream,
    pub code: i32,
}

#[cfg(test)]
mod tests;
