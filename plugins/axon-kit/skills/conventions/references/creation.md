# 作成と照合

新規登録は `axon capture [--accept] --kind issue|group --label LABEL --title TITLE -m TEXT|-F FILE [--parent G] [--needs B]... [--command 'CMD']` で行う。未判断の懸念は `--accept` なしで`Undecided`、採用済み計画は `--accept` 付きで`NotStarted`を作る。titleは一行で200文字以内。必要な `--parent G`、複数指定できる `--needs B`、供給された初期条件 `--command` は同じ作成へ含める。`--kind` は省略するとissueになるため、供給されたkindを毎回明示し、未供給なら既定に頼らず呼び出し側へ返す。labelは固定集合（[モデルと参照](model.md#情報を混同しない)）の値で、未供給なら推測せず呼び出し側へ返す。

登録後の種類の変換は `axon convert ID --kind issue|group` で、呼び出し側が種類を与えた場合だけ行う。保存値が`Undecided`・`NotStarted`のEntityだけに行え、子を持つGroupは変換できない（`InProgress`のIssueを`axon release`するかは呼び出し側の判断）。lifecycle・所属・dependency・文面・label・条件・Noteは変わらない。

結果不明なら `axon list` と個別の `axon show ID --details --skip-conditions`・`axon log ID` から渡した全入力とCreated記録を照合する。時刻、actor、同名だけで自分の操作と決めない。全入力に一致する候補がなく未適用を立証できる場合に限り、同じpayloadで一度だけ再試行し、その結果も同じ手順で照合する。一致候補があっても今回分の新規作成と立証できない場合（同内容の既存Entityがある等）は適用済みとみなさず結果不明として返す。
