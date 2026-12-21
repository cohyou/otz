use std::{collections::{BTreeMap, HashMap}, rc::Rc};

use crate::{
    completion::{subst::{Subst, Var}, CompletionError}, context::Context, equation::Equation, id::{EntityId, OperId, TypeId, VarId}, instance::{Elem, Instance}, symbol_table::Names, term::{Term, TermInner}
};

// 以下の 2 つの定義は、P. Schultz, R. Wisnesky, "Algebraic Data Integration"
// (arXiv:1503.03571) の 4.3 節（Uber-flower Queries）からの引用。

/// A tableau over a schema S is a pair of:
/// • a context over S, called the for clause, fr and
/// • a set of quantifier-free equations between terms in Terms(S,fr), called the where clause wh.

/// An uber-flower S →T consists of, for each entity t ∈ T:
/// • a tableau (fr(t), wh(t)) over S and,
/// • for each attribute att: t→t′∈T, a term [att] in Termst′ (S,frt), called the return clause for att, and
/// • for each foreign key fk: t→t′∈T, a transform [fk] from the tableau for t′to the tableau for t (note
/// the reversed direction), called the keys clause for fk,
/// • such that an equality-preservation condition holds. We defer a description of this condition until
/// section 4.3.1.

#[derive(Default)]
pub struct Query(pub Vec<QueryEntity>);

/// tableau (fr, wh)。#for の型付き変数の context と、#where の等式の連言。
/// Uber-flower の各エンティティの条件にも、アクションの適用条件 Q_a にも使う。
///
/// 出典: Schultz & Wisnesky, "Algebraic Data Integration"（arXiv:1503.03571）の 4.3 節。
/// context は 3 節の定義（変数と sort の組の有限集合で、同じ変数に 2 つの sort は付かない）。
/// 論文との違い:
/// - 論文は uber-flower の for 節の変数を entity に限ることを通常要求する（4.3 節）が、
///   ここでは検査していない（バックログ C-04）。
/// - マッチの行き先は、論文の eval（5.4.1 節）では ⟦I_EA⟧ の元だが、
///   ここでは生成元に限る（ADR-0005。外部キーが全域的なら一致する。検査は #17）。
#[derive(Default, Debug, Clone)]
pub struct Tableau {
    pub fr: Context,
    pub wh: Vec<Equation>,
}

impl Tableau {
    /// この tableau のマッチを列挙する（matches を参照）
    pub fn matches(&self, instance: &Instance) -> Result<Vec<Match>, CompletionError> {
        matches(instance, self)
    }
}

#[derive(Default, Debug)]
pub struct QueryEntity {
    pub entity: Vec<TypeId>,
    pub tableau: Tableau,
    pub ret: Vec<(OperId, TermInner)>,
    // keys: t -> t'
    // transform from tableau for t' to tableau for t
    pub keys: Vec<(OperId, VarId, TermInner)>,
}

