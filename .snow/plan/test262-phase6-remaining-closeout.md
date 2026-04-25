# Test262 Phase 6 剩余收口计划

## Context
当前代码库已经稳定通过以下基线：

- `cargo test`：通过
- `test262/test/language/statements/if`：69/69
- `test262/test/language/statements/do-while`：36/36
- `test262/test/language/statements/while`：37/38
- `test262/test/language/statements/throw`：11/14

目前剩余缺口已经收敛到 4 个明确失败点：

1. `test262/test/language/statements/while/cptn-abrupt-empty.js`
2. `test262/test/language/statements/throw/S12.13_A3_T3.js`
3. `test262/test/language/statements/throw/S12.13_A3_T4.js`
4. `test262/test/language/statements/throw/S12.13_A3_T5.js`

本轮目标不是扩圈到全量 Test262，而是先把这 4 个剩余失败闭环收口，保持已通过目录不回退，并为后续继续扩圈建立更稳定的解释器基础。

## Analysis
- **Affected files**:
  - `src/interpreter.rs`：循环 completion value、labeled continue 消费、`ConditionalExpression` 运行时求值、`Array.prototype.concat`、`new Array(...)` 构造行为都集中在这里
  - `src/lexer.rs`：当前没有 `%` token，遇到 `%` 会退化到 `Token::Eof`
  - `src/parser.rs`：需要把 `%` 接入 `parse_infix` 和 `current_precedence`
  - `src/ast.rs`：需要为 `BinaryOperator` 补 `Modulo`
- **New files**:
  - `.snow/plan/test262-phase6-remaining-closeout.md`：本次执行计划与后续阶段验收记录
- **Dependencies**:
  - 内部模块：`ast`、`lexer`、`parser`、`interpreter`
  - 验证入口：`cargo test`、`cargo run -- --test262 ...`
  - Test262 目标用例：`while/cptn-abrupt-empty.js`、`throw/S12.13_A3_T3.js`、`S12.13_A3_T4.js`、`S12.13_A3_T5.js`
- **Complexity**: medium
- **Risk areas**:
  - `src/interpreter.rs` 体积大且此前曾被模糊编辑破坏过，必须小步修改、改后立刻回读
  - `EvaluationResult` 依赖 `Empty + Break/Continue(value)` 做类似 `UpdateEmpty` 的传播，不能用 `unwrap_or(...)` 吞错或压平完成记录
  - `labeled continue` 必须由目标迭代语句消费，不能让 `LabeledStatement` 通用吞掉 `continue`
  - `src/lexer.rs` / `src/parser.rs` 的 `let` / ASI / 换行语义较脆弱，本轮只能做与 `%` 直接相关的最小修改
  - `new Array(...)` 与 `Array.prototype.concat` 只应补足当前失败所需的最小语义，避免扩展到 hole / species / spreadability 等更大范围

## Phases

### Phase 1: 收口 while 的 labeled continue 与 completion value
- **Goal**: 修复 `while/cptn-abrupt-empty.js`，让匹配标签的 `continue` 由目标迭代语句消费，并保持已有 `break`/`do-while`/`if` 基线不回退。
- **Files**:
  - `src/interpreter.rs`
- **Steps**:
  - [ ] 在 `Statement::LabeledStatement` 周边梳理标签传播边界：仅保留通用 `break` 消费，不对普通 labeled block 通用吞 `continue`
  - [ ] 调整 `WhileStatement` / `DoWhileStatement` / `ForStatement` / `ForInStatement` 的 `Continue` 消费规则：无标签 `continue` 与匹配当前 loop label 的 `continue` 由目标迭代语句消费，其他标签继续向外传播
  - [ ] 保持现有 `EvaluationResult::update_empty` / `completion_value` 机制，修正 loop 内 `last` 值更新，覆盖 `continue outer` 与 `break` 的 completion value 传播
  - [ ] 定向回归 `test262/test/language/statements/while/cptn-abrupt-empty.js`，再回扫 `while` 与 `do-while` 目录
- **Done when**:
  - `cargo test` 通过
  - `cargo run -- --test262 test262/test/language/statements/while/cptn-abrupt-empty.js` 通过
  - `cargo run -- --test262 test262/test/language/statements/while` 达到 **38/38**
  - `cargo run -- --test262 test262/test/language/statements/do-while` 保持 **36/36**
  - 无 Rust 编译错误、无新的运行时崩溃；IDE diagnostics 当前不可用，如恢复连接需补跑且不得出现新错误

### Phase 2: 收口 throw 所需的 `%` / 位移 / 条件表达式
- **Goal**: 修复 `S12.13_A3_T3.js` 与 `S12.13_A3_T5.js`，补齐 `%`、`<<`、`>>`、`>>>` 以及 `ConditionalExpression` 的最小运行时语义。
- **Files**:
  - `src/lexer.rs`
  - `src/parser.rs`
  - `src/ast.rs`
  - `src/interpreter.rs`
