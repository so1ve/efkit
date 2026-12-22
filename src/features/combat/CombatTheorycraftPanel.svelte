<script lang="ts">
  import { onDestroy } from "svelte";
  import { AlertTriangle, Check, CheckCircle2, Copy } from "@lucide/svelte";
  import {
    computeCombatTablesSync,
    getCombatOperator,
    RESOLVED_ROLE_LABELS,
    type CombatPlannerState,
    type SlotLoadoutState,
    type TierSolutionReport,
  } from "#lib/combat";
  import type {
    CombatSuitDragPayload,
    CombatWeaponDragPayload,
    EfkitDragPayload,
  } from "#lib/dnd";
  import { combatWasm } from "#stores/combat-wasm.svelte";
  import {
    dragState,
    efDraggable,
    efDropZone,
    formatWan,
    OperatorAvatar,
    SegmentedControl,
  } from "#ui/index";
  import ChargeTiersSheet from "./sheets/ChargeTiersSheet.svelte";
  import MasteryPrioritySheet from "./sheets/MasteryPrioritySheet.svelte";
  import PotentialLadderSheet from "./sheets/PotentialLadderSheet.svelte";
  import SuitSpreadsheetSheet from "./sheets/SuitSpreadsheetSheet.svelte";
  import WeaponSpreadsheetSheet from "./sheets/WeaponSpreadsheetSheet.svelte";
  import type { MetricBasis } from "./sheets/types";

  type SheetSubTab =
    | "mastery"
    | "charge_tiers"
    | "weapons"
    | "suits"
    | "potentials";

  const SUB_TAB_OPTIONS: readonly { value: SheetSubTab; label: string }[] = [
    { value: "mastery", label: "专精优先级" },
    { value: "charge_tiers", label: "充能速算" },
    { value: "weapons", label: "武器拉表" },
    { value: "suits", label: "套装拉表" },
    { value: "potentials", label: "潜能阶梯" },
  ];

  const BASIS_OPTIONS: readonly { value: MetricBasis; label: string }[] = [
    { value: "personal", label: "个人伤害%" },
    { value: "team", label: "全队秒伤%" },
  ];

  let {
    combatState,
    effectiveSquad,
    solution,
    focusSlotIndex,
    onSelectFocusSlot,
    onSwapSquadSlots,
    onDropWeaponOnSlot,
    onDropSuitOnSlot,
    onChangeSlot,
  }: {
    combatState: CombatPlannerState;
    effectiveSquad: readonly SlotLoadoutState[];
    solution: TierSolutionReport;
    focusSlotIndex: number;
    onSelectFocusSlot: (slotIdx: number) => void;
    onSwapSquadSlots?: (fromIdx: number, toIdx: number) => void;
    onDropWeaponOnSlot?: (idx: number, payload: CombatWeaponDragPayload) => void;
    onDropSuitOnSlot?: (idx: number, payload: CombatSuitDragPayload) => void;
    onChangeSlot: (slotIdx: number, nextSlot: SlotLoadoutState, label: string) => void;
  } = $props();

  const activeSlotIdx = $derived(Math.max(0, Math.min(3, focusSlotIndex)));
  let subTab = $state<SheetSubTab>("mastery");
  let copiedMd = $state(false);
  let copyTimer: number | null = null;
  let hoverTabIdx = $state<number | null>(null);

  onDestroy(() => {
    if (copyTimer !== null) window.clearTimeout(copyTimer);
  });

  const focusSlot = $derived(effectiveSquad[activeSlotIdx] ?? effectiveSquad[0]);
  const focusRole = $derived(solution.resolvedRoles[activeSlotIdx]?.resolved ?? "sub_core");
  const isCarryRole = $derived(focusRole === "primary_core" || focusRole === "sub_core");

  let metricBasis = $state<MetricBasis>("personal");
  $effect(() => {
    void activeSlotIdx;
    void focusSlot?.operatorName;
    metricBasis = isCarryRole ? "personal" : "team";
  });

  $effect(() => {
    combatWasm.ensureReady();
  });

  const tablesResponse = $derived.by(() => {
    if (!combatWasm.ready) {
      return {
        ok: false,
        error: combatWasm.error ?? undefined,
        focusOperatorId: "",
        focusOperator: "",
        requiredChargeEff: 1.0,
        chargeRows: [],
        weaponRows: [],
        suitRows: [],
        potentialRows: [],
      };
    }
    return computeCombatTablesSync({
      squad: [...effectiveSquad],
      target: combatState.target,
      scenario: combatState.scenario,
      timedSeconds: combatState.timedSeconds,
      mainControlOperator: solution.mainControlOperator,
      focusSlot: activeSlotIdx,
      program: solution.program,
    });
  });

  const focusPanel = $derived(solution.panels[activeSlotIdx] ?? null);
  const focusCharge = $derived(solution.chargeBySlot[activeSlotIdx]);

  function canAcceptOnTab(p: EfkitDragPayload, idx: number): boolean {
    const slot = effectiveSquad[idx];
    if (!slot) return false;
    const op = getCombatOperator(slot.operatorId || slot.operatorName);
    if (p.channel === "combat-squad-slot") {
      return Boolean(onSwapSquadSlots) && p.fromSlotIndex !== idx;
    }
    if (p.channel === "combat-weapon") {
      return Boolean(onDropWeaponOnSlot && op && op.weaponType === p.weaponType);
    }
    if (p.channel === "combat-suit") {
      return Boolean(onDropSuitOnSlot);
    }
    return false;
  }

  function handleDropOnTab(p: EfkitDragPayload, idx: number) {
    if (p.channel === "combat-squad-slot") {
      onSwapSquadSlots?.(p.fromSlotIndex, idx);
    } else if (p.channel === "combat-weapon") {
      onDropWeaponOnSlot?.(idx, p);
    } else if (p.channel === "combat-suit") {
      onDropSuitOnSlot?.(idx, p);
    }
  }

  async function handleCopyMarkdown() {
    if (!focusSlot) return;
    const lines: string[] = [
      `## ${focusSlot.operatorName} 拉表数据 (${solution.tierLabel} / 实机秒伤 ${formatWan(solution.elapsedDps)}/s)`,
      "",
      "### 全队充能阈值",
      "| 干员 | 定位 | 大招能量 | 战技回能 | 连携回能 | 耗技转化 | 所需充能 | 当前充能 | 状态 |",
      "| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |",
    ];
    for (let i = 0; i < effectiveSquad.length; i++) {
      const ch = solution.chargeBySlot[i];
      const rl = solution.resolvedRoles[i];
      if (!ch) continue;
      lines.push(
        `| ${ch.operatorName} | ${rl?.badge ?? RESOLVED_ROLE_LABELS[rl?.resolved ?? "sub_core"]} | ${Math.round(ch.ultCost)} | +${ch.baseFromBattle.toFixed(1)} | +${ch.baseFromCombo.toFixed(1)} | +${ch.baseFromSpConvert.toFixed(1)} | ${(ch.requiredEff * 100).toFixed(1)}% | ${(ch.actualEff * 100).toFixed(1)}% | ${ch.label} |`
      );
    }
    lines.push("");
    if (solution.masteryBySlot && solution.masteryBySlot.length > 0) {
      lines.push("### 全队技能专精优先级 (= 表示同优先级)");
      lines.push("| 干员 | 专精优先级 | 全专三总提升 | 核心收益说明 |");
      lines.push("| --- | --- | ---: | --- |");
      for (const m of solution.masteryBySlot) {
        const topNotes = m.skills
          .filter((s) => s.priorityTier === 1)
          .map((s) => `${s.slotLabel}: ${s.highlightNote}`)
          .join("; ");
        lines.push(
          `| ${m.operatorName} | ${m.expression} | +${m.fullM3TeamGainPct.toFixed(1)}% | ${topNotes || "常规提升"} |`
        );
      }
      lines.push("");
    }
    lines.push(`### ${focusSlot.operatorName} 武器对比`);
    lines.push("| 武器 | 0潜全队秒伤 | 0潜相对% | 满潜全队秒伤 | 满潜相对% | 面板攻 | 充能 |");
    lines.push("| --- | ---: | ---: | ---: | ---: | ---: | ---: |");
    for (const w of tablesResponse.weaponRows) {
      const t0 = w.tiers[0];
      const t5 = w.tiers[5] ?? t0;
      if (!t0) continue;
      lines.push(
        `| ${w.weaponName} (${w.rarity}★) | ${formatWan(t0.teamElapsedDps)}/s | ${t0.relTeamPct.toFixed(1)}% | ${formatWan(t5.teamElapsedDps)}/s | ${t5.relTeamPct.toFixed(1)}% | ${Math.round(t0.panelAtk)} | ${(t0.ultChargeEff * 100).toFixed(1)}% |`
      );
    }
    try {
      await navigator.clipboard.writeText(lines.join("\n"));
      copiedMd = true;
      if (copyTimer !== null) window.clearTimeout(copyTimer);
      copyTimer = window.setTimeout(() => {
        copiedMd = false;
        copyTimer = null;
      }, 1800);
    } catch {
      // ignore clipboard errors
    }
  }
