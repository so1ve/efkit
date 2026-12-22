<script lang="ts">
  import {
    getCombatOperator,
    RESOLVED_ROLE_LABELS,
    type OperatorMasteryPriorityReport,
    type SkillMasteryEntryReport,
    type SlotLoadoutState,
    type TierSolutionReport,
  } from "#lib/combat";
  import { formatSkillLevel } from "#lib/planner-data";
  import { OperatorAvatar } from "#ui/index";
  import type { ChangeSlotFn } from "./types";

  let {
    effectiveSquad,
    solution,
    activeSlotIdx,
    onSelectFocusSlot,
    onChangeSlot,
  }: {
    effectiveSquad: readonly SlotLoadoutState[];
    solution: TierSolutionReport;
    activeSlotIdx: number;
    onSelectFocusSlot: (slotIdx: number) => void;
    onChangeSlot: ChangeSlotFn;
  } = $props();

  const masteryList = $derived(solution.masteryBySlot ?? []);
  const focusSlot = $derived(effectiveSquad[activeSlotIdx] ?? effectiveSquad[0]);
  const focusReport = $derived(
    masteryList.find((m) => m.slot === activeSlotIdx) ?? masteryList[0]
  );
  const focusOp = $derived(
    focusSlot ? getCombatOperator(focusSlot.operatorId || focusSlot.operatorName) : undefined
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
    Math.max(4, ...sortedFocusSkills.map((s) => s.teamDpsGainPct))
  );

  function getTiers(report: OperatorMasteryPriorityReport): SkillMasteryEntryReport[][] {
    const out: SkillMasteryEntryReport[][] = [];
    for (const t of [1, 2, 3]) {
      const group = report.skills.filter((s) => s.priorityTier === t);
      if (group.length > 0) out.push(group);
    }
    return out;
  }

  function upgradeSkillToM3(sk: SkillMasteryEntryReport) {
    if (!focusSlot) return;
    const next: [number, number, number, number] = [...focusSlot.skillLevels];
    next[sk.skillIndex] = 12;
    onChangeSlot(
      activeSlotIdx,
      { ...focusSlot, skillLevels: next },
      `将「${focusSlot.operatorName}」${sk.slotLabel}升至专三`
    );
  }
</script>