/// クエリを評価して出力インスタンスを作る。
/// マッチの判定や値の正規化に使う補完が上限までに終わらなければ CompletionError を返す。
pub fn eval(instance: Instance, query: Query) -> Result<Instance, CompletionError> {
    let saturated = instance.saturate();

    // generator
    let matches = query.0.iter().map(|query_entity| {
        query_entity.tableau.matches(&saturated)
    })
    // .inspect(|subst| { dbg!(&subst); })
    .collect::<Result<Vec<_>, _>>()?;

    let elems = matches.into_iter().flatten().map(|m| {
        Elem::Subst(m.to_subst(&saturated))
    }).collect::<Vec<_>>();

    // #return・#keys の値の正規化にも、マッチの判定と同じ規則（データ + スキーマの公理）を使う
    let rules = saturated.equality_rules()?;

    // attの処理
    let attrs = query.0.iter().map(|qe| {
        qe.ret.iter().map(|(operid, term)| {
            // dbg!(operid, term);
            let attrs = elems.iter().filter_map(|e| {
                if let Elem::Subst(subst) = e {
                    let substed_term = term.substitute(subst);
                    let subst_vec = subst.sorted_entries();

                    let right_term = Term {
                        context: Rc::new(Context::default()),
                        names: Rc::new(Names::default()),
                        inner: substed_term.clone(),
                    };
                    let right = right_term.normalize(&rules);
                    Some(Equation {
                        context: Rc::new(Context::default()),
                        names: instance.names.clone(),
                        left: Rc::new(TermInner::Fun(
                            operid.clone(),
                            vec![
                                Rc::new(TermInner::Subst(subst_vec))
                            ],
                        )),
                        right: right.inner.clone(),
                    })
                } else {
                    None
                }
            }).collect::<Vec<_>>();
            // dbg!(&attrs);
            attrs
        }).flatten().collect::<Vec<_>>()
    }).flatten().collect::<Vec<_>>();
    
    // foreign keyの処理
    let keys = query.0.iter().map(|qe| {
        qe.keys.iter().map(|(operid, varid, term)| {
            let keys = elems.iter().filter_map(|e| {
                if let Elem::Subst(subst) = e {
                    let substed_term = term.substitute(subst);
                    let subst_vec = subst.sorted_entries();

                    let keys_map = HashMap::from([(
                        Var::Id(varid.clone()),
                        substed_term.clone(),
                    )]);
                    let keys_subst = Subst::new(keys_map);
                    let right_subst = subst.compose(&keys_subst);
                    let right_subst_vec = right_subst.sorted_entries().into_iter().map(|(varid, inner)| {
                        let term = Term {
                            context: Rc::new(Context(HashMap::new())),
                            names: Rc::new(HashMap::new()),
                            inner: inner.clone(),
                        };
                        let inner = term.normalize(&rules).inner.clone();
                        (varid.clone(), inner)
                    }).collect::<Vec<_>>();

                    Some(Equation {
                        context: Rc::new(Context(HashMap::new())),
                        names: instance.names.clone(),
                        left: Rc::new(TermInner::Fun(
                            operid.clone(),
                            vec![
                                Rc::new(TermInner::Subst(subst_vec))
                            ],
                        )),
                        right: Rc::new(TermInner::Subst(right_subst_vec)),
                    })
                } else {
                    None
                }
            }).collect::<Vec<_>>();
            keys
        }).flatten().collect::<Vec<_>>()
    }).flatten().collect::<Vec<_>>();
                    
    let data = [attrs, keys].concat();

    Ok(Instance {
        names: instance.names.clone(),
        schema: instance.schema,
        elems: elems,
        data: data,
        // 出力の要素はマッチ（Elem::Subst）で、エンティティ ID はまだ割り当てない
        next_entity_id: Default::default(),
    })
}

/// クエリのマッチ（証人）。frozen instance F_Q からインスタンス I への準同型
/// m: F_Q → I を、#for の各変数の行き先（I のエンティティの永続 ID）で表したもの。
/// 異なる変数が同じエンティティに移ってもよい（非単射のマッチ）。
/// アクションの Patch（バックログ D-02）は、ここから対象のエンティティ ID を受け取る。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Match(BTreeMap<VarId, EntityId>);

impl Match {
    /// 変数 var の行き先のエンティティ
    #[allow(dead_code)]
    pub fn get(&self, var: &VarId) -> Option<EntityId> {
        self.0.get(var).copied()
    }

    /// (変数, 行き先) を VarId の昇順に列挙する
    #[allow(dead_code)]
    pub fn iter(&self) -> impl Iterator<Item = (&VarId, &EntityId)> {
        self.0.iter()
    }

    /// 各変数を、行き先のエンティティを表す定数の項に置き換える代入。
    /// 等式の判定や Uber-flower の出力の組み立てに使う。
    /// instance は、このマッチを列挙したインスタンス（そこに無い ID が含まれていれば panic）。
    pub fn to_subst(&self, instance: &Instance) -> Subst {
        let map = self
            .0
            .iter()
            .map(|(var, id)| {
                let term = instance
                    .entity_term(*id)
                    .unwrap_or_else(|| panic!("entity {:?} is not in the instance", id));
                (Var::Id(var.clone()), term)
            })
            .collect::<HashMap<_, _>>();
        Subst::new(map)
    }
}