</script>

<div class="tcp-root">
  <!-- Section 1: Squad-Wide Exact Charge Threshold Ledger -->
  <section class="tcp-card">
    <div class="tcp-head">
      <h3 class="tcp-title">全队充能阈值与回能拆解</h3>
      <button type="button" class="ef-btn ef-btn--sm" onclick={handleCopyMarkdown}>
        {#if copiedMd}
          <Check size={14} class="tcp-ok" />
          <span class="tcp-ok">已复制</span>
        {:else}
          <Copy size={14} />
          <span class="tcp-sm-only">复制拉表</span>
          <span class="tcp-md-up">复制 Markdown 拉表</span>
        {/if}
      </button>
    </div>

    <!-- Mobile cards -->
    <div class="tcp-mobile tabular-nums">
      {#each effectiveSquad as slot, idx (`m-thr-${idx}-${slot.operatorName}`)}
        {#if slot.operatorName}
          {const ch = $derived(solution.chargeBySlot.find((c) => c.slot === idx))}
          {const rl = $derived(solution.resolvedRoles.find((r) => r.slot === idx))}
          {#if ch}
            <button
              type="button"
              class={["tcp-mcard", idx === activeSlotIdx && "is-cur"]}
              onclick={() => onSelectFocusSlot(idx)}
            >
              <div class="tcp-mtop">
                <div class="tcp-op-id">
                  <OperatorAvatar name={slot.operatorName} size="xs" />
                  <strong>{slot.operatorName}</strong>
                  <span class="tcp-role-chip">
                    {rl?.badge ?? RESOLVED_ROLE_LABELS[rl?.resolved ?? "sub_core"]}
                  </span>
                </div>

                <div class="tcp-mstat">
                  {#if ch.status === "no_target"}
                    <span class="tcp-muted">{ch.label} ({(ch.actualEff * 100).toFixed(1)}%)</span>
                  {:else}
                    <span class="tcp-mreq">
                      需 <strong class="font-display-num">{(ch.requiredEff * 100).toFixed(1)}%</strong>
                      / 面板 <strong class="font-display-num">{(ch.actualEff * 100).toFixed(1)}%</strong>
                    </span>
                    {#if ch.status === "deficit"}
                      <span class="tcp-badge is-danger">缺{Math.abs(ch.marginPctPoints).toFixed(1)}%</span>
                    {:else}
                      <span class={["tcp-badge", ch.status === "tight" ? "is-warn" : "is-ok"]}>
                        +{Math.max(0, ch.marginPctPoints).toFixed(1)}%
                      </span>
                    {/if}
                  {/if}
                </div>
              </div>

              <div class="tcp-mgrid">
                <span>能量 <strong>{Math.round(ch.ultCost)}</strong></span>
                <span>
                  耗技 <strong>{ch.acceptsSpConvert === false ? "—" : `+${ch.baseFromSpConvert.toFixed(1)}`}</strong>
                </span>
                <span>战技 <strong>+{ch.baseFromBattle.toFixed(1)}</strong></span>
                <span>连携 <strong>+{(ch.baseFromCombo + ch.flatEnergy).toFixed(1)}</strong></span>
              </div>
            </button>
          {/if}
        {/if}
      {/each}
    </div>

    <!-- Desktop 9-column table -->
    <div class="tcp-desktop">
      <table class="tcp-table tabular-nums">
        <thead>
          <tr>
            <th>干员 / 实际定位</th>
            <th class="r">大招能量</th>
            <th class="r">全队耗技转化</th>
            <th class="r">战技基础能</th>
            <th class="r">连携基础能</th>
            <th class="r">固定返能</th>
            <th class="r">精确充能阈值</th>
            <th class="r">当前面板充能</th>
            <th class="r">达标状态</th>
          </tr>
        </thead>
        <tbody>
          {#each effectiveSquad as slot, idx (`thr-${idx}-${slot.operatorName}`)}
            {#if slot.operatorName}
              {const ch = $derived(solution.chargeBySlot.find((c) => c.slot === idx))}
              {const rl = $derived(solution.resolvedRoles.find((r) => r.slot === idx))}
              {#if ch}
                <tr
                  class={["tcp-row", idx === activeSlotIdx && "is-cur"]}
                  onclick={() => onSelectFocusSlot(idx)}
                >
                  <td>
                    <div class="tcp-op-id">
                      <OperatorAvatar name={slot.operatorName} size="xs" />
                      <strong>{slot.operatorName}</strong>
                      <span class="tcp-role-chip">
                        {rl?.badge ?? RESOLVED_ROLE_LABELS[rl?.resolved ?? "sub_core"]}
                      </span>
                    </div>
                  </td>
                  <td class="r tcp-semi">{Math.round(ch.ultCost)}</td>
                  <td class="r tcp-sec">
                    {ch.acceptsSpConvert === false ? "不吃耗技" : `+${ch.baseFromSpConvert.toFixed(1)}`}
                  </td>
                  <td class="r tcp-sec">+{ch.baseFromBattle.toFixed(1)}</td>
                  <td class="r tcp-sec">+{ch.baseFromCombo.toFixed(1)}</td>
                  <td class="r tcp-sec">{ch.flatEnergy > 0 ? `+${ch.flatEnergy.toFixed(1)}` : "0.0"}</td>
                  <td class="r tcp-big font-display-num">
                    {ch.status === "no_target" ? "—" : `${(ch.requiredEff * 100).toFixed(1)}%`}
                  </td>
                  <td class="r tcp-big font-display-num">{(ch.actualEff * 100).toFixed(1)}%</td>
                  <td class="r">
                    {#if ch.status === "no_target"}
                      <span class="tcp-muted">{ch.label}</span>
                    {:else if ch.status === "deficit"}
                      <span class="tcp-status is-danger">
                        <AlertTriangle size={14} />
                        <span>缺 {Math.abs(ch.marginPctPoints).toFixed(1)}%</span>
                      </span>
                    {:else if ch.status === "tight"}
                      <span class="tcp-status is-warn">
                        <AlertTriangle size={14} />
                        <span>余 +{Math.max(0, ch.marginPctPoints).toFixed(1)}%</span>
                      </span>
                    {:else}
                      <span class="tcp-status is-ok">
                        <CheckCircle2 size={14} />
                        <span>余 +{Math.max(0, ch.marginPctPoints).toFixed(1)}%</span>
                      </span>
                    {/if}
                  </td>
                </tr>
              {/if}
            {/if}
          {/each}
        </tbody>
      </table>
    </div>
  </section>

  <!-- Section 2: Single-Operator Theorycraft Spreadsheets -->
  <section class="tcp-card">
    <div class="tcp-sheet-head">
      <div class="tcp-op-tabs">
        {#each effectiveSquad as slot, idx (`sheet-op-${idx}`)}
          <button
            type="button"
            class={[
              "tcp-op-tab",
              idx === activeSlotIdx && "is-active",
              hoverTabIdx === idx && "is-over",
              dragState.active !== null && canAcceptOnTab(dragState.active, idx) && hoverTabIdx !== idx && "is-accept",
            ]}
            {@attach efDraggable({
              disabled: !onSwapSquadSlots,
              payload: {
                channel: "combat-squad-slot",
                fromSlotIndex: idx,
                operatorName: slot.operatorName,
              },
              ghost: {
                kind: "pill",
                badge: "站位",
                label: slot.operatorName,
              },
            })}
            {@attach efDropZone({
              accept: (p): p is EfkitDragPayload => canAcceptOnTab(p, idx),
              onDrop: (p) => {
                hoverTabIdx = null;
                handleDropOnTab(p, idx);
              },
              onStateChange: ({ isOver }) => {
                if (isOver) hoverTabIdx = idx;
                else if (hoverTabIdx === idx) hoverTabIdx = null;
              },
            })}
            onclick={() => onSelectFocusSlot(idx)}
          >
            <span class="tcp-tab-num font-display-num">0{idx + 1}</span>
            <OperatorAvatar name={slot.operatorName} size="xs" />
            <span class="tcp-tab-name">{slot.operatorName}</span>
          </button>
        {/each}
      </div>

      <div class="tcp-sub-controls">
        <SegmentedControl
          value={subTab}
          options={SUB_TAB_OPTIONS}
          ariaLabel="切换拉表维度"
          onchange={(v) => (subTab = v)}
        />
        {#if subTab === "weapons" || subTab === "suits" || subTab === "potentials"}
          <SegmentedControl
            value={metricBasis}
            options={BASIS_OPTIONS}
            ariaLabel="拉表对比口径"
            onchange={(v) => (metricBasis = v)}
          />
        {/if}
      </div>
    </div>

    {#if subTab === "mastery"}
      <MasteryPrioritySheet
        {effectiveSquad}
        {solution}
        {activeSlotIdx}
        {onSelectFocusSlot}
        {onChangeSlot}
      />
    {:else if !combatWasm.ready && !combatWasm.error}
      <div class="tcp-state">正在加载计算引擎...</div>
    {:else if combatWasm.error || !tablesResponse.ok}
      <div class="tcp-state is-error" role="alert">
        {tablesResponse.error || combatWasm.error || "计算拉表失败"}
      </div>
    {:else if subTab === "charge_tiers" && focusSlot}
      <ChargeTiersSheet
        rows={tablesResponse.chargeRows}
        requiredChargeEff={tablesResponse.requiredChargeEff}
        {activeSlotIdx}
        {focusSlot}
        {focusPanel}
        chargeReport={focusCharge}
        {onChangeSlot}
      />
    {:else if subTab === "weapons" && focusSlot}
      <WeaponSpreadsheetSheet
        rows={tablesResponse.weaponRows}
        {metricBasis}
        {activeSlotIdx}
        {focusSlot}
        {onChangeSlot}
      />
    {:else if subTab === "suits" && focusSlot}
      <SuitSpreadsheetSheet
        rows={tablesResponse.suitRows}
        {metricBasis}
        {activeSlotIdx}
        {focusSlot}
        {onChangeSlot}
      />
    {:else if subTab === "potentials" && focusSlot}
      <PotentialLadderSheet
        rows={tablesResponse.potentialRows}
        {metricBasis}
        {activeSlotIdx}
        {focusSlot}
        {onChangeSlot}
      />
    {/if}
  </section>
</div>

<style>
  .tcp-root { display: flex; flex-direction: column; gap: 0.75rem; }
  .tcp-card {
    border-radius: 6px;
    border: 1px solid var(--border);
    background: var(--surface);
    padding: 0.625rem;
    min-width: 0;
  }
  @media (min-width: 640px) { .tcp-card { padding: 0.875rem; } }
  .tcp-head {
    margin-bottom: 0.625rem;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
  }
  .tcp-title { margin: 0; font-size: 0.875rem; font-weight: 700; color: var(--ink); }
  .tcp-sm-only { display: inline; }
  .tcp-md-up { display: none; }
  @media (min-width: 640px) {
    .tcp-sm-only { display: none; }
    .tcp-md-up { display: inline; }
  }
  .tcp-ok { color: var(--ok); }
  .tcp-mobile { display: grid; grid-template-columns: 1fr; gap: 0.5rem; font-size: 0.75rem; }
  .tcp-desktop { display: none; overflow-x: auto; }
  @media (min-width: 768px) {
    .tcp-mobile { display: none; }
    .tcp-desktop { display: block; }
  }
  .tcp-mcard {
    display: flex;
    width: 100%;
    flex-direction: column;
    gap: 0.375rem;
    border-radius: 4px;
    border: 1px solid var(--border-subtle);
    background: color-mix(in srgb, var(--surface-subtle) 40%, transparent);
    padding: 0.5rem;
    text-align: left;
    color: var(--ink);
  }
  .tcp-mcard.is-cur { border-color: var(--accent); background: color-mix(in srgb, var(--accent-bg) 35%, transparent); }
  .tcp-mtop { display: flex; align-items: center; justify-content: space-between; gap: 0.5rem; }
  .tcp-op-id { display: flex; min-width: 0; align-items: center; gap: 0.375rem; }
  .tcp-op-id strong { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .tcp-role-chip {
    flex-shrink: 0;
    border-radius: 4px;
    background: var(--surface-subtle);
    padding: 0.0625rem 0.375rem;
    font-size: 0.625rem;
    color: var(--ink-muted);
  }
  .tcp-mstat { display: inline-flex; flex-shrink: 0; align-items: center; gap: 0.375rem; text-align: right; }
  .tcp-mreq { font-size: 0.6875rem; color: var(--ink-secondary); }
  .tcp-mreq strong { color: var(--ink); font-size: 0.75rem; }
  .tcp-muted { font-size: 0.6875rem; color: var(--ink-muted); }
  .tcp-badge { border-radius: 4px; padding: 0.125rem 0.25rem; font-size: 0.625rem; font-weight: 700; }
  .tcp-badge.is-danger { background: var(--danger-bg); color: var(--danger); }
  .tcp-badge.is-warn { background: var(--warn-bg); color: var(--warn); }
  .tcp-badge.is-ok { background: var(--ok-bg); color: var(--ok); }
  .tcp-mgrid {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 0.25rem;
    border-radius: 4px;
    background: color-mix(in srgb, var(--surface) 80%, transparent);
    padding: 0.25rem 0.5rem;
    font-size: 0.656rem;
    color: var(--ink-secondary);
  }
  .tcp-mgrid strong { color: var(--ink); }
  .tcp-table { width: 100%; min-width: 740px; border-collapse: collapse; font-size: 0.75rem; }
  .tcp-table thead tr {
    border-bottom: 1px solid var(--border);
    background: color-mix(in srgb, var(--surface-subtle) 75%, transparent);
    text-align: left;
    font-size: 0.6875rem;
    font-weight: 600;
    color: var(--ink-muted);
  }
  .tcp-table th, .tcp-table td { padding: 0.5rem; }
  .tcp-table tbody tr { border-bottom: 1px solid var(--border-subtle); }
  .tcp-table tbody tr:last-child { border-bottom: 0; }
  .tcp-row { cursor: pointer; }
  .tcp-row:hover { background: color-mix(in srgb, var(--surface-subtle) 60%, transparent); }
  .tcp-row.is-cur { background: color-mix(in srgb, var(--accent-bg) 45%, transparent); }
  .r { text-align: right; }
  .tcp-semi { font-weight: 600; color: var(--ink); }
  .tcp-sec { color: var(--ink-secondary); }
  .tcp-big { font-size: 0.875rem; font-weight: 700; color: var(--ink); }
  .tcp-status {
    display: inline-flex;
    align-items: center;
    justify-content: flex-end;
    gap: 0.25rem;
    font-weight: 600;
  }
  .tcp-status.is-danger { font-weight: 700; color: var(--danger); }
  .tcp-status.is-warn { color: var(--warn); }
  .tcp-status.is-ok { color: var(--ok); }
  .tcp-sheet-head {
    display: flex;
    flex-direction: column;
    gap: 0.5rem;
    border-bottom: 1px solid var(--border-subtle);
    padding-bottom: 0.625rem;
  }
  @media (min-width: 1024px) {
    .tcp-sheet-head {
      flex-direction: row;
      flex-wrap: wrap;
      align-items: center;
      justify-content: space-between;
    }
  }
  .tcp-op-tabs {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 0.25rem;
  }
  @media (min-width: 640px) {
    .tcp-op-tabs {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      gap: 0.375rem;
    }
  }
  .tcp-op-tab {
    display: inline-flex;
    height: 2.125rem;
    min-width: 0;
    cursor: grab;
    user-select: none;
    align-items: center;
    justify-content: center;
    gap: 0.25rem;
    border-radius: 4px;
    border: 1px solid var(--border);
    background: var(--surface-subtle);
    padding: 0 0.375rem;
    font-size: 0.75rem;
    font-weight: 500;
    color: var(--ink-secondary);
  }
  .tcp-op-tab:hover { border-color: var(--border-strong); color: var(--ink); }
  .tcp-op-tab:active { cursor: grabbing; }
  .tcp-op-tab.is-active {
    border-color: var(--accent);
    background: var(--accent-bg);
    font-weight: 700;
    color: var(--ink);
  }
  .tcp-op-tab.is-accept {
    border-style: dashed;
    border-color: var(--accent);
    font-weight: 600;
    color: var(--ink);
  }
  .tcp-op-tab.is-over {
    border-color: var(--accent);
    background: var(--accent-bg);
    box-shadow: 0 0 0 2px var(--accent-bright);
    font-weight: 700;
    color: var(--ink);
  }
  .tcp-tab-num { display: none; font-size: 0.6875rem; color: var(--ink-muted); }
  .tcp-tab-name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  @media (min-width: 640px) {
    .tcp-op-tab { height: 2rem; justify-content: flex-start; gap: 0.375rem; padding: 0 0.625rem; }
    .tcp-tab-num { display: inline; }
  }
  .tcp-sub-controls { display: flex; flex-direction: column; gap: 0.375rem; }
  .tcp-sub-controls :global(.seg-root) { display: flex; width: 100%; }
  .tcp-sub-controls :global(.seg-item) { flex: 1; min-width: 0; }
  @media (min-width: 640px) {
    .tcp-sub-controls { flex-direction: row; flex-wrap: wrap; align-items: center; gap: 0.5rem; }
    .tcp-sub-controls :global(.seg-root) { display: inline-flex; width: auto; }
    .tcp-sub-controls :global(.seg-item) { flex: 0 0 auto; }
  }
  .tcp-state {
    margin-top: 0.75rem;
    padding: 1.5rem 1rem;
    border-radius: 4px;
    border: 1px dashed var(--border);
    text-align: center;
    font-size: 0.75rem;
    color: var(--ink-muted);
  }
  .tcp-state.is-error {
    border-style: solid;
    border-color: color-mix(in srgb, var(--danger) 40%, transparent);
    background: var(--danger-bg);
    color: var(--danger);
  }
</style>
