# sf-ext-package

`extension.toml` を持つ拡張の検証と `.sfext`（標準 ZIP）の生成。拡張のコードは実行もビルドもしない。

```sh
cargo run --release -- check <directory|file.sfext>   # manifest を JSON で出力
cargo run --release -- pack <directory> <出力先>       # <出力先>/<id>.sfext
```

終了コードは 0: 適合 / 1: 不適合 / 2: 使い方の誤り。

## extension.toml（作者が書く source）

| key | 必須 | 内容 |
| --- | --- | --- |
| `id` | はい | 小文字英数字と `.` `-` `_`、64 byte まで。`snowfairy.core` などは予約 |
| `version` | はい | `X.Y.Z` |
| `name` | はい | 表示名（1〜128 byte） |
| `[requires]` | はい | 契約名（`snowfairy.` を省略）= semver の版の条件（`1.0.0` は `^1.0.0`） |
| `assets` | いいえ | エントリポイント・言語パック以外に同梱する asset の path |
| `[[localizations]]` | いいえ | `locale`・`path`、任意で `name`（表示名）・`target`（省略時は本体） |
| `[[capabilities]]` | いいえ | `id` と `version` |
| `bundled` | いいえ | `true` だけが有効（本体同梱の拡張） |
| `[dispatch]` | いいえ | 本体が読む宣言。table であることだけを SDK が見る |

source に `schema` は書かない。同梱する file も列挙しない。次の順で集める。

1. エントリポイント（source に `extension.wasm` があれば同梱し、WebAssembly component として検証する）
2. `localizations[].path`（文字列値だけの JSON object として検証する）
3. `assets`
4. `native/` 直下の file

## 配布物（`.sfext`）の manifest

`pack` は source とは別の manifest を書き、`.sfext` の直下 `extension.toml` に入れる。

| key | 内容 |
| --- | --- |
| `schema` | `3` |
| `kind` | `extension` |
| `id` / `version` / `name` | source と同じ |
| `[requires]` | 契約名 = 版の条件（source のまま） |
| `[[files]]` | 同梱 file の `path` と `sha256`（path 順） |
| `[[capabilities]]` / `[dispatch]` / `[[localizations]]` / `bundled` | source にあれば写す |
| `key_id` / `signature` | 本体が付ける署名。SDK は付けないが、付いた `.sfext` は受理する |

`check` は `.sfext` を渡すと、manifest の `files` と中身が一致するか（余り・不足・sha256）まで確かめる。

## 拡張の CI から使う

```yaml
jobs:
  package:
    uses: yuki-net/sf-ext-sdk/.github/workflows/package-ci.yml@<commit>
    with:
      sdk-ref: <commit>
```

Release まで行う場合は、tag の push で `publish: true` を指定し、呼び出し側に `permissions: contents: write` を付ける。
tag は `v<version>` でなければならない。
