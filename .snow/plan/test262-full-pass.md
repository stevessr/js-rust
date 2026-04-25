# Test262 全量通过计划

## Context

当前仓库是一个 Rust 实现的简化 JavaScript 解释器，已经接入了 Test262 运行入口（`src/test262.rs` / `src/main.rs`），但距离“完全通过 Test262”还有明显差距。

本次分析得到的当前基线：

- `cargo test` 可以通过，但目前没有单元测试覆盖核心语义
- IDE 诊断不可用（插件未连接），因此阶段验证将以 `cargo test` / `cargo run -- --test262 ...` / Rust 编译错误为主
- `cargo test` 可通过，但当前仍是 **0 个 Rust 单元测试**，只能依赖目录级 Test262 回归
- `test262/test/language/statements/if` 已达到 **69/69 passed**
- 新扩圈基线：
  - `test262/test/language/statements/do-while`：**25/36 passed**
  - `test262/test/language/statements/while`：**25/38 passed**
  - `test262/test/language/statements/throw`：**11/14 passed**
- 新暴露的失败类型集中在：
  - labeled statement / label target 解析缺失，导致 `Colon` 相关 `SyntaxError`
  - `IterationStatement` 后接 lexical declaration 的 early error 尚未实现（`decl-let` / `decl-const` / `decl-fun` / `decl-cls` / `decl-async-fun`）
  - `let-array-with-newline.js` 在 `do-while` / `while` 目录中被错误放行，说明当前 `let` 判定仍是最小修补而非通用实现
  - while / do-while 的 completion value、作用域或循环体执行语义仍不完整（如 `cptn-abrupt-empty.js`、`S12.6.*_A8/A9`）
  - `throw` 语句与异常值传播仍有缺口（`S12.13_A3_T3/T4/T5`）
  - Test262 runner 仍有结构性阻塞：硬编码 1000 条上限、跳过 `module` / `async`、模板字符串文本替换、negative 匹配仅靠字符串 contains

目标是：先把 runner 扩圈阻塞点与邻近 statement 目录的共性失败打通，建立可持续扩圈的验证路径，再继续向更大范围 Test262 推进。

## Analysis

- **Affected files**:
  - `src/interpreter.rs`：`evaluate_statement`、`evaluate_expression`、`call_function` 需要补齐控制流、异常传播、命名函数表达式和 TCO 路径
  - `src/parser.rs`：`parse_if_statement`、`parse_throw_statement`、`parse_return_statement`、`parse_statement` 需要修复单语句上下文限制、ASI 和 `let` 语义判断
  - `src/lexer.rs`：`internal_next_token` / `skip_whitespace` 需要支持与换行相关的解析决策，避免把 `let` 永远词法化为声明关键字
  - `src/environment.rs`：函数名自绑定、循环作用域、后续 `let/const` 语义扩展会牵涉环境模型
  - `src/value.rs`：错误对象 / 函数对象 / 原型与字符串化可能需要随运行时修复一起调整
  - `src/ast.rs`：若需要更严格的 break/continue/completion 传播，可能要补充结构信息
  - `src/test262.rs`：`Test262Runner::run_tests` 需要去掉硬编码限制、改进元数据/negative/error 匹配与全量执行能力
  - `src/main.rs`：如需增加更灵活的 Test262 CLI 参数或全量回归入口，可能需要同步调整
- **New files**:
  - `.snow/plan/test262-full-pass.md`：实施与回归的唯一计划文档
- **Dependencies**:
  - Rust 标准库
  - `serde` / `serde_yaml`：Test262 metadata 解析
  - `regex`：metadata 提取
  - `walkdir`：测试文件遍历
  - Test262 harness（`test262/harness/assert.js`、`sta.js`、`tcoHelper.js` 等）
- **Complexity**: complex
- **Risk areas**:
  - 当前解释器没有完整 completion record 语义，修复一个控制流点可能牵动多个语句类型
  - `let` / ASI / contextual keyword 需要 lexer 与 parser 联动修改，容易引入新的解析回归
  - TCO 不能只修表面现象，若仍沿用 Rust 深递归调用，很可能出现栈溢出或假通过
  - Runner 当前对 harness 的文本替换可能掩盖真实语义问题，清理后会暴露更多失败
  - “全量通过整个 Test262”范围很大，后续可能暴露超出当前已读目录的新语义缺口

## Phases

### Phase 1: 修正控制流完成值与异常传播地基

- **Goal**: 先让解释器正确传播异常、执行 `do...while`、处理 `break` / `continue`，消除当前 `if` 目录里的基础运行时错误。
- **Files**:
  - `src/interpreter.rs`
  - `src/ast.rs`（如需要补充控制流结构）
- **Steps**:
  - [ ] 修复 `Interpreter::evaluate_statement` 中 `IfStatement` / `WhileStatement` / `ForStatement` 对条件求值异常的吞掉行为
  - [ ] 为 `Statement::DoWhileStatement`、`BreakStatement`、`ContinueStatement` 补齐真实执行与传播逻辑
  - [ ] 调整 block / if / loop 的完成值返回逻辑，至少覆盖当前 Test262 失败所需的 `UpdateEmpty` 语义
  - [ ] 用已知失败用例 `S12.5_A3.js`、`cptn-no-else-true-abrupt-empty.js` 做回归验证
