---
name: capture
description: Axonに未判断の懸念を新しいIssueまたはGroupとして登録する。採用や実装には使わない。
---

# 未判断を残す

`axon-kit:conventions` と [作成契約](../conventions/references/creation.md) に従う。与えられた懸念の目的と境界を保ち、`axon capture --kind issue|group --label LABEL --title TITLE -m TEXT|-F FILE [--parent G] [--needs B]... [--command 'CMD']` で`Undecided`として登録する（各optionは作成契約）。`--accept` は付けない。採用済みとして登録する依頼は `axon-kit:plan` が扱う。
