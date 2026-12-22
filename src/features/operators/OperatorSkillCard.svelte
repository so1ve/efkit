<script lang="ts">
  import { ChevronDown, ChevronUp, Zap } from "@lucide/svelte";
  import {
    formatSpBars,
    resolveInterpolatedTriggerHint,
    stripTriggerSentenceFromDesc,
    type CombatCatalogOperator,
    type CombatSkillEntry,
  } from "#lib/combat";
  import { formatSkillLevel } from "#lib/planner-data";

  let {
    op,
    slotKey,
    slotLabel,
    ringColor,
    ringBg,
    skill,
    skillLevel,
    defaultTriggerRule,
  }: {
    op: CombatCatalogOperator;
    slotKey: "attack" | "battle" | "combo" | "ultimate";
    slotLabel: string;
    ringColor: string;
    ringBg: string;
    skill: CombatSkillEntry;
    skillLevel: number;
    defaultTriggerRule: string;
  } = $props();

  let formIdx = $state(0);
  let showCompareTable = $state(false);

  function splitParagraphs(text: string): string[] {
    return text.split(/\r?\n/).map((line) => line.trim()).filter(Boolean);
  }

  const dualForms = $derived(skill.dualForms ?? []);
  const activeDual = $derived(
    dualForms.length > 0 ? dualForms[Math.min(formIdx, dualForms.length - 1)] : null
  );
  const activeRawDesc = $derived(activeDual?.desc ?? skill.desc);
  const activeTriggerRule = $derived.by(() => {
    if (slotKey !== "combo") return null;
    if (activeDual) {
      const firstLine = splitParagraphs(activeDual.desc)[0] ?? "";
      if (firstLine.includes("发动")) return firstLine;
    }
    return resolveInterpolatedTriggerHint(op, defaultTriggerRule);
  });
  const effectParagraphs = $derived(
    splitParagraphs(
      activeTriggerRule ? stripTriggerSentenceFromDesc(activeRawDesc, activeTriggerRule) : activeRawDesc
    )
  );

  const rows = $derived.by(() => {
    const out: Array<{
      id: string; label: string; current: string; lv1: string; lv9: string; lv12: string; hasScaling: boolean;
    }> = [];
    const lvIdx = Math.max(0, Math.min(11, skillLevel - 1));
    for (const sub of skill.subSkills) {
      for (const row of sub.subDescs ?? []) {
        const vals = row.values ?? [];
        if (vals.length === 0) continue;
        const lv1 = vals[0] ?? "";
        const lv9 = vals.length >= 9 ? (vals[8] ?? lv1) : lv1;
        const lv12 = vals[vals.length - 1] ?? lv1;
        const current = vals.length === 1 ? lv1 : (vals[lvIdx] ?? lv12);
        out.push({
          id: `${sub.id}-${row.label}`,
          label: row.label,
          current,
          lv1,
          lv9,
          lv12,
          hasScaling: vals.length > 1 && (lv1 !== lv9 || lv9 !== lv12),
        });
      }
    }
    return out;
  });

  const visibleSummaryRows = $derived(rows.slice(0, 6));
  const hasScalingRows = $derived(rows.some((r) => r.hasScaling));
</script>

