# Test262 Phase 6 / throw 收口计划

## 总览

本计划仅聚焦当前已确认的三个剩余目录缺口：

- `test262/test/language/statements/do-while`
- `test262/test/language/statements/while`
- `test262/test/language/statements/throw`

建议的执行顺序如下，并保持每阶段都先跑 build，再跑目录级 Test262 回归：

1. **先修循环 A8 的 runtime 基础**：优先处理 `eval` 运行时异常传播与 `String.prototype.split` 最小可用实现，先打通 `S12.6.1_A8.js` / `S12.6.2_A8.js`。
2. **再修 labeled continue completion**：在循环条件和 `eval` 条件正确生效后，再处理 `continue outer` 的 label 消费与 completion value 传播。
3. **最后补 throw 所需运算 / 内建 / 条件表达式**：收口 `%`、位移、`Array.prototype.concat`、`ConditionalExpression` 运行时求值，拿下 `throw` 目录剩余 3 个失败。

本计划**不扩圈**到更大范围的 `for` / `try` / 全量 Test262，只围绕当前已确认失败闭环推进。

## 当前基线

- 项目形态：**Rust 实现的 JS 解释器 + Test262 runner**。
- 已完成事项：
  - `if` 目录已达到 **69/69**。
  - Runner / CLI 已完成重构。
  - `labeled statement` + `labeled break` + `while` / `do-while` 单语句 early error 已支持。
- 当前验证基线：
  - `cargo test` 通过（**0 tests**）。
  - `test262/test/language/statements/do-while`：**35/36**，唯一失败 `S12.6.1_A8.js`。
  - `test262/test/language/statements/while`：**36/38**，失败 `S12.6.2_A8.js` 和 `cptn-abrupt-empty.js`。
  - `test262/test/language/statements/throw`：**11/14**，失败 `S12.13_A3_T3.js` / `S12.13_A3_T4.js` / `S12.13_A3_T5.js`。
- 已确认实现缺口：
  - `/home/steve/文档/vibe coding/js-rust/src/interpreter.rs::Interpreter::new` 内 `eval` 走 `parse_program` 后调用 `interp.evaluate_program(&prog).unwrap_or(JsValue::Undefined)`，会吞运行时异常。
  - `/home/steve/文档/vibe coding/js-rust/src/interpreter.rs::Interpreter::new` 当前只提供 `Array.prototype.push` / `forEach`，没有 `concat`。
  - `/home/steve/文档/vibe coding/js-rust/src/interpreter.rs::Interpreter::get_property` 对字符串只特判 `length`，没有 `split`。
  - `/home/steve/文档/vibe coding/js-rust/src/interpreter.rs::Interpreter::evaluate_expression` 尚未覆盖 `ConditionalExpression`，默认尾部分支会返回 `undefined`。
  - `/home/steve/文档/vibe coding/js-rust/src/interpreter.rs::Interpreter::evaluate_binary` 还未覆盖 `%`、位移及部分位运算。
  - `/home/steve/文档/vibe coding/js-rust/src/lexer.rs::Lexer::internal_next_token` 没有 `%` token，未知字符会落到 `Token::Eof`。
  - `/home/steve/文档/vibe coding/js-rust/src/ast.rs::BinaryOperator` 目前没有 `Modulo`。
  - `/home/steve/文档/vibe coding/js-rust/src/interpreter.rs::Interpreter::evaluate_statement` 中循环语句只消费**无标签** `break` / `continue`；`LabeledStatement` 仅消费匹配 label 的 `Break`，不会消费 `Continue`。
- 环境限制：**IDE diagnostics 不可用**，阶段验收必须依赖 `cargo test` 与目录级 Test262 结果。

## 阶段依赖关系

| 阶段 | 依赖 | 依赖原因 |
| --- | --- | --- |
| Phase 1 | 无 | `A8` 失败首先是 runtime 基础问题；如果 `eval` 继续吞异常或 `split` 缺失，循环条件会持续误判，后续 completion 修复无法有效验收。 |
| Phase 2 | Phase 1 | `continue outer` 的 completion 传播要建立在循环条件、`eval` 结果和 `String.prototype.split` 已正确工作的前提上。 |
| Phase 3 | Phase 1、Phase 2 | `throw` 修复虽集中在表达式/内建，但共享解释器运行时出口；应在循环目录稳定后补运算与内建，避免交叉回归时难以归因。 |

## 阶段计划

### Phase 1：修复循环 A8 所需 runtime 基础

**目标**

- 修复 `do-while` / `while` 的 `A8` 用例依赖的 runtime 地基问题。
- 重点让 `eval("... ((''+__condition/2).split('.')).length > 1 ... continue ...")` 这类逻辑在解释器中按预期执行，不再因为异常被吞或 `split` 缺失而让 `__odds === 0`。
- 至少消除 `S12.6.1_A8.js` 与 `S12.6.2_A8.js` 的失败来源。

