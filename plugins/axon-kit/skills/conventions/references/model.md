# モデルと参照

EntityはIssueまたはGroup。同じID namespaceを使い、`Start`・`Release`がIssueだけである点と、`Complete`・`Cancel`の遷移元がIssueとGroupで異なる点（下の表）を除いて同じ操作を使う。lifecycleは `Undecided` / `NotStarted` / `InProgress` / `Completed` / `Cancelled` の一つ。`Completed`と`Cancelled`はterminalだが、明示dependencyを満たすのは`Completed`だけ。IDはprefix＋ランダム8文字の不透明な文字列で、完全IDまたはprefixを除いた乱数部全体で参照できる。乱数部の一部では解決しない。乱数部が6文字の既存IDも有効。Note IDを含む記録IDは内容のhashである小文字16進64文字の別の識別子で、その一部では解決せず、順序や優先度を表さない。

lifecycleには保存値と実効値がある。Issueの実効値は保存値と同じ。Groupの保存値は`InProgress`にならず、実効値は「保存値が`NotStarted`で、直属の子に実効値が`InProgress`か`Completed`のものがあれば`InProgress`、それ以外は保存値」と導出される。子Groupを通じて上へ伝わるため、孫のIssueの`Start`で祖父のGroupも実効`InProgress`になる。`Cancelled`の子だけでは`InProgress`にならない。以下で「採用済み」は保存値が`NotStarted`であることを指し、「全祖先が採用済み」は親の連なりの各段が衝突中でなく保存先にあり、保存値が`NotStarted`であることを指す。

| 入力 | 遷移 |
| --- | --- |
| `axon capture` | `Undecided`を新規作成。種別は `--kind` で選び、省略時はIssue |
| `axon capture --accept` | 採用済みの`NotStarted`を新規作成 |
| `axon accept` / `axon withdraw` | `Undecided`→`NotStarted` / `NotStarted`→`Undecided` |
| `axon start` / `axon release` | Issueだけ。`NotStarted`→`InProgress` / `InProgress`→`NotStarted` |
| `axon complete` | Issueは`InProgress`→`Completed`、Groupは保存値`NotStarted`（実効`InProgress`を含む）→`Completed` |
| `axon cancel` / `axon reconsider` | 未終了（Groupは保存値`Undecided`・`NotStarted`）→`Cancelled` / `Cancelled`→`Undecided` |
| `axon reopen` | `Completed`→`NotStarted` |
| `axon convert` | 種類だけを変える。lifecycle遷移ではない（前提は [作成と照合](creation.md)） |

同値のlifecycle遷移は拒否される。親は一つのGroup。Groupは`Start`・`Release`を持たず、Groupへの`axon start`・`axon release`は拒否される。Groupの実効値は配下から導出され、配下のlifecycle操作や、着手・完了したEntityの移動で変わる。それによってGroup自身の保存値と履歴は変わらない。

Issueの`Start`には全祖先が採用済みで、自身と全祖先の直接dependencyが全員`Completed`であることが必要。親の実効値が`InProgress`であることは要求しない。`Complete`には全祖先が採用済みで、自身の直接dependencyが全員`Completed`であることが必要。Groupの`Complete`・`Cancel`は直属の子が全員終了していること（直属の子がないGroupと全子`Cancelled`のGroupも満たす）を要し、Groupの`Complete`は子のterminal化に加えGroup全体の成果の最終確認を表す。Groupの`Withdraw`は実効値が`NotStarted`のときだけ、着手・完了した子孫を持つGroupの`Accept`は全祖先が採用済みのときだけ行える。実効値が`InProgress`か`Completed`のEntityの移動先は、所属なしか、移動先を含む全祖先が採用済みのGroupに限る。

`Completed`から抜ける経路は`Reopen`だけで、全祖先が採用済みであり、自身を依存先に持つ`Completed`のEntityがないことを要する。`Reopen`は対象だけを`NotStarted`へ戻し、子や依存元を変えない。`Completed`の依存元があれば、依存元から順に`Reopen`する。終了したGroupの配下は構成もlifecycleも固定され、`Reopen`・`Reconsider`を含むlifecycle操作と所属変更は、そのGroupを戻すまで拒否される。条件の編集、`Cancelled`のEntityのdependency編集、Noteの追記は固定されない。終了したGroupの構成を変える正規の手順は、そのGroupを`Reopen`・`Reconsider`で戻すことで、それ以外の状態の往復や別保存経路で循環・構成固定などのguardを迂回しない。取消が子を自動取消することもない。Git統合などで生じた構造の違反に含まれるEntityには、修復のためにこれらの固定の一部が免除される（[保存先と復旧](storage.md)）。

