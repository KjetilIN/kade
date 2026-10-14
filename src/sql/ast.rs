#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Literal {
    /// Raw digit text, kept as a string rather than parsed to `i64` so an
    /// out-of-range literal still round-trips instead of failing to parse.
    Integer(String),
    /// Raw numeric text (`f64` doesn't implement `Eq`, and parsing isn't
    /// needed yet — nothing executes this AST).
    Float(String),
    String(String),
    Boolean(bool),
    Null,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOperator {
    Eq,
    NotEq,
    Lt,
    Gt,
    Le,
    Ge,
    And,
    Or,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Expr {
    Literal(Literal),
    Identifier(String),
    Not(Box<Self>),
    BinaryOp {
        left: Box<Self>,
        op: BinaryOperator,
        right: Box<Self>,
    },
    Paren(Box<Self>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SelectColumns {
    All,
    Columns(Vec<String>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectStatement {
    pub columns: SelectColumns,
    pub from: String,
    pub where_clause: Option<Expr>,
    pub order_by: Vec<String>,
    pub limit: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InsertStatement {
    pub table: String,
    pub columns: Vec<String>,
    pub values: Vec<Vec<Literal>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateStatement {
    pub table: String,
    pub assignments: Vec<(String, Expr)>,
    pub where_clause: Option<Expr>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeleteStatement {
    pub table: String,
    pub where_clause: Option<Expr>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Statement {
    Select(SelectStatement),
    Insert(InsertStatement),
    Update(UpdateStatement),
    Delete(DeleteStatement),
}