/// クエリ Q = (fr, wh) のインスタンス I におけるマッチ全体
///
///     Sol(Q, I) ≅ Hom(F_Q, I)
///
/// を列挙する。Q は tableau で、fr は型付き変数の context（#for）、wh は等式の連言（#where）。
///
/// - 変数の行き先は、I のエンティティ（#elem で宣言した生成元）のうち型が合うもの。
///   マッチはその永続 ID（EntityId）を持つ。
/// - wh の各等式は、データの等式とスキーマの公理から導けるかで判定する
///   （Instance::equality_rules）。その補完が上限までに終わらなければ CompletionError を返す。
/// - 結果の順序は決定的: 変数を VarId の昇順（#for で宣言した順）に並べ、
///   各変数の行き先を I のエンティティの順（#elem で宣言した順）に並べたときの辞書式順序。
///   VarId の小さい変数ほど上位の桁になる。
///
/// Uber-flower の評価では、マッチが eval(Q)(I)(t) の生成元になる
/// （Schultz & Wisnesky, arXiv:1503.03571 の 5.4.1 節）:
/// eval(Q)(I)(t) := { [v_i → e_i] | I ⊢ eq[v_i → e_i], ∀eq ∈ wh(t), ∀e_i ∈ I_EA(s_i) }
pub fn matches(instance: &Instance, tableau: &Tableau) -> Result<Vec<Match>, CompletionError> {
    let Tableau { fr, wh } = tableau;
    // fr の各変数に、型の合う要素を独立に割り当てた環境（直積）をすべて作る。
    // Context は HashMap で反復順が実行ごとに変わるので、VarId 順に並べてから直積を作る。
    let mut vars = fr.0.iter().collect::<Vec<_>>();
    vars.sort_by_key(|(varid, _)| *varid);
    let candidates = vars.into_iter().fold(
        vec![Match(BTreeMap::new())],
        |partials, (varid, tp)| {
            let mut next = Vec::new();
            for partial in &partials {
                for (id, oper) in instance.entities() {
                    if oper.cod.as_ref() == tp {
                        let mut m = partial.0.clone();
                        m.insert(varid.clone(), id);
                        next.push(Match(m));
                    }
                }
            }
            next
        },
    );

    if wh.is_empty() {
        return Ok(candidates);
    }

    // 補完は一度だけ行い、すべての候補の判定で使い回す
    let rules = instance.equality_rules()?;

    // すべての等式を満たす必要がある(all)
    let matches = candidates
        .into_iter()
        .filter(|candidate| {
            let subst = &candidate.to_subst(instance);
            wh.iter().all(|eq| {
                let left_substed = eq.left_term().substitute(subst);
                let right_substed = eq.right_term().substitute(subst);

                let substituted_equation = Equation {
                    context: left_substed.context,
                    names: left_substed.names,
                    left: left_substed.inner,
                    right: right_substed.inner,
                };
                // println!("substituted_equation: {}", substituted_equation);
                substituted_equation.holds_under(&rules)
            })
        })
        .collect();
    Ok(matches)
}

