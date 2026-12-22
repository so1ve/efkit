<script lang="ts">
  import { clamp } from "#lib/utils/math";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import type { SkillMasteryEntryReport } from "#lib/domains/combat/api.gen";
  import type { CombatCatalogOperator } from "#lib/domains/combat/catalog";
  import { formatSkillLevel } from "#lib/domains/planner/constants";
  import { getSkillPicture } from "#lib/utils/assets/skills";
  import { EMPTY_CELL } from "#lib/utils/format";

  let {
    skill,
    operator,
    currentLevel,
    maxSkillGain,
    variant = "row",
    onUpgradeM3,
  }: {
    skill: SkillMasteryEntryReport;
    operator?: CombatCatalogOperator;
    currentLevel: number;
    maxSkillGain: number;
    variant?: "row" | "card";
    onUpgradeM3: () => void;
  } = $props();

  const iconPath = $derived.by(() => {
    if (!operator) return "";
    if (skill.slotKey === "attack" || skill.slotKey === "battle" || skill.slotKey === "combo" || skill.slotKey === "ultimate") {
      return operator.skills[skill.slotKey].icon;
    }
    return operator.skills.battle.icon;
  });
  const iconPic = $derived(getSkillPicture(iconPath));
  const barWidth = $derived(
    skill.teamDpsGainPct > 0.02
      ? clamp((skill.teamDpsGainPct / Math.max(1, maxSkillGain)) * 100, 5, 100)
      : 0,
  );
  const usageText = $derived(
    skill.casts === 0 ? "未施放" : skill.slotKey === "attack" ? `${skill.casts} 套` : `${skill.casts} 次`,
  );
</script>

