# 战斗仿真与开放式配队排轴求解器架构说明

本文档记录 `efkit` 已落地的 Rust/WASM 战斗仿真、开放式配队探索与统一排轴求解器架构，以及与之配合的多 crate 工作区布局与质量门禁。

---

## 1. 工作区与模块分层

Rust 工作区拆分为 4 个职责清晰、依赖单向的 crate：

| Crate | 路径 | 目标产物 | 职责 |
|---|---|---|---|
| `endfield_operators` | `crates/operators` | Rust 叶子库 | 由 `scripts/codegen-operators.mjs` 生成 canonical `OperatorId`（支持 `serde` 与可选 `ts-rs` 导出），零业务依赖 |
| `endfield_dijiang_solver` | `crates/dijiang-solver` | 单线程 WASM (`src/lib/wasm/dijiang/`) | 帝江号排班与心情仿真求解器，不依赖 `rayon` / `wasm-bindgen-rayon` / `combat-solver.json`，无需 `SharedArrayBuffer` |
| `endfield_combat_solver` | `crates/combat-solver` | 多线程 WASM (`src/lib/wasm/combat/`) | 统一 `KitIr` 规则编译、物理内核、因果抽象分析、配装配药、排轴搜索、开放式配队/多队发现与可中断求解会话（支持 `rayon` + `wasm-bindgen-rayon` 线程池） |
| `xtask` | `crates/xtask` | 本地开发工具 | `cargo xtask ts-bindings [--check]`、`cargo xtask build-wasm`、`cargo xtask check-isolation`（基于 `syn` 的 AST 静态隔离门禁） |

战斗求解器（`crates/combat-solver/src/`）内部保持严格的单向 8 核心隔离层与声明式数据层（由 `scripts/check-operators.mjs` 与 `cargo xtask check-isolation` 双重静态守卫）：

```mermaid
flowchart TD
    Kits["kits/ 纯声明式 KitIr 数据定义\n(36 干员 / 87 武器 / 24 套装 / 消耗品)"] --> Rules["rules/ 通用声明式规则 IR 与类型安全构建器"]
    Rules --> Compile["compile/ IR 合并、常量折叠、寄存器活跃分析与 CapabilitySummary 提取"]
    Compile --> Engine["engine/ 物理内核 (泛型 SimSink 单态化 + 统一事件相位)"]
    Compile --> Analysis["analysis/ 因果超图闭包、经济可行性、单调性与对称性去重"]

    Engine -->|"SensitivitySink / NoopSink"| Build["build/ 面板计算、雅可比敏感度配装与消耗品优化"]
    Analysis --> Search["search/ 统一战术假设 + 充能/爆发状态机搜索 + PrefixTape LNS"]
    Build --> Search
    Engine -->|"NoopSink (ZST 零开销)"| Search

    Analysis --> Discovery["discovery/ 无预设开放式选人、主控编队优化、Racing 晋级与多队库存打包"]
    Search --> Discovery
    Build --> Discovery

    Discovery --> Runtime["runtime/ UnifiedSolveSession + SolveSession WASM FFI + Atomics 协作取消"]
    Search --> Runtime
    Engine -->|"EventLogSink (仅终选胜出者)"| Report["report/ 纯只读投影 (步骤指令 / 多轨时间轴 / 覆盖审计 / 充能 / 专精 / 回放)"]
    Runtime --> Report
    Report --> UI["Svelte 5 前端 (query / runtime / results 分层)"]
```

---

## 2. 声明式规则 IR 与物理内核（`kits/` + `rules/` + `compile/` + `engine/`）

