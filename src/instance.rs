use std::rc::Rc;

use crate::{completion::subst::Subst, equation::Equation, id::EntityId, oper::Oper, schema::Schema, symbol_table::Names, term::TermInner};

#[derive(Clone, Default)]
pub struct Instance {
    pub names: Rc<Names>,
    pub schema: Schema,
    pub elems: Vec<Elem>,
    pub data: Vec<Equation>,
    /// 次に割り当てるエンティティ ID。割り当てるたびに増やし、減らさない。
    /// エンティティを削除しても戻さないので、ID は再利用されない（ADR-0002）。
    pub next_entity_id: EntityId,
}

#[derive(Clone, Debug)]
pub enum Elem {
    /// エンティティ。永続 ID と、項の中でそのエンティティを表す定数記号（Oper）の組。
    /// 等式の判定（補完）は定数記号の項 Fun(oper.id, []) の上で行う。
    Entity(EntityId, Oper),
    /// クエリの評価結果の要素（マッチを代入として表したもの）
    Subst(Subst),
}

impl Instance {
    /// エンティティを追加し、新しい ID を割り当てて返す。
    /// ID は既存のどの ID とも異なり、削除済みの ID とも重ならない。
    pub fn add_entity(&mut self, oper: Oper) -> EntityId {
        let id = self.next_entity_id;
        self.next_entity_id = EntityId(id.0 + 1);
        self.elems.push(Elem::Entity(id, oper));
        id
    }

    /// エンティティを宣言順に列挙する
    pub fn entities(&self) -> impl Iterator<Item = (EntityId, &Oper)> {
        self.elems.iter().filter_map(|e| match e {
            Elem::Entity(id, oper) => Some((*id, oper)),
            Elem::Subst(_) => None,
        })
    }

    /// ID からエンティティの定数記号を引く
    pub fn entity(&self, id: EntityId) -> Option<&Oper> {
        self.entities().find(|(eid, _)| *eid == id).map(|(_, oper)| oper)
    }

    /// エンティティを項の中で表す定数 Fun(oper.id, [])
    pub fn entity_term(&self, id: EntityId) -> Option<std::rc::Rc<TermInner>> {
        self.entity(id)
            .map(|oper| std::rc::Rc::new(TermInner::Fun(oper.id.clone(), vec![])))
    }
}

impl std::fmt::Debug for Instance {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let data = self
            .data
            .iter()
            .map(|d| format!("{:?} = {:?}", d.left.clone(), d.right.clone()))
            .collect::<Vec<_>>();

        f.debug_struct("Instance")
            .field("schema", &self.schema)
            .field("elems", &self.elems)
            .field("data", &data)
            .finish()
    }
}

impl std::fmt::Display for Instance {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        writeln!(f, "{}", self.schema)?;

        writeln!(f, "<Instance>")?;

        for elem in &self.elems {
            match elem {
                Elem::Entity(_, op) => {
                    let oname = self.names.iter()
                        .find(|(_, sym)| sym == &&crate::id::Symbol::Fun(op.id.clone()));
                    if let Some((nm, _)) = oname {
                        writeln!(f, "#elem {}", nm)?;
                    } else {
                        writeln!(f, "#elem {:?}", op)?;
                    }                    
                }
                Elem::Subst(subst) => {
                    writeln!(f, "#subst {}", subst)?;
                }
            }
        }

        writeln!(f, "")?;

        for eq in &self.data {
            writeln!(f, "{}", eq)?;
        }

        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use crate::{
        id::{EntityId, OperId, TypeId},
        instance::{Elem, Instance},
        oper::Oper,
        r#type::Type,
    };

    fn oper(id: usize) -> Oper {
        Oper::new(
            OperId(id),
            Rc::new(Type::Unary(TypeId(0))),
            Rc::new(Type::Unary(TypeId(1))),
        )
    }

    /// エンティティ ID は追加した順に割り当てられ、記号表の番号（OperId）とは独立している
    #[test]
    fn test_add_entity_assigns_fresh_ids() {
        let mut instance = Instance::default();
        let a = instance.add_entity(oper(10));
        let b = instance.add_entity(oper(5));
        assert_eq!((a, b), (EntityId(0), EntityId(1)));
        assert_eq!(instance.entity(a).unwrap().id, OperId(10));
        assert_eq!(instance.entity(b).unwrap().id, OperId(5));
        assert_eq!(
            instance.entities().map(|(id, _)| id).collect::<Vec<_>>(),
            vec![a, b]
        );
    }

    /// エンティティが取り除かれても、その ID は再利用されない（ADR-0002）。
    /// 削除の API はまだ無いので、elems から直接取り除いて確かめる
    #[test]
    fn test_entity_id_is_not_reused() {
        let mut instance = Instance::default();
        let a = instance.add_entity(oper(1));
        let b = instance.add_entity(oper(2));
        instance
            .elems
            .retain(|e| !matches!(e, Elem::Entity(id, _) if *id == b));
        assert!(instance.entity(b).is_none());

        let c = instance.add_entity(oper(3));
        assert_ne!(c, a);
        assert_ne!(c, b);
        assert_eq!(c, EntityId(2));
    }

    /// インスタンスのファイルを読むと、#elem の宣言順にエンティティ ID が付く
    #[test]
    fn test_parsed_instance_entity_ids_follow_declaration_order() {
        use crate::{context_table::CtxtTable, symbol_table::SymbolTable};

        let types = SymbolTable::<TypeId>::new();
        let opers = SymbolTable::<OperId>::new();
        let ctxts = CtxtTable::new();
        let instance = crate::parser::parse_instance_with(
            "example/instance/i.instance",
            &types,
            &opers,
            &ctxts,
        );

        let name_of = |oper_id: &OperId| {
            opers
                .table
                .borrow()
                .iter()
                .find(|(_, v)| *v == oper_id)
                .map(|(k, _)| k.clone())
                .unwrap()
        };
        let entities = instance
            .entities()
            .map(|(id, oper)| (id.0, name_of(&oper.id)))
            .collect::<Vec<_>>();
        let ids = entities.iter().map(|(id, _)| *id).collect::<Vec<_>>();
        assert_eq!(ids, (0..entities.len()).collect::<Vec<_>>());
        assert_eq!(instance.next_entity_id, EntityId(entities.len()));
        // 先頭は最初の #elem 行の最初の要素
        let names = entities.iter().map(|(_, n)| n.as_str()).collect::<Vec<_>>();
        assert_eq!(&names[..3], &["e1", "e2", "e3"]);
    }
}
