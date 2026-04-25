#[derive(Debug, Clone, PartialEq)]
pub enum BindingPattern {
    Identifier(String),
    ObjectPattern {
        properties: Vec<ObjectBindingElement>,
        rest: Option<Box<BindingPattern>>,
    },
    ArrayPattern {
        elements: Vec<Option<ArrayBindingElement>>,
        rest: Option<Box<BindingPattern>>,
    },
    AssignmentPattern {
        left: Box<BindingPattern>,
        right: Box<Expression>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct ObjectBindingElement {
    pub key: Expression,
    pub pattern: BindingPattern,
    pub default_value: Option<Expression>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ArrayBindingElement {
    pub pattern: BindingPattern,
    pub default_value: Option<Expression>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Statement {
    VariableDeclaration {
        declarations: Vec<(BindingPattern, Option<Expression>)>,
        is_const: bool,
        token_kind: crate::lexer::Token,
    },
    ClassDeclaration {
        id: String,
        super_class: Option<Box<Expression>>,
        body: Vec<ClassElement>,
    },
    ExpressionStatement(Expression),
    EmptyStatement,
    Block(Vec<Statement>),
    IfStatement {
        condition: Expression,
        consequence: Box<Statement>,
        alternative: Option<Box<Statement>>,
    },
    WhileStatement {
        condition: Expression,
        body: Box<Statement>,
    },
    DoWhileStatement {
        body: Box<Statement>,
        condition: Expression,
    },
    ForStatement {
        init: Option<Box<Statement>>,
        test: Option<Expression>,
        update: Option<Expression>,
        body: Box<Statement>,
    },
    ForInStatement {
        left: Box<Statement>,
        right: Expression,
        body: Box<Statement>,
    },
    ForOfStatement {
        left: Box<Statement>,
        right: Expression,
        body: Box<Statement>,
    },
    ForAwaitOfStatement {
        left: Box<Statement>,
        right: Expression,
        body: Box<Statement>,
    },
    SwitchStatement {
        discriminant: Expression,
        cases: Vec<(Option<Expression>, Vec<Statement>)>,
    },
    LabeledStatement {
        label: String,
        body: Box<Statement>,
    },
    BreakStatement {
        label: Option<String>,
    },
    ContinueStatement {
        label: Option<String>,
    },
    ReturnStatement(Option<Expression>),
    TryStatement {
        block: Vec<Statement>,
        handler: Option<(String, Vec<Statement>)>,
        finalizer: Option<Vec<Statement>>,
    },
    ThrowStatement(Expression),
    WithStatement {
        object: Expression,
        body: Box<Statement>,
    },
    FunctionDeclaration {
        name: String,
        parameters: Vec<BindingPattern>,
        rest_parameter: Option<BindingPattern>,
        body: Vec<Statement>,
        is_async: bool,
        is_generator: bool,
    },
    ImportDeclaration {
        specifiers: Vec<ImportSpecifier>,
        source: String,
    },
    ExportDeclaration {
        declaration: Option<Box<Statement>>,
        specifiers: Vec<ExportSpecifier>,
        source: Option<String>,
        is_default: bool,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum ImportSpecifier {
    Default(String),
    Namespace(String),
    Named(String, String), // (local, imported)
}

#[derive(Debug, Clone, PartialEq)]
pub enum ExportSpecifier {
    Named(String, String), // (local, exported)
    All(Option<String>),   // export * as ns
}

#[derive(Debug, Clone, PartialEq)]
pub enum Expression {
    NumberLiteral(f64),
    BigIntLiteral(String),
    StringLiteral(String),
    BooleanLiteral(bool),
    NullLiteral,
    UndefinedLiteral,
    Identifier(String),
    PrivateIdentifier(String),
    ThisExpression,
    Super,
    RegExpLiteral {
        pattern: String,
        flags: String,
    },
    TemplateLiteral {
        quasis: Vec<String>,
        expressions: Vec<Expression>,
    },
    ObjectLiteral {
        properties: Vec<ObjectLiteralElement>,
    },
    ArrayLiteral {
        elements: Vec<Expression>,
    },
    ClassExpression {
        id: Option<String>,
        super_class: Option<Box<Expression>>,
        body: Vec<ClassElement>,
    },
    FunctionExpression {
        name: Option<String>,
        parameters: Vec<BindingPattern>,
        rest_parameter: Option<BindingPattern>,
        body: Vec<Statement>,
        is_async: bool,
        is_generator: bool,
    },
    ArrowFunctionExpression {
        parameters: Vec<BindingPattern>,
        rest_parameter: Option<BindingPattern>,
        body: Box<ArrowFunctionBody>,
        is_async: bool,
    },
    YieldExpression {
        argument: Option<Box<Expression>>,
        delegate: bool,
    },
    AwaitExpression(Box<Expression>),
    UnaryExpression {
        operator: UnaryOperator,
        argument: Box<Expression>,
    },
    UpdateExpression {
        operator: UpdateOperator,
        argument: Box<Expression>,
        prefix: bool,
    },
    BinaryExpression {
        operator: BinaryOperator,
        left: Box<Expression>,
        right: Box<Expression>,
    },
    AssignmentExpression {
        left: Box<Expression>,
        right: Box<Expression>,
    },
    SequenceExpression {
        expressions: Vec<Expression>,
    },
    MemberExpression {
        object: Box<Expression>,
        property: Box<Expression>,
        computed: bool,
    },
    CallExpression {
        callee: Box<Expression>,
        arguments: Vec<Expression>,
    },
    NewExpression {
        callee: Box<Expression>,
        arguments: Vec<Expression>,
    },
    ConditionalExpression {
        test: Box<Expression>,
        consequent: Box<Expression>,
        alternate: Box<Expression>,
    },
    ParenthesizedExpression(Box<Expression>),
    SpreadElement {
        argument: Box<Expression>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum ObjectLiteralElement {
    Property { key: Expression, value: Expression },
    AssignmentProperty { key: Expression, value: Expression },
    Spread(Expression),
}

#[derive(Debug, Clone, PartialEq)]
pub struct ClassElement {
    pub key: Expression,
    pub value: Expression, // FunctionExpression
    pub kind: ClassElementKind,
    pub is_static: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ClassElementKind {
    Constructor,
    Method,
    Field,
    Get,
    Set,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ArrowFunctionBody {
    Expression(Expression),
    Block(Vec<Statement>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum UnaryOperator {
    Plus,
    Minus,
    Not,
    BitwiseNot,
    Typeof,
    Void,
    Delete,
}

#[derive(Debug, Clone, PartialEq)]
pub enum UpdateOperator {
    Increment,
    Decrement,
}

#[derive(Debug, Clone, PartialEq)]
pub enum BinaryOperator {
    Add,
    Subtract,
    Multiply,
    Exponentiate,
    Divide,
    Modulo,
    Equals,
    StrictEquals,
    NotEquals,
    StrictNotEquals,
    LessThan,
    GreaterThan,
    LessThanOrEqual,
    GreaterThanOrEqual,
    LogicalAnd,
    LogicalOr,
    NullishCoalescing,
    BitwiseAnd,
    BitwiseOr,
    BitwiseXor,
    LeftShift,
    RightShift,
    UnsignedRightShift,
    Instanceof,
    In,
}