- **Done when**:
  - `cargo test` 通过
  - `cargo run -- --test262 test262/test/language/statements/if` 至少提升到 **65/69**
  - `S12.5_A3.js` 与 `cptn-no-else-true-abrupt-empty.js` 通过
  - 无 Rust 编译错误、无新增运行时崩溃
- **Actual result (2026-04-15)**:
  - 状态：已完成
  - 修改文件：`src/interpreter.rs`
  - 验证结果：`cargo test` 通过；`cargo run -- --test262 test262/test/language/statements/if` 达到 **65/69**
  - 已修复：`S12.5_A3.js`、`cptn-no-else-true-abrupt-empty.js`
  - 剩余失败：`tco-if-body.js`、`tco-else-body.js`、`let-block-with-newline.js`、`let-identifier-with-newline.js`

### Phase 2: 修复 `let` 上下文关键字与换行/ASI 语义

- **Goal**: 解决 `if` 单语句上下文中 `let` 的误判，并为 `throw` / `return` / `break` / `continue` 的换行规则建立可扩展基础。
- **Files**:
  - `src/lexer.rs`
  - `src/parser.rs`
- **Steps**:
  - [ ] 调整 `Lexer::skip_whitespace` / `internal_next_token`，让 parser 能感知与换行相关的解析决策
  - [ ] 修复 `Parser::parse_statement` 与 `Parser::parse_if_statement` 对 `let` 的区分逻辑，避免把表达式上下文误判为 lexical declaration
  - [ ] 同步修正 `parse_throw_statement`、`parse_return_statement` 等语句的 ASI / no-LineTerminator 行为
  - [ ] 回归验证 `let-block-with-newline.js` 与 `let-identifier-with-newline.js`
- **Done when**:
  - `cargo test` 通过
  - `let-block-with-newline.js` 与 `let-identifier-with-newline.js` 通过
  - `cargo run -- --test262 test262/test/language/statements/if` 至少提升到 **67/69**
  - 无 Rust 编译错误、无新增解析崩溃
- **Actual result (2026-04-15)**:
  - 状态：已完成
  - 修改文件：`src/lexer.rs`、`src/parser.rs`
  - 验证结果：`cargo test` 通过；`let-block-with-newline.js` 与 `let-identifier-with-newline.js` 均通过；`cargo run -- --test262 test262/test/language/statements/if` 达到 **67/69**
  - 额外确认：`let-array-with-newline.js` 仍保持 parse fail 预期，没有引入当前目录内的新 let 解析回归
  - 剩余失败：`tco-if-body.js`、`tco-else-body.js`

### Phase 3: 补齐函数调用语义并落地 TCO 执行路径

- **Goal**: 解决命名函数表达式自绑定和尾调用递归，拿下当前 `if` 目录剩余的 TCO 用例。
- **Files**:
  - `src/interpreter.rs`
  - `src/environment.rs`
  - `src/value.rs`
- **Steps**:
  - [ ] 修复 `Expression::FunctionExpression` 的命名函数表达式自绑定，使函数体内部可正确引用自身
  - [ ] 改造 `Interpreter::call_function` / 相关执行路径，提供不会依赖 Rust 深递归栈的 TCO / trampoline 方案
  - [ ] 验证尾位置传播在 `if` / `else` / `return` 场景中的行为一致性
  - [ ] 回归验证 `tco-if-body.js` 与 `tco-else-body.js`
- **Done when**:
  - `cargo test` 通过
  - `tco-if-body.js` 与 `tco-else-body.js` 通过
  - `cargo run -- --test262 test262/test/language/statements/if` 达到 **69/69**
  - 长递归回归中无栈溢出或运行时崩溃
- **Actual result (2026-04-15)**:
  - 状态：已完成
  - 修改文件：`src/interpreter.rs`
  - 验证结果：`cargo test` 通过；`tco-if-body.js` 与 `tco-else-body.js` 均通过；`cargo run -- --test262 test262/test/language/statements/if` 达到 **69/69**
  - 已修复：命名函数表达式自绑定；`return <CallExpression>` 的最小非递归 TCO 路径；tail call 在 `if/else` 中的传播
  - 已知限制：当前 TCO 仍主要覆盖直接 `return <CallExpression>`，尚未推广到更复杂尾位置形式

### Phase 4: 强化 Test262 Runner 与 CLI 基线

- **Goal**: 去掉当前 runner 的结构性阻塞，让后续扩圈结果可信且可重复。
- **Files**:
  - `src/test262.rs`
  - `src/main.rs`
- **Steps**:
  - [ ] 重构 `Test262Runner::run_tests`，去掉 `if total >= 1000 { break; }` 上限并保留稳定进度输出
  - [ ] 把 metadata / negative / includes / strict-mode 处理拆成更清晰的辅助逻辑，减少当前散落在单函数里的特判
  - [ ] 收敛模板字符串替换与 `assert.throws` hack，至少把现有文本替换集中管理并标明适用范围，避免继续 silently 掩盖语义问题
  - [ ] 让 CLI 能明确区分“单文件 / 单目录 / 全量目录”回归入口，便于后续批量验证