### 2.1 纯声明式 `KitIr` 与 8 层严格隔离
- 全部 36 名干员（`kits/operators/<slug>.rs`）、87 把武器（`kits/weapons/`）、24 套装备套装（`kits/suits/`）和战术消耗品（`kits/consumables.rs`）全部通过 `KitDefinition` 与单位安全 `KitBuilder`（`Expr<Hp>`、`Expr<MilliSp>`、`Expr<CombatMs>` 等幻影单位标记）声明为纯数据 `KitIr`。
- `rules/`、`compile/`、`engine/`、`analysis/`、`build/`、`search/`、`discovery/`、`runtime/` 这 8 个核心层严禁出现任何干员 ID/slug、武器 ID、套装 ID、角色硬编码标签或自动角色封禁逻辑。`cargo xtask check-isolation` 直接解析 Rust AST 逐文件阻断违规引用。

### 2.2 编译期规范化与能力摘要提取（`compile/`）
- `CompiledSlotProgram::compile` 将单槽的干员、武器与套装 `KitIr` 合并为统一 `MergedSlotIr`，在编译期完成寄存器布局、常量折叠与结构校验。
- 自动从动作时间线与事件监听器中推导 `MoveFlags`、`event_interest_mask`、`immediate_event_mask` 与 `CapabilitySummary`（产生/消耗的附着、异常、连携触发条件、控场、团队增伤与共享光环），消除手工维护的第二份能力表或硬编码角色分类。

### 2.3 统一物理内核与编译期单态化 `SimSink`
- 顶层动作统一使用物理按键 `ActionButton`（`Battle`、`Combo`、`Ultimate`、`Context`）与静态形态编号 `FormId(u8)`（`0..16`，Check `#10c` 强制校验）；热路径 `SimMove` 保持 `Copy` 且零字符串（Check `#10b` 强制校验）。
- `StateTags` 用单个位掩码表达物理互斥约束；`MoveBlock::disposition()` 将阻塞归为 `Ready`、`Waitable(UnlockEvent)` 与 `External`。
- `WorldState` 与 `SchedulerCtx` 内的高频小集合使用 `SmallVec` / `ArrayVec` 与内联最小堆事件队列；`SimStepper::clone_from()` 在热搜索与 `PrefixTape` 中复用缓冲以降低分配。
- `engine/observers.rs` 的泛型 `SimSink` 提供三种零开销单态实现：`NoopSink`（搜索与 LNS）、`SensitivitySink`（雅可比敏感度配装）、`EventLogSink`（仅终选胜出者与手动回放，供 `report/` 纯只读投影）。

---

## 3. 抽象分析、统一搜索与开放式配队发现（`analysis/` + `build/` + `search/` + `discovery/`）

### 3.1 静态因果闭包与对称性（`analysis/`）
- `compute_causal_closure` 从真实初始战斗状态 $X_0$ 出发，在有限格上执行单调工作表不动点闭包，结合终末地通用反应规则（法术爆发、元素异常、冻结+碎冰、破防+猛击/碎甲），计算每槽连携可达性、触发覆盖率、状态竞争冲突度与共享光环重叠度。
- `economy`、`monotonicity` 与 `symmetry` 提供能量充能结构评估、单调上界裁剪与同构状态/成员置换去重。

### 3.2 雅可比敏感度配装与消耗品优化（`build/`）
- 基于 `SensitivitySink` 对骨架轴计算各槽对属性、增伤、暴击与充能效率的敏感度，联合优化候选武器、四件套装备与消耗品。
- 支持 `InventoryMode::Unconstrained` 与 `InventoryMode::OwnedWithCopyLimits` 严格武器持有件数约束；始终将当前基线配置纳入候选集以保证 `WeaponsAndEquips >= KeepWeapons >= LockedOnly` 与自动配药单调性。

