# sf-ext-package

`extension.toml` を持つ拡張の検証と `.sfext`（標準 ZIP）の生成。拡張のコードは実行もビルドもしない。

```sh
cargo run --release -- check <directory|file.sfext>   # manifest を JSON で出力
cargo run --release -- pack <directory> <出力先>       # <出力先>/<id>.sfext
```

終了コードは 0: 適合 / 1: 不適合 / 2: 使い方の誤り。

## extension.toml

| key | 必須 | 内容 |
| --- | --- | --- |
| `schema` | はい | `1` |
| `id` | はい | 小文字英数字と `.` `-` `_`、64 byte まで。`snowfairy.core` などは予約 |
| `version` | はい | `X.Y.Z` |
| `name` | はい | 表示名 |
| `description` | いいえ | 1 行の説明 |
| `entry` | いいえ | WebAssembly component の path |
| `files` | いいえ | `entry` と翻訳以外に同梱する asset の path |
| `[requires]` | はい | 契約名（`snowfairy.` を省略）= `"X.Y.Z"` |
| `[[localizations]]` | いいえ | `locale`・`path`、任意で `label`・`target`（省略時は本体） |

配布物は `extension.toml` と宣言した file だけを含む。翻訳ファイルは文字列値だけの JSON object。
翻訳キーの網羅性は本体側のテストが見る。版の範囲指定と `capabilities` / `dispatch` 宣言は
本体の仕様（yuki-net/snowfairy#675）が決まってから追加し、それまでは未知の key として拒否する。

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