- **Done when**:
  - `cargo test` 通过
  - `cargo run -- --test262 test262/test/language/statements/if` 仍保持 **69/69**
  - Runner 不再因 1000 条上限提前停止
  - `src/test262.rs` / `src/main.rs` 无新增编译错误，且目录级运行无 harness 崩溃

### Phase 5: 修复循环语句的 parse early error 与 labeled statement 缺口

- **Goal**: 解决 `do-while` / `while` 当前最集中的 parse 失败，让循环目录的失败从“结构性语法缺口”下降到“真实运行时语义缺口”。
- **Files**:
  - `src/parser.rs`
  - `src/lexer.rs`
  - `src/ast.rs`（如 labeled statement 需要补 AST）
  - `src/interpreter.rs`（如 label/break/continue 传播需要联动）
- **Steps**:
  - [ ] 为 labeled statement / label target 增加最小可用支持，消除 `Unexpected prefix Colon` 类失败
  - [ ] 在 `parse_while_statement` / `parse_do_while_statement` / 相关单语句入口实现 `IterationStatement` 后接 lexical declaration 的 early error
  - [ ] 统一 `let` 在循环单语句上下文的判定，修复 `let-array-with-newline.js` 等目录级回归
  - [ ] 回归验证 `test262/test/language/statements/{do-while,while}`
- **Done when**:
  - `cargo test` 通过
  - `do-while` 与 `while` 目录中的 `Colon` 相关 parse 失败消失
  - `decl-let.js` / `decl-const.js` / `decl-fun.js` / `decl-cls.js` / `decl-async-fun.js` 按 negative 预期处理
  - 无新增解析崩溃

### Phase 6: 修复循环 completion / 作用域与 throw 异常传播语义

- **Goal**: 处理邻近 statement 目录剩余的真实运行时语义缺口，为继续扩圈到 `for` / `return` / `try` 打基础。
- **Files**:
  - `src/interpreter.rs`
  - `src/environment.rs`
  - `src/value.rs`
  - `src/parser.rs`（如 throw 解析仍需补充）
- **Steps**:
  - [ ] 修正 `while` / `do-while` 的 completion value 与 abrupt completion 传播，回归 `cptn-abrupt-empty.js`、`S12.6.*_A8/A9`
  - [ ] 检查循环体作用域 / 变量解析链，定位 `ReferenceError: x is not defined` 一类问题
  - [ ] 修复 `throw` 语句在对象/数组/条件表达式场景中的解析与异常值传播
  - [ ] 回归验证 `test262/test/language/statements/{do-while,while,throw}`
- **Done when**:
  - `cargo test` 通过
  - `do-while`、`while`、`throw` 三个目录较当前基线显著提升，且已定位剩余失败类别
  - 无 Rust 编译错误、无新增运行时崩溃

## Risks & Mitigations

| Risk                                               | Impact | Mitigation                                                                                 |
| -------------------------------------------------- | ------ | ------------------------------------------------------------------------------------------ |
| completion 语义修复引发连锁回归                    | 高     | 每一阶段都先锁定最小失败集，修复后立刻跑 `cargo test` + 定向 Test262 子目录                |
| `let` / ASI 修复导致 parser 大面积回归             | 高     | 先补充最小可用的换行感知，再用 `if` / `throw` / `return` 相关目录逐步扩大回归              |
| TCO 改造范围过大，出现新的调用语义错误             | 高     | 先做命名函数表达式自绑定，再用 trampoline/循环执行替代 Rust 深递归，并添加长递归回归       |
| Runner 文本 hack 清理后暴露大量新失败              | 中     | 在 Phase 4 中按目录扩圈，先修可重复出现的共性问题，避免一次性全量爆炸                      |
| IDE 诊断不可用，无法依赖编辑器错误面板             | 中     | 以 `cargo test` / `cargo run` / Rust 编译错误输出作为阶段验收；如后续 IDE 恢复，再补跑诊断 |
| “完整通过整个 Test262”超出当前 toy engine 现有能力 | 高     | 先完成当前目录闭环，再依 runner 扩圈逐步暴露并消化结构性缺口，不在未验证前宣称完成         |

## Rollback Strategy

- 每个阶段开始前记录当前 `cargo test` 与目标目录的 Test262 基线结果
- 每次子代理完成阶段后，先读回修改文件并执行 `cargo test` / 定向 Test262；若结果恶化，立即回退该阶段改动，再缩小修改面重做
- 优先保持 `src/interpreter.rs`、`src/parser.rs`、`src/lexer.rs` 的阶段性可编译状态，避免跨多个阶段混合修改导致难以定位回归
- 若 Phase 4 扩圈后出现大面积失败，保留 `statements/if` 已通过状态，按目录逐级推进，不一次性把所有实验性改动混入主线
