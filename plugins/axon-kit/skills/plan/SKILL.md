---
name: plan
description: Axonに採用判断と目的・完了条件が確定したIssueまたはGroupを未着手として登録する。
---

# 採用済み計画を登録する

`axon-kit:conventions` と [作成契約](../conventions/references/creation.md) に従う。Issue・Groupの採用判断と目的・完了条件が供給済みなら `axon capture --accept --kind issue|group --label LABEL --title TITLE -m TEXT|-F FILE [--parent G] [--needs B]... [--command 'CMD']` で`NotStarted`として登録する（各optionは作成契約）。採用判断と目的・完了条件が揃っていなければ登録せず呼び出し側へ返し、未判断として残す依頼は `axon-kit:capture` が扱う。
