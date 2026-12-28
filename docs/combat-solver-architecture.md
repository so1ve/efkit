# 战斗仿真与排轴求解器架构说明

本文档记录 `efkit` 已落地的 Rust/WASM 战斗仿真与排轴求解器架构，以及与之配合的多 crate 工作区布局与质量门禁。

---

## 1. 工作区与模块分层

Rust 工作区拆分为 4 个职责清晰、依赖单向的 crate：

| Crate | 路径 | 目标产物 | 职责 |
|---|---|---|---|
| `endfield_operators` | `crates/operators` | Rust 叶子库 | 由 `scripts/codegen-operators.mjs` 生成 canonical `OperatorId`（支持 `serde` 与可选 `ts-rs` 导出），零业务依赖 |
| `endfield_dijiang_solver` | `crates/dijiang-solver` | 单线程 WASM (`src/lib/wasm/dijiang/`) | 帝江号排班与心情仿真求解器，不依赖 `rayon` / `wasm-bindgen-rayon` / `combat-solver.json`，无需 `SharedArrayBuffer` |
| `endfield_combat_solver` | `crates/combat-solver` | 多线程 WASM (`src/lib/wasm/combat/`) | 战斗面板、仿真引擎、配装/配药与排轴求解器（支持 `rayon` + `wasm-bindgen-rayon` 线程池） |
| `xtask` | `crates/xtask` | 本地开发工具 | `cargo xtask ts-bindings [--check]` 与 `cargo xtask build-wasm` |

战斗求解器（`crates/combat-solver/src/`）内部保持严格的单向依赖层级（由 `scripts/check-operators.mjs` 静态守卫）：

```mermaid
flowchart TD
    Ops["operators/*.rs (36 干员纯 Rust 状态机 + 组合子)"] --> HotMove["热路径: SimMove (Copy) + MoveEntry + StateTags + MoveBlock"]
    Ops --> ColdMeta["冷路径: MovePresentation + ScenarioRequirements + KitBuildProfile"]
    Gear["equipment/* (武器 / 套装 / 消耗品钩子)"] --> Engine

    HotMove --> Engine["engine/ 物理内核 (泛型 SimSink 单态化)"]
    Engine -->|"NoopSink (ZST 零开销)"| Planner["plan/ 三阶段求解管道"]
    Engine -->|"SensitivitySink"| Build["build/ 面板、角色与敏感度配装"]
    Engine -->|"EventLogSink (仅终选 3 档位)"| EventLog["物理事件流 SimEvent"]

    subgraph PlannerBox["plan/ 三阶段求解管道"]
        P1["阶段 1: 单遍帕累托 Beam 搜索 (Cross-Depth TT + PV 复用 + reachable_forms_mask)"]
        P2["阶段 2: 雅可比敏感度配装/配药 (Incumbent 0 号候选保单调)"]
        P3["阶段 3: PrefixTape 增量检查点 + 5 算子确定性 LNS <-> 增量 Reoptimize"]
        P1 --> P2 --> P3
    end

    Planner --> P1
    P3 -->|"仅 Easy / Standard / Limit 最终胜出者"| Engine
    EventLog --> Report["report/ 纯只读投影 (projection / trace / audit / energy / mastery / tables / replay)"]
    ColdMeta --> Report
    Report --> UI["Svelte 5 前端 (数据驱动通用组件)"]
```

---

## 2. 物理内核契约（`engine/` + `operators/` + `equipment/`）

### 2.1 统一动作寻址与静态 `FormId`
- 顶层动作统一使用物理按键 `ActionButton`（`Battle`、`Combo`、`Ultimate`、`Context`）加编译期静态形态编号 `FormId(u8)`（`0..16`，由 `scripts/check-operators.mjs` Check `#10c` 强制校验）。
- 4 槽 × 16 形态正好映射到 64 位位图 `reachable_forms_mask: u64`（位偏移 `slot * 16 + form.0`），无论条件形态当前是否亮起，其位位置保持稳定。
- 历史导出轴中的旧别名（如 `"ultimate_p2"` / `"after_p2_open"`）只在导入解析与 `api/request.rs` 边界归一化为标准 `(ActionButton, form_id)`，内核与规划层无任何单干员动作特例。

