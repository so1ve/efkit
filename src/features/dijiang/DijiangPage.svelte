<script lang="ts">
  import {
    Activity,
    ArrowDown,
    ArrowUp,
    CheckCircle2,
    ChevronDown,
    ChevronUp,
    Lock,
    PieChart,
    Play,
    SlidersHorizontal,
    Sparkles,
    Table2,
    Users,
  } from "@lucide/svelte";
  import { CATALOG, CATEGORY_LABELS, resolveOperatorForSolver } from "#lib/game-data";
  import { OPERATOR_ID, resolveOperatorId } from "#lib/operators.gen";
  import type {
    Category,
    ClueSnipeMode,
    ManualRoomAssignment,
    MfgKind,
    OperatorInput,
    RoomLock,
    WorkspaceConfig,
  } from "#lib/types";
  import { account } from "#stores/account.svelte";
  import { dijiangSolver } from "#stores/dijiang-solver.svelte";
  import {
    BottomSheet,
    OperatorAvatar,
    SegmentedControl,
    Switch,
  } from "#ui/index";
  import ClueDistributionPanel from "./ClueDistributionPanel.svelte";
  import MoodTimelineView from "./MoodTimelineView.svelte";
  import QuickTweakBar from "./QuickTweakBar.svelte";
  import RosterDrawer from "./RosterDrawer.svelte";
  import ScheduleBoard from "./ScheduleBoard.svelte";

  const CAT_COLOR: Record<Category, string> = {
    clue: "var(--cat-clue)",
    op_exp: "var(--cat-op)",
    wp_exp: "var(--cat-wp)",
    grow: "var(--cat-grow)",
  };
  const CATALOG_RARITY = new Map(CATALOG.map((op) => [op.name, op.rarity]));
  const MFG_OPTIONS = [{ value: "op_exp" as MfgKind, label: "干员经验" }, { value: "wp_exp" as MfgKind, label: "武器经验" }];

  let selectedCurveRoom = $state("guest");
  let rosterOpen = $state(false);
  let advancedOpen = $state(false);

  const config = $derived(account.config);
  const result = $derived(dijiangSolver.result);
  const baseline = $derived(dijiangSolver.baseline);
  const solving = $derived(dijiangSolver.solving);

  const resolvedOperators = $derived(
    config.operators.map(resolveOperatorForSolver).filter((x): x is OperatorInput => x !== null)
  );
  const ownedNames = $derived(config.operators.map((o) => o.name));
  const previewNames = $derived(
    [...ownedNames]
      .sort((a, b) => {
        const aId = resolveOperatorId(a);
        const bId = resolveOperatorId(b);
        if (aId === OPERATOR_ID.mimino) return -1;
        if (bId === OPERATOR_ID.mimino) return 1;
        if (aId === OPERATOR_ID.kay) return -1;
        if (bId === OPERATOR_ID.kay) return 1;
        return (CATALOG_RARITY.get(b) ?? 4) - (CATALOG_RARITY.get(a) ?? 4);
      })
      .slice(0, 6)
  );

  const maxMfgLv = $derived(config.levels.center >= 4 ? 3 : config.levels.center >= 2 ? 2 : 1);
  const maxGrowLv = $derived(config.levels.center >= 5 ? 3 : config.levels.center >= 3 ? 2 : config.levels.center >= 2 ? 1 : 0);
  const maxGuestLv = $derived(config.levels.center >= 5 ? 3 : config.levels.center >= 4 ? 2 : config.levels.center >= 3 ? 1 : 0);
  const maxPlots = $derived(config.levels.grow * 3);
  const usedPlots = $derived(config.grow.crystal + config.grow.fungus + config.grow.mineral);
  const activeLockCount = $derived(
    config.locks.reduce((s, l) => s + l.locked_a.length + l.locked_b.length + (l.hour != null ? 1 : 0), 0)
  );

  function clampGrow(g: WorkspaceConfig["grow"], max: number): WorkspaceConfig["grow"] {
    const crystal = Math.min(g.crystal, max);
    const fungus = Math.min(g.fungus, max - crystal);
    const mineral = Math.min(g.mineral, max - crystal - fungus);
    return { crystal, fungus, mineral };
  }

  function updateCenter(level: number) {
    const mMfg = level >= 4 ? 3 : level >= 2 ? 2 : 1;
    const mGrow = level >= 5 ? 3 : level >= 3 ? 2 : level >= 2 ? 1 : 0;
    const mGuest = level >= 5 ? 3 : level >= 4 ? 2 : level >= 3 ? 1 : 0;
    const nextGrowLv = Math.min(config.levels.grow, mGrow);
    account.setConfig((prev) => ({
      ...prev,
      levels: {
        center: level,
        mfg1: Math.min(prev.levels.mfg1, mMfg),
        mfg2: Math.min(prev.levels.mfg2, mMfg),
        grow: nextGrowLv,
        guest: Math.min(prev.levels.guest, mGuest),
      },
      grow: clampGrow(prev.grow, nextGrowLv * 3),
    }));
  }

  function movePriority(idx: number, dir: -1 | 1) {
    const target = idx + dir;
    if (target < 0 || target >= config.priority.length) return;
    account.setConfig((prev) => {
      const next = [...prev.priority];
      [next[idx], next[target]] = [next[target], next[idx]];
      return { ...prev, priority: next };
    });
  }

  function toggleOpLock(roomKey: RoomLock["room_key"], shift: "A" | "B", name: string) {
    account.setConfig((prev) => {
      const cleaned = prev.locks.map((l) => ({
        ...l,
        locked_a: l.locked_a.filter((n) => n !== name),
        locked_b: l.locked_b.filter((n) => n !== name),
      }));
      const wasHere = prev.locks.some(
        (l) => l.room_key === roomKey && (shift === "A" ? l.locked_a.includes(name) : l.locked_b.includes(name))
      );
      if (wasHere) {
        return { ...prev, locks: cleaned.filter((l) => l.hour != null || l.locked_a.length > 0 || l.locked_b.length > 0) };
      }
      const existing = cleaned.find((l) => l.room_key === roomKey);
      if (existing) {
        if (shift === "A") existing.locked_a.push(name);
        else existing.locked_b.push(name);
        return { ...prev, locks: cleaned };
      }
      return {
        ...prev,
        locks: [...cleaned, { room_key: roomKey, hour: null, locked_a: shift === "A" ? [name] : [], locked_b: shift === "B" ? [name] : [] }],
      };
    });
  }

  function toggleHourLock(roomKey: RoomLock["room_key"], hour: number) {
    account.setConfig((prev) => {
      const existing = prev.locks.find((l) => l.room_key === roomKey);
      if (existing) {
        return {
          ...prev,
          locks: prev.locks
            .map((l) => (l.room_key === roomKey ? { ...l, hour: l.hour != null ? null : hour } : l))
            .filter((l) => l.hour != null || l.locked_a.length > 0 || l.locked_b.length > 0),
        };
      }
      return { ...prev, locks: [...prev.locks, { room_key: roomKey, hour, locked_a: [], locked_b: [] }] };
    });
  }

  function buildAssignments(): ManualRoomAssignment[] {
    if (!result?.center) return [];
    return [
      { room_key: "center", hour: result.center.hour, a: [...result.center.a], b: [...result.center.b] },
      ...result.rooms.map((r) => ({ room_key: r.room_key, hour: r.hour, a: [...r.a], b: [...r.b], assist: r.assist })),
    ];
  }

  function handleChangeHour(roomKey: string, nextHour: number) {
    const assignments = buildAssignments().map((a) => (a.room_key === roomKey ? { ...a, hour: nextHour } : a));
    if (assignments.length) dijiangSolver.runManualEvaluate(config, assignments);
  }

  function handleSwapOperator(roomKey: string, shift: "A" | "B", oldName: string, newName: string) {
    const assignments = buildAssignments();
    const tgt = assignments.find((a) => a.room_key === roomKey);
    if (!tgt) return;
    const tgtList = shift === "A" ? tgt.a : tgt.b;
    const oldIdx = tgtList.indexOf(oldName);
    if (oldIdx < 0) return;
    let srcList: string[] | null = null;
    let srcIdx = -1;
    for (const a of assignments) {
      const ia = a.a.indexOf(newName);
      if (ia >= 0) { srcList = a.a; srcIdx = ia; break; }
      const ib = a.b.indexOf(newName);
      if (ib >= 0) { srcList = a.b; srcIdx = ib; break; }
    }
    if (srcList && srcIdx >= 0) srcList[srcIdx] = oldName;
    tgtList[oldIdx] = newName;
    dijiangSolver.runManualEvaluate(config, assignments);
  }

  function toggleSnipeClue(clueNum: number) {
    const exists = config.cluePolicy.snipe_clues.includes(clueNum);
    const nextSnipe = exists
      ? config.cluePolicy.snipe_clues.filter((n) => n !== clueNum)
      : [...config.cluePolicy.snipe_clues, clueNum].sort((a, b) => a - b);
    const nextCfg: WorkspaceConfig = {
      ...$state.snapshot(config) as WorkspaceConfig,
      cluePolicy: { ...$state.snapshot(config.cluePolicy), snipe_clues: nextSnipe },
    };
    account.setConfig(nextCfg, { label: exists ? `取消捞取线索 ${clueNum}` : `临时捞取线索 ${clueNum}` });
    dijiangSolver.runQuickSnipe(nextCfg, dijiangSolver.keepOtherRooms);
  }

  function clearSnipe() {
    const nextCfg: WorkspaceConfig = {
      ...$state.snapshot(config) as WorkspaceConfig,
      cluePolicy: { ...$state.snapshot(config.cluePolicy), snipe_clues: [] },
    };
    account.setConfig(nextCfg, { label: "恢复日常均衡线索" });
    dijiangSolver.runQuickSnipe(nextCfg, dijiangSolver.keepOtherRooms);
  }

  function changeSnipeMode(mode: ClueSnipeMode) {
    const nextCfg: WorkspaceConfig = {
      ...$state.snapshot(config) as WorkspaceConfig,
      cluePolicy: { ...$state.snapshot(config.cluePolicy), snipe_mode: mode },
    };
    account.setConfig(nextCfg);
    dijiangSolver.runQuickSnipe(nextCfg, dijiangSolver.keepOtherRooms);
  }