<article class="ef-panel sk-card">
  <div class="sk-head">
    <div class="sk-head-id">
      <span class="sk-ring" style:border-color={ringColor} style:background={ringBg}>
        {#if skill.icon}
          <img src={skill.icon} alt={skill.name} decoding="async" />
        {/if}
      </span>
      <div class="sk-head-meta">
        <div class="sk-name-row">
          <h3 class="sk-name">{skill.name}</h3>
          <span class="ef-badge">{slotLabel}</span>
        </div>
        <div class="sk-costs tabular-nums">
          {#if skill.spCost > 0}
            <span class="ef-badge">消耗 {formatSpBars(skill.spCost)}技力</span>
          {/if}
          {#if skill.ultCost > 0}
            <span class="ef-badge ef-badge--accent">能量 {skill.ultCost}</span>
          {/if}
          {#if skill.cd > 0}
            <span class="ef-badge">冷却 {skill.cd}s</span>
          {/if}
          {#if slotKey === "attack"}
            <span class="sk-hint">主控普攻与重击</span>
          {/if}
        </div>
      </div>
    </div>

    {#if dualForms.length > 0}
      <div role="tablist" aria-label="{skill.name} 形态切换" class="sk-forms">
        {#each dualForms as df, idx (df.name)}
          <button
            type="button"
            role="tab"
            aria-selected={idx === formIdx}
            class={["sk-form-btn", idx === formIdx && "is-active"]}
            onclick={() => (formIdx = idx)}
          >
            {df.name}
          </button>
        {/each}
      </div>
    {/if}
  </div>

  {#if activeTriggerRule}
    <div class="sk-trigger">
      <span class="sk-trigger-badge"><Zap size={10} /><span>触发条件</span></span>
      <p>{activeTriggerRule}</p>
    </div>
  {/if}

  <div class="sk-effect">
    <div class="sk-effect-label">技能效果</div>
    {#each effectParagraphs as line, i (`${slotKey}-${i}`)}
      <p>{line}</p>
    {/each}
  </div>

  {#if rows.length > 0}
    <div class="sk-nums">
      <div class="sk-nums-head">
        <span>当前数值（{formatSkillLevel(skillLevel)}）</span>
        {#if hasScalingRows || rows.length > visibleSummaryRows.length}
          <button type="button" class="ef-btn ef-btn--xs" onclick={() => (showCompareTable = !showCompareTable)}>
            <span>{showCompareTable ? "收起倍率表" : `查看全部倍率 (${rows.length})`}</span>
            {#if showCompareTable}<ChevronUp size={12} />{:else}<ChevronDown size={12} />{/if}
          </button>
        {/if}
      </div>

      {#if showCompareTable}
        <div class="sk-table-wrap">
          <table class="sk-table tabular-nums">
            <thead>
              <tr>
                <th>项目</th>
                <th class={[skillLevel === 1 && "is-cur"]}>Lv.1</th>
                <th class={[skillLevel === 9 && "is-cur"]}>Lv.9</th>
                <th class={[skillLevel === 12 && "is-cur"]}>专三</th>
                {#if ![1, 9, 12].includes(skillLevel)}
                  <th class="is-cur">{formatSkillLevel(skillLevel)}</th>
                {/if}
              </tr>
            </thead>
            <tbody>
              {#each rows as r (r.id)}
                <tr>
                  <td class="sk-td-label">{r.label}</td>
                  <td class={[skillLevel === 1 && "is-cur"]}>{r.lv1}</td>
                  <td class={[skillLevel === 9 && "is-cur"]}>{r.lv9}</td>
                  <td class={[skillLevel === 12 && "is-cur"]}>{r.lv12}</td>
                  {#if ![1, 9, 12].includes(skillLevel)}
                    <td class="is-cur">{r.current}</td>
                  {/if}
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
      {:else}
        <div class="sk-sum-grid">
          {#each visibleSummaryRows as r (r.id)}
            <div class="sk-sum-cell tabular-nums">
              <span class="ef-trunc" title={r.label}>{r.label}</span>
              <strong class="font-display-num">{r.current}</strong>
            </div>
          {/each}
        </div>
      {/if}
    </div>
  {/if}
</article>

<style>
  .sk-card { display: flex; flex-direction: column; padding: 0.875rem; }
  .sk-head {
    display: flex; flex-wrap: wrap; align-items: flex-start; justify-content: space-between;
    gap: 0.5rem; padding-bottom: 0.625rem; border-bottom: 1px solid var(--border-subtle);
  }
  .sk-head-id { display: flex; align-items: center; gap: 0.625rem; min-width: 0; }
  .sk-ring {
    display: inline-flex; align-items: center; justify-content: center;
    width: 2.5rem; height: 2.5rem; flex-shrink: 0; border-radius: 999px; border: 2px solid;
  }
  .sk-ring img { width: 1.5rem; height: 1.5rem; object-fit: contain; }
  .sk-head-meta { min-width: 0; }
  .sk-name-row { display: flex; flex-wrap: wrap; align-items: center; gap: 0.375rem; }
  .sk-name { margin: 0; font-size: 0.875rem; font-weight: 700; color: var(--ink); }
  .sk-costs { display: flex; flex-wrap: wrap; align-items: center; gap: 0.3rem; margin-top: 0.25rem; }
  .sk-hint { font-size: 0.65rem; color: var(--ink-muted); }
  .sk-forms {
    display: inline-flex; padding: 2px; border-radius: 4px;
    border: 1px solid var(--border); background: var(--surface-subtle);
  }
  .sk-form-btn {
    padding: 0.25rem 0.5rem; border: 0; border-radius: 3px;
    background: transparent; color: var(--ink-muted); font-size: 0.6875rem; font-weight: 600;
  }
  .sk-form-btn.is-active {
    background: var(--surface); color: var(--ink);
    box-shadow: var(--shadow-xs); outline: 1px solid color-mix(in srgb, var(--border) 70%, transparent);
  }
  .sk-trigger {
    display: flex; align-items: flex-start; gap: 0.5rem; margin-top: 0.625rem;
    padding: 0.5rem 0.625rem; border-radius: 4px;
    border: 1px solid color-mix(in srgb, var(--ok) 35%, transparent);
    background: color-mix(in srgb, var(--ok-bg) 70%, transparent);
    font-size: 0.75rem;
  }
  .sk-trigger-badge {
    display: inline-flex; align-items: center; gap: 2px; flex-shrink: 0; margin-top: 1px;
    padding: 1px 6px; border-radius: 3px;
    background: var(--surface); color: var(--ok);
    border: 1px solid color-mix(in srgb, var(--ok) 30%, transparent);
    font-size: 0.625rem; font-weight: 700;
  }
  .sk-trigger p { margin: 0; line-height: 1.55; font-weight: 500; color: var(--ink); }
  .sk-effect { margin-top: 0.625rem; display: flex; flex-direction: column; gap: 0.35rem; font-size: 0.75rem; line-height: 1.55; color: var(--ink-secondary); }
  .sk-effect p { margin: 0; }
  .sk-effect-label { font-size: 0.65rem; font-weight: 600; color: var(--ink-muted); }
  .sk-nums { margin-top: 0.75rem; padding-top: 0.625rem; border-top: 1px solid var(--border-subtle); }
  .sk-nums-head { display: flex; align-items: center; justify-content: space-between; gap: 0.5rem; margin-bottom: 0.4rem; font-size: 0.6875rem; font-weight: 600; color: var(--ink-muted); }
  .sk-table-wrap { overflow-x: auto; border-radius: 4px; border: 1px solid var(--border-subtle); }
  .sk-table { width: 100%; min-width: 300px; border-collapse: collapse; font-size: 0.6875rem; }
  .sk-table thead tr { background: color-mix(in srgb, var(--surface-subtle) 75%, transparent); border-bottom: 1px solid var(--border-subtle); }
  .sk-table th { padding: 0.375rem 0.5rem; text-align: right; font-weight: 600; color: var(--ink-muted); }
  .sk-table th:first-child { text-align: left; }
  .sk-table td { padding: 0.275rem 0.5rem; text-align: right; color: var(--ink-muted); border-top: 1px solid var(--border-subtle); }
  .sk-table td.sk-td-label { text-align: left; color: var(--ink-secondary); }
  .sk-table .is-cur { color: var(--ink); font-weight: 700; font-family: var(--font-display); }
  .sk-sum-grid { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 0.375rem; }
  @media (min-width: 640px) { .sk-sum-grid { grid-template-columns: repeat(3, minmax(0, 1fr)); } }
  .sk-sum-cell {
    display: flex; align-items: center; justify-content: space-between; gap: 0.5rem;
    padding: 0.28rem 0.5rem; border-radius: 4px; border: 1px solid var(--border-subtle);
    background: color-mix(in srgb, var(--surface-subtle) 55%, transparent);
    font-size: 0.6875rem; color: var(--ink-muted);
  }
  .sk-sum-cell strong { flex-shrink: 0; font-weight: 700; color: var(--ink); }
</style>
