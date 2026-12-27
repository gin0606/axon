# axon

[English](README.md)

Issue と Group で個人の仕事や計画を管理するローカル CLI です。アイデアを未判断（`Undecided`）のまま記録し、Group の階層や依存関係で仕事を整理して、Note と変更履歴を残せます。

データはローカルの `.axon/` に保存します。個人用に保持することも、プロジェクトと一緒に Git で管理することもできます。

## Issue のライフサイクル

思いついた仕事は、実施するか決める前に記録できます。`Accept` した Issue は、`NotStarted` から `InProgress`、`Completed` へ進みます。

```mermaid
flowchart LR
    U["未判断<br/>Undecided"] -->|採用| N["未着手<br/>NotStarted"]
    N -->|着手| I["着手中<br/>InProgress"]
    I -->|完了| D["完了<br/>Completed"]
    N -->|採用撤回| U
    I -->|中断| N
    D -->|再開| N
```

`Undecided`・`NotStarted`・`InProgress` の Issue は、`Cancel` によって `Cancelled` にできます。`Reconsider` すると `Undecided` に戻ります。全ての状態と遷移は [ライフサイクルの詳細](docs/reference/lifecycle.md#遷移) を参照してください。

## 必要になったら再浮上

「この日になったら」「ファイルができたら」「外部サービスの状態が変わったら」。シェルコマンドで判定できることなら、何でも再浮上条件にできます。既存の CLI や自作スクリプトを使い、複数の条件を組み合わせることもできます。

条件は候補一覧を取得するときなどに評価され、成立した仕事が再び候補に現れます。たとえば、`ready.txt` が存在することを条件にするには、`ID` を対象の Issue の ID に置き換えて実行します。

```sh
axon condition set ID --command 'test -f ready.txt'
```

コマンドの終了コードが `0` なら成立、`1` なら未成立、それ以外は判定エラーです。「後で考える」Issue は、`Undecided` のまま条件を付けて残せます。詳しくは [再浮上条件](docs/reference/candidates.md#条件の種類) を参照してください。

条件は、このマシンで許可したものだけが実行されます。自分で設定した条件は許可されます。Git で他人から入った条件は `axon condition unapproved` で一覧でき、中身を読んで `axon condition allow ID --digest DIGEST` で許可するまで実行されません。詳しくは [条件の許可](docs/reference/candidates.md#条件の許可) を参照してください。

## インストール

macOS 15（Sequoia）以上の Apple Silicon と [Homebrew](https://brew.sh) が必要です。

```sh
brew install gin0606/tap/axon
```

更新するときは次を実行します。

```sh
brew update
brew upgrade gin0606/tap/axon
```

記録を閲覧するデスクトップアプリ（`Axon.app`、`axon gui` で開く）は別の cask で導入します。

```sh
brew install --cask gin0606/tap/axon-gui
```

x86_64 の Linux では、静的リンクした CLI の最新版を [GitHub Releases](https://github.com/gin0606/axon/releases) から `~/.local/bin` に導入します。`~/.local/bin` を `PATH` に含めてください。

```sh
mkdir -p ~/.local/bin
curl -fsSL https://github.com/gin0606/axon/releases/latest/download/axon-x86_64-unknown-linux-musl.tar.gz |
  tar -xz -C ~/.local/bin --strip-components=1 axon-x86_64-unknown-linux-musl/axon
```

更新するときは、同じ手順をもう一度実行します。デスクトップアプリは Linux 向けに配布していません。

Rust の導入は不要です。開発やソースからのビルドに必要な Rust の version は [導入ガイド](docs/guide/getting-started.md#開発者向けのソースビルド) を参照してください。Linux と WSL2 はベストエフォート（WSL2 は未検証）、ネイティブ Windows は非対応です。

## 使い始める

仕事を管理したいディレクトリで実行します。

```sh
axon init work
axon capture --label docs --title '利用ガイドを書く' -m 'インストールと基本操作を説明する。'
axon proposals
```

作業の進め方や Git での設定は [導入ガイド](docs/guide/getting-started.md) を参照してください。

## エージェント向けスキル

Claude Code と Codex 向けのプラグインを同梱しています。

- [axon-kit](plugins/axon-kit/skills): 独自のワークフローを作るための基本操作と契約。

[ワークフローのサンプル](examples/agent-workflow/README.md) に、プラグインの導入手順と、計画・実装・検証・commit を進めるスキルがあります。そのまま利用することも、自分の運用に合わせて変更することもできます。

## ドキュメント

コマンド一覧は `axon --help`、状態と日常の操作は `axon docs` で確認できます。

- [使い始める](docs/guide/getting-started.md)
- [日常の操作](docs/guide/usage.md)
- [開発資料を含む文書一覧](docs/README.md)

## ライセンス

[MIT](LICENSE)
