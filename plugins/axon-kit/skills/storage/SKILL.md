---
name: storage
description: Axonの保存先を`axon init`で新規初期化し、求められれば運用の手順を案内し、保存先を`axon storage check`で検査する。衝突・違反の解決や既存データの修復には使わない。
---

# 新規初期化と保存先の検査

`axon-kit:conventions` と [保存先と復旧](../conventions/references/storage.md) に従う。`axon init [PREFIX]` はGit内では現在のworktree rootが対象で、Git外では現在directoryが対象になる。独立試用はGit外かつ既存保存先配下ではないdirectoryで行う。

対象rootで単独commandで初期化し、終了コード0と成功出力のheaderのpathを確認する。Git内で初期化した場合は、`.axon` がuntrackedであること、運用を選ぶまでは `git add -A` でcommitされること、無視する運用と追跡する運用のどちらを使うかは利用者が決め一つのrepositoryでは混ぜないことを呼出し側へ返す。`axon init`が表示する手順の案内は呼出し側が明示的に求めた場合だけ行い、ignore fileの編集、stage・commitはこのskillから実行しない。

`axon storage check [ROOT]` は探索で確定した保存先、または指定した管理rootを、条件実行や保存先の変更なしに検査し、破損・衝突・違反・gapを報告する。破損・衝突・違反があれば終了1、gapだけなら終了0。Git indexで `.axon/` の下のpathがunmergedと報告された場合は、診断が示すworktreeでのGitでの解決とstageが要ることを呼出し側へ返す。`.axon/header.json` のGitでの衝突は、両側のstore IDが違えば別々の`axon init`で作ったstoreどうしで一つの保存先にはできないこと、store ID・format・prefixが同じで整形（改行・空白）だけが違うならどちらの側を採っても読めること（整形済みのheaderを読めない古いbinaryと共有するなら、`axon init`が書いたままの末尾のLFまで1行の側を採る必要があること）も返す。種類ごとの行がない `Error:` の終了1（未初期化など）は検査結果ではない。検査結果、初期化の保存結果、残ったartifactを返す。