### 3.3 统一排轴搜索引擎（`search/`）
- **无角色封禁的战术假设（`hypothesis.rs`）**：从编译后的 `CapabilitySummary` 与队伍经济结构直接生成主控、终结技对齐和反应节奏假设，不预设角色槽位标签或硬性禁用动作形态。
- **单一结构自动机（`structure.rs` + `trajectory.rs`）**：在统一的 `expand()` 与帕累托 `Frontier` 上同时覆盖 `Free`、`MotifLearn`、`MotifRepeat`、`TailVar` 与 `Burst` 状态，把 `Easy`、`Standard`、`Limit` 三个档位统一纳入 `O * M^n * V * B` 结构搜索。
- **增量精修（`prefix_tape.rs` + `lns.rs` + `refinement.rs`）**：使用 `PrefixTape` 检查点与确定性 LNS 算子局部精修，并在充能或伤害结构发生显著变化时交替重配装备与消耗品。

### 3.4 零预设开放式选人与多队库存打包（`discovery/`）
- **开放式选人与编队优化（`open.rs` + `racing.rs`）**：支持 0 到 4 名锁定成员的任意补全（`MemberDomain::Complete`）与 `FormationMode::OptimizeSlot0`，先通过因果闭包与粗筛缩窄候选，再通过多保真 Racing（`Fast` / `Balanced` / `Exact`）逐级晋级并在真实物理仿真上验证。
- **多队共享武器库存打包（`multiteam.rs`）**：支持在一次 `SolveQuery` 中联合规划多支互斥队伍，在真实物理仿真得分与全局武器副本上限下执行集合打包，保证跨队干员互斥且共享武器总数不超限。

---

## 4. 可中断运行会话与前端集成（`runtime/` + `src/lib/domains/combat/`）

- **统一 FFI 契约（`api/` + `runtime/`）**：单一 `SolveQuery` / `SolveResponse` / `SearchProgress` 协议覆盖固定排轴、单槽补全、全开放式配队发现与多队规划；`SolveSession` 支持增量推进（`step(budget)`）、进度流式快照（`progress_json()`）与基于 `AtomicU32` 的零锁协作取消（`cancel_flag_ptr()` + Worker 侧 `Atomics.store`）。
- **前端分层**：`src/lib/domains/combat/query/`（查询构建与序列化）、`runtime/`（WASM Worker 与 `SolveSession` 生命周期管理）、`results/`（结果投影与报告消费）；所有角色展示改为基于物理能力推导的 `SlotCapabilityReport`，不再依赖旧版角色意图弹窗或预设探针脚本。

---

## 5. 自动化验证与质量门禁

1. **物理回放精确对齐（`tests/phase0_replay_parity.rs`）**：固定动作序列与配装，验证新 `KitIr` 引擎对历史全预设回放保持相对误差 `<= 1e-6`。
2. **搜索单向超越与形式化验证（`tests/phase4_solver_superiority.rs`、`tests/next_gen_verification.rs`）**：
   - 校验全物理守恒与合法性不变量，对比历史可行下界；
   - 验证 IR 标签重命名与名册乱序不变性、零预设开放发现与 `OptimizeSlot0`、抽象闭包健全性与半血阈值边界、小名册穷举 Regret 与严格武器件数约束、多队互斥库存打包与原子取消。
3. **不变量、契约与快照测试（`tests/combat_invariants.rs`、`tests/combat_presets.rs`、`tests/combat_engine.rs`、`tests/combat_gear_latency.rs`、`tests/combat_audit_regressions.rs`）**：覆盖 `NoopSink`/`EventLogSink` 比特级等价、`PrefixTape` 增量等价、配装/配药/档位单调性与全预设报告不变量。
4. **静态一致性与 AST 隔离门禁（`just check-operators` + `just check-ts-bindings` + `just lint-rust`）**：
   - `scripts/check-operators.mjs` 校验全干员/武器跨目录一致、零 `U+00B7`、Rust 生产代码零 CJK、`SimMove` 与静态 `FormId < 16` 契约、战斗 i18n 键全覆盖，以及禁止已删除旧目录与旧线协议回归；
   - `cargo xtask check-isolation` 使用 `syn` 解析 AST 校验 8 大核心层零干员/武器/套装泄漏；
   - `cargo xtask ts-bindings --check` 保证 Rust FFI 类型与生成 TS 绑定零漂移。
