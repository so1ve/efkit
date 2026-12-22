<script lang="ts">
  import { toast } from "svelte-sonner";
  import OperatorAvatar from "#lib/components/game/OperatorAvatar.svelte";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import type {
    OperatorMasteryPriorityReport,
    SkillMasteryEntryReport,
    TierSolutionReport,
  } from "#lib/domains/combat/api.gen";
  import {
    getCombatOperator,
    RESOLVED_ROLE_LABELS,
    type CombatCatalogOperator,
  } from "#lib/domains/combat/catalog";
  import type { ResolvedSlotLoadout } from "#lib/domains/combat/types";
  import { getSkillPicture } from "#lib/utils/assets/skills";
  import { useCombatUi } from "../context";
  import MasterySkillRow from "./MasterySkillRow.svelte";

  let {
    squad,
    solution,
    activeSlotIdx,
    onSelectSlot,
  }: {
    squad: readonly ResolvedSlotLoadout[];
    solution: TierSolutionReport;
    activeSlotIdx: number;
    onSelectSlot: (slotIdx: number) => void;
  } = $props();

  const store = useCombatUi().store;
  const masteryList = $derived(solution.masteryBySlot ?? []);
  const focusSlot = $derived(squad[activeSlotIdx] ?? squad[0]);
  const focusReport = $derived(
    masteryList.find((m) => m.slot === activeSlotIdx) ?? masteryList[0],
  );
  const focusOp = $derived(
    focusSlot ? getCombatOperator(focusSlot.operatorId || focusSlot.operatorName) : undefined,
  );

  const sortedFocusSkills = $derived.by(() => {
    if (!focusReport) return [];
    return [...focusReport.skills].sort((a, b) => {
      const ta = a.priorityTier === 0 ? 99 : a.priorityTier;
      const tb = b.priorityTier === 0 ? 99 : b.priorityTier;
      if (ta !== tb) return ta - tb;
      return b.teamDpsGainPct - a.teamDpsGainPct;
    });
  });

  const maxSkillGain = $derived(
    Math.max(4, ...sortedFocusSkills.map((s) => s.teamDpsGainPct)),
  );

  function getTiers(report: OperatorMasteryPriorityReport): SkillMasteryEntryReport[][] {
    const out: SkillMasteryEntryReport[][] = [];
    for (const t of [1, 2, 3]) {
      const group = report.skills.filter((s) => s.priorityTier === t);
      if (group.length > 0) out.push(group);
    }
    return out;
  }

  function skillIconForKey(op: CombatCatalogOperator | undefined, key: string): string {
    if (!op) return "";
    if (key === "attack" || key === "battle" || key === "combo" || key === "ultimate") {
      return op.skills[key].icon;
    }
    return op.skills.battle.icon;
  }

  function upgradeSkillToM3(sk: SkillMasteryEntryReport) {
    if (!focusSlot) return;
    const next: [number, number, number, number] = [...focusSlot.skillLevels];
    next[sk.skillIndex] = 12;
    store.updateSlot(activeSlotIdx, { skillLevels: next }, true);
    toast.success(`已将「${focusSlot.operatorName}」${sk.slotLabel}升至专三`);
  }
</script>

