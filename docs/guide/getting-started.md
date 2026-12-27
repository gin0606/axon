# 使い始める

AxonはIssueとGroupを一つのlifecycleで管理します。以下は配布バイナリを導入し、独立した保存先で登録から完了までを試す手順です。

## インストールと対応環境

配布バイナリはmacOS 15（Sequoia）以上のApple Siliconと、x86_64のLinuxに対応し、Rustは不要です。LinuxとWSL2はbest effort（WSL2は未検証）、native Windowsは非対応です。

### macOS

[Homebrew](https://brew.sh)で導入します。

```sh
brew install gin0606/tap/axon
```

更新には次を使います。

```sh
brew update
brew upgrade gin0606/tap/axon
```

記録を閲覧するデスクトップアプリ（`Axon.app`）は別のcaskで、`/Applications` に入ります。Developer IDで署名・公証してあるため、初回起動で許可の操作は要りません。CLIと同じversionで公開され、`brew upgrade` で一緒に更新されます。リポジトリの登録とデータの置き場は [デスクトップアプリ](gui.md) にあります。

```sh
brew install --cask gin0606/tap/axon-gui
```

### Linux

静的リンクしたCLIの最新版を [GitHub Releases](https://github.com/gin0606/axon/releases) から `~/.local/bin` に導入します。`~/.local/bin` を `PATH` に含めてください。更新するときは、同じ手順をもう一度実行します。デスクトップアプリはLinux向けに配布していません。

```sh
mkdir -p ~/.local/bin
curl -fsSL https://github.com/gin0606/axon/releases/latest/download/axon-x86_64-unknown-linux-musl.tar.gz |
  tar -xz -C ~/.local/bin --strip-components=1 axon-x86_64-unknown-linux-musl/axon
```

### 開発者向けのソースビルド

Rustの版は `rust-toolchain.toml` で固定しており、rustupを使っていればcheckout内でこの版が使われます。詳しくは [検証方針](../development/verification.md) を参照してください。

```sh
git clone https://github.com/gin0606/axon.git
cd axon
cargo install --locked --path .
```

Cargoの実行ファイルの保存先（通常は `~/.cargo/bin`）を `PATH` に追加してください。checkout内だけで試す場合は `cargo build --locked --bin axon` でビルドし、以下の `AXON_BIN` に `target/debug/axon` の絶対パスを指定します。

## 独立した保存先で試す

導入した実行ファイルを固定し、一時ディレクトリで試します。Linuxでは `AXON_BIN` に `$HOME/.local/bin/axon` を指定します。

```sh
AXON_BIN="$(brew --prefix gin0606/tap/axon)/bin/axon"
"$AXON_BIN" --version
"$AXON_BIN" --help
AXON_TRIAL_DIR="$(mktemp -d)"
cd "$AXON_TRIAL_DIR"
"$AXON_BIN" init trial
"$AXON_BIN" capture --accept --label feat --title '最初の仕事' -m '目的と完了条件'
```

登録には仕事の種類を表す `--label` が必須です。値と意味は [日常の操作](usage.md#labelで仕事の種類を示す) にあります。以降の `ID` は直前の登録出力で返ったIDへ置き換えます。試用先はGit repository外で、既存の `.axon` を持つディレクトリの配下も避けてください。

```sh
"$AXON_BIN" tasks
"$AXON_BIN" show ID
"$AXON_BIN" start ID
"$AXON_BIN" note add ID -m '確認した結果'
"$AXON_BIN" complete ID
"$AXON_BIN" log ID --recorder-details
"$AXON_BIN" note list ID --recorder-details
```

初期化は新規作成専用です。`axon init` は管理rootに記録のdirectory `.axon/records/`、header `.axon/header.json`、lockと一時fileだけを除外する `.axon/.gitignore`、Gitの改行変換を止める `* -text` の1行だけの `.axon/.gitattributes` を作ります。repository rootのfileとGit configには触れません。保存形式は一つ、配置や形式を選ぶoptionはありません。

## Git repositoryで使う

Gitが保存先を無視するか追跡するかにAxonは関与しません。Git内での使い方は二つあり、どちらになるかは利用者のGitの運用だけで決まります。

```sh
AXON_GIT_TRIAL_DIR="$(mktemp -d)"
cd "$AXON_GIT_TRIAL_DIR"
git init
"$AXON_BIN" init trial
"$AXON_BIN" capture --accept --label feat --title 'Gitのrepositoryで管理する仕事' -m '目的と完了条件'
```

作った直後のheader、`.axon/.gitignore`、`.axon/.gitattributes`（記録を作ればその記録も）はGitからuntrackedに見え、`git add -A` すればcommitされます。二つの運用のどちらを使うかを決め、一つのrepositoryでは混ぜないでください。

無視する運用は、`.git/info/exclude` やglobalのignore fileに `.axon/` の行を書いて、利用者がGitに無視させて選びます。linked worktreeには `.axon` が現れないため、全worktreeがmain worktreeの保存先を共有します。worktreeごとに `axon init` を繰り返す必要はありません。無視した保存先はGitのcheckout・mergeの上書きから保護されなくなり、`.axon/` を追跡しているcommitを取り込むと警告なしに置き換わります。

追跡する運用は、`git add .axon` で記録、header、`.axon/.gitignore`、`.axon/.gitattributes` をstageしてcommitして選びます。`axon init` が作った `.axon/.gitignore` がlockと一時fileを除き、`.axon/.gitattributes` が記録fileをcheckout時の改行変換から外すので、ほかにGitの設定は要りません（属性の適用範囲と改行変換が起きた場合の対処は [保存先とworktree](storage.md#改行変換と-axongitattributes)）。各worktreeが自分の保存先を持ち、branchごとに分岐した計画と記録をGitで取り込めます。両側が記録を追加したbranchは、記録が別fileなのでmergeの属性やGitの設定なしでそのままmergeできます（契約の範囲はローカルのGit操作です。[保存先とworktree](storage.md)）。統合後は `axon storage check` で衝突・違反・記録の欠けを確認し、`axon resolve` と通常操作で直します。Axonの状態の取り消しはlifecycle操作（`axon reopen` など）で行い、Gitのrevertに頼らないでください。`axon init` は `.axon/` の外については手順を表示するだけで、repository rootの `.gitignore`、`.gitattributes`、Git configを作成も編集もしません。

通常操作はどちらの運用でも同じです。統合の検査と解決は [保存と統合の契約](../reference/storage.md#検査と解決の入口)、保存先の選ばれ方は [保存先とworktree](storage.md) を参照してください。

## Agent向けskill

[`axon-kit`](../../plugins/axon-kit/skills) は操作契約と、[再浮上条件](usage.md#再浮上)の許可をユーザー本人に確認する規則を提供します。それ以外の協業方針は利用側のworkflowで定め、[サンプル](../../examples/agent-workflow/README.md)を出発点にできます。plugin内に必要なreferenceを同梱しているため、利用先repositoryにAxonのソースcheckoutを置く必要はありません。対応するCLIとpluginを対象環境へ導入し、管理するrepositoryで呼び出します。

skillは扱う操作の構文を本文に持ち、同じrepositoryのCLIに合わせて更新されるため、通常の操作ではhelpを読みません。helpを読むのは、skillに構文のない操作をするときと、コマンドが構文のエラーなどで拒否されたときです。`axon` が操作に対応していなければ、別の `axon` へ切り替えず、観測したversion・構文・対象を報告して止まります。CLIとsessionに読み込まれたskillの版がずれていると、この報告で止まることがあります。その場合はCLIとpluginをどちらも最新に更新してください。

同梱skillは、Groupを直接着手せず配下から実効lifecycleを導出する規則（[Group の実効 lifecycle](../reference/lifecycle.md#group-の実効-lifecycle)）、`axon reopen`、記録の集合の保存先と `axon storage check`・`axon resolve`・`axon convert`、必須のlabel（`axon capture --label`・`axon label set`）と `axon-declaration/v2` を前提にします。

例えば「このrepositoryの懸念をAxonに未判断として記録して」と依頼できます。対象と任せる範囲は依頼が決め、登録から実装・commitの権限を推測しません。