### 2.2 物理互斥与阻塞分类：`StateTags` + `MoveBlock`
- `StateTags`（基于 `bitflags`）用单个位掩码统一表达全队与主控物理约束（如禁止切人、禁止地面走位、禁止下落、格挡中、强化普攻、浮空点射、脱手释放等）。招式互斥判定通过 `SimMove::allowed_by(world_tags)` 一次位运算完成。
- `MoveBlock::disposition()` 将所有干员阻塞原因归为三类：`Ready`（立即可按）、`Waitable(UnlockEvent)`（推进时间、技力、重击次数、飞行物结算或敌方动作即可自解）与 `External`（必须由其他动作触发，纯等待无解）。规划器只消费 `disposition()`，不认识具体干员机制。
- `operators/helpers.rs` 提供零堆分配值类型组合子（`TimedWindow`、`TimedCounter`、`PreciseWindow`），各干员可在自己的 `State` 中按需组合，完整规则仍用普通 Rust 编写。

### 2.3 热/冷数据分离与紧致状态存储
- **热路径 `SimMove`（`Copy`、13 字段、零字符串）**：仅包含 `button`、`form`、`sp_cost_milli`、`cd_ms`、`occupy_ms`、`input_lock_ms`、`cinematic_ms`、`flags: MoveFlags`、`tags`、`requires_tags`、`blocked_by_tags`、`block`、`precise_subwindow_ms`，并与 `cues: ArrayVec<(u32, LocalCueEnum), 8>`、`counter: Option<LocalCueEnum>` 组成 `MoveEntry`。Check `#10b` 强制限制字段上限并禁止任何字符串进入 `SimMove`。
- **冷路径元数据**：`MovePresentation`（动作/提示/变体 i18n 键与视觉标签）、`ScenarioRequirements`、`KitBuildProfile` 与热路径彻底隔离，热搜索不调用冷展示构造方法。
- **低分配仿真快照**：`WorldState` 与 `SchedulerCtx` 内的高频小集合全部使用 `SmallVec` / `ArrayVec`（含内联二叉最小堆事件队列），`SimStepper::clone()` 仅产生 1~2 次堆分配，`SimStepper::clone_from()` 达到 0 次堆分配。

### 2.4 编译期单态化 `SimSink` 与事件投影
`engine/observers.rs` 定义了泛型 `SimSink` trait 与三种实现：
- `NoopSink`（ZST，`const ENABLED = false`）：热路径搜索与 LNS 使用，编译期彻底消除全部日志与统计分支；
- `SensitivitySink`（`const SENSITIVITY = true`）：配装阶段用于单遍累积 4 槽 `SlotDamageSensitivity` 雅可比敏感度；
- `EventLogSink`（`const ENABLED = true`）：仅对最终定稿的 `Easy` / `Standard` / `Limit` 3 个档位胜出者各执行 1 次完整回放（以及用户手动 `replay_combat`），记录结构化 `SimEvent` 流（`StepStarted`、`StepFinished`、`BasicStageResolved`、`HitDealt`、`TargetStatusChanged`、`CausalLinkRecorded`、`DefenseAndSupport`、`ControllerChanged`、`ComboPromptOpened/ReadyUpdated/Closed`、`StepStateSnapshot`）。

`report/projection.rs` 与 `report/trace.rs` 将 `EventLogSink` 产出纯只读投影为步骤指令报告（含多标签 `player_ops`、每步 `badges`、副目标与血量/护盾快照）、多轨道时间轴、覆盖率审计、充能核算与专精收益表。

---

## 3. 三阶段求解器管道（`plan/`）

### 3.1 阶段 1：充能参数化的单遍共享帕累托搜索（`plan/beam/`）
- 在同一 `(技能姿态组合, 主控槽位)` 下运行单遍虚拟充能帕累托 Beam 搜索，同步追踪每槽峰值充能需求向量，避免按档位与配装范围外层反复重搜。
- Easy 同构循环由独立的轻量模板生成器（`plan/beam/easy_tier.rs`）产出，避免与非同构自由轴在帕累托池中互相挤压。
- 通过 `reachable_forms_mask: u64` 的新增位差（`Delta M != 0`）与 `StateTags` 变化为新解锁派生形态保留独立探索配额，零干员标签自动覆盖多段派生、二段终结、浮空连射、伤害池与防反。
- 合法展开边统一打包为立即可用招或复合跳转边（`WaitUntil(UnlockEvent) -> Cast`），配合跨层分量偏序支配置换表（`Cross-Depth Dominance TT`）、Principal Variation（PV）Rollout 复用与 Branch-and-Bound 上界早停，既放宽爆发步数上限又显著压缩总评估步数。

