# ADR-0007: マッチの表現と列挙の方針

- 状態: MVP 提案仕様（一部は暫定）
- 日付: 2026-11-23（C-03 の実装 #13 で決定）

## Context

アクションの実行（ADR-0002）には、クエリが成り立つかどうかだけでなく、どの要素にマッチしたか（証人）が必要である。修正前は、マッチの列挙が `eval` の内部（`eval_generators`）に隠れていて、すぐに Uber-flower の出力インスタンスに変換されていた。

## Decision

- **API**: `eval::matches(instance, &tableau) -> Result<Vec<Match>, CompletionError>` と `Tableau::matches(&instance)` を公開する。`Tableau { fr, wh }` は `#for` と `#where` の組で、`QueryEntity` はこれに `#return` / `#keys` を加えたもの（#20）。
- **表現**: `Match` は、$F_Q \to I$ の準同型を「`#for` の各変数の行き先」で表す。`VarId → EntityId` の対応（`BTreeMap`）で、行き先はエンティティの永続 ID（#18）。等式の判定や出力の組み立てでは、`Match::to_subst(&instance)` でエンティティの定数記号 `TermInner::Fun(OperId, [])` の代入に戻す。
- **非単射**: 異なる変数が同じ要素に移るマッチを許す（$\operatorname{Hom}$ は単射を要求しない）。
- **順序**: 同じ入力に対しては、同じ順序でマッチを返す（計画の再現性のため）。順序は、変数を `VarId` の昇順（`#for` で宣言した順）に並べ、各変数の行き先を `Instance.elems` の順（`#elem` で宣言した順）に並べたときの辞書式順序とする。先に宣言した変数ほど上位の桁になる（#15 で実装）。

## Consequences / 暫定事項と対応する Issue

| 項目 | 現状 | 対応 |
| --- | --- | --- |
| 列挙の順序 | `matches` の中で変数を `VarId` 順に並べてから直積を作る（`Context` 自体は `HashMap` のまま） | #15 で対応済み |
| 行き先の表現 | エンティティの永続 ID（`EntityId`） | #18 で対応済み。D-02 の Symbolic Patch はここから対象の ID を受け取る |
| tableau の型 | `Tableau { fr, wh }` を切り出し、`QueryEntity` が持つ | #20 で対応済み。D-01 のアクションの適用条件にも使う |
| 列挙の方式 | 直積をすべて作ってから絞り込み、`Vec` で返す | 遅延列挙と早めの絞り込み（#21、C-05） |
| 非単射の禁止 | 等式の連言では「x ≠ y」を書けない | 書き方を決める（#22、C-04） |
