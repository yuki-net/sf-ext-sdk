# sf-ext-sdk

SnowFairy の拡張（Extension API v2）の共通契約。本体（`yuki-net/snowfairy`）と拡張（`sf-ext-sandbox` など）が、同じワイヤー型・同じ OpenRPC 文書・同じ検証を参照するための正本です。

- 1 行 1 JSON-RPC 2.0 over stdio。`sf.*` は本体が定義する標準契約、`<拡張ID>.*` は拡張が生やす独自メソッド。
- 副作用属性（`read` / `write` / `destructive`）は OpenRPC に無いため `x-snowfairy-effect` で載せる。

## 中身

| モジュール | 役割 |
| --- | --- |
| `jsonrpc` | 封筒（request / response / notification）、エラーコード、1 行の上限 |
| `lifecycle` | `sf.lifecycle.init`（プロトコル版と capability の交渉）と `shutdown` |
| `method` | メソッド名の名前空間（`MethodScope`）、副作用属性、カタログ |
| `target` | `sf.target.*`（一覧・作成・実行・端末・fs・git・ポート）と通知 |
| `ui` | 宣言 UI（`PanelUi` の型と検証）と `sf.ui.describe` |
| `openrpc` | 本体標準契約の OpenRPC 文書（`document()`）と拡張の文書 |
| `verify` | 拡張が出力した OpenRPC 文書を契約と照合する（`verify_document`） |

`sf-ext-sdk-verify` は文書を照合する CLI です。

```sh
cargo run --bin sf-ext-sdk-verify -- path/to/openrpc.json   # 0: 適合 / 1: 問題あり / 2: 使い方・読み込みの誤り
```

## 検証の内容

1. 形: `openrpc` の版（1.2.6）、`info`、各メソッドの `name` / `params` / `result` と `x-snowfairy-effect`
2. 名前空間: `sf.*` は本体標準のメソッドだけ。それ以外は `<拡張ID>.<メソッド>`（小文字英数字と `-`）
3. 標準との一致: `sf.*` の標準メソッドは副作用属性・params・result が本体の標準契約と同じであること

## 拡張の CI から使う（再利用 workflow）

```yaml
jobs:
  extension:
    uses: yuki-net/sf-ext-sdk/.github/workflows/extension-ci.yml@v0.3.1
    with:
      openrpc-command: cargo run --locked -p my-extension -- openrpc
      openrpc-file: target/openrpc.json
      sdk-ref: v0.3.1
  package:
    # .sfext の検証と生成。publish: true で tag 実行時に Release へ上げる。
    uses: yuki-net/sf-ext-sdk/.github/workflows/package-ci.yml@v0.3.1
    with:
      sdk-ref: v0.3.1
```

fmt（`--check`）、clippy（`-D warnings`）、test、そして `openrpc-command` が出力した文書の契約検証を行う。package（`.sfext`）の検証・生成は `package-ci.yml` が担う（source manifest は `extension.toml`）。署名と配布（GitHub Releases、`sf-ext-catalog`）は拡張リポジトリ側の工程。`sdk-ref` は呼び出しの参照版と揃える。

## 版の扱い

- 公開の版はタグ（`vX.Y.Z`）で固定して参照する。動く枝（`main`）を直接参照しない。
- 契約（ワイヤー型・標準メソッドの副作用属性・params）を変えたら minor 以上を上げ、参照側（本体と各拡張）を同じタグへ揃えてから出す。
- Cargo からは `sf-ext-sdk = { git = "https://github.com/yuki-net/sf-ext-sdk", tag = "v0.3.1" }` で使う。

## 移行の状況

- `yuki-net/snowfairy`: v2 の契約は本 SDK が正本で、`sf-extension-api::v2` はタグ固定で再エクスポートする（`PanelUi` の型は本体の `sf-protocol` にもあり、同じ JSON 形を保つ）。
- `sf-ext-sandbox`: 独自の契約ミラー（`sf-ext-sandbox-protocol`）を持つ。再利用 workflow と検証を使い、ミラーが SDK と同じ形で読めることをテストで確かめる。拡張固有のメソッドは拡張側に残す。

## 開発

```sh
cargo fmt --all --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --all-targets
```

Epic: yuki-net/snowfairy#663（子 Issue: #665）
