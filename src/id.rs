use autoincrement::prelude::*;

#[derive(AsyncIncremental, PartialEq, Eq, Clone, Default)]
pub struct TypeId(pub usize);

#[derive(AsyncIncremental, PartialEq, Eq, Clone, PartialOrd, Ord)]
pub struct OperId(pub usize);

/// インスタンスのエンティティ（#elem で宣言した要素など）の永続 ID。
/// インスタンスの中で一意で、エンティティを削除しても再利用しない（ADR-0002）。
/// 記号表の番号である OperId とは別物で、記号表を作り直しても変わらない。
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct EntityId(pub usize);

#[derive(Default, Hash, AsyncIncremental, PartialEq, Eq, Clone)]
pub struct CtxtId(pub usize);
#[derive(Hash, AsyncIncremental, PartialEq, Eq, Clone, PartialOrd, Ord)]
pub struct VarId(pub usize);

impl std::fmt::Debug for TypeId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Type{}", self.0)
    }
}

impl std::fmt::Debug for OperId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Oper{}", self.0)
    }
}

impl std::fmt::Debug for EntityId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Ent{}", self.0)
    }
}

impl std::fmt::Debug for CtxtId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Ctxt{}", self.0)
    }
}

impl std::fmt::Debug for VarId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Var{}", self.0)
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum Symbol {
    Type(TypeId),
    Fun(OperId),
    Var(VarId),
}