{#snippet priorityChain(rep: OperatorMasteryPriorityReport)}
  {const tiers = $derived(getTiers(rep))}
  {const op = $derived(getCombatOperator(rep.operatorId || rep.operatorName))}
  <div class="mps-chain">
    {#if tiers.length === 0}
      <span class="mps-muted">{rep.expression}</span>
    {:else}
      {#each tiers as group, gIdx (gIdx)}
        {#if gIdx > 0}
          <span aria-label="高于" class="mps-gt font-display-num">&gt;</span>
        {/if}
        {#each group as entry, eIdx (entry.slotKey)}
          {const iconPic = $derived(getSkillPicture(skillIconForKey(op, entry.slotKey)))}
          {#if eIdx > 0}
            <span aria-label="同优先级" title="同优先级，无严格先后顺序" class="mps-eq font-display-num">=</span>
          {/if}
          <span
            title="{entry.slotLabel} ({entry.skillName}): 全队 +{entry.teamDpsGainPct.toFixed(1)}% / {entry.highlightNote}"
            class={["mps-pill", gIdx === 0 && "is-top"]}
          >
            <span class={["mps-ring", `slot-${entry.slotKey}`]}>
              {#if iconPic}<EnhancedImg picture={iconPic} alt="" class="mps-ring-ic" />{/if}
            </span>
            <span>{entry.slotLabel}</span>
          </span>
        {/each}
      {/each}
    {/if}
  </div>
{/snippet}

<div class="mps-root">
  <div class="mps-mobile tabular-nums">
    {#each squad as slot, idx (`m-mst-${idx}-${slot.operatorName}`)}
      {const rep = $derived(masteryList.find((m) => m.slot === idx))}
      {const rl = $derived(solution.resolvedRoles.find((r) => r.slot === idx))}
      {#if rep}
        {const skipped = $derived(rep.skills.filter((s) => s.priorityTier === 0))}
        <button type="button" class={["mps-mcard", idx === activeSlotIdx && "is-cur"]} onclick={() => onSelectSlot(idx)}>
          <div class="mps-mtop">
            <div class="mps-op-id">
              <OperatorAvatar name={slot.operatorName} size="xs" />
              <strong>{slot.operatorName}</strong>
              <span class="mps-role">{rl?.badge ?? RESOLVED_ROLE_LABELS[rl?.resolved ?? "sub_core"]}</span>
            </div>
            <span class="mps-gain font-display-num">+{rep.fullM3TeamGainPct.toFixed(1)}%</span>
          </div>
          {@render priorityChain(rep)}
          {#if skipped.length > 0}
            <div class="mps-skip">可缓: {skipped.map((s) => s.slotLabel).join(" / ")}</div>
          {/if}
        </button>
      {/if}
    {/each}
  </div>

  <div class="mps-desktop mps-box">
    <table class="mps-table tabular-nums">
      <thead>
        <tr>
          <th>干员 / 定位</th>
          <th>本轴专精优先级 (= 同级并列，无严格先后)</th>
          <th>可缓 / 未施放</th>
          <th class="r">全专三总收益</th>
        </tr>
      </thead>
      <tbody>
        {#each squad as slot, idx (`mst-row-${idx}-${slot.operatorName}`)}
          {const rep = $derived(masteryList.find((m) => m.slot === idx))}
          {const rl = $derived(solution.resolvedRoles.find((r) => r.slot === idx))}
          {#if rep}
            {const skipped = $derived(rep.skills.filter((s) => s.priorityTier === 0))}
            <tr class={["mps-row", idx === activeSlotIdx && "is-cur"]} onclick={() => onSelectSlot(idx)}>
              <td class="nowrap">
                <div class="mps-op-id">
                  <OperatorAvatar name={slot.operatorName} size="xs" />
                  <strong>{slot.operatorName}</strong>
                  <span class="mps-role">{rl?.badge ?? RESOLVED_ROLE_LABELS[rl?.resolved ?? "sub_core"]}</span>
                </div>
              </td>
              <td>{@render priorityChain(rep)}</td>
              <td class="mps-muted-sm">{skipped.length > 0 ? skipped.map((s) => s.slotLabel).join(" / ") : "四技能均有效"}</td>
              <td class="r mps-gain-lg font-display-num">+{rep.fullM3TeamGainPct.toFixed(1)}%</td>
            </tr>
          {/if}
        {/each}
      </tbody>
    </table>
  </div>

  {#if focusReport && focusSlot}
    <div class="mps-mobile tabular-nums">
      {#each sortedFocusSkills as sk (`m-sk-${sk.slotKey}`)}
        <MasterySkillRow
          skill={sk}
          operator={focusOp}
          currentLevel={focusSlot.skillLevels[sk.skillIndex] ?? 12}
          {maxSkillGain}
          variant="card"
          onUpgradeM3={() => upgradeSkillToM3(sk)}
        />
      {/each}
    </div>

    <div class="mps-desktop">
      <table class="mps-table mps-table--wide tabular-nums">
        <thead>
          <tr>
            <th>{focusSlot.operatorName} 四技能专三拆解 (对比 Lv.9)</th>
            <th>优先级档位</th>
            <th class="r">本轴用量</th>
            <th>专三关键变化</th>
            <th class="r">个人伤害提升</th>
            <th class="mps-col-bar">全队秒伤提升</th>
            <th class="r">当前等级</th>
          </tr>
        </thead>
        <tbody>
          {#each sortedFocusSkills as sk (sk.slotKey)}
            <MasterySkillRow
              skill={sk}
              operator={focusOp}
              currentLevel={focusSlot.skillLevels[sk.skillIndex] ?? 12}
              {maxSkillGain}
              variant="row"
              onUpgradeM3={() => upgradeSkillToM3(sk)}
            />
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
</div>

<style>
  .mps-root { margin-top: 0.75rem; display: flex; flex-direction: column; gap: 0.75rem; }
  .mps-mobile { display: flex; flex-direction: column; gap: 0.5rem; font-size: 0.75rem; }
  .mps-desktop { display: none; overflow-x: auto; }
  .mps-box { border-radius: 4px; border: 1px solid var(--border-subtle); }
  @media (min-width: 768px) { .mps-mobile { display: none; } .mps-desktop { display: block; } }
  .mps-mcard { width: 100%; border-radius: 4px; border: 1px solid var(--border-subtle); background: color-mix(in srgb, var(--surface-subtle) 35%, transparent); padding: 0.625rem; text-align: left; font-size: 0.75rem; color: var(--ink); }
  .mps-mcard.is-cur { border-color: var(--accent); background: color-mix(in srgb, var(--accent-bg) 45%, transparent); }
  .mps-mtop { display: flex; align-items: center; justify-content: space-between; gap: 0.5rem; }
  .mps-op-id { display: flex; align-items: center; gap: 0.5rem; min-width: 0; }
  .mps-role { border-radius: 4px; background: var(--surface-subtle); padding: 0.0625rem 0.375rem; font-size: 0.625rem; color: var(--ink-muted); }
  .mps-gain { font-size: 0.75rem; font-weight: 700; color: var(--ok); }
  .mps-gain-lg { font-size: 0.875rem; font-weight: 700; color: var(--ok); }
  .mps-chain { margin-top: 0.375rem; display: flex; flex-wrap: wrap; align-items: center; gap: 0.25rem; }
  .mps-desktop .mps-chain { margin-top: 0; }
  .mps-gt { padding: 0 0.125rem; font-size: 0.75rem; font-weight: 700; color: var(--ink-muted); }
  .mps-eq { padding: 0 0.125rem; font-size: 0.75rem; font-weight: 700; color: var(--ink-secondary); }
  .mps-pill { display: inline-flex; align-items: center; gap: 0.25rem; border-radius: 4px; border: 1px solid var(--border); background: var(--surface); padding: 0.125rem 0.375rem; font-size: 0.75rem; font-weight: 600; color: var(--ink); }
  .mps-pill.is-top { border-color: var(--accent); background: var(--accent-bg); font-weight: 700; }
  .mps-ring { display: inline-flex; height: 1.125rem; width: 1.125rem; flex-shrink: 0; align-items: center; justify-content: center; border-radius: 999px; border: 1px solid #64748b; background: #1e242c; }
  .mps-ring.slot-battle { border-color: #4d7bb0; background: #1c232d; }
  .mps-ring.slot-combo { border-color: #34d399; background: #182428; }
  .mps-ring.slot-ultimate { border-color: #f2ca27; background: #1e2129; }
  .mps-ring :global(.mps-ring-ic) { height: 0.625rem; width: 0.625rem; object-fit: contain; pointer-events: none; }
  .mps-skip { margin-top: 0.25rem; font-size: 0.6875rem; color: var(--ink-muted); }
  .mps-muted { color: var(--ink-muted); }
  .mps-muted-sm { font-size: 0.6875rem; color: var(--ink-muted); }
  .mps-table { width: 100%; min-width: 660px; border-collapse: collapse; font-size: 0.75rem; }
  .mps-table--wide { min-width: 680px; }
  .mps-table thead tr { border-bottom: 1px solid var(--border); background: color-mix(in srgb, var(--surface-subtle) 75%, transparent); text-align: left; font-size: 0.6875rem; font-weight: 600; color: var(--ink-muted); }
  .mps-table th, .mps-table td { padding: 0.5rem; }
  .mps-table tbody tr { border-bottom: 1px solid var(--border-subtle); }
  .mps-table tbody tr:last-child { border-bottom: 0; }
  .mps-table tbody tr:hover { background: color-mix(in srgb, var(--surface-subtle) 45%, transparent); }
  .mps-row { cursor: pointer; }
  .mps-row.is-cur { background: color-mix(in srgb, var(--accent-bg) 45%, transparent); }
  .mps-col-bar { width: 10rem; }
  .r { text-align: right; }
  .nowrap { white-space: nowrap; }
</style>
