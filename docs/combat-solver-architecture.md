# 战斗仿真与排轴求解器新一代架构设计

> 目标：打造游戏战斗工具领域的标杆级求解架构——在保证 Rust/WASM 确定性与低延迟的前提下，实现**新干员机制零侵入接入**、**核心模拟与评估层长期稳定**、**排轴质量更接近全局最优且求解耗时显著低于现状**。

---

## 1. 现状诊断与性能账本

当前 `efkit` 的底座已经具备两个非常优秀的工程基础：**编译期静态枚举分发（`OperatorKit` + `registry_gen.rs`）**与**命令/事件总线（`WorldEffect` / `CombatFact`）**。但在 36 名干员逐步上线后，四类结构性瓶颈已经集中暴露：

### 1.1 外层搜索乘法爆炸，倒逼内层砍断深度与宽度
- **外层 2× 到 6× 全流程重跑**：`crates/solver/src/combat/plan/solve/mod.rs` 中的 `solve_combat` 在开启 `WeaponsAndEquips` + `auto_consumables` + 已选未锁定药品时，会依次跑无药 `KeepWeapons` / `WeaponsAndEquips`、有药 `KeepWeapons` / `WeaponsAndEquips`，以及 `has_unlocked_preselected` 新建空缓存再跑 `KeepWeapons` / `WeaponsAndEquips`，最多把整套搜索管线重跑 **6 遍**。
- **笛卡尔积重复搜轴**：`ensure_beams_for_tiers` 按 `tier × hypothesis × controller × (envelopes + promoted_subcore_env + seed_envelopes + consumable_seeds)` 展开，仅因充能斜率参数不同，就把同一批干员与技能空间从 `t = 0` 重复搜索 **3 到 9 遍**。
- **内层被严重压榨**：为了兜住总耗时，`charge_beam_width` 被压到 `10..14`，`burst_bw` 被压到 `6..8`，`max_burst_steps` 被硬截断在 **`9..10` 步**。多段战技链、二段终结、浮空连射、切主控并存的爆发轴很容易直接撞顶被腰斩。

### 1.2 内层搜索存在大量可消除的重复计算
- **无跨层置换表**：`expand_burst_layer` 每层清空 `seen_states`，不同步数到达同一战斗状态时无法跨层支配剪枝。
- **全子节点盲目 Rollout**：每个候选子节点在去重/截断之前都先做 `950ms` 预览 clone 再跑完整 `rollout_burst_completion`，连父节点 rollout 已经选中的主变招也重新跑一遍。
- **充能-爆发 5 检查点硬切缝**：`charge_loop` 强行截留最多 5 个爆发入口，接缝不顺时只能靠 4900 行的 `eval.rs` 做大量特化修轴补丁；且 `eval.rs` 内有 20+ 处从 `t = 0` 重建 `SimStepper::new`、`solve/mod.rs` 在中途多次调用全量带 trace 的 `build_tier_solution_report`。

### 1.3 机制契约在 4 层重复硬编码
- **`MoveDescriptor` 膨胀至 42 字段**：混杂了物理执行信息、UI 文案/图标字符串（每秒跑数万次的 Beam 热路径都在反复拷贝）、以及为规划器打补丁的布尔标记（`is_armed_payoff`、`fuels_charge_loop`、`opens_final_strike_window`、`is_precise_followup` 等）。
- **单干员特例渗透全局**：36 名干员中仅有 1 名（`arcane.rs`）使用 `InstructionActionKind::UltimateP2`，但整个 `plan/`、`engine/`、`snapshot.rs`（甚至硬编码 `2u8.saturating_sub(remaining)`）到处是它的特判；`solve/mod.rs` 甚至被迫用 `sp_cost_milli in 1..=25_000` 逆向猜测特定干员的派生招。
- **展示层反向侵入引擎**：每次新增机制展示都要修改 `engine/scheduler/instruction.rs` 的单槽互斥 `PendingPlayerOpSpec`；`trace.rs` 靠 `bucket.direct > 0.0` 反推反击是否触发；副目标、血量/护盾、干员私有徽章（`hud_badges`）在主轨道与步骤检视器缺失。

### 1.4 WASM 堆分配暗耗
- `WorldState` 持有 6 个独立 `Vec`（`buffs`、`active_fields`、`saved_casts`、`sp_coupons`、`attachments`、`damage_pools`）+ 4 个槽位的 `ult_intervals: Vec`，`SchedulerCtx` 持有 `BinaryHeap` 与 `counters: Vec`。单次节点快照克隆触发约 10~12 次小 `Vec` 堆分配，在 WASM 单线程分配器下消耗可观。

