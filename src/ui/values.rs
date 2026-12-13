use super::*;

/// 値の参照元。`State` はパネル全体の状態、`Item` は描画中のリスト項目。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "source", rename_all = "snake_case")]
pub enum UiBinding {
    Literal { value: UiValue },
    State { key: String },
    Item { key: String },
}

impl UiBinding {
    pub fn literal(value: UiValue) -> Self {
        Self::Literal { value }
    }

    pub fn text(value: impl Into<String>) -> Self {
        Self::Literal {
            value: UiValue::Text(value.into()),
        }
    }

    pub fn boolean(value: bool) -> Self {
        Self::Literal {
            value: UiValue::Bool(value),
        }
    }

    pub fn state(key: impl Into<String>) -> Self {
        Self::State { key: key.into() }
    }

    pub fn item(key: impl Into<String>) -> Self {
        Self::Item { key: key.into() }
    }
}

/// バインディングが返す値。大量行の仮想化は持たず、行リストは件数を
/// 絞って供給する前提にする。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum UiValue {
    Text(String),
    Bool(bool),
    Number(f64),
    Items(Vec<UiItem>),
}

impl UiValue {
    /// 表示用の文字列。型が違う場合は `None`（呼び出し側がフォールバックを決める）。
    pub fn text(&self) -> Option<&str> {
        match self {
            Self::Text(text) => Some(text),
            _ => None,
        }
    }

    pub fn boolean(&self) -> Option<bool> {
        match self {
            Self::Bool(value) => Some(*value),
            _ => None,
        }
    }

    pub fn number(&self) -> Option<f64> {
        match self {
            Self::Number(value) => Some(*value),
            _ => None,
        }
    }

    pub fn items(&self) -> Option<&[UiItem]> {
        match self {
            Self::Items(items) => Some(items),
            _ => None,
        }
    }
}

/// リスト 1 行分の値。`key` はアクションのペイロードに使う安定 ID。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UiItem {
    pub key: UiItemKey,
    #[serde(default)]
    pub values: BTreeMap<String, UiValue>,
}

impl UiItem {
    pub fn new(key: impl Into<UiItemKey>) -> Self {
        Self {
            key: key.into(),
            values: BTreeMap::new(),
        }
    }

    pub fn with(mut self, key: impl Into<String>, value: UiValue) -> Self {
        self.values.insert(key.into(), value);
        self
    }

    pub fn get(&self, key: &str) -> Option<&UiValue> {
        self.values.get(key)
    }
}

/// 機能側が供給する読み取り専用の状態。キーは宣言の `State` バインディング
/// と一致させる。
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct UiState {
    #[serde(default)]
    pub values: BTreeMap<String, UiValue>,
}

impl UiState {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, key: impl Into<String>, value: UiValue) {
        self.values.insert(key.into(), value);
    }

    pub fn text(&mut self, key: impl Into<String>, value: impl Into<String>) {
        self.insert(key, UiValue::Text(value.into()));
    }

    pub fn boolean(&mut self, key: impl Into<String>, value: bool) {
        self.insert(key, UiValue::Bool(value));
    }

    pub fn items(&mut self, key: impl Into<String>, value: Vec<UiItem>) {
        self.insert(key, UiValue::Items(value));
    }

    pub fn get(&self, key: &str) -> Option<&UiValue> {
        self.values.get(key)
    }
}

/// 描画器が機能側へ返す操作イベント。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UiActionEvent {
    pub node: UiNodeId,
    pub action: UiAction,
    /// リスト項目内の操作なら、その項目のキー。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<UiItemKey>,
    /// 入力欄など、操作時の値を伴う場合の文字列。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
}