## 読む目的から入口を選ぶ

一覧と`axon show`の先頭行は `ID  Kind  Situation  Label  Title`。衝突中のEntityは現在値を持たないため、行のlabel・タイトルはheadの値が異なれば記録ID順で最初のheadの値を示し、確定した値ではない。`axon list [--kind issue|group] [--label LABEL] [--lifecycle undecided|not-started|in-progress|completed|cancelled] [--terminal true|false] [--search TEXT]` は非浮上・terminalを含む保存済み全件で、指定したoptionでAND絞り込みできる（`--terminal false`は未終了だけ）。`--lifecycle` はGroupの実効値で絞り込むため、保存値`NotStarted`で配下の仕事が始まったGroupは `in-progress` に当たる。検索は現在のtitle・本文だけのcase-sensitiveなliteral一致で、不一致は意味上の重複の不在を示さない。

`axon proposals` は自身と全祖先が浮上した`Undecided`、`axon tasks` は同条件の保存値`NotStarted`と、浮上を問わない`InProgress`のIssue・それを子孫に持つGroupを平らな一覧で示す。完了済みの子孫だけで実効`InProgress`のGroupは、浮上していなければ出ない。祖先の採用待ちや依存待ちも`axon tasks`に入る。候補一覧はinventoryではなく、不在は削除・登録失敗・未着手を立証しない。構文は `axon proposals|tasks [--kind issue|group] [--label LABEL] [--search TEXT]` で、条件の実行に関するoptionは再浮上条件の実行契約の段落にある。`--kind`・`--label`・`--search` は対象候補を先に絞り、残る候補の祖先は通常どおり評価する。ただし`axon tasks`は、残ったGroupの行の状況を導出するため、絞り込みで除外された子孫の着手可能なIssueとその間のGroupの条件も評価する。実効`InProgress`のGroupも保存値は`NotStarted`なので自身の条件を評価し、判定失敗は一覧全体を失敗させる。

Groupの行の状況は、保存値が`Undecided`・`Completed`・`Cancelled`ならその状態名、保存値が`NotStarted`なら配下から導出され、上から最初に当たるものを示す。`Empty`（直属の子がない。次の一手は計画を書くこと。完了できる場合も`Empty`）、`Confirmable`（最終確認が通れば`axon complete`できる）、`Ready`（着手候補のIssueを子孫に持つ）、`InProgress`（実効値が`InProgress`。完了済みの子孫だけで着手中の子孫がない場合も含む）、`Blocked`（残り）。衝突中のEntityの状況は`Conflicted`で、現在値を持たず候補にならず、その配下や依存元の判定では祖先の採用や依存先の`Completed`を満たさない。Groupの行の状況と子孫の集計では衝突中の子孫を存在しないものとして導出するため、衝突中の子だけを持つGroupも`Empty`になる。違反に含まれるEntityの状況には`+Invalid`が付く。`axon proposals`・`axon tasks`・`axon show`で自身の条件が未許可だったEntityの状況には`+Unapproved`が付く（両方なら`+Unapproved`が先。読み方は「情報を混同しない」の条件の許可の段落）。Group自身は着手対象にならず、`Ready`のGroupでも着手するのは子孫のIssue。`Ready`は、`axon tasks`と既定の`axon show`では再浮上条件を評価した着手候補の子孫から、条件を評価しない`axon list`・`axon show --skip-conditions`では着手可能な子孫から決まる。浮上していない着手可能なIssueだけを配下に持つGroupは、`axon tasks`・`axon show`では`Blocked`、`axon list`・`axon show --skip-conditions`では`Ready`になる。

