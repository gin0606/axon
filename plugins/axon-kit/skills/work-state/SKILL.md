---
name: work-state
description: Axonの指定Issueの`axon start`・`axon release`と、指定Issue・Groupの`axon complete`を同期する。実装、対象選択、採用判断は行わない。
---

# 作業状態を同期する

`axon-kit:conventions` に従う。操作は `axon start ID`・`axon release ID`・`axon complete ID` を使う。

Issueがすでに`InProgress`なら無条件に開始し直さず、作業の継続意図を呼び出し側へ返す。記録者情報から作業再開や所有権を推測しない。`axon start ID`や`axon complete ID`が`Undecided`の祖先や未完了の依存先で拒否されたら、採用判断や前提の完了を呼び出し側へ返す。

`axon complete ID` は外部workflowの成果・検証が完了したという判断を受けて実行する。Groupの完了前には、直属の子がない場合も含め、子の終了とは別に目的・完了条件と成果の統合、全子孫の終了、必要な検証を最終確認する。確認では不足する情報（子孫の状況・本文・Note・log）だけを読み、全子孫のNote一括取得は必須にしない。子の終了から親の`axon complete`へ自動で広げない。

`Completed`から`NotStarted`へ戻す`axon reopen`はその判断を要し、このcapabilityでは扱わず`axon-kit:update`が適用する。追加Noteは`axon-kit:add-note`で保存確認してから進める。