**涉及文件（精确到路径与函数名）**

- `/home/steve/文档/vibe coding/js-rust/src/interpreter.rs`
  - `Interpreter::new`
    - 修正 `eval` 内建的运行时异常传播路径。
    - 为 `String` 原型补最小可用的 `split`。
  - `Interpreter::get_property`
    - 确保字符串装箱后能拿到 `split` 与现有 `length`。
  - `Interpreter::evaluate_program`
    - 保持运行时异常直接向上传递，不再被中途压成 `undefined`。
  - `Interpreter::call_function`
    - 若 `eval` / native builtin 的错误出口需要统一，收敛调用链的异常传播行为。

**风险**

- `eval` 异常传播一旦改错，可能影响现有 harness 初始化与其他 native builtin 调用路径。
- `String.prototype.split` 若一次做得过大，容易引入 `separator` / `limit` / `RegExp` 语义误差；本阶段应坚持**最小可用实现**，优先满足 A8。
- `/home/steve/文档/vibe coding/js-rust/src/interpreter.rs` 文件体积较大，编辑时最容易再次出现文件损坏或闭合符不匹配问题。

**验证方式**

- Build：`cargo test`
- 目录级 Test262：
  - `cargo run -- --test262 test262/test/language/statements/do-while`
  - `cargo run -- --test262 test262/test/language/statements/while`
- 重点观察：
  - `S12.6.1_A8.js` 通过。
  - `S12.6.2_A8.js` 通过。
  - 目录结果至少不低于当前基线；理想结果为 `do-while` 提升到 **36/36**，`while` 至少提升到 **37/38**。

### Phase 2：修复 labeled continue 与循环 completion value 传播

**目标**

- 修复 `outer: do { while(true) { continue outer; } } while(false)` 这类带标签 `continue` 的传播与消费逻辑。
- 解决 `test262/test/language/statements/while/cptn-abrupt-empty.js` 暴露的 completion value 语义缺口。
- 保证现有 `labeled break` 支持不回退。

**涉及文件（精确到路径与函数名）**

- `/home/steve/文档/vibe coding/js-rust/src/interpreter.rs`
  - `Interpreter::evaluate_statement`
    - 修正 `Statement::LabeledStatement` 对匹配 label 的 `Continue` 处理策略。
    - 调整 `WhileStatement` / `DoWhileStatement` / `ForStatement` / `ForInStatement` 对有标签 `continue` 的消费规则。
    - 校正循环完成值（completion value）与 `Empty` / `Value` / `Break` / `Continue` 的更新关系。
  - `Interpreter::evaluate_program`
    - 复核最终 completion 输出，不让外层程序过早压平带值完成记录。

**风险**

- `break` 与 `continue` 的 label 匹配逻辑容易互相污染，特别是在嵌套循环与外层 `LabeledStatement` 场景中。
- completion value 处理一旦把 `Empty` / `Value` 更新关系改坏，已通过的 `if` / `while` / `do-while` 用例可能回退。
- 该阶段修改集中在同一个大函数 `/home/steve/文档/vibe coding/js-rust/src/interpreter.rs::Interpreter::evaluate_statement`，必须严格按完整分支块进行小步编辑。

**验证方式**

- Build：`cargo test`
- 目录级 Test262：
  - `cargo run -- --test262 test262/test/language/statements/do-while`
  - `cargo run -- --test262 test262/test/language/statements/while`
- 重点观察：
  - `cptn-abrupt-empty.js` 通过。
  - `Phase 1` 已修复的 `A8` 用例不回退。
  - `while` 理想结果提升到 **38/38**，`do-while` 保持 **36/36**。

### Phase 3：补齐 throw 目录所需运算、内建与条件表达式

**目标**

- 一次性收口 `throw` 目录剩余三类缺口：
  - `S12.13_A3_T3.js`：`%` + 位移运行时支持。
  - `S12.13_A3_T4.js`：`Array.prototype.concat`。
  - `S12.13_A3_T5.js`：`ConditionalExpression` 运行时求值。
- 在完成 `throw` 修复后，同步验证不会把 `while` / `do-while` 已修好的行为打回去。

**涉及文件（精确到路径与函数名）**

- `/home/steve/文档/vibe coding/js-rust/src/lexer.rs`
  - `Lexer::internal_next_token`
    - 识别 `%`（必要时连同 `%=` 一并补齐），避免未知字符直接落到 `Token::Eof`。
  - `Lexer::skip_whitespace`
    - 仅做回归确认，保证新增 token 处理不破坏当前换行/ASI 语义。
