---
name: add-note
description: Axonの既存IssueまたはGroupへ確定した補足情報をimmutableなNoteとして追記する。
---

# 補足を追記する

`axon-kit:conventions` と [保存操作](../conventions/references/mutations.md) に従う。保存済みreasonの補足・訂正では、元の操作を特定する情報と補足・訂正内容を追記する。

最初の追記前に `axon note list ID` のNote ID集合と固定payloadを保持する。`axon note add ID -m TEXT|-F FILE` を実行し、終了コード0と `ID  Note <NOTE_ID> recorded` で保存を確認して返されたNote IDを返す。

結果不明なら `axon note list ID --recorder-details` で事前集合になかったNoteを取得し、本文を固定payloadと比較する。必要な個別Noteは `axon note show ID NOTE_ID --recorder-details` で読む。日時と取得できた記録者は補助情報として扱う。actor一致だけで自分の操作と決めない。一致候補なしで未適用を確認できる場合だけ同じpayloadで一度再試行できる。

古いNoteの訂正は、元の安定IDを参照する新しいNoteで行う。追記後の状態操作が失敗しても、保存済みNoteは再追加しない。