</script>

{#snippet configPanel()}
  <div class="dj-cfg">
    <section data-tour="roster" class="dj-cfg-sec">
      <div class="dj-cfg-row">
        <strong>可用干员 ({resolvedOperators.length})</strong>
        <button type="button" class="ef-btn ef-btn--xs" onclick={() => (rosterOpen = true)}>
          <Users size={12} />快速勾选
        </button>
      </div>
      <div class="dj-av-strip">
        {#each previewNames as n (n)}
          <OperatorAvatar name={n} size="sm" />
        {/each}
        {#if ownedNames.length > 6}<span class="dj-muted">+{ownedNames.length - 6}</span>{/if}
      </div>
      <a href="/roster" class="dj-roster-link">去干员名册详细维护 →</a>
    </section>

    <section data-tour="facilities" class="dj-cfg-sec">
      <strong>舱室等级与配方</strong>
      <div class="dj-lv-row">
        <span>总控中枢</span>
        <div class="dj-lv-group">
          {#each [1, 2, 3, 4, 5] as lv (lv)}
            <button type="button" class={["dj-lv-btn", config.levels.center === lv && "is-active"]} onclick={() => updateCenter(lv)}>{lv}</button>
          {/each}
        </div>
      </div>
      <div class="dj-lv-row">
        <span>会客室</span>
        <div class="dj-lv-group">
          {#each [0, 1, 2, 3] as lv (lv)}
            <button type="button" class={["dj-lv-btn", config.levels.guest === lv && "is-active"]} disabled={lv > maxGuestLv} onclick={() => account.setConfig((p) => ({ ...p, levels: { ...p.levels, guest: lv } }))}>
              {lv === 0 ? "关" : lv}
            </button>
          {/each}
        </div>
      </div>
      <div class="dj-lv-row">
        <span>制造舱 1/2</span>
        <div class="dj-lv-pair">
          <div class="dj-lv-group">
            {#each [0, 1, 2, 3] as lv (lv)}
              <button type="button" class={["dj-lv-btn", config.levels.mfg1 === lv && "is-active"]} disabled={lv > maxMfgLv} onclick={() => account.setConfig((p) => ({ ...p, levels: { ...p.levels, mfg1: lv } }))}>{lv === 0 ? "关" : lv}</button>
            {/each}
          </div>
          <div class="dj-lv-group">
            {#each [0, 1, 2, 3] as lv (lv)}
              <button type="button" class={["dj-lv-btn", config.levels.mfg2 === lv && "is-active"]} disabled={lv > maxMfgLv} onclick={() => account.setConfig((p) => ({ ...p, levels: { ...p.levels, mfg2: lv } }))}>{lv === 0 ? "关" : lv}</button>
            {/each}
          </div>
        </div>
      </div>
      <div class="dj-mfg-row">
        <SegmentedControl size="sm" fullWidth value={config.mfg[0]} options={MFG_OPTIONS} ariaLabel="制造舱1配方" onchange={(v) => account.setConfig((p) => ({ ...p, mfg: [v, p.mfg[1]] }))} />
        <SegmentedControl size="sm" fullWidth value={config.mfg[1]} options={MFG_OPTIONS} ariaLabel="制造舱2配方" onchange={(v) => account.setConfig((p) => ({ ...p, mfg: [p.mfg[0], v] }))} />
      </div>
      {#if account.plannerSummary.recommendedMfg}
        <button type="button" class="ef-btn ef-btn--xs" onclick={() => account.applyRecommendedMfg(account.plannerSummary.recommendedMfg!)}>
          按养成缺口调制造：{account.plannerSummary.recommendedMfgLabel}
        </button>
      {/if}

      <div class="dj-lv-row">
        <span>培养舱（{usedPlots}/{maxPlots}）</span>
        <div class="dj-lv-group">
          {#each [0, 1, 2, 3] as lv (lv)}
            <button type="button" class={["dj-lv-btn", config.levels.grow === lv && "is-active"]} disabled={lv > maxGrowLv} onclick={() => account.setConfig((p) => ({ ...p, levels: { ...p.levels, grow: lv }, grow: clampGrow(p.grow, lv * 3) }))}>{lv === 0 ? "关" : lv}</button>
          {/each}
        </div>
      </div>
      {#if maxPlots > 0}
        <div class="dj-grow-grid">
          {#each [["crystal", "晶植"], ["fungus", "菌类"], ["mineral", "矿物"]] as const as [k, lbl] (k)}
            <div class="dj-grow-box">
              <span>{lbl}</span>
              <input
                type="number"
                min={0}
                max={maxPlots}
                value={config.grow[k]}
                class="ef-input dj-grow-in tabular-nums"
                oninput={(e) => {
                  const v = Math.max(0, Math.min(maxPlots, Number((e.currentTarget as HTMLInputElement).value) || 0));
                  account.setConfig((p) => ({ ...p, grow: clampGrow({ ...p.grow, [k]: v }, maxPlots) }));
                }}
              />
            </div>
          {/each}
        </div>
      {/if}
      {#if account.plannerSummary.recommendedGrow}
        <button type="button" class="ef-btn ef-btn--xs" onclick={() => account.applyRecommendedGrow(account.plannerSummary.recommendedGrow!)}>
          按养成缺口填配比：{account.plannerSummary.recommendedGrowLabel}
        </button>
      {/if}
    </section>

    <section data-tour="strategy" class="dj-cfg-sec">
      <div class="dj-cfg-row">
        <span>开启好友助力</span>
        <Switch checked={config.assist} ariaLabel="开启好友助力" onchange={(v) => account.setConfig((p) => ({ ...p, assist: v }))} />
      </div>
      <div class="dj-prio-list">
        {#each config.priority as cat, idx (cat)}
          <div class="dj-prio-row">
            <span class="dj-prio-lbl"><i style:background={CAT_COLOR[cat]}></i>{idx + 1}. {CATEGORY_LABELS[cat]}</span>
            <div class="dj-prio-btns">
              <button type="button" class="ef-btn ef-btn--xs ef-btn--icon ef-btn--ghost" disabled={idx === 0} onclick={() => movePriority(idx, -1)}><ArrowUp size={12} /></button>
              <button type="button" class="ef-btn ef-btn--xs ef-btn--icon ef-btn--ghost" disabled={idx === config.priority.length - 1} onclick={() => movePriority(idx, 1)}><ArrowDown size={12} /></button>
            </div>
          </div>
        {/each}
      </div>

      <button type="button" class="dj-adv-toggle" onclick={() => (advancedOpen = !advancedOpen)}>
        <span>进阶策略微调</span>
        {#if advancedOpen}<ChevronUp size={13} />{:else}<ChevronDown size={13} />{/if}
      </button>
      {#if advancedOpen}
        <div class="dj-adv-body">
          <SegmentedControl
            fullWidth
            value={config.objective}
            ariaLabel="优化目标模式"
            options={[{ value: "lexicographic", label: "按优先级" }, { value: "weighted", label: "自定义权重" }]}
            onchange={(v) => account.setConfig((p) => ({ ...p, objective: v }))}
          />
          <SegmentedControl
            fullWidth
            value={config.cluePolicy.mode === "custom" ? "balanced16" : config.cluePolicy.mode}
            ariaLabel="日常线索策略"
            options={[{ value: "balanced16", label: "1-6 均衡" }, { value: "balanced17", label: "1-7 均衡" }]}
            onchange={(mode) =>
              account.setConfig((p) => ({
                ...p,
                cluePolicy: { ...p.cluePolicy, mode, weights: mode === "balanced16" ? [1, 1, 1, 1, 1, 1, 0] : [1, 1, 1, 1, 1, 1, 1] },
              }))}
          />
        </div>
      {/if}

      {#if activeLockCount > 0}
        <div class="dj-lock-banner">
          <span><Lock size={12} />已锁定 {activeLockCount} 项约束</span>
          <button type="button" class="dj-clear-locks" onclick={() => account.setConfig((p) => ({ ...p, locks: [] }), { label: "清除全部舱室锁定" })}>
            全部清除
          </button>
        </div>
      {/if}
    </section>
  </div>
{/snippet}

<div class="dj-layout">
  <aside class="ef-panel dj-sidebar">
    {@render configPanel()}
  </aside>

  <BottomSheet bind:open={dijiangSolver.mobileConfigOpen} title="帝江号配置">
    {@render configPanel()}
  </BottomSheet>

  <div class="dj-main">
    <section class="ef-panel dj-topbar">
      <div class="dj-topbar-left">
        <h1>帝江号基建排班</h1>
        <span class="ef-badge tabular-nums">可用干员 {resolvedOperators.length} / {CATALOG.length}</span>
        <span class="ef-badge tabular-nums hide-sm">总控中枢 Lv.{config.levels.center}</span>
      </div>
      <div class="dj-topbar-right">
        <button type="button" data-tour="mobile-config" class="ef-btn dj-mob-cfg" onclick={() => (dijiangSolver.mobileConfigOpen = true)}>
          <SlidersHorizontal size={14} /><span>配置</span>
          {#if activeLockCount > 0}<span class="ef-badge ef-badge--solid-accent tabular-nums">{activeLockCount}</span>{/if}
        </button>
        <button type="button" class="ef-btn hide-sm" onclick={() => account.applyMaxedAll()}>
          <Sparkles size={14} color="var(--accent)" /><span>全员精四满级</span>
        </button>
        <button type="button" data-tour="generate" class="ef-btn ef-btn--primary" disabled={solving || resolvedOperators.length === 0} onclick={() => dijiangSolver.runSolve(config)}>
          <Play size={14} /><span>{solving ? "计算中..." : "生成排班"}</span>
        </button>
      </div>
    </section>

    <QuickTweakBar
      policy={config.cluePolicy}
      keepOtherRooms={dijiangSolver.keepOtherRooms}
      {baseline}
      current={result}
      {solving}
      onToggleSnipeClue={toggleSnipeClue}
      onClearSnipe={clearSnipe}
      onChangeSnipeMode={changeSnipeMode}
      onToggleKeepOtherRooms={(keep) => dijiangSolver.runQuickSnipe(config, keep)}
    />

    {#if result}
      <section class="ef-panel dj-kpi">
        <div class="dj-kpi-cell">
          <div class="dj-kpi-k"><i style:background="var(--cat-op)"></i>制造日均等效理智</div>
          <div class="dj-kpi-v font-display-num">{result.production.total_exp_sanity.toFixed(2)}</div>
          <div class="dj-kpi-sub tabular-nums">干员 {result.production.op_exp_sanity.toFixed(1)}<span class="ef-divider-slash">/</span>武器 {result.production.wp_exp_sanity.toFixed(1)}</div>
        </div>
        <div class="dj-kpi-cell">
          <div class="dj-kpi-k"><i style:background="var(--cat-wp)"></i>干员 / 武器经验</div>
          <div class="dj-kpi-v"><span class="font-display-num">{(result.production.op_exp_daily / 10000).toFixed(2)}</span><small>万</small></div>
          <div class="dj-kpi-sub tabular-nums">武器 {(result.production.wp_exp_daily / 10000).toFixed(2)}万 / 日</div>
        </div>
        <div class="dj-kpi-cell">
          <div class="dj-kpi-k"><i style:background="var(--cat-clue)"></i>日均线索产出</div>
          <div class="dj-kpi-v"><span class="font-display-num">{result.production.clue_daily.toFixed(3)}</span><small>条</small></div>
          <div class="dj-kpi-sub tabular-nums">
            {result.clue_distribution ? `1-6 均衡 ${result.clue_distribution.balance_score_1_6.toFixed(1)}% / ${result.clue_distribution.clue7_boosted ? "含7加成" : "已避7"}` : "会客室未启用"}
          </div>
        </div>
        <div class="dj-kpi-cell">
          <div class="dj-kpi-k"><i style:background="var(--cat-grow)"></i>培养舱日均产出</div>
          <div class="dj-kpi-grow">
            {#if result.production.grow_items.length > 0}
              {#each result.production.grow_items as g (g.kind)}
                <span><strong class="font-display-num">{g.daily_units.toFixed(1)}</strong><small>{g.kind}</small></span>
              {/each}
            {:else}
              <span class="dj-muted">未启用</span>
            {/if}
          </div>
          <div class="dj-kpi-ok"><CheckCircle2 size={12} /><span>{result.verified ? "全舱稳态，无重复上岗" : "存在待核查项"}</span></div>
        </div>
      </section>
    {/if}

    <div data-tour="tabs" class="dj-tabs">
      {#each [
        { id: "schedule" as const, label: "两班排班表", icon: Table2 },
        { id: "mood" as const, label: "24h 心情曲线", icon: Activity },
        { id: "clues" as const, label: "线索分布与策略", icon: PieChart },
      ] as tab (tab.id)}
        {const Icon = $derived(tab.icon)}
        <button type="button" class={["dj-tab", dijiangSolver.activeTab === tab.id && "is-active"]} onclick={() => (dijiangSolver.activeTab = tab.id)}>
          <Icon size={14} /><span>{tab.label}</span>
        </button>
      {/each}
    </div>

    {#if !result || !result.center}
      <div class="ef-empty">{solving ? "正在求解最优两班制排班..." : "点击右上角「生成排班」开始计算。"}</div>
    {:else if dijiangSolver.activeTab === "schedule"}
      <ScheduleBoard
        center={result.center}
        rooms={result.rooms}
        {baseline}
        locks={config.locks}
        {ownedNames}
        onToggleOperatorLock={toggleOpLock}
        onToggleHourLock={toggleHourLock}
        onChangeHour={handleChangeHour}
        onSwapOperator={handleSwapOperator}
        onInspectRoomCurve={(rk) => { selectedCurveRoom = rk; dijiangSolver.activeTab = "mood"; }}
      />
    {:else if dijiangSolver.activeTab === "mood"}
      <MoodTimelineView
        center={result.center}
        rooms={result.rooms}
        selectedRoomKey={selectedCurveRoom}
        onSelectRoomKey={(k) => (selectedCurveRoom = k)}
      />
    {:else}
      <ClueDistributionPanel
        distribution={result.clue_distribution}
        policy={config.cluePolicy}
        onChangePolicy={(next) => {
          const nextCfg = { ...$state.snapshot(config) as WorkspaceConfig, cluePolicy: next };
          account.setConfig(nextCfg);
          dijiangSolver.runSolve(nextCfg);
        }}
      />
    {/if}
  </div>
</div>

<RosterDrawer
  bind:open={rosterOpen}
  operators={config.operators}
  onChangeOperators={(ops) => account.updateSolverOperators(ops)}
  onTriggerImport={() => {
    const inp = document.querySelector("input[type=file][accept*=\"json\"]") as HTMLInputElement | null;
    inp?.click();
  }}
/>

<style>
  .dj-layout { display: grid; grid-template-columns: 1fr; gap: 1rem; align-items: start; }
  @media (min-width: 1024px) { .dj-layout { grid-template-columns: 280px minmax(0, 1fr); gap: 1.25rem; } }
  .dj-sidebar { display: none; overflow: hidden; }
  @media (min-width: 1024px) { .dj-sidebar { display: block; } }
  .dj-main { display: flex; flex-direction: column; gap: 0.875rem; min-width: 0; }
  .dj-cfg { display: flex; flex-direction: column; }
  .dj-cfg-sec { display: flex; flex-direction: column; gap: 0.55rem; padding: 0.875rem; border-bottom: 1px solid var(--border-subtle); font-size: 0.75rem; }
  .dj-cfg-sec:last-child { border-bottom: 0; }
  .dj-cfg-row { display: flex; align-items: center; justify-content: space-between; gap: 0.5rem; }
  .dj-av-strip { display: flex; align-items: center; gap: 0.25rem; }
  .dj-roster-link { font-size: 0.6875rem; color: var(--auto); font-weight: 500; }
  .dj-roster-link:hover { text-decoration: underline; }
  .dj-lv-row { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.35rem 0.4rem; }
  .dj-lv-row > span { white-space: nowrap; flex-shrink: 0; }
  .dj-lv-pair { display: flex; gap: 0.25rem; }
  .dj-lv-group { display: inline-flex; padding: 2px; border-radius: 4px; border: 1px solid var(--border); background: var(--surface-subtle); }
  .dj-lv-btn { min-width: 1.55rem; padding: 0.15rem 0.25rem; border: 0; border-radius: 2px; background: transparent; color: var(--ink-muted); font-size: 0.6875rem; font-weight: 600; }
  .dj-lv-btn.is-active { background: var(--ink); color: var(--surface); }
  .dj-lv-btn:disabled { opacity: 0.3; cursor: not-allowed; }
  .dj-mfg-row { display: grid; grid-template-columns: 1fr 1fr; gap: 0.35rem; }
  .dj-mfg-row :global(.seg-root) { min-width: 0; overflow: hidden; }
  .dj-mfg-row :global(.seg-root .seg-item) { min-width: 0; padding: 0 0.25rem; font-size: 0.6875rem; }
  .dj-grow-grid { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 0.35rem; }
  .dj-grow-box { display: flex; flex-direction: column; gap: 2px; font-size: 0.65rem; color: var(--ink-muted); }
  .dj-grow-in { width: 100%; text-align: right; font-weight: 600; }
  .dj-prio-list { display: flex; flex-direction: column; gap: 0.2rem; }
  .dj-prio-row { display: flex; align-items: center; justify-content: space-between; padding: 0.2rem 0.45rem; border-radius: 4px; background: var(--surface-subtle); font-size: 0.72rem; }
  .dj-prio-lbl { display: inline-flex; align-items: center; gap: 0.35rem; }
  .dj-prio-lbl i { width: 7px; height: 7px; border-radius: 999px; display: inline-block; }
  .dj-prio-btns { display: inline-flex; gap: 2px; }
  .dj-adv-toggle { display: flex; align-items: center; justify-content: space-between; padding: 0.35rem 0; border: 0; background: transparent; color: var(--ink-muted); font-size: 0.72rem; font-weight: 600; }
  .dj-adv-body { display: flex; flex-direction: column; gap: 0.4rem; }
  .dj-lock-banner { display: flex; align-items: center; justify-content: space-between; padding: 0.45rem 0.625rem; border-radius: 4px; border: 1px solid color-mix(in srgb, var(--accent) 40%, transparent); background: var(--accent-bg); font-size: 0.72rem; }
  .dj-lock-banner span { display: inline-flex; align-items: center; gap: 0.3rem; font-weight: 500; }
  .dj-clear-locks { border: 0; background: transparent; color: var(--danger); font-size: 0.7rem; font-weight: 600; }
  .dj-topbar { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.5rem; padding: 0.625rem 0.9rem; }
  .dj-topbar-left, .dj-topbar-right { display: flex; flex-wrap: wrap; align-items: center; gap: 0.45rem; }
  .dj-topbar-left h1 { margin: 0; font-size: 0.875rem; font-weight: 700; }
  .dj-mob-cfg { display: inline-flex; }
  @media (min-width: 1024px) { .dj-mob-cfg { display: none; } }
  .hide-sm { display: none; }
  @media (min-width: 640px) { .hide-sm { display: inline-flex; } }
  .dj-kpi { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); overflow: hidden; }
  @media (min-width: 640px) { .dj-kpi { grid-template-columns: repeat(4, minmax(0, 1fr)); } }
  .dj-kpi-cell { padding: 0.75rem 0.9rem; border-right: 1px solid var(--border-subtle); border-bottom: 1px solid var(--border-subtle); }
  @media (min-width: 640px) { .dj-kpi-cell { padding: 0.95rem 1.2rem; border-bottom: 0; } .dj-kpi-cell:last-child { border-right: 0; } }
  .dj-kpi-k { display: flex; align-items: center; gap: 0.35rem; font-size: 0.6875rem; font-weight: 500; color: var(--ink-muted); }
  .dj-kpi-k i { width: 6px; height: 6px; border-radius: 999px; display: inline-block; }
  .dj-kpi-v { display: flex; align-items: baseline; gap: 0.25rem; margin-top: 0.4rem; font-size: 1.65rem; font-weight: 600; line-height: 1; color: var(--ink); }
  .dj-kpi-v small { font-size: 0.75rem; color: var(--ink-secondary); }
  .dj-kpi-sub { margin-top: 0.35rem; font-size: 0.6875rem; color: var(--ink-muted); }
  .dj-kpi-grow { display: flex; flex-wrap: wrap; gap: 0.25rem 0.5rem; margin-top: 0.4rem; }
  .dj-kpi-grow strong { font-size: 1.45rem; font-weight: 600; }
  .dj-kpi-grow small { margin-left: 2px; font-size: 0.72rem; color: var(--ink-secondary); }
  .dj-kpi-ok { display: flex; align-items: center; gap: 0.25rem; margin-top: 0.35rem; font-size: 0.6875rem; color: var(--ok); }
  .dj-muted { font-size: 0.6875rem; color: var(--ink-muted); }
  .dj-tabs { display: flex; flex-wrap: wrap; gap: 0.25rem; border-bottom: 1px solid var(--border); }
  .dj-tab {
    display: inline-flex; align-items: center; gap: 0.35rem; padding: 0.5rem 0.875rem;
    border: 0; border-bottom: 2px solid transparent; background: transparent;
    color: var(--ink-muted); font-size: 0.75rem; font-weight: 600;
  }
  .dj-tab:hover { color: var(--ink); }
  .dj-tab.is-active { color: var(--ink); border-bottom-color: var(--accent-bright); }
</style>