impl TermInner {
    pub fn var(varid: VarId) -> Self {
        TermInner::Var(varid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::oper::Oper;
    use crate::r#type::Type;

    fn make_oper(id: usize, cod: &Type) -> Oper {
        Oper::new(
            OperId(id),
            Rc::new(Type::Unary(TypeId(0))),
            Rc::new(cod.clone()),
        )
    }

    /// 定数記号の列からエンティティを順に追加したインスタンス
    fn instance_with(opers: Vec<Oper>) -> Instance {
        let mut instance = Instance::default();
        for oper in opers {
            instance.add_entity(oper);
        }
        instance
    }

    /// #for x y: Tp のように同じ型の複数変数がある場合、
    /// それぞれ独立に要素を割り当てた直積の環境がすべて得られること。
    ///
    /// 実際のクエリ構文では以下に対応する(#where等は無し):
    ///   #instance i
    ///   #for e1 e2: Emp
    /// Empが2件なら、(e1,e2)の組は (e1,e1)(e1,e2)(e2,e1)(e2,e2) の4通り。
    /// これはEmpテーブル自身とのCROSS JOIN(自己結合)に相当する。
    /// 修正前は1つの要素をe1,e2両方に割り当てていたため、
    /// (e1,e1)(e2,e2)のような対角成分しか得られず、
    /// (e1,e2)(e2,e1)のような異なる要素同士の組が漏れていた。
    #[test]
    fn test_eval_generators_cross_product_same_type() {
        let tp = Type::Unary(TypeId(1));
        let instance = instance_with(vec![make_oper(1, &tp), make_oper(2, &tp)]);

        let mut fr = Context::default();
        fr.0.insert(VarId(0), tp.clone());
        fr.0.insert(VarId(1), tp.clone());

        let tableau = Tableau {
            fr,
            ..Default::default()
        };

        let substs = tableau.matches(&instance).unwrap();
        // 2変数 x 2要素 = 4通りの直積になっているはず(修正前は2通りだった)
        assert_eq!(substs.len(), 4);
    }

    /// 型が異なる複数の#for行(エンティティ間のjoin)も、
    /// マージされた1つのcontextとして直積が取れること。
    ///
    /// 実際のクエリ構文では以下に対応する(#where等は無し):
    ///   #instance i
    ///   #for e: Emp
    ///   #for d: Dept
    /// Empが2件・Deptが1件なら、(e,d)の組は2通り。
    /// これはEmpとDeptのCROSS JOIN(全組み合わせ)に相当する
    /// (実務上は続けて `#where wrk!e = d` のように書いて
    ///  INNER JOIN相当に絞ることが多いが、このテストはその手前の
    ///  「直積が正しく生成されるか」だけを見ている)。
    /// 修正前は#for行ごとに別のcontextとして扱われ、
    /// eとdを両方含む環境が1件も生成されなかった。
    #[test]
    fn test_eval_generators_cross_product_different_types() {
        let tp1 = Type::Unary(TypeId(1));
        let tp2 = Type::Unary(TypeId(2));
        let instance = instance_with(vec![
            make_oper(1, &tp1),
            make_oper(2, &tp1),
            make_oper(3, &tp2),
        ]);

        let mut fr = Context::default();
        fr.0.insert(VarId(0), tp1.clone());
        fr.0.insert(VarId(1), tp2.clone());

        let tableau = Tableau {
            fr,
            ..Default::default()
        };

        let substs = tableau.matches(&instance).unwrap();
        // tp1の要素2つ x tp2の要素1つ = 2通り
        assert_eq!(substs.len(), 2);
    }

    /// マッチの行き先はエンティティの永続 ID で、定数記号の番号（OperId）ではない（#18）。
    /// 項に戻すときは、そのエンティティの定数記号を使う。
    #[test]
    fn test_match_targets_are_entity_ids() {
        let tp = Type::Unary(TypeId(1));
        // OperId の順とエンティティ ID の順をわざと逆にする
        let instance = instance_with(vec![make_oper(10, &tp), make_oper(5, &tp)]);

        let mut fr = Context::default();
        fr.0.insert(VarId(0), tp.clone());
        let tableau = Tableau { fr, ..Default::default() };

        let ms = tableau.matches(&instance).unwrap();
        let targets = ms.iter().map(|m| m.get(&VarId(0)).unwrap()).collect::<Vec<_>>();
        assert_eq!(targets, vec![EntityId(0), EntityId(1)]);

        let terms = ms
            .iter()
            .map(|m| m.to_subst(&instance).sorted_entries()[0].1.clone())
            .collect::<Vec<_>>();
        assert_eq!(
            terms,
            vec![
                Rc::new(TermInner::Fun(OperId(10), vec![])),
                Rc::new(TermInner::Fun(OperId(5), vec![])),
            ]
        );
    }

    /// サンプルのインスタンス（example/instance/i.instance）とクエリを同じ記号表で読み込み、
    /// マッチを「変数↦要素」の文字列にして、matches が返した順に返す。
    /// 1 つのマッチの中も、変数を VarId 順（#for で宣言した順）に並べる。
    fn sample_matches(query: &str) -> Vec<String> {
        use crate::{context_table::CtxtTable, id::Symbol, symbol_table::SymbolTable};
        use combine::EasyParser;

        let types = SymbolTable::<TypeId>::new();
        let opers = SymbolTable::<OperId>::new();
        let ctxts = CtxtTable::new();
        let instance = crate::parser::parse_instance_with(
            "example/instance/i.instance",
            &types,
            &opers,
            &ctxts,
        );
        let query_entity = crate::parser::query::query_entity_parser::<combine::easy::Stream<&str>>(
            &types, &opers, &ctxts,
        )
        .easy_parse(query)
        .unwrap()
        .0;

        let var_names: HashMap<VarId, String> = ctxts
            .current_var_table()
            .into_iter()
            .filter_map(|(name, sym)| match sym {
                Symbol::Var(id) => Some((id, name)),
                _ => None,
            })
            .collect();
        // エンティティ ID → 定数記号 → 名前
        let elem_name = |id: EntityId| {
            let oper_id = instance.entity(id).unwrap().id.clone();
            opers
                .table
                .borrow()
                .iter()
                .find(|(_, v)| **v == oper_id)
                .map(|(k, _)| k.clone())
                .unwrap()
        };

        let mut vars = query_entity.tableau.fr.0.keys().collect::<Vec<_>>();
        vars.sort();
        query_entity
            .tableau
            .matches(&instance.saturate())
            .unwrap()
            .iter()
            .map(|m| {
                vars.iter()
                    .map(|v| format!("{}↦{}", var_names[*v], elem_name(m.get(v).unwrap())))
                    .collect::<Vec<_>>()
                    .join(",")
            })
            .collect()
    }

    /// Hom(F_Q, I) に対応するマッチの列挙（バックログ C-03）
    ///
    /// サンプルのデータ（抜粋）:
    ///   wrk: e1↦d3, e2↦d2, e3↦d1, e4↦d2, e5↦d3, e6↦d2（e7 はデータなし）
    ///   mgr: e1↦e1, e2↦e4, e3↦e3, e4↦e4, e5↦e1, e6↦e7（e7 はデータなし）
    /// スキーマの公理:
    ///   mgr(mgr(e)) = mgr(e),  wrk(mgr(e)) = wrk(e)
    /// e7 にはデータが無いが、公理から次が導ける:
    ///   wrk(e7) = wrk(mgr(e6)) = wrk(e6) = d2
    ///   mgr(e7) = mgr(mgr(e6)) = mgr(e6) = e7
    #[rstest::rstest]
    // 成立する: 複数のマッチ。e7 はスキーマの公理を使って初めてマッチする
    #[case("#for e: Emp\n#where wrk!e = d2;", &["e↦e2", "e↦e4", "e↦e6", "e↦e7"])]
    // 成立しない: e2 を上司に持つ社員はいない
    #[case("#for e: Emp\n#where mgr!e = e2;", &[])]
    // 変数が複数: 異なる変数が同じ要素に移る非単射のマッチ（x↦e1,y↦e1 など）を含む
    #[case("#for x y: Emp\n#where mgr!x = y", &[
        "x↦e1,y↦e1", "x↦e2,y↦e4", "x↦e3,y↦e3", "x↦e4,y↦e4",
        "x↦e5,y↦e1", "x↦e6,y↦e7", "x↦e7,y↦e7",
    ])]
    // 外部キーを辿る: 途中の mgr の等式（Emp 型）も使う必要がある
    #[case("#for e: Emp\n#where wrk!mgr!e = d2;", &["e↦e2", "e↦e4", "e↦e6", "e↦e7"])]
    // 属性（Int / Str）の等式
    #[case("#for e: Emp\n#where sal!e = 250", &["e↦e1"])]
    #[case("#for e: Emp\n#where last!e = \"Gauss\"", &["e↦e1"])]
    // 型の異なる変数の結合
    #[case("#for e: Emp\n#for d: Dept\n#where wrk!e = d\n#where sec!d = e", &[
        "e↦e3,d↦d1", "e↦e5,d↦d3", "e↦e6,d↦d2",
    ])]
    // 条件なし: 型の合う全要素
    #[case("#for e: Emp", &["e↦e1", "e↦e2", "e↦e3", "e↦e4", "e↦e5", "e↦e6", "e↦e7"])]
    fn test_matches(#[case] query: &str, #[case] expected: &[&str]) {
        // 期待値は列挙順そのもの（ソートしない）
        assert_eq!(sample_matches(query), expected);
    }

    /// マッチの列挙順序は決定的（#15）。
    /// #for で先に宣言した変数（VarId が小さい）が上位の桁になり、各桁は #elem の宣言順に進む。
    #[rstest::rstest]
    // x が上位: x の宣言順（e1, e2, …）に並ぶ
    #[case("#for x y: Emp\n#where mgr!x = y", &[
        "x↦e1,y↦e1", "x↦e2,y↦e4", "x↦e3,y↦e3", "x↦e4,y↦e4",
        "x↦e5,y↦e1", "x↦e6,y↦e7", "x↦e7,y↦e7",
    ])]
    // 同じ条件で宣言順を入れ替えると y が上位になり、y の宣言順に並ぶ。
    // 名前のソート順とは異なる順序になることも確かめている
    #[case("#for y x: Emp\n#where mgr!x = y", &[
        "y↦e1,x↦e1", "y↦e1,x↦e5", "y↦e3,x↦e3", "y↦e4,x↦e2",
        "y↦e4,x↦e4", "y↦e7,x↦e6", "y↦e7,x↦e7",
    ])]
    fn test_matches_order(#[case] query: &str, #[case] expected: &[&str]) {
        // HashMap の反復順は HashMap ごとに変わり得るので、何度か読み直して同じ順序になることを確かめる
        for _ in 0..10 {
            assert_eq!(sample_matches(query), expected);
        }
    }

    /// 補完が停止しない公理を持つインスタンスでは、matches は返ってこなくなるのではなく、
    /// 上限で打ち切ってエラーを返す（#16）。
    /// example/schema/diverge.schema の公理 f(g(f(x))) = g(f(x)) は、補完が停止しない。
    #[test]
    fn test_matches_diverging_completion() {
        use crate::{completion::CompletionError, context_table::CtxtTable, symbol_table::SymbolTable};
        use combine::EasyParser;

        let types = SymbolTable::<TypeId>::new();
        let opers = SymbolTable::<OperId>::new();
        let ctxts = CtxtTable::new();
        let instance = crate::parser::parse_instance_with(
            "example/instance/diverge.instance",
            &types,
            &opers,
            &ctxts,
        );
        let query_entity = crate::parser::query::query_entity_parser::<combine::easy::Stream<&str>>(
            &types, &opers, &ctxts,
        )
        .easy_parse("#for x: A\n#where f!x = x")
        .unwrap()
        .0;

        let started = std::time::Instant::now();
        let result = query_entity.tableau.matches(&instance.saturate());
        assert!(
            matches!(result, Err(CompletionError::RuleSizeExceeded { .. })),
            "{:?}",
            result
        );
        // 打ち切りは早い段階で起きる（上限の目安。実際は 1 秒よりずっと短い）
        assert!(started.elapsed() < std::time::Duration::from_secs(10));

        // #where が無ければ補完は不要なので、停止しない公理があってもマッチを列挙できる
        let no_where = crate::parser::query::query_entity_parser::<combine::easy::Stream<&str>>(
            &types, &opers, &ctxts,
        )
        .easy_parse("#for y: A")
        .unwrap()
        .0;
        assert_eq!(no_where.tableau.matches(&instance.saturate()).unwrap().len(), 2);
    }
}
