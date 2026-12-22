---
name: resolve
description: Axonの保存先の衝突と構造の違反を`axon storage check`で検出し、`axon resolve`と通常操作で解消して通常操作へ戻す。Git操作の完遂、破損したfileの修復、保存先の初期化には使わない。
---

# 衝突と違反の解決

`axon-kit:conventions` に従う。境界は [保存先と復旧](../conventions/references/storage.md) を読む。採るheadと修復の効果は呼出し側の判断または合意済みの効果から決め、意味上の選択が未確定なら候補を返す。

1. `axon storage check` を単独で実行し、終了コードと種類ごとの行を読む。破損があれば報告されたpathと理由、`Hint:` の案内を返し、fileの復元（Gitの履歴からの取り出し、改行変換の解消）は呼出し側の権限で行う。gapだけなら終了0の情報で、操作は続けられる。headerのformatがbinaryより新しい診断なら、fileを戻さずにaxonの更新が要ることを返す。Git indexで `.axon/` の下のpathがunmergedと報告されたら、診断が示すworktreeでそのpathのGitでの解決とstageが要ることを返す。`.axon/header.json` のGitでの衝突は、両側のstore IDが違えば別々の`axon init`で作ったstoreどうしの統合で、一つの保存先にはできないことも返す。store ID・format・prefixが同じで整形（改行・空白）だけが違うなら同じheaderで、どちらの側を採っても読めることを返す。整形済みのheaderを読めない古いbinaryと共有するなら、`axon init`が書いたままの側（末尾のLFまで1行）をGitで採る必要があることも返す。
2. 衝突中のEntityがあれば、`axon resolve [ID]` で各headの記録ID・操作・lifecycle・種類・label・タイトルを読み、両側の経緯は `axon log ID` と `axon note list ID`、headの本文や関係の値は確定した保存先の記録file `.axon/records/<記録IDの先頭2文字>/<記録ID>` の `after` を読んで確かめる。解決はheadの一つの現在値全体を採り、項目ごとの合成はできない。`parent missing; likely newer` の付いたheadはgapによる偽の衝突の新しい側である可能性が高いが、この印や日時だけで採る側を決めない。欠けた記録fileをGitの履歴から戻せる場合は、解決せずに衝突が消えることがあるので、その選択肢も返す。
3. `axon resolve ID --head RECORD_ID`（`RECORD_ID`は完全な記録ID）を実行する。reasonの付与・保存確認・結果不明の照合は [保存操作](../conventions/references/mutations.md) に従う。`axon resolve`は採ったheadの再浮上条件を許可しない。その文字列がこのclone・管理rootで許可済みでなければ、以後評価の範囲で実行されず`+Unapproved`になる。成功出力の `+Invalid` は対象Entity自身の違反だけを示し、他のEntityに残った違反は次の手順の `axon storage check` で読む。採らなかったheadの変更をやり直すかは呼出し側の判断で、衝突がなくなってから通常操作で行う。条件の変更をやり直すときも、記録fileやheadの値を`axon condition set --command`へ写さず、[共通契約](../conventions/SKILL.md#再浮上条件の許可をユーザー本人に確認する)に従ってユーザー本人の確認を得た文字列だけを使う（渡した文字列は許可される）。衝突中のEntityが一つでも残る間は通常操作が拒否されるため、全Entityを解決してから次へ進む。
4. 衝突を解決した後は `axon storage check` で衝突が残っていないことと残った違反を確認する。違反があれば `axon show ID --details --skip-conditions` も読み、`axon reopen ID`（依存元から順に）、`axon parent unset ID`・`axon parent set ID --parent G`、`axon dep rm A --needs B`、再採用の`axon accept ID`、`axon withdraw ID`・`axon cancel ID`などの通常操作で直す。通常操作は違反を増やせないため、拒否されたら診断に従って順序や操作を変え、Git操作や記録fileの削除で回避しない。途中で止まった `axon import apply` が残した違反は通常操作で直さず、`axon-kit:declaration` の再試行に任せる。修復が呼出し側の与えた範囲を超える違反は報告して残す。
5. 違反を修復した場合は `axon storage check` で、衝突が残らず残る違反が報告済みのものだけであることを確認して通常操作へ戻る。gapは欠けた記録fileをGitの履歴から戻せば埋まるが、戻すかどうかとそのGit操作は呼出し側の権限で行う。

記録fileのstage・commit、merge・rebaseの続行・中止は呼出し側の権限で行う。対象、採ったhead、残った違反・gap・破損、保存結果を返す。