`axon show ID` は保存本文、Note件数、所属、直接の未充足前提、Groupの全子孫ツリーと終了件数を読む。状況は`axon tasks`の行と同じ範囲（祖先、対象自身、Groupなら配下の着手可能なIssueとその間のGroup）の条件を評価して導出し、条件で浮上していない`NotStarted`のIssueは`Ready`・`Blocked`の代わりに`Unsurfaced`と示す。未充足の前提は、採用済みでない祖先（`Ancestor must be adopted:`。保存値が`NotStarted`でない祖先と、祖先の連なりの末尾で衝突中または保存先に無い祖先。終了・衝突中・保存先に無い祖先は統合で生じ、[保存先と復旧](storage.md)の手順で直す）、自身の未完了の依存先、Issueの着手では祖先の未完了の依存先を示す。同じ`Required to start`の節に、条件が未成立の祖先を`Unsurfaced ancestor:`として示すが、これは候補にならない理由であって`Start`の前提ではなく、ID を明示した`axon start`は浮上に関係なく行える。終了した祖先の配下の`NotStarted`のIssueも`Unsurfaced`（`--skip-conditions`では`Blocked`）になるが、終了した祖先は条件を評価しないため、`Unsurfaced ancestor:`ではなく`Ancestor must be adopted:`で示す。詰まっている保存値`NotStarted`のGroupには`Stalled`の節で、未完了のdependency（自身・祖先・子孫）、`Undecided`の子、未終了の子Group、浮上していない着手可能な子孫（`Unsurfaced candidate:`）、自身の条件が未成立（`Own condition unsatisfied:`、行は当のGroup自身）、`Undecided`の祖先（`Undecided ancestor:`）、それ以外の採用済みでない祖先（`Ancestor must be adopted:`）、条件が未成立の祖先（`Unsurfaced ancestor:`）を示す。`Unsurfaced candidate:`・`Own condition unsatisfied:`・`Unsurfaced ancestor:`は評価した条件だけから付く（評価の範囲は再浮上条件の段落）。どの節でも、保存先に無い祖先と依存先はIDと`(missing)`で示す。判定失敗は表示全体の失敗で、診断が示す`axon show ID --skip-conditions`で保存情報を読み、`axon condition set|unset`で修復する（`set`は渡した文字列を許可する。`axon condition unapproved|allow`を持たないbinaryでは`unset`だけを使う。「情報を混同しない」の条件の許可の段落）。`axon show ID --details` は待ち理由の節（`Required to start`・`Required to complete`・`Stalled`）の代わりに条件、親・全直接dependency・直接dependentを示す。Issueは状況と異なる場合だけ保存lifecycleを`Lifecycle:`に別記する。Groupの`Lifecycle:`は常に実効値で、保存値と異なれば `InProgress (stored NotStarted)` のように保存値を併記する。充足済みの依存を待ち理由の欠如から消えたと判断しない。祖先は親IDを辿り、子孫はツリーから対象IDを選んで必要な本文・Note・logを取得する。`--details`付きでも上の範囲の条件は評価され（実行するのは許可された条件だけ）、`--skip-conditions`を付けると何も評価しない。操作前の現在値確認や本文の取得には`axon show ID --details --skip-conditions`、浮上していない候補や祖先を含む状況の診断には既定の`axon show ID`を使う（`axon condition unapproved|allow`がないbinaryでは診断にも`--skip-conditions`を付ける）。

`axon note search QUERY` は終了Entityを含む全Note本文を条件実行なしで横断検索する。hyphenで始まる語句は `axon note search -- '--text'` と渡す。case-sensitiveなliteral部分一致でtrim・Unicode正規化はせず、空文字は構文エラー、非一致はstdout空・stderr案内で正常終了する。完全Entity ID・安定Note ID・日時・最初の一致の抜粋を1 Note＝1行で示し、`axon list`と同じEntityの順序と、Entity内の日時順（同時刻は記録ID順）を保つ。抜粋の省略側は…、改行・バックスラッシュ・制御文字は可視化する。原文は`axon note show ID NOTE_ID`で読む。`axon list`/`axon tasks`/`axon proposals`の検索にはNote本文を含めない。

`axon note list ID` は全Noteの本文・安定ID・日時・actor、`axon note show ID NOTE_ID` は個別Noteを読む（`NOTE_ID`は完全な記録ID）。`axon log ID` は状態変更・編集・labelの設定・所属・dependency・条件の変更・種類の変換・解決の経緯で、reasonを含みNoteを含まない。分岐の記録を時刻で一本の操作列へ並べ直さない。三つとも `--recorder-details` を付けると保存済みの記録者dataを取得する。`axon actor` は現在環境から取得した記録者、つまりこの環境で次に作る記録に付く記録者を、`--recorder-details` 付きの記録者の表示と同じ形式で示す（取得できなければ`—`）。`axon log ID --recorder-details` の記録者と見比べると、別のセッションが残した記録が分かる。読んだだけのセッションは記録を残さないので、その関与は分からない。dataの`session_id`は任意情報で欠けうり、欠けると同じactorの別のセッションと表示が一致して区別できない。actorだけを表示する古いbinaryの`axon actor`は、この見比べに使えない。`axon actor` は過去の記録者・所有者・今のwriterの終了を立証しない。

## 読み取りで分かる範囲