<div class="mps-root">
  <!-- Part A: Squad-Wide Priority Overview (Mobile) -->
  <div class="mps-mobile tabular-nums">
    {#each effectiveSquad as slot, idx (`m-mst-${idx}-${slot.operatorName}`)}
      {#if slot.operatorName}
        {const rep = $derived(masteryList.find((m) => m.slot === idx))}
        {const rl = $derived(solution.resolvedRoles.find((r) => r.slot === idx))}
        {#if rep}
          {const skipped = $derived(rep.skills.filter((s) => s.priorityTier === 0))}
          {const tiers = $derived(getTiers(rep))}
          <button
            type="button"
            class={["mps-mcard", idx === activeSlotIdx && "is-cur"]}
            onclick={() => onSelectFocusSlot(idx)}
          >
            <div class="mps-mtop">
              <div class="mps-op-id">
                <OperatorAvatar name={slot.operatorName} size="xs" />
                <strong>{slot.operatorName}</strong>
                <span class="mps-role-chip">
                  {rl?.badge ?? RESOLVED_ROLE_LABELS[rl?.resolved ?? "sub_core"]}
                </span>
              </div>
              <span class="mps-gain font-display-num">+{rep.fullM3TeamGainPct.toFixed(1)}%</span>
            </div>

            <div class="mps-chain">
              {#if tiers.length === 0}
                <span class="mps-muted">{rep.expression}</span>
              {:else}
                {#each tiers as group, gIdx (gIdx)}
                  {#if gIdx > 0}
                    <span aria-label="高于" class="mps-gt font-display-num">&gt;</span>
                  {/if}
                  {#each group as entry, eIdx (entry.slotKey)}
                    {const op = $derived(getCombatOperator(rep.operatorId || rep.operatorName))}
                    {const iconSrc = $derived(op?.skills[entry.slotKey]?.icon ?? "")}
                    {#if eIdx > 0}
                      <span aria-label="同优先级" title="同优先级，无严格先后顺序" class="mps-eq font-display-num">=</span>
                    {/if}
                    <span
                      title={`${entry.slotLabel} (${entry.skillName}): 全队 +${entry.teamDpsGainPct.toFixed(1)}% / ${entry.highlightNote}`}
                      class={["mps-pill", gIdx === 0 && "is-top"]}
                    >
                      <span class={["mps-ring", `slot-${entry.slotKey}`]}>
                        {#if iconSrc}
                          <img src={iconSrc} alt="" loading="lazy" draggable="false" />
                        {/if}
                      </span>
                      <span>{entry.slotLabel}</span>
                    </span>
                  {/each}
                {/each}
              {/if}
            </div>

            {#if skipped.length > 0}
              <div class="mps-skip">可缓: {skipped.map((s) => s.slotLabel).join(" / ")}</div>
            {/if}
          </button>
        {/if}
      {/if}
    {/each}
  </div>

  <!-- Part A: Squad-Wide Priority Overview (Desktop) -->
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
        {#each effectiveSquad as slot, idx (`mst-row-${idx}-${slot.operatorName}`)}
          {#if slot.operatorName}
            {const rep = $derived(masteryList.find((m) => m.slot === idx))}
            {const rl = $derived(solution.resolvedRoles.find((r) => r.slot === idx))}
            {#if rep}
              {const skipped = $derived(rep.skills.filter((s) => s.priorityTier === 0))}
              {const tiers = $derived(getTiers(rep))}
              <tr
                class={["mps-row", idx === activeSlotIdx && "is-cur"]}
                onclick={() => onSelectFocusSlot(idx)}
              >
                <td class="nowrap">
                  <div class="mps-op-id">
                    <OperatorAvatar name={slot.operatorName} size="xs" />
                    <strong>{slot.operatorName}</strong>
                    <span class="mps-role-chip">
                      {rl?.badge ?? RESOLVED_ROLE_LABELS[rl?.resolved ?? "sub_core"]}
                    </span>
                  </div>
                </td>
                <td>
                  <div class="mps-chain">
                    {#if tiers.length === 0}
                      <span class="mps-muted">{rep.expression}</span>
                    {:else}
                      {#each tiers as group, gIdx (gIdx)}
                        {#if gIdx > 0}
                          <span aria-label="高于" class="mps-gt font-display-num">&gt;</span>
                        {/if}
                        {#each group as entry, eIdx (entry.slotKey)}
                          {const op = $derived(getCombatOperator(rep.operatorId || rep.operatorName))}
                          {const iconSrc = $derived(op?.skills[entry.slotKey]?.icon ?? "")}
                          {#if eIdx > 0}
                            <span aria-label="同优先级" title="同优先级，无严格先后顺序" class="mps-eq font-display-num">=</span>
                          {/if}
                          <span
                            title={`${entry.slotLabel} (${entry.skillName}): 全队 +${entry.teamDpsGainPct.toFixed(1)}% / ${entry.highlightNote}`}
                            class={["mps-pill", gIdx === 0 && "is-top"]}
                          >
                            <span class={["mps-ring", `slot-${entry.slotKey}`]}>
                              {#if iconSrc}
                                <img src={iconSrc} alt="" loading="lazy" draggable="false" />
                              {/if}
                            </span>
                            <span>{entry.slotLabel}</span>
                          </span>
                        {/each}
                      {/each}
                    {/if}
                  </div>
                </td>
                <td class="mps-muted-sm">
                  {skipped.length > 0 ? skipped.map((s) => s.slotLabel).join(" / ") : "四技能均有效"}
                </td>
                <td class="r mps-gain-lg font-display-num">+{rep.fullM3TeamGainPct.toFixed(1)}%</td>
              </tr>
            {/if}
          {/if}
        {/each}
      </tbody>
    </table>
  </div>

  <!-- Part B: Focused Operator 4-Skill Breakdown -->
  {#if focusReport && focusSlot}
    <div class="mps-mobile tabular-nums">
      {#each sortedFocusSkills as sk (`m-sk-${sk.slotKey}`)}
        {const iconSrc = $derived(focusOp?.skills[sk.slotKey]?.icon ?? "")}
        {const curLv = $derived(focusSlot.skillLevels[sk.skillIndex] ?? 12)}
        {const barWidth = $derived(sk.teamDpsGainPct > 0.02 ? Math.max(5, Math.min(100, (sk.teamDpsGainPct / maxSkillGain) * 100)) : 0)}
        {const usageText = $derived(sk.casts === 0 ? "未施放" : sk.slotKey === "attack" ? `${sk.casts} 套` : `${sk.casts} 次`)}
        <div class="mps-sk-mcard">
          <div class="mps-mtop">
            <div class="mps-op-id">
              <span class={["mps-ring mps-ring--lg", `slot-${sk.slotKey}`]}>
                {#if iconSrc}
                  <img src={iconSrc} alt="" loading="lazy" draggable="false" />
                {/if}
              </span>
              <div>
                <strong>{sk.skillName}</strong>
                <span class="mps-sk-meta">{sk.slotLabel} / {usageText}</span>
              </div>
            </div>
            {#if curLv >= 12}
              <span class="mps-m3">专三</span>
            {:else}
              <button type="button" class="mps-up-btn" onclick={() => upgradeSkillToM3(sk)}>
                {formatSkillLevel(curLv)} -&gt; 专三
              </button>
            {/if}
          </div>
          {#if sk.highlightNote}
            <div class="mps-sk-note">{sk.tierLabel}: {sk.highlightNote}</div>
          {/if}
          <div class="mps-bar-row">
            <div class="mps-track">
              {#if barWidth > 0}
                <div
                  class={["mps-fill", sk.priorityTier === 1 && "is-top"]}
                  style={`width:${barWidth}%;`}
                ></div>
              {/if}
            </div>
            <span class="mps-bar-val font-display-num">
              全队 {sk.teamDpsGainPct > 0.02 ? `+${sk.teamDpsGainPct.toFixed(1)}%` : "0.0%"}
            </span>
          </div>
        </div>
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
            {const iconSrc = $derived(focusOp?.skills[sk.slotKey]?.icon ?? "")}
            {const curLv = $derived(focusSlot.skillLevels[sk.skillIndex] ?? 12)}
            {const barWidth = $derived(sk.teamDpsGainPct > 0.02 ? Math.max(5, Math.min(100, (sk.teamDpsGainPct / maxSkillGain) * 100)) : 0)}
            {const usageText = $derived(sk.casts === 0 ? "未施放" : sk.slotKey === "attack" ? `${sk.casts} 套` : `${sk.casts} 次`)}
            <tr>
              <td>
                <div class="mps-op-id">
                  <span class={["mps-ring mps-ring--lg", `slot-${sk.slotKey}`]}>
                    {#if iconSrc}
                      <img src={iconSrc} alt="" loading="lazy" draggable="false" />
                    {/if}
                  </span>
                  <div>
                    <strong>{sk.skillName}</strong>
                    <span class="mps-sk-meta">{sk.slotLabel}</span>
                  </div>
                </div>
              </td>
              <td class="nowrap">
                <span class={["mps-tier", `t-${sk.priorityTier}`]}>{sk.tierLabel}</span>
              </td>
              <td class="r mps-sec">{usageText}</td>
              <td class="mps-sk-note-d">{sk.highlightNote}</td>
              <td class="r mps-semi">{sk.personalGainPct > 0.04 ? `+${sk.personalGainPct.toFixed(1)}%` : "—"}</td>
              <td>
                <div class="mps-bar-row">
                  <div class="mps-track">
                    {#if barWidth > 0}
                      <div
                        class={["mps-fill", sk.priorityTier === 1 && "is-top"]}
                        style={`width:${barWidth}%;`}
                      ></div>
                    {/if}
                  </div>
                  <span class="mps-bar-val-d font-display-num">
                    {sk.teamDpsGainPct > 0.02 ? `+${sk.teamDpsGainPct.toFixed(1)}%` : "0.0%"}
                  </span>
                </div>
              </td>
              <td class="r nowrap">
                {#if curLv >= 12}
                  <span class="mps-m3">专三</span>
                {:else}
                  <button type="button" class="mps-desk-btn" onclick={() => upgradeSkillToM3(sk)}>
                    <span>{formatSkillLevel(curLv)}</span>
                    <span class="mps-muted">-&gt;</span>
                    <span>专三</span>
                  </button>
                {/if}
              </td>
            </tr>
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
  @media (min-width: 768px) {
    .mps-mobile { display: none; }
    .mps-desktop { display: block; }
  }
  .mps-mcard {
    width: 100%;
    border-radius: 4px;
    border: 1px solid var(--border-subtle);
    background: color-mix(in srgb, var(--surface-subtle) 35%, transparent);
    padding: 0.625rem;
    text-align: left;
    font-size: 0.75rem;
    color: var(--ink);
  }
  .mps-mcard.is-cur { border-color: var(--accent); background: color-mix(in srgb, var(--accent-bg) 45%, transparent); }
  .mps-sk-mcard {
    border-radius: 4px;
    border: 1px solid var(--border-subtle);
    background: color-mix(in srgb, var(--surface-subtle) 30%, transparent);
    padding: 0.625rem;
  }
  .mps-mtop { display: flex; align-items: center; justify-content: space-between; gap: 0.5rem; }
  .mps-op-id { display: flex; align-items: center; gap: 0.5rem; min-width: 0; }
  .mps-role-chip {
    border-radius: 4px;
    background: var(--surface-subtle);
    padding: 0.0625rem 0.375rem;
    font-size: 0.625rem;
    color: var(--ink-muted);
  }
  .mps-gain { font-size: 0.75rem; font-weight: 700; color: var(--ok); }
  .mps-gain-lg { font-size: 0.875rem; font-weight: 700; color: var(--ok); }
  .mps-chain { margin-top: 0.375rem; display: flex; flex-wrap: wrap; align-items: center; gap: 0.25rem; }
  .mps-desktop .mps-chain { margin-top: 0; }
  .mps-gt { padding: 0 0.125rem; font-size: 0.75rem; font-weight: 700; color: var(--ink-muted); }
  .mps-eq { padding: 0 0.125rem; font-size: 0.75rem; font-weight: 700; color: var(--ink-secondary); }
  .mps-pill {
    display: inline-flex;
    align-items: center;
    gap: 0.25rem;
    border-radius: 4px;
    border: 1px solid var(--border);
    background: var(--surface);
    padding: 0.125rem 0.375rem;
    font-size: 0.75rem;
    font-weight: 600;
    color: var(--ink);
  }
  .mps-pill.is-top {
    border-color: var(--accent);
    background: var(--accent-bg);
    font-weight: 700;
  }
  .mps-ring {
    display: inline-flex;
    height: 1.125rem;
    width: 1.125rem;
    flex-shrink: 0;
    align-items: center;
    justify-content: center;
    border-radius: 999px;
    border: 1px solid #64748b;
    background: #1e242c;
  }
  .mps-ring--lg { height: 1.5rem; width: 1.5rem; border-width: 2px; }
  .mps-ring.slot-battle { border-color: #4d7bb0; background: #1c232d; }
  .mps-ring.slot-combo { border-color: #34d399; background: #182428; }
  .mps-ring.slot-ultimate { border-color: #f2ca27; background: #1e2129; }
  .mps-ring img { height: 0.625rem; width: 0.625rem; object-fit: contain; }
  .mps-ring--lg img { height: 0.875rem; width: 0.875rem; }
  .mps-skip { margin-top: 0.25rem; font-size: 0.6875rem; color: var(--ink-muted); }
  .mps-muted { color: var(--ink-muted); }
  .mps-muted-sm { font-size: 0.6875rem; color: var(--ink-muted); }
  .mps-sk-meta { margin-left: 0.375rem; font-size: 0.6875rem; color: var(--ink-muted); }
  .mps-sk-note { margin-top: 0.25rem; font-size: 0.6875rem; color: var(--ink-secondary); }
  .mps-sk-note-d { font-size: 0.6875rem; color: var(--ink-secondary); }
  .mps-m3 { font-size: 0.75rem; font-weight: 600; color: var(--ink); }
  .mps-up-btn {
    display: inline-flex;
    height: 1.75rem;
    align-items: center;
    gap: 0.25rem;
    border-radius: 4px;
    border: 1px solid var(--border);
    background: var(--surface);
    padding: 0 0.5rem;
    font-size: 0.6875rem;
    font-weight: 600;
    color: var(--ink);
  }
  .mps-desk-btn {
    display: inline-flex;
    height: 1.5rem;
    align-items: center;
    gap: 0.25rem;
    border-radius: 4px;
    border: 1px solid var(--border);
    background: var(--surface);
    padding: 0 0.5rem;
    font-size: 0.6875rem;
    font-weight: 600;
    color: var(--ink);
  }
  .mps-desk-btn:hover { border-color: var(--accent); background: var(--accent-bg); }
  .mps-bar-row { margin-top: 0.375rem; display: flex; align-items: center; gap: 0.5rem; }
  .mps-desktop .mps-bar-row { margin-top: 0; }
  .mps-track {
    height: 0.5rem;
    flex: 1;
    overflow: hidden;
    border-radius: 999px;
    background: var(--surface-subtle);
  }
  .mps-fill { height: 100%; border-radius: 999px; background: var(--cat-op); }
  .mps-fill.is-top { background: var(--accent-bright); }
  .mps-bar-val { font-size: 0.75rem; font-weight: 700; color: var(--ink); white-space: nowrap; }
  .mps-bar-val-d { width: 2.75rem; text-align: right; font-size: 0.75rem; font-weight: 700; color: var(--ink); }
  .mps-tier {
    display: inline-flex;
    align-items: center;
    border-radius: 4px;
    border: 1px solid var(--border-subtle);
    background: color-mix(in srgb, var(--surface-subtle) 60%, transparent);
    padding: 0.125rem 0.375rem;
    font-size: 0.6875rem;
    color: var(--ink-muted);
  }
  .mps-tier.t-1 { border-color: var(--accent); background: var(--accent-bg); font-weight: 700; color: var(--ink); }
  .mps-tier.t-2 { border-color: var(--auto-border); background: var(--auto-bg); font-weight: 600; color: var(--auto); }
  .mps-tier.t-3 { border-color: var(--border); background: var(--surface-subtle); font-weight: 500; color: var(--ink-secondary); }
  .mps-table { width: 100%; min-width: 660px; border-collapse: collapse; font-size: 0.75rem; }
  .mps-table--wide { min-width: 680px; }
  .mps-table thead tr {
    border-bottom: 1px solid var(--border);
    background: color-mix(in srgb, var(--surface-subtle) 75%, transparent);
    text-align: left;
    font-size: 0.6875rem;
    font-weight: 600;
    color: var(--ink-muted);
  }
  .mps-table th, .mps-table td { padding: 0.5rem; }
  .mps-table tbody tr { border-bottom: 1px solid var(--border-subtle); }
  .mps-table tbody tr:last-child { border-bottom: 0; }
  .mps-table tbody tr:hover { background: color-mix(in srgb, var(--surface-subtle) 45%, transparent); }
  .mps-row { cursor: pointer; }
  .mps-row.is-cur { background: color-mix(in srgb, var(--accent-bg) 45%, transparent); }
  .mps-col-bar { width: 10rem; }
  .r { text-align: right; }
  .nowrap { white-space: nowrap; }
  .mps-sec { color: var(--ink-secondary); }
  .mps-semi { font-weight: 600; color: var(--ink); }
</style>
