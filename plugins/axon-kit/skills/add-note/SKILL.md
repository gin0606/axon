---
name: add-note
description: Axonの既存IssueまたはGroupへ確定した補足情報をimmutableなNoteとして追記する。
---

# 補足を追記する

`axon-kit:conventions` と [保存操作](../conventions/references/mutations.md) に従う。保存済みreasonの補足・訂正では、元の操作を特定する情報と補足・訂正内容を追記する。

`axon note add ID -m TEXT|-F FILE` を実行し、終了コード0と `ID  Note <NOTE_ID> recorded` で保存を確認して返されたNote IDを返す。

結果不明なら、診断の `result unknown after publication at PATH` が示す記録fileの名前がNote IDで、`axon note show ID NOTE_ID` で読めれば適用済みとする。PATHがないか読めなければ、`axon note list ID --recorder-details` で本文を渡したpayloadと比較する。日時やactorの一致だけで自分の操作と決めない。一致候補なしで未適用を確認できる場合だけ同じpayloadで一度再試行できる。一致候補があっても今回分の追記と立証できない場合（同内容の既存Noteがある等）は適用済みとみなさず結果不明として返す。

古いNoteの訂正は、元の安定IDを参照する新しいNoteで行う。追記後の状態操作が失敗しても、保存済みNoteは再追加しない。