---

## 2. 设计原则与反过度抽象护栏

为避免陷入“换一种形式的死板大枚举”或“空心分层协议”，新架构遵守 5 条硬约束：

1. **单点真相（Single Source of Truth）**：干员私有机制状态只存在各自 `operators/<slug>.rs` 的 Rust `State` 中，不在引擎内建立镜像窗口状态机。
2. **宿主语言表达逻辑，内核只管物理公理**：不造解释型 DSL/AST（例如把触发条件和结果强塞进封闭的嵌套枚举）。干员规则 100% 用普通 Rust 编写；引擎只提供极小的封闭物理代数（统一动作寻址、位掩码互斥、二分阻塞分类）。
3. **热/冷路径彻底分离**：热路径零字符串、零 UI 结构体、零 trace 分支；所有可视化、审计与指标投影全部推迟到最终胜出者的单次事件回放。
4. **确定性步数预算（Deterministic Anytime）**：搜索预算以 `sim_steps`（而非墙钟时间）计费，确保跨机器、跨浏览器比特级可复现，兼容 `insta` 快照测试。
5. **第 37 个干员检验**：新增一个带复合条件（如“3 次队友异常或 1 次格挡受击 -> 解锁蓄力二段并刷新队友连携”）的干员时，目标为 **`engine/`、`plan/`、前端展示组件 0 行改动**，仅需实现 `operators/<slug>.rs` 与 i18n 词条。

---

## 3. 整体架构总览

```mermaid
flowchart TD
    Ops["operators/*.rs (纯 Rust 状态机 + 轻量组合子)"] --> HotMove["热路径: SimMove (Copy) + StateTags + MoveBlock"]
    Ops --> ColdMeta["冷路径: MovePresentation + ScenarioRequirements"]

    HotMove --> Engine["engine/ 物理内核 (泛型 SimSink)"]
    Engine -->|"NoopSink (ZST 零开销)"| Planner["plan/ 新求解器"]
    Engine -->|"EventLogSink (仅终选 3 次)"| EventLog["无损物理事件流 EventLog"]

    subgraph PlannerBox["plan/ 三阶段单遍求解管道"]
        P1["阶段 1: 单遍共享帕累托搜索 (Cross-Depth TT + PV 复用 + 新解锁掩码)"]
        P2["阶段 2: 敏感度雅可比配装/配药 (Incumbent 0号候选保单调)"]
        P3["阶段 3: Prefix Tape 增量检查点 + 5 算子通用 LNS <-> 增量 Reoptimize"]
        P1 --> P2 --> P3
    end

    Planner --> P1
    P3 -->|"仅 Top 3 档位胜出者"| Engine
    EventLog --> Project["report/ 纯函数投影 (CueReport / MultiLane / Hud / Audit)"]
    ColdMeta --> Project
    Project --> UI["Svelte 前端 (数据驱动通用组件)"]
```

---

## 4. 核心模块一：物理内核契约（稳定 `engine/`）

### 4.1 统一动作寻址：废除 `UltimateP2` 等机制特例 + 静态 `FormId` 契约

将顶层动作回归物理按键/通用交互，消除所有“某干员特有二段占据全局枚举”的耦合：

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ActionButton {
    Battle,
    Combo,
    Ultimate,
    Context, // 下落 / 拾取等场景交互
}

/// 干员内部的编译期静态招式 ID（0..16，禁止按 describe_moves 输出顺序动态分配）
/// 每个槽位占 16 bit，4 槽合计正好映射到 reachable_forms_mask: u64
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub struct FormId(pub u8);