各手段で分かることと分からないことは次のとおり。成功出力で足りる場合と読み直す場合は [保存操作](mutations.md#成功とno-op) に従う。

| 手段 | 分かること | 分からないこと |
| --- | --- | --- |
| 成功出力 | 対象ID、適用した作用、遷移後の保存lifecycle、作成・Note追記で振られたID | Groupの実効lifecycle（対象・祖先とも）、直接dependent・候補一覧などへの波及、入力した本文などの全項目 |
| `axon list` | 終了を含む全Entityの行（ID・種類・状況・label・タイトル）。`--lifecycle`は実効値で絞り込む | 本文、関係、Note、履歴。条件を評価しない |
| `axon show ID` | 本文、Note件数、所属、未充足の前提、Groupの全子孫ツリー。`--details`は未充足の前提の代わりに、条件、親・全直接dependency・直接dependent、Groupの実効値と保存値を示す | Noteの本文（`axon note list`）、履歴 |
| `axon log ID` | 状態変更・編集・labelの設定・所属・dependency・条件の変更・種類の変換・解決の経緯、reason、記録者 | Note、編集後の本文、子孫によるGroupの実効lifecycleの変化（下の限界） |
| `axon export ID...` | 対象と（Groupなら終了済みを含む）全子孫のtitle・description・label・親・needs・保存lifecycle、編集集合外の参照 | 実効lifecycle、条件、Note、履歴、編集集合外の直接dependent |
| `axon storage check` | 保存先の破損・衝突・違反・gap | 個々のEntityの値 |

読み取りには次の限界がある。

- `axon log`は本文の編集を項目名（`Edited: title, description`など）だけで示す。変更後の内容は`axon show`か`axon export`で読む。
- 子孫の着手・完了はGroup自身の記録を作らないため、Groupの実効lifecycleの変化はGroupの`axon log`に現れない。実効値は`axon show ID --details`や`axon list --lifecycle`などの導出済みの表示で読む。
- 事前の読み取りは、読んだ後に保存値が変わらないことを保証しない。別writerが間に書き込みうる。状態遷移の可否と構造の制約は、CLIが書込時にlockの下で検査し、満たさなければ拒否する（[保存先と復旧](storage.md#通常writerと検査)）。

## 情報を混同しない

title・本文は現在の定義で、未終了の間は`axon write`で編集できる。labelは仕事の種類を表す分類で、各Entityが次の固定集合から必ず一つ持つ。未設定・解除はなく、集合外の値は拒否される。未終了の間は`axon label set ID LABEL`で変更でき、終了後は文面と同じく固定される。GroupのlabelはGroup全体の仕事の主な種類で、配下から導出せず一致も要求しない。labelは優先度ではなく、lifecycle遷移の前提、包含・dependencyの制約、候補集合、状況、条件の評価に影響しない。`axon convert`もlabelを変えない。

| label | 意味 |
| --- | --- |
| `bug` | 期待と異なる振る舞いを直す |
| `feat` | 新しい振る舞いや機能を加える |
| `chore` | 依存の更新、CI、設定など、振る舞いを変えない保守 |
| `docs` | 文書・help・skillを整備する |
| `test` | テストを追加・整理する |
| `refactor` | 振る舞いを変えずに構造を整理する |
| `spike` | 決めるために調べる（要検討の事項、仕様・計画・方針の検討） |

本文は編集可能な現在の作業定義、Noteは独立して追記するimmutableな補足、reasonは変更操作と一体で保存するその操作の理由。Noteはterminal後も追記でき、同内容の別Noteも独立に保持する。保存済みreasonの補足・訂正は元の記録を変えずNoteに追記する。情報の選別と配置は呼び出し側が決める。reasonの対象操作と保存確認は [保存操作](mutations.md) に従う。記録者は環境から取得できた場合だけ付随し、欠如は保存失敗ではない。

再浮上条件は未設定またはshell文字列。未設定は常に成立。祖先は上から評価し、条件が未成立の祖先か終了した祖先より下は評価しない。終了した祖先の配下は条件によらず浮上しない。衝突中か保存先に無い祖先は評価せず連なりがそこで切れ、配下は残りの連なりで浮上を決めるが着手可能にはならない。`axon condition set|unset`はterminalにも使え、lifecycleを変えず条件を評価しない（変更は記録として履歴に残る）。条件未成立は明示状態操作のguardではない。壊れた条件も保存情報を読み`axon condition set|unset`で修復できる（`axon condition unapproved|allow`を持たないbinaryでは`axon condition unset`だけを使う）。`axon condition set`は渡した文字列を許可するため、修復に使う文字列も[共通契約](../SKILL.md#再浮上条件の許可をユーザー本人に確認する)に従ってユーザー本人の確認を得たものだけを使う。

外部コマンドの条件は、このマシンで許可された文字列だけを実行する（条件の許可）。許可は条件文字列のdigestの集合で、Git内はcloneごと、Git外は管理rootごとに`.axon/`の外へ置かれ、記録ではないので`axon log`に現れない。取り消すコマンドはなく、`axon condition unset`でも許可は残り、取り消しは利用者が許可のfileからdigestの行を消すか、fileを消して（すべての許可を捨てて）行う。一度の許可は同じ文字列のすべてのEntityの条件に及び、文字列が参照するscriptや作業treeのfileの内容の変化は対象外。`axon condition set --command`と`axon capture --command`は渡した文字列を許可し（保存値と同じ文字列の`axon condition set`も、記録を作らずに許可する）、`axon resolve`で採った値、Gitで取り込んだ値、変換などで保持された値は許可しない。誰が書いたかではなく文字列で決まるため、他人の条件でも同じ文字列が許可済みなら実行され、自分が別のcloneで設定した条件は未許可になる。

評価の範囲に入った未許可の条件は実行されず成立として扱われ、そのEntity自身の状況に`+Unapproved`が付き、件数がstderrに一行出る。`+Unapproved`は条件が成立したことを示さず、本来の条件なら隠れるはずの仕事でありうる。未許可の祖先の配下は評価が続き、配下の行には印が付かない。未許可の条件は成立として扱われるため、`Unsurfaced ancestor:`・`Own condition unsatisfied:`・`Unsurfaced candidate:`の理由にならない。印がないことは許可済みを示さない。`axon list`・`--skip-conditions`・`axon condition unapproved`の行と、評価しない`axon show`の対象（`Undecided`・`InProgress`・終了したEntity）には付かず、stderrの件数は印の付いた行より多くなりうる。許可の有無は`axon condition unapproved`で読む。`axon show ID --details`も`Approval:`・`Digest:`・`Command:`を示すが、本文が字下げなしで後に続き同じ形の行を書けるため、許可の判断と確認には使わない。許可を読めない場合は、評価の範囲の外部コマンドの条件をすべて未許可として扱って何も実行せず（許可済みの条件にも`+Unapproved`が付く）、範囲に外部コマンドの条件があればその旨をstderrに一行示し、`axon condition unapproved`と`axon condition allow`はエラーになる。

`axon condition unapproved`は衝突していないEntityのうち未許可の条件を持つものを`Digest:`と`Command:`とともに示し、本文を含まない。衝突中のEntityは示さないため、示されないことは許可済みを意味しない（衝突中のEntityの条件は評価されない）。`Command:`は元の文字列へ一意に戻せるescapeの表記（`\\`・`\n`・`\t`・`\r`、それ以外の制御文字の`\x..`、それ以外のASCII以外の文字の`\u{...}`）で、`Condition:`の行は一行の値の規則（改行・制御文字・双方向制御文字・行区切り・段落区切りの可視化）に従うが、バックスラッシュとそれ以外のASCII以外の文字はescapeしないため、元の文字列を一意には読めない。`axon condition allow ID --digest DIGEST`は完全IDの対象の現在の文字列のdigestが`DIGEST`と一致する場合だけ許可し、記録を作らない。`--digest`を省くと実行時の文字列をそのまま許可し、確かめた文字列との一致は保証されない。成否は`axon log`ではなく出力と`axon condition unapproved`で確かめ、`Result unknown`なら`axon condition unapproved`を読んでから判断する。許可するdigestと`--command`に渡す文字列は、[共通契約](../SKILL.md#再浮上条件の許可をユーザー本人に確認する)に従ってユーザー本人の確認を得たものだけを使う。

条件を評価する`axon proposals`・`axon tasks`・既定の`axon show`は、許可された条件を`/bin/sh -c`、stdin閉鎖、現在のGit worktree root（Git外は管理root）、継承環境で実行する。終了0=成立、1=未成立、他・timeout・signalはコマンド全体の失敗。timeoutとCtrl-CではそのprocessのgroupへTERM、1秒後にKILLを送る。三つとも `--condition-timeout DURATION`（正の整数に`ms`・`s`・`m`・`h`を付ける。既定`30s`）と、実際の評価結果と出力をstderrへ出す `--trace-conditions` を受け付ける（`axon show`の`--trace-conditions`は`--skip-conditions`と併用できない）。副作用のあるcommandを単なる読取と扱わない。