{#if variant === "card"}
  <div class="msr-card">
    <div class="msr-top">
      <div class="msr-id">
        <span class={["msr-ring", `slot-${skill.slotKey}`]}>
          {#if iconPic}<EnhancedImg picture={iconPic} alt="" class="msr-ic" />{/if}
        </span>
        <div>
          <strong>{skill.skillName}</strong>
          <span class="msr-meta">{skill.slotLabel} / {usageText}</span>
        </div>
      </div>
      {#if currentLevel >= 12}
        <span class="msr-m3">专三</span>
      {:else}
        <button type="button" class="ef-btn ef-btn--xs" onclick={onUpgradeM3}>
          {formatSkillLevel(currentLevel)} -&gt; 专三
        </button>
      {/if}
    </div>
    {#if skill.highlightNote}
      <div class="msr-note">{skill.tierLabel}: {skill.highlightNote}</div>
    {/if}
    <div class="msr-bar-row">
      <div class="msr-track">
        {#if barWidth > 0}
          <div class={["msr-fill", skill.priorityTier === 1 && "is-top"]} style:width="{barWidth}%"></div>
        {/if}
      </div>
      <span class="msr-val font-display-num">
        全队 {skill.teamDpsGainPct > 0.02 ? `+${skill.teamDpsGainPct.toFixed(1)}%` : "0.0%"}
      </span>
    </div>
  </div>
{:else}
  <tr class="msr-tr">
    <td>
      <div class="msr-id">
        <span class={["msr-ring", `slot-${skill.slotKey}`]}>
          {#if iconPic}<EnhancedImg picture={iconPic} alt="" class="msr-ic" />{/if}
        </span>
        <div>
          <strong>{skill.skillName}</strong>
          <span class="msr-meta">{skill.slotLabel}</span>
        </div>
      </div>
    </td>
    <td class="nowrap">
      <span class={["msr-tier", `t-${skill.priorityTier}`]}>{skill.tierLabel}</span>
    </td>
    <td class="r msr-sec">{usageText}</td>
    <td class="msr-note-d">{skill.highlightNote || EMPTY_CELL}</td>
    <td class="r msr-semi">{skill.personalGainPct > 0.04 ? `+${skill.personalGainPct.toFixed(1)}%` : EMPTY_CELL}</td>
    <td>
      <div class="msr-bar-row is-desk">
        <div class="msr-track">
          {#if barWidth > 0}
            <div class={["msr-fill", skill.priorityTier === 1 && "is-top"]} style:width="{barWidth}%"></div>
          {/if}
        </div>
        <span class="msr-val-d font-display-num">
          {skill.teamDpsGainPct > 0.02 ? `+${skill.teamDpsGainPct.toFixed(1)}%` : "0.0%"}
        </span>
      </div>
    </td>
    <td class="r nowrap">
      {#if currentLevel >= 12}
        <span class="msr-m3">专三</span>
      {:else}
        <button type="button" class="ef-btn ef-btn--xs" onclick={onUpgradeM3}>
          <span>{formatSkillLevel(currentLevel)}</span>
          <span class="msr-muted">-&gt;</span>
          <span>专三</span>
        </button>
      {/if}
    </td>
  </tr>
{/if}

<style>
  .msr-card { border-radius: 4px; border: 1px solid var(--border-subtle); background: color-mix(in srgb, var(--surface-subtle) 30%, transparent); padding: 0.625rem; }
  .msr-top { display: flex; align-items: center; justify-content: space-between; gap: 0.5rem; }
  .msr-tr { border-bottom: 1px solid var(--border-subtle); }
  .msr-tr:last-child { border-bottom: 0; }
  .msr-tr:hover { background: color-mix(in srgb, var(--surface-subtle) 45%, transparent); }
  .msr-tr td { padding: 0.5rem; }
  .msr-id { display: flex; align-items: center; gap: 0.5rem; min-width: 0; }
  .msr-ring { display: inline-flex; height: 1.5rem; width: 1.5rem; flex-shrink: 0; align-items: center; justify-content: center; border-radius: 999px; border: 2px solid #64748b; background: #1e242c; }
  .msr-ring.slot-battle { border-color: #4d7bb0; background: #1c232d; }
  .msr-ring.slot-combo { border-color: #34d399; background: #182428; }
  .msr-ring.slot-ultimate { border-color: #f2ca27; background: #1e2129; }
  .msr-ring :global(.msr-ic) { height: 0.875rem; width: 0.875rem; object-fit: contain; pointer-events: none; }
  .msr-meta { margin-left: 0.375rem; font-size: 0.6875rem; color: var(--ink-muted); }
  .msr-note { margin-top: 0.25rem; font-size: 0.6875rem; color: var(--ink-secondary); }
  .msr-note-d { font-size: 0.6875rem; color: var(--ink-secondary); }
  .msr-m3 { font-size: 0.75rem; font-weight: 600; color: var(--ink); }
  .msr-muted { color: var(--ink-muted); }
  .msr-sec { color: var(--ink-secondary); }
  .msr-semi { font-weight: 600; color: var(--ink); }
  .msr-bar-row { margin-top: 0.375rem; display: flex; align-items: center; gap: 0.5rem; }
  .msr-bar-row.is-desk { margin-top: 0; }
  .msr-track { height: 0.5rem; flex: 1; overflow: hidden; border-radius: 999px; background: var(--surface-subtle); }
  .msr-fill { height: 100%; border-radius: 999px; background: var(--cat-op); }
  .msr-fill.is-top { background: var(--accent-bright); }
  .msr-val { font-size: 0.75rem; font-weight: 700; color: var(--ink); white-space: nowrap; }
  .msr-val-d { width: 2.75rem; text-align: right; font-size: 0.75rem; font-weight: 700; color: var(--ink); }
  .msr-tier { display: inline-flex; align-items: center; border-radius: 4px; border: 1px solid var(--border-subtle); background: color-mix(in srgb, var(--surface-subtle) 60%, transparent); padding: 0.125rem 0.375rem; font-size: 0.6875rem; color: var(--ink-muted); }
  .msr-tier.t-1 { border-color: var(--accent); background: var(--accent-bg); font-weight: 700; color: var(--ink); }
  .msr-tier.t-2 { border-color: var(--auto-border); background: var(--auto-bg); font-weight: 600; color: var(--auto); }
  .msr-tier.t-3 { border-color: var(--border); background: var(--surface-subtle); font-weight: 500; color: var(--ink-secondary); }
  .r { text-align: right; }
  .nowrap { white-space: nowrap; }
</style>