impl FormId {
    pub const DEFAULT: Self = Self(0); // 常规战技 / 连携 / 终结默认形态
    pub const MAX_PER_SLOT: u8 = 16;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SimCommand {
    Cast {
        slot: u8,
        button: ActionButton,
        form: FormId,
    },
    SwitchController {
        to_slot: u8,
    },
    Wait(WaitTarget),
}
```

- **静态稳定编号（防位图漂移）**：每个干员在自己的模块内用编译期常量声明派生形态 ID（例如 `const FORM_ULT_P2: FormId = FormId(1)`、`const FORM_DETONATE: FormId = FormId(2)`；或 `const FORM_S2: FormId = FormId(1)`、`const FORM_S3: FormId = FormId(2)`）。无论某个条件形态当前是否可触发、是否从 `describe_moves` 输出，其 `FormId` 与在 `reachable_forms_mask: u64` 中的 bit 位 `(slot * 16 + form.0)` 永远固定。
- **内部统一 + 外部兼容边界**：
  - `engine/` 与 `plan/` 热路径全面使用 `SimCommand`，彻底清除 `UltimateP2` 特判；
  - 边界反序列化与轴文本导入层（`ProgramInstruction` / `rotation-io/parser.ts`）保留 `"ultimate_p2"` 历史兼容别名，在入参归一时自动折叠为 `(ActionButton::Ultimate, form_id = "ult_p2")`，确保旧分享链接、旧轴文本与用户本地存档无缝兼容。

### 4.2 极简物理约束代数：`StateTags` + 二分 `MoveBlock`

#### 1) 轻量 `GameplayTag` 位掩码（基于 `bitflags`）
用单个 `u64` 位掩码统一表达全队物理互斥规则，替代分散的 `blocks_plunge`、`blocks_ground_footwork`、`active_enhanced_stance`、`forced_controller_lock`、`guards_controller` 钩子：

```rust
bitflags::bitflags! {
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct StateTags: u64 {
        const LOCK_SWITCH         = 1 << 0; // 强制接管主控，禁止切人
        const LOCK_GROUND_MOVE    = 1 << 1; // 浮空/特殊态，禁止地面走位拾取
        const LOCK_PLUNGE         = 1 << 2; // 禁止下落攻击
        const GUARDING            = 1 << 3; // 格挡态，拦截敌方命中
        const ENHANCED_BASIC      = 1 << 4; // 强化普攻模组激活中
        const CHANNELING          = 1 << 5; // 持续引导中
        const AERIAL_VOLLEY       = 1 << 6; // 浮空点射态
        const PRESERVE_CHAIN      = 1 << 7; // 出招不重置主控普攻段数
        const ALLOW_OFF_FIELD     = 1 << 8; // 允许后台脱手释放
    }
}
```

招式互斥判断收敛为一行位运算：`(world_tags & mv.blocked_by_tags).is_empty() && world_tags.contains(mv.requires_tags)`。

#### 2) 二分 `MoveBlock`（干员与算法之间的唯一桥梁）
保留现有 `MoveBlock` 的详细诊断变体，但在语义上严格划分为两类：

```rust
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum UnlockEvent {
    TimeMs(u32),             // 技能 CD / 动作占场 / 切人 CD
    SpMilli(i32),            // 等待自然回技 + 主控普攻回技
    FinalStrikes(u8),        // 等待主控打出 N 次重击（支持任意 N）
    InflightDrain,           // 等待场上飞行物 / 道具 / 伤害池结算
    EnemyTelegraph,          // 等待敌方读条（开启 enemy_attacks 时）
    EnemyAttack,             // 等待敌方攻击命中（开启 enemy_attacks 时）
}

pub enum BlockDisposition {
    Ready,                   // 立即可按
    Waitable(UnlockEvent),   // 单靠推进时间/事件即可自解
    External,                // 必须由其他动作解锁，纯等无解
}
```

干员可在 `describe_moves` 中使用任意复杂 Rust 条件算出 `MoveBlock`，规划器只需查询 `block.disposition()` 即可决定是否生成“等待解锁”边，彻底摆脱干员特判。

### 4.3 干员内部轻量 Rust 组合子（可选复用，不强制中心化）

为减少干员代码重复，同时保留 100% Rust 表达自由，在 `crates/solver/src/combat/operators/helpers.rs` 提供几个纯值类型小积木（`Copy`、无堆分配、可自由组合进干员自己的 `State`）：
- `TimedWindow { expires_ms: u64 }`（通用限时窗，带 `is_active` / `remain_ms` / `dedup_bucket`）
- `TimedCounter { expires_ms: u64, current: u8, target: u8 }`（通用计数解锁，覆盖 2 次/3 次重击、多段叠层等）
- `PreciseWindow { expires_ms: u64, precise_until_ms: u64 }`（带精准时机子窗的派生，覆盖洛茜等）

干员可按需组合它们，触发后做什么（解锁新 `FormId`、自动发 `WorldEffect`、切换普攻链、叠加 Buff）完全由干员自己的 Rust 代码实现。

### 4.4 热/冷数据分离 + 内联小容器化 + 零开销 `SimSink`

- **热路径 `SimMove`（`Copy`，约 32~40 字节）**：仅保留 `button`、`form: FormId`、`sp_cost_milli`、`spends_ult`、`cd_ms`、`occupy_ms`、`input_lock_ms`、`cinematic_ms`、`tags: StateTags`、`requires_tags`、`blocked_by_tags`、`block`、`cues: ArrayVec<(u32, LocalCueEnum), 8>`、`precise_subwindow_ms: Option<u32>`。剔除全部字符串与启发式补丁字段。
- **冷路径元数据（启动/编队时查询一次）**：
  - `MovePresentation`：`form_key`、`action_key`、`icon_kind`、`cue_hint_key`、`visual_tag`、`elem_hint`、`optional_policy`；
  - `ScenarioRequirements`：静态声明该干员是否依赖 `enemy_attacks`、`allow_target_kill`、`target_below_half_hp`、`target_count > 1` 或属于纯防御/治疗核心（前端据此提示靶场条件，`mastery.rs` 不再靠 `<0.35% DPS` 猜测）。
- **`WorldState` 与 `SchedulerCtx` 紧致化**：
  - `active_fields`、`saved_casts`、`sp_coupons`、`attachments`、`damage_pools`、`counters` -> `SmallVec<[T; 2..4]>`；
  - `SlotWorldState::ult_intervals` -> `SmallVec<[CompletedSpendInterval; 4]>`；
  - `SchedulerCtx::queue` -> 基于 `SmallVec<[ScheduledEvent; 16]>` 的极简内联二叉最小堆（常规队列仅 3~12 个事件，clone 零堆分配）。
- **编译期单态化 `SimSink` 与最小闭合事件集 `SimEvent`**：
  ```rust
  pub trait SimSink {
      const ENABLED: bool;
      fn emit(&mut self, event: SimEvent);
  }
  pub struct NoopSink; // ZST，const ENABLED = false，热路径完全内联消除
  pub struct EventLogSink { pub events: Vec<SimEvent> }
  ```
  `SimEvent` 只承载引擎已经持有的原始物理事实，按 9 个正交变体闭合（不再把 UI 展示样式写回 `engine/`）：
  1. `StepStarted { program_index, slot, button, form, wait_reason, press_elapsed_ms, press_combat_ms, sp_before }`
  2. `StepFinished { program_index, release_elapsed_ms, release_combat_ms, cinematic_ms, sp_after, ult_pct_after }`
  3. `BasicStageResolved { slot, stage_index, total_stages, is_final_strike, is_enhanced, is_finisher, is_aerial, damage, start_elapsed_ms, end_elapsed_ms, hit_combat_ms }`
  4. `HitDealt { program_index, slot, target_index, hit_key, elem, kind, damage, breakdown_idx }`（`target_index == 0` 为主目标，`1..=3` 为副目标）
  5. `TargetStatusChanged { program_index, target_index, change }`（附着、异常、破防、失衡、附着物、场域与记录池变更）
  6. `CausalLinkRecorded { consumer_program_index, producer_program_index, kind }`（连携触发源、派生解锁父步、场域归属步）
  7. `DefenseAndSupport { program_index, slot, kind }`（`Guarded` / `CounterTriggered` / `Evaded` / `ShieldApplied { amount, dur_ms }` / `Healed { target_slot, amount, was_full }` / `ControllerDamaged { amount }` / `EnemyTelegraph`）
  8. `ControllerChanged { program_index, from_slot, to_slot, forced_until_ms }`
  9. `StepStateSnapshot { program_index, badges: Vec<HudBadgeSpec>, enemy_primary, secondary_summary, squad_health_shields }`

  `report/trace.rs`、`report/audit.rs`、`MultiLaneReport`、`HudKeyframe` 全部改写为对 `EventLog` 的**纯只读投影**；`CueInstructionReport` 将单槽 `player_op: Option<PlayerOperationKind>` 升级为多标签 `player_ops: Vec<PlayerOperationKind>`（向后保留旧字段投影或一次性同步 `ts-bindings`），反击触发直接读取 `DefenseAndSupport(CounterTriggered)` 而不再靠 `direct > 0.0` 反推，主轨道与步骤检视器直接消费每步的 `badges`、盾/血事件与副目标摘要。

---

## 5. 核心模块二：求解器算法设计（更优 + 更快）

整体求解收敛为 **单遍三阶段管道**，彻底消除 `solve_combat` 的 2×~6× 外层重跑与 `eval.rs` 的特化修轴补丁。

### 5.1 阶段 1：充能参数化的单遍共享帕累托搜索

#### 1) 外层乘法塌缩与两类独立候选源（Easy 同构循环 + 离散回能道具）
- 同一 `(技能姿态组合, 主控槽位)` 的自由搜索**只跑 1 次共享搜索**（不再按 `Easy / Standard / Limit`、`KeepWeapons / WeaponsAndEquips`、`无药 / 有药`、`3 套充能包络` 重复跑 Beam）。
- 搜索时在**虚拟最大可达充能效率**下展开，每个节点同时维护精确的每槽位峰值充能需求向量 $\vec{e}_{\text{req}} = (e_0, e_1, e_2, e_3)$（已有 `slot_peak_required_eff` 可直接复用）。
- 候选池维护多维帕累托前沿，按充能分档（零额外充能 $\max e_i \le 1.0$ / 中等充能 / 高充能）与新解锁动作签名保留非支配解。
- **Easy 同构周期循环作为独立轻量旁路源（不与自由轴混池竞争）**：自由搜轴产出的非同构充能轮在同充能下 DPS 通常高于同构循环，若混在同一个帕累托池里会把 Easy 可记忆的同构循环支配淘汰。因此保留一个极轻量的单轮同构模板生成器（复用同一套 `SmallVec`/`NoopSink` 快速内核），专门产出 Easy 候选并直接汇入阶段 2 评估池。
- **离散延迟回能战术道具的定点衔接（避免 6 遍外循环）**：充能效率是乘算，可由虚拟充能连续覆盖；但团队回能瓶等战术道具属于**离散触发 + 飞行延迟 + 加法回能**（可能催生“等道具落地 0.7s 后提前 1 轮开大”的新拓扑）。处理规则明确为：
  - 未开启 `auto_consumables` 或所有道具槽均已锁定时，阶段 1 仅跑 1 遍；
  - 开启 `auto_consumables` 且存在未锁定战术道具槽时，仅在基础骨架的最高需求充能超标或存在典型团队回能瓶可提前核心大招轮次的情况下，追加 **1 条**挂载代表性回能道具的轻量骨架搜索（最多 2 遍，彻底取代现状最多 6 遍的重跑）。
- **主控位预筛**：在非锁定主控时，先跑极短的 1 轮热身探测淘汰明显劣势主控，集中算力在 Top 1~2 主控上。

#### 2) 无干员标签的通用机制发现：`reachable_forms_mask: u64`
每个状态以 $O(1)$ 计算 64 位位图 `reachable_forms_mask`（4 个槽位 × 最多 16 个 `FormId`，记录哪些招处于 `Ready` 或 `Waitable(_)`）：
- 设父状态掩码为 $M_p$，子状态掩码为 $M_c$，若 $\Delta M = M_c \setminus M_p \ne 0$（出现新亮起的派生 `form`），或 `StateTags` 切入新姿态位，则说明该步打开了新的动作空间。
- Beam 分层淘汰时，对 $\Delta M \ne 0$ 的前沿状态给予独立探索配额（按新亮起的位图签名去重保活），让搜索器自然推进到后续步数去尝试兑现它，最终由真实仿真得分淘汰低价值机制。
- **零干员标签、零魔数权重**，自动覆盖诀 P2、洛茜 P2、弥弗 S2/S3、卡缪猎杀、祀开闭墨魂、汤汤下落、格挡反击以及所有未来派生机制。

#### 3) 复合事件跳转展开（`WaitUntil + Cast`）
状态 $x$ 的合法展开边 $A(x)$ 仅由两类有意义的决策构成：
- 所有 `block == Ready` 的 `(slot, button, form)`（以及确实有收益的 `SwitchController`）；
- 所有 `block == Waitable(ev)` 的高价值招，直接打包成一条复合边 **`WaitUntil(ev) -> Cast`**（若存在 `precise_subwindow_ms`，优先锚定贴窗首帧）。

每一步都对应一次实质性战术决策，避免把搜索深度浪费在无意义的空白 `Hold` 层上。

#### 4) 跨层支配置换表（严格分量偏序）+ PV Rollout 复用 + 上界剪枝
- **跨层支配置换表（Cross-Depth Dominance TT）**：
  - **键 `canonical_state_hash(stepper)`**（跨深度不清空）：包含离散化战斗时间桶、主控槽位、SP 桶、连携层数、`StateTags`、`reachable_forms_mask`、目标主/副异常与破防/失衡/场域/附着物/记录池、各槽技能冷却桶与干员 `state_dedup_hash`，以及核心短期 Buff 余量桶。
  - **值（每桶 `ArrayVec<DomEntry, 3>`）**：记录到达该规范状态的最多 3 条非支配记录：
    ```rust
    struct DomEntry {
        elapsed_ms: u64,
        total_damage: f64,
        energy_milli: [i32; 4],       // 必须逐槽分量比较，禁止用能量标量和！
        peak_req_eff_x100: [u16; 4],  // 必须逐槽分量比较，防止高借能路径淘汰低借能路径
        buff_area: f32,
    }
    ```
  - **严格支配剪枝条件**：仅当存在旧记录 `prev` 同时满足
    `elapsed_ms >= prev.elapsed_ms`
    且 `total_damage <= prev.total_damage`
    且 `buff_area <= prev.buff_area`
    且 **对全部 4 个槽位** `energy_milli[i] <= prev.energy_milli[i]`
    且 **对全部 4 个槽位** `peak_req_eff_x100[i] >= prev.peak_req_eff_x100[i]` 时，才在克隆与 rollout 前执行 $O(1)$ 剪枝。
    （逐槽分量偏序保证不会出现“`[100%, 0%, 0%, 0%]` 被 `[25%, 25%, 25%, 25%]` 误杀”的假剪枝。）
- **Principal Variation（PV）Rollout 复用 + 两级过滤**：
  - 父节点保存其 rollout 的动作序列 $[a_1, a_2, \dots, a_m]$；当某子节点恰好执行 $a_1$ 时，直接继承 $[a_2, \dots, a_m]$ 与精确终端得分，**零 rollout 开销**。
  - 其余子节点先做轻量 1 步前向推进评估，仅对 Top-M 节点与 $\Delta M \ne 0$ 节点跑完整 rollout。
- **动态物理终止 + Branch-and-Bound 上界剪枝**：
  - 取消 `max_burst_steps = 10` 硬截断，放宽安全上限至 `24~28` 步；
  - 只要存在未闭合的新解锁派生招、活跃姿态/伤害池或未释放的核心大招就继续展开；
  - 同步计算乐观剩余 DPS 上界 $U(x)$，一旦 $U(x) < (1 - \epsilon) \cdot \text{best\_complete\_dps}$ 立即早停。短轴提前结束更快，长复杂爆发不再被截断。

---

### 5.2 阶段 2：双层交替联合优化（Rotation ↔ Loadout）

保留并强化现有 `loadout_opt.rs` 中极其有效的**虚拟充能探测 + `SlotDamageSensitivity` 雅可比敏感度初筛**，重构其外层编排：

1. **跨档位骨架去重**：从阶段 1 取出 $K \approx 10\text{–}16$ 条跨档位去重后的完整骨架轴，每条骨架仅执行 **1 次**敏感度探测与配装/配药优化。
2. **一行不变量保证单调性**：在 `loadout_opt` 内永远把用户当前 `incumbent_loadout`（含未锁定预选药品）作为 0 号基线候选参与取优（`best = max(incumbent, optimized)`），**直接删除 `solve_combat` 外层为防止“自动配药/换武器反而变弱”而整套重跑 2~6 遍的防御循环**。
3. **补充展开条件极窄**：仅当武器或战术道具把某核心槽位的可达充能效率提升到超出阶段 1 已覆盖前沿的分档阈值时，才针对性追加 1 次局部补充展开，不再全盘重搜。

---

### 5.3 阶段 3：前缀检查点带（Prefix Tape）+ 通用确定性 LNS（收编 `eval.rs`）

只对各档位进入决胜圈的 Top 2~3 条候选轴执行精细优化，取代 `eval.rs` 中数千行针对特定干员形态的手写修轴逻辑：

1. **前缀检查点带（`PrefixTape`）**：
   - 缓存候选轴每一步之后的紧凑 `SimStepper` 快照 `tape[0..=n]`（借助 `SmallVec` 与 `ArrayVec`，每步快照极小且几乎零堆分配）。
   - 试探修改第 $k$ 步时，直接从 `tape[k-1]` 续跑后半段，避免从第 0 步重算，微调评估耗时降低 **60%~80%**。
2. **5 个封闭、干员无关的通用 LNS 算子**（按确定性步数预算迭代至不动点）：
   - **`InsertUnlocked(i)`**：检查 `tape[i]` 后新亮起或可等待自解的 `FormId`，尝试插入（自动补全遗漏的二段大招、收笔、连携二段、下落、拾取、防反）。
   - **`DeleteStep(i)`**：尝试删除第 $i$ 步，剪掉负收益填充或多余切人。
   - **`SwapOrRelocate(i, j)`**：在局部窗口（如 $\pm 3$ 步）内交换或前移辅助技能/大招，自动把增伤/脆弱/易伤对齐到主 C 爆发之前。
   - **`RefineWait(i)`**：在 `Immediate / Ready / Waitable(ev)` 之间微调时机（自动贴合精准连携子窗、等待道具/飞行物落地或压缩死等）。
   - **`DestroyAndRepair(i..i+4)`**：拆除 3~5 步局部片段（重点针对**充能->爆发接缝处**与爆发收尾段），从 `tape[i-1]` 用小宽度局部 Beam 重建，根治充能与爆发的接缝次优问题。
3. **轴-配装不动点收敛**：若 LNS 使目标指标提升且改变了 $\vec{e}_{\text{req}}$ 或伤害构成超过 2%，触发 1 次增量 `LoadoutPass::Reoptimize`（最多 2 轮即可收敛）。
4. **单次最终投影**：仅对最终定稿的 `Easy`、`Standard`、`Limit` 3 条轴各跑 1 次带 `EventLogSink` 的全量回放生成 `TierSolutionReport`。

---

## 6. 成熟库复用与选型决策（兼顾 WASM 体积、性能与确定性）

Rust 生态中并非所有“知名算法库”都适合高频 clone 的 WASM 确定性求解器。以下按**“继续复用 / 推荐新增 / 明确不采纳”**三类给出工程级选型：

### 6.1 直接复用的已有依赖（0 新增体积）

| Crate | 当前状态 | 在新架构中的核心角色 |
|---|---|---|
| `smallvec` (`1.15`) | 已在 `crates/solver/Cargo.toml` | `WorldState` 内联小容器（`active_fields`、`damage_pools`、`attachments`、`saved_casts`、`sp_coupons`、`ult_intervals`、`counters`）以及内联最小堆事件队列 |
| `rustc-hash` (`2.1`) | 已在 `crates/solver/Cargo.toml` | 确定性 `FxHashMap` / `FxHashSet`，支撑跨层支配置换表（TT）与状态去重，无随机种子且 WASM 体积最小 |
| `rayon` + `wasm-bindgen-rayon` | 已在 `crates/solver/Cargo.toml` | 跨 `(姿态, 主控)` 帕累托搜索、骨架敏感度配装与 Top-K 候选 LNS 的多线程并行 |
| `serde` / `serde_json` / `ts-rs` | 已在 `crates/solver/Cargo.toml` | 边界序列化与自动生成 TypeScript 绑定 |
| `insta` (`1.49`, dev) | 已在 `dev-dependencies` | 确定性排轴与报告快照回归保护 |

### 6.2 已引入的新增轻量成熟库（已验证 native 与 `wasm32-unknown-unknown` 编译通过）

| Crate | 版本与范围 | WASM 体积影响 | 选型理由 |
|---|---|---|---|
| **`bitflags`** | `2.13.2`（`dependencies`，复用原 `Cargo.lock` 版本） | 近乎为 0（编译为纯位运算） | 实现 `StateTags` 及各类物理掩码，类型安全、支持 `Copy`/`Hash`/`serde`，零过程宏编译负担 |
| **`arrayvec`** | `0.7.9`（`dependencies`，纯 Rust、零传递依赖） | 极小（< 2 KB） | 用于上界静态已知的热路径容器（每招最多 8 个 `InlineCues`、单槽位 `MoveList` 栈缓冲、最多 4 槽固定数组、`TT` 每桶最多 3 条帕累托记录）。相比 `SmallVec` 无堆溢出指针与分支，克隆更快 |
| **`divan`** | `0.1.21`（仅 `dev-dependencies`） | **0**（不进 WASM） | 现代 Rust 基准测试框架，编译快、支持按配队参数化对比，且内置 **`AllocProfiler` 堆分配统计**——能直接定量验收 `SimStepper::clone()` 堆分配是否从 ~12 次降到 1~2 次 |
| **`proptest`** | `1.12.0`（仅 `dev-dependencies`） | **0**（不进 WASM） | 属性测试，专门用来死守核心数学不变量（见第 7 节） |

### 6.3 明确评估后不采纳的库（避坑清单）

| 候选库 | 不采纳原因 |
|---|---|
| `bevy_ecs` / 通用 ECS | 战斗实体规模恒定（4 干员 + 1~4 目标），固定数组 + 静态枚举分发在 WASM 克隆与迭代上完胜 Archetype ECS |
| `pathfinding` | `astar` / `dijkstra` 面向单标量代价与完整 `Eq + Hash + Clone` 节点，无法承载多维帕累托支配、PV Rollout 零重算复用与 `SimStepper::clone_from` 零分配 scratch 复用 |
| `good_lp` / `highs` / `coin_cbc` | C++ MILP 求解器难以轻量编译到 `wasm32-unknown-unknown`；且本问题配装含非线性套装/武器耦合，已有雅可比敏感度初筛 + 坐标下降在 4 槽规模下更快更准 |
| `priority-queue` | 内部附带 `IndexMap` 哈希表以支持随机调优先级，克隆开销远高于 16 元素 `SmallVec` 内联二叉堆 |
| `ahash` | 默认带随机种子不利于跨平台确定性，且在 `wasm32` 下没有 AES 硬件指令优势，不如已有 `rustc-hash` 简洁稳定 |
| `argmin` / 通用元启发式库 | 面向连续向量或随机模拟退火/遗传算法，既无法利用 `PrefixTape` 增量检查点，又会破坏确定性与快照稳定性 |

---

## 7. 质量门禁与属性不变量

用自动化门禁把标杆标准固化到 CI（`Justfile`）中：

1. **双指标基准集（`crates/solver/benches/solver_bench.rs`，基于 `divan`）**
   - 固定收录 12 支覆盖全部机制原型的典型配队：多段战技链（弥弗）、二段终结（诀）、浮空连射（提弗洛斯）、伤害记录池（祀）、精准连携（洛茜）、下落场（汤汤）、强化普攻主控（莱万汀/庄方宜/伊冯）、格挡反击（`enemy_attacks = true`）、多目标扩散（`target_count = 3`）、全自动武器+装备+配药。
   - 每次架构改动同时验收三项硬指标：**各队 DPS（只升不降或极窄容差内）**、**P50/P95 求解耗时与 `sims_evaluated`**、**单次 `SimStepper::clone()` 堆分配次数**。
2. **核心数学不变量（基于 `proptest`）**
   - **Sink 等价性**：任意合法指令序列下，`NoopSink` 与 `EventLogSink` 产出的 `total_damage`、最终 `WorldState` 比特级完全一致。
   - **PrefixTape 等价性**：从 `tape[k-1]` 续跑修改后的第 $k..n$ 步，与从 `t = 0` 全量重跑结果比特级完全一致。
   - **求解单调性**：同队同场景下 `WeaponsAndEquips >= KeepWeapons >= LockedOnly`，`auto_consumables == true >= false`，`Limit >= Standard >= Easy`。
3. **静态架构防退化检查（扩展 `scripts/check-operators.mjs`）**
   - 保留现有“零干员/装备逻辑泄漏进 `engine/` 与 `plan/`”硬规则；
   - 新增 `SimMove` 字段上限告警与 `UltimateP2` 特判清零检查，防止未来再次回流为补丁式设计。

---

## 8. 分阶段落地路线

每阶段独立可验收、独立可合入，不中断主线可用性：

| 阶段 | 核心交付 | 预期收益 | 验收方式 |
|---|---|---|---|
| **Phase 0：建立基准与护栏** | 引入 `divan` + `proptest`（仅 dev）；建立 12 支原型配队基线（DPS / 耗时 / 仿真数 / 克隆分配数） | 锁定量化对照基线 | `cargo bench` 基线留档，`just test` 全绿 |
| **Phase 1：内核减重与展示解耦** | 引入 `bitflags` + `arrayvec`；`WorldState`/`SchedulerCtx` 内联化；`SimSink` 单态化；`SimMove` 热冷分离；`player_ops: Vec<_>` 与反击/护盾/副目标/徽章接入事件流；延迟 `build_tier_solution_report` 到终选 | 不动搜索逻辑先获得 **2×~3× 提速**，彻底切断 UI 对 `engine/` 的反向侵入 | `NoopSink == EventLogSink` 属性测试全绿；`insta` 快照无回归；克隆分配数降至 <= 2 |
| **Phase 2：统一动作与单遍帕累托搜索** | 删 `UltimateP2` 顶层特例，统一 `(slot, button, FormId)`；落地 `reachable_forms_mask` 新解锁保活、复合事件跳转边、跨层 Dominance TT、PV Rollout 复用与 Branch-and-Bound；把 `solve_combat` 的 2~6 遍外循环塌缩为 1 遍共享搜索并放开 `max_burst_steps = 10` | 外层算力浪费消除，复杂队伍搜索深度放开，**更快且复杂队 DPS 提升** | 12 队基准耗时显著下降、DPS >= 基线、单调性属性测试全绿 |
| **Phase 3：Prefix Tape LNS 收编 `eval.rs`** | 实现 `PrefixTape` 与 5 个通用 LNS 算子；用 `incumbent` 0 号候选保证配装/配药单调性；按基准逐批删净 `eval.rs` 特化修轴函数 | `eval.rs` 从 ~4900 行收口到千行级通用优化器，达成“第 37 个干员零侵入” | `PrefixTape` 等价性测试全绿；全部快照与 12 队基准持平或更优；`just ci` 全绿 |