- **Steps**:
  - [ ] 在 `src/lexer.rs` 中增加 `%` 的 token 识别，并保持现有换行/ASI 逻辑不被波及
  - [ ] 在 `src/ast.rs` 补 `BinaryOperator::Modulo`，并在 `src/parser.rs` 的 `parse_infix` / `current_precedence` 中把 `%` 接入乘除同级优先级
  - [ ] 直接在 `Interpreter::evaluate_expression` 的 `BinaryExpression` 主分支补 `%` 与位移运算，不额外把主路径切到 `evaluate_binary`
  - [ ] 在 `Interpreter::evaluate_expression` 实现 `ConditionalExpression` 的短路求值，只计算命中的分支
- **Done when**:
  - `cargo test` 通过
  - `cargo run -- --test262 test262/test/language/statements/throw/S12.13_A3_T3.js` 通过
  - `cargo run -- --test262 test262/test/language/statements/throw/S12.13_A3_T5.js` 通过
  - `while 38/38` 与 `do-while 36/36` 不回退
  - 无 Rust 编译错误、无新的运行时崩溃；IDE diagnostics 当前不可用，如恢复连接需补跑且不得出现新错误

### Phase 3: 收口 `Array.prototype.concat` / `new Array(...)` 并做最终回归
- **Goal**: 修复 `S12.13_A3_T4.js`，补齐当前用例所需的最小数组构造与拼接行为，并完成本轮剩余目录的最终验收。
- **Files**:
  - `src/interpreter.rs`
- **Steps**:
  - [ ] 在 `Interpreter::new` 的 `array_proto_props` 中补最小可用的 `Array.prototype.concat`，返回新的 `JsValue::Array`，并挂回 `array_proto`
  - [ ] 在构造调用路径中为 `new Array()` 与 `new Array("a", "b", ...)` 补最小可用行为，不扩展到 `new Array(3)` 等 length-overload 语义
  - [ ] 定向回归 `S12.13_A3_T4.js`，随后回扫 `throw`、`while`、`do-while` 三个目录
  - [ ] 更新计划文件的完成总结，记录阶段实际结果与偏差（如有）
- **Done when**:
  - `cargo test` 通过
  - `cargo run -- --test262 test262/test/language/statements/throw/S12.13_A3_T4.js` 通过
  - `cargo run -- --test262 test262/test/language/statements/throw` 达到 **14/14**
  - `cargo run -- --test262 test262/test/language/statements/while` 保持 **38/38**
  - `cargo run -- --test262 test262/test/language/statements/do-while` 保持 **36/36**
  - 如需保险回扫，`cargo run -- --test262 test262/test/language/statements/if` 仍保持 **69/69**
  - 无 Rust 编译错误、无新的运行时崩溃；IDE diagnostics 当前不可用，如恢复连接需补跑且不得出现新错误

## Risks & Mitigations
| Risk | Impact | Mitigation |
|------|--------|------------|
| 把普通 `LabeledStatement` 错误改成通用吞 `continue` | 高 | 只让目标迭代语句消费匹配 label 的 `continue`，`LabeledStatement` 继续只处理通用 `break` 场景 |
| 修改 `src/interpreter.rs` 时再次破坏大函数结构 | 高 | 每次只改一个 `match` 分支，改完立即回读对应代码段并执行定向回归 |
| `%` 词法、语法、运行时不同步 | 高 | 按 `lexer -> ast/parser -> interpreter` 顺序推进，每步完成后先跑单文件 throw 用例 |
| `ConditionalExpression` 未保持短路求值 | 中 | 仅在命中分支执行 `evaluate_expression`，禁止两侧同时求值 |
| `concat` 或 `new Array(...)` 扩圈过大引入隐蔽回归 | 中 | 只覆盖当前 Test262 用例需要的最小行为，不实现 hole / species / spreadability 等更广语义 |
| IDE diagnostics 不可用导致漏看静态错误 | 中 | 以 `cargo test`、`cargo run -- --test262 ...`、Rust 编译输出为阶段验收主依据；若 IDE 恢复连接则补跑 diagnostics |

## Rollback Strategy
优先采用**阶段内文件级回退**，而不是跨阶段整体回退：

1. 每个阶段开始前记录当前基线：
   - `cargo test`
   - `cargo run -- --test262 test262/test/language/statements/while`
   - `cargo run -- --test262 test262/test/language/statements/do-while`
   - `cargo run -- --test262 test262/test/language/statements/throw`
2. 每次只修改当前阶段涉及的文件；若引入回归，只回退该阶段的目标文件与对应改动，不扩大回滚面。
3. 严禁未经授权使用 `git restore` / `git checkout` / `git reset` / `git revert` 等 Git 回滚命令；如确需使用，必须先获得用户明确许可。
4. 回退后立即重跑该阶段的 `cargo test` 与定向 Test262，用结果确认已恢复到上一阶段基线，再重新规划更小的修改面。