### 3.2 阶段 2：敏感度雅可比配装与配药（`plan/solve/{loadout_opt.rs, consumables.rs}` + `build/domain/`）
- 对阶段 1 去重后的骨架轴，利用 `SensitivitySink` 单遍计算各槽伤害对属性/增伤/暴击/充能的敏感度，再做候选武器、四件套装备与战术道具/战前药联合优化。
- 始终将当前 `incumbent_loadout`（含未锁定预选消耗品）作为 0 号基线候选参与取优，用单点不变量保证 `WeaponsAndEquips >= KeepWeapons >= LockedOnly` 与自动配药单调性。

### 3.3 阶段 3：`PrefixTape` 增量检查点 + 通用确定性 LNS（`plan/solve/{prefix_tape.rs, lns.rs, eval.rs}`）
- **`PrefixTape<'a>`**：使用 `NoopSink` 缓存每一步后的紧凑 `SimStepper` 检查点；试探修改第 `k` 步时直接从 `checkpoints[k]` 通过 `clone_from` 续跑后缀，避免从 `t = 0` 全量重放。
- **5 个确定性、干员无关的通用 LNS 算子**（在固定 `sim_steps` 预算内迭代至不动点）：
  1. `InsertUnlocked(i)`：在检查点 `i` 后尝试插入新解锁或可等待自解的形态；
  2. `DeleteStep(i)`：剔除负收益填充或冗余切人；
  3. `SwapOrRelocate(i, j)`：局部重排辅助与爆发顺序以对齐增伤/脆弱/易伤窗口；
  4. `RefineWait(i)`：微调等待策略以贴合精准连携子窗、飞行物落地或压缩空转；
  5. `DestroyAndRepair(i..i+4)`：拆除 3~5 步局部窗口（含充能-爆发接缝）并从 `checkpoints[i]` 局部重建。
- 当 LNS 明显改变充能需求或伤害构成时触发有界 `LoadoutPass::Reoptimize` 交替收敛；最终仅对 3 个档位胜出者运行 1 次带 `EventLogSink` 的投影生成完整报告。

---

## 4. 关键依赖与验证门禁

### 4.1 依赖选型
- 运行时核心：`smallvec`（内联小容器与最小堆）、`arrayvec`（固定上界热缓冲）、`bitflags`（位掩码）、`rustc-hash`（确定性 `FxHashMap`/`FxHashSet`）、`rayon` + `wasm-bindgen-rayon`（仅战斗求解器 MT WASM）、`serde` / `serde_json`、`ts-rs`（`ts-export` 特性）。
- 测试与基准（仅 `dev-dependencies`，零 WASM 体积）：`insta`（49 预设 / 147 档位确定性快照）、`proptest`（核心数学不变量）、`divan`（12 原型配队耗时与 `AllocProfiler` 堆分配基准，需 `--features bench-support`）。

### 4.2 自动化门禁
1. **属性不变量（`crates/combat-solver/src/lib.rs` 与 `crates/combat-solver/tests/combat_invariants/property_scaffolding.rs`）**：
   - `NoopSink` 与 `EventLogSink` 比特级等价；
   - `PrefixTape` 后缀增量续跑与从 `t = 0` 全量执行比特级等价；
   - 配装范围、自动消耗品与档位目标严格单调。
2. **静态一致性与分层隔离（`just check-operators`）**：
   - 36 干员 / 87 武器跨目录一致、零 `U+00B7`、Rust 生产代码零 CJK；
   - `engine/`、`plan/`、`build/` 零干员/具体装备特判；
   - 全部 Rust 动作/增益/命中/徽章/场域/姿态阻塞键均在 `src/lib/i18n/combat-{action,buff,hit}-keys.ts` 中具备翻译；
   - `SimMove` 字段与零字符串约束、静态 `FormId < 16`、旧 wire 别名隔离在导入边界。
3. **基准测试（`crates/combat-solver/benches/solver_bench.rs`）**：
   - 使用 `cargo bench -p endfield_combat_solver --features bench-support` 验证 12 支原型配队求解耗时与 `SimStepper::clone` / `clone_from` 分配数。