- `/home/steve/文档/vibe coding/js-rust/src/parser.rs`
  - `Parser::parse_throw_statement`
    - 确认 `throw <expr>` 仍沿现有 no-LineTerminator 约束进入表达式解析。
  - `Parser::parse_expression`
  - `Parser::parse_infix`
  - `Parser::current_precedence`
    - 将 `%` 正确接入表达式优先级体系。
- `/home/steve/文档/vibe coding/js-rust/src/ast.rs`
  - `BinaryOperator`
    - 补 `Modulo`。
- `/home/steve/文档/vibe coding/js-rust/src/interpreter.rs`
  - `Interpreter::new`
    - 补 `Array.prototype.concat`。
  - `Interpreter::get_property`
    - 确认数组原型链可正确获取 `concat`。
  - `Interpreter::evaluate_expression`
    - 实现 `ConditionalExpression` 的运行时求值与分支短路。
  - `Interpreter::evaluate_binary`
    - 实现 `Modulo`、`LeftShift`、`RightShift`、`UnsignedRightShift`；若实现路径相近，可顺带补齐相关位运算分支，但本阶段以当前失败所需为准。

**风险**

- `%` 的词法、语法、运行时三段若不同步，最容易出现“能 parse 但运行时报错”或“词法直接截断到 EOF”的混合问题。
- `Array.prototype.concat` 如果错误地原地修改原数组，会破坏 JS 复制语义并引入隐蔽回归。
- `ConditionalExpression` 若未遵守短路求值，可能影响 `throw` 以外的普通表达式场景。
- `throw` 用例修复涉及多个文件，必须控制改动面，避免同时混入无关位运算扩圈。

**验证方式**

- Build：`cargo test`
- 目录级 Test262：
  - `cargo run -- --test262 test262/test/language/statements/throw`
  - `cargo run -- --test262 test262/test/language/statements/do-while`
  - `cargo run -- --test262 test262/test/language/statements/while`
- 重点观察：
  - `S12.13_A3_T3.js` / `S12.13_A3_T4.js` / `S12.13_A3_T5.js` 全部通过。
  - `throw` 理想结果提升到 **14/14**。
  - `while` / `do-while` 不低于 `Phase 2` 完成后的结果。

## 统一收口门槛

当三个阶段全部完成后，按以下顺序做最终验收：

1. `cargo test`
2. `cargo run -- --test262 test262/test/language/statements/do-while`
3. `cargo run -- --test262 test262/test/language/statements/while`
4. `cargo run -- --test262 test262/test/language/statements/throw`

最终收口目标：

- `do-while`：**36/36**
- `while`：**38/38**
- `throw`：**14/14**
- 且不回退 `if 69/69` 的既有基线

## 风险缓解

- **Boundary-first**：每次编辑前必须先完整读取目标函数或完整 `match` 分支，确认所有 `{}`、`()`、`[]` 闭合完整后再改，禁止局部截断编辑。
- **小步推进**：优先按“一个函数、一类语义、一次验证”推进，避免在 `/home/steve/文档/vibe coding/js-rust/src/interpreter.rs` 中一次混改 `eval`、loop、throw 三类逻辑。
- **阶段基线**：每阶段开始前记录一次：
  - `cargo test`
  - `do-while` 目录结果
  - `while` 目录结果
  - `throw` 目录结果
- **小步备份**：鉴于之前曾出现文件损坏，建议每阶段开始前先保存当前目标文件副本或 patch；若用户允许，再采用**小步 Git 提交**建立阶段基线。
- **聚焦最小实现**：
  - `split` 先做满足 A8 的最小可用实现。
  - `%` / 位移先覆盖当前 `throw` 用例必需路径。
  - `concat` 先覆盖当前数组拼接场景，不在本阶段扩展到过多边角行为。
- **验收优先级**：任何阶段只要目录级结果低于上一阶段基线，先停下修回归，不继续进入下一阶段。

## 回滚策略

- **优先文件级回滚**：若某阶段引入回归，先恢复该阶段开始前保存的文件副本或 patch，只回退当阶段涉及的文件，不扩大回滚面。
- **严禁未授权 Git 回滚**：如需使用 `git restore`、`git checkout`、`git reset`、`git revert` 等 Git 回滚操作，必须先获得用户明确许可。
- **按阶段回退，不跨阶段混退**：
  - `Phase 1` 回退仅处理 `eval` / `split` 相关改动。
  - `Phase 2` 回退仅处理 labeled continue / completion 相关改动。
  - `Phase 3` 回退仅处理 `%` / 位移 / `concat` / 条件表达式相关改动。
- **回退后立即重跑基线**：任何回退完成后，立刻执行 `cargo test` 与对应目录级 Test262，确认已回到上一阶段基线，再重新规划更小改动面。
