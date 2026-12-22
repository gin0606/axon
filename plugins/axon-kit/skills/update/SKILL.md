---
name: update
description: Axonの対象と変更内容が確定したEntityに、状態・種類・本文・label・包含・依存・再浮上条件の更新・許可を適用・検証する操作契約。同じGroupや依存でつながる複数Entityのtitle・本文・label・包含・依存の一括変更は通常`axon-kit:declaration`の対象。採用判断や変更内容の策定は行わない。
---

# 既存Entityを更新する

`axon-kit:conventions` に従う。与えられた判断に対応する次の操作を使う。

- lifecycle: `axon accept|withdraw|cancel|reconsider|reopen ID`
- タイトルと本文: `axon write ID [--title TITLE] [-m TEXT|-F FILE]`（`--title`と本文の少なくとも一方。titleは一行で200文字以内）
- label: `axon label set ID LABEL`
- 包含: `axon parent set ID --parent G`・`axon parent unset ID`
- 依存: `axon dep add|rm A --needs B`（AがBの`Completed`を待つ）
- 条件: `axon condition set ID --command 'CMD'`・`axon condition unset ID`
- 条件の許可: `axon condition unapproved`・`axon condition allow ID --digest DIGEST`（`ID`は完全IDだけ、`DIGEST`は小文字16進64文字）
- 種類: `axon convert ID --kind issue|group`（前提は [作成と照合](../conventions/references/creation.md)）

未終了の本文は`axon write`、labelは`axon label set`で直接編集し、terminal後の訂正はNoteで行うため、本文やlabelの変更のためだけにlifecycleを往復させない。`axon condition`はシェル文字列を保存し、実行環境（[再浮上条件の実行契約](../conventions/references/model.md#再浮上条件の実行契約)）と副作用を呼び出し側の意図と照合する。

前提を満たさない場合や拒否された場合でも、予定にない子の終了、別対象や祖先の採用、終了した祖先の`Reopen`・`Reconsider`、`Completed`の依存元の`Reopen`へ自動で広げず、行うかを呼び出し側へ返す。
