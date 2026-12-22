<script lang="ts">
  import { Building2 } from "@lucide/svelte";
  import type { AttrKey } from "#lib/domains/combat/api.gen";
  import { ATTR_LABELS } from "#lib/domains/combat/catalog";
  import {
    computeAtlasBaseStats,
    type OperatorAtlasEntry,
  } from "#lib/domains/operators/atlas";
  import type { OperatorProfileEntry } from "#lib/domains/roster/profile";
  import EnhancedImg from "#lib/components/ui/EnhancedImg.svelte";
  import SegmentedControl from "#lib/components/ui/SegmentedControl.svelte";
  import StageLevelControl from "#lib/components/game/StageLevelControl.svelte";
  import { getSkillPicture } from "#lib/utils/assets/skills";
  import { ELITE_LABELS } from "#lib/utils/format";

  let {
    entry,
    rosterEntry,
  }: {
    entry: OperatorAtlasEntry;
    rosterEntry?: OperatorProfileEntry;
  } = $props();

  let statMode = $state<"lv90" | "lv80" | "roster" | "custom">("lv90");
  let customElite = $state(4);
  let customLevel = $state(90);
  let talentTierIdx = $state<0 | 1>(1);

  const combatOp = $derived(entry.combatOp);
  const shipOp = $derived(entry.shipOp);
  const isOwned = $derived(Boolean(rosterEntry?.owned));
  const effectiveMode = $derived(statMode === "roster" && !isOwned ? "lv90" : statMode);

  const previewElite = $derived(
    effectiveMode === "roster" && rosterEntry
      ? rosterEntry.elite
      : effectiveMode === "lv80"
        ? 3
        : effectiveMode === "lv90"
          ? 4
          : customElite,
  );
  const previewLevel = $derived(
    effectiveMode === "roster" && rosterEntry
      ? rosterEntry.level
      : effectiveMode === "lv80"
        ? 80
        : effectiveMode === "lv90"
          ? 90
          : customLevel,
  );
  const baseStats = $derived(computeAtlasBaseStats(combatOp, previewLevel, previewElite));
  const attrItems = $derived([
    { key: "str" as AttrKey, val: baseStats.str },
    { key: "agi" as AttrKey, val: baseStats.agi },
    { key: "wisd" as AttrKey, val: baseStats.wisd },
    { key: "will" as AttrKey, val: baseStats.will },
  ]);
</script>

<section class="ef-panel asc-card">
  <div class="asc-head">
    <span class="asc-title">基础属性（{ELITE_LABELS[previewElite]} Lv.{previewLevel}）</span>
    <div class="asc-ctrl">
      <div class="asc-presets">
        <button type="button" class={["ef-btn ef-btn--xs", effectiveMode === "lv90" && "ef-btn--dark"]} onclick={() => (statMode = "lv90")}>精四 90</button>
        <button type="button" class={["ef-btn ef-btn--xs", effectiveMode === "lv80" && "ef-btn--dark"]} onclick={() => (statMode = "lv80")}>精三 80</button>
        <button type="button" class={["ef-btn ef-btn--xs", effectiveMode === "roster" && "ef-btn--dark"]} disabled={!isOwned} onclick={() => (statMode = "roster")}>我的名册</button>
      </div>
      <StageLevelControl
        stageLabels={ELITE_LABELS}
        stage={previewElite}
        level={previewLevel}
        showMilestones={false}
        inline
        ariaLabelPrefix="{combatOp.name} 属性预览"
        onchange={(nextElite, nextLv) => {
          statMode = "custom";
          customElite = nextElite;
          customLevel = nextLv;
        }}
      />
    </div>
  </div>

  <div class="asc-stats-grid">
    <div class="asc-stat tabular-nums">
      <div class="asc-stat-k">生命上限</div>
      <div class="asc-stat-v font-display-num">{baseStats.hp.toLocaleString()}</div>
    </div>
    <div class="asc-stat tabular-nums">
      <div class="asc-stat-k">基础攻击</div>
      <div class="asc-stat-v font-display-num">{baseStats.atk.toLocaleString()}</div>
    </div>
    {#each attrItems as item (item.key)}
      {const isMain = $derived(item.key === combatOp.mainAttr)}
      {const isSub = $derived(item.key === combatOp.subAttr)}
      <div class={["asc-stat tabular-nums", isMain && "is-main"]}>
        <div class="asc-stat-k">
          <span>{ATTR_LABELS[item.key]}</span>
          {#if isMain || isSub}<span class="asc-role">{isMain ? "主" : "副"}</span>{/if}
        </div>
        <div class="asc-stat-v font-display-num">{item.val}</div>
      </div>
    {/each}
  </div>
</section>

<div class="asc-two-col">
  <section class="ef-panel asc-card">
    <div class="asc-head">
      <h3>干员天赋</h3>
      <SegmentedControl
        value={talentTierIdx}
        ariaLabel="天赋等级"
        options={[{ value: 0, label: "1级" }, { value: 1, label: "2级" }]}
        onchange={(v) => (talentTierIdx = v)}
      />
    </div>
    <div class="asc-stack">
      {#each combatOp.talents as tiers, idx (idx)}
        {const chosen = $derived(tiers[Math.min(talentTierIdx, tiers.length - 1)] ?? tiers[0])}
        {#if chosen}
          <div class="asc-sub-card">
            <div class="asc-sub-top">
              <strong>天赋 {idx + 1} {chosen.name}</strong>
              <span class="ef-badge">{ELITE_LABELS[chosen.breakStage] ?? `E${chosen.breakStage}`}解锁</span>
            </div>
            <p class="asc-pre">{chosen.desc}</p>
          </div>
        {/if}
      {/each}
    </div>
  </section>

  <section class="ef-panel asc-card">
    <div class="asc-head">
      <h3>潜能提升</h3>
      <span class="asc-muted">1潜 - 5潜</span>
    </div>
    <div class="asc-pot-list">
      {#each combatOp.potentials ?? [] as p (p.level)}
        <div class="asc-pot-row">
          <div class="asc-sub-top">
            <span class="asc-pot-lv font-display-num">{p.level}潜</span>
            <strong>{p.name}</strong>
            {#if p.ultCostMult && p.ultCostMult < 0.999}
              <span class="ef-badge ef-badge--accent">能量 ×{p.ultCostMult.toFixed(2)}</span>
            {/if}
            {#if p.comboCdDelta && Math.abs(p.comboCdDelta) > 0.01}
              <span class="ef-badge ef-badge--accent">
                连携冷却 {p.comboCdDelta > 0 ? `+${p.comboCdDelta}` : p.comboCdDelta}s
              </span>
            {/if}
          </div>
          <p class="asc-pre">{p.desc}</p>
        </div>
      {/each}
    </div>
  </section>
</div>

<section class="ef-panel asc-card">
  <div class="asc-head">
    <h3>帝江号基建技能</h3>
    <a href="/dijiang" class="ef-btn ef-btn--xs">
      <Building2 size={12} /><span>前往排班</span>
    </a>
  </div>
  {#if shipOp && shipOp.skills.length > 0}
    <div class="asc-ship-grid">
      {#each shipOp.skills as s (s.skillId)}
        <div class="asc-base-row">
          {#if s.icon}
            <EnhancedImg picture={getSkillPicture(s.icon)} alt={s.name} class="asc-base-ic" />
          {/if}
          <div class="asc-base-meta">
            <div class="asc-sub-top">
              <strong>{s.name}</strong>
              <span class="ef-badge">{s.roomName}</span>
              <span class="asc-muted tabular-nums">E{s.unlock}解锁</span>
            </div>
            <p class="asc-pre">{s.desc}</p>
          </div>
        </div>
      {/each}
    </div>
  {:else}
    <div class="ef-empty">无帝江号舱室技能</div>
  {/if}
</section>

<style>
  .asc-card { padding: 0.875rem; }
  .asc-head { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.5rem; margin-bottom: 0.625rem; padding-bottom: 0.5rem; border-bottom: 1px solid var(--border-subtle); }
  .asc-head h3, .asc-title { margin: 0; font-size: 0.875rem; font-weight: 700; color: var(--ink); }
  .asc-ctrl { display: flex; flex-wrap: wrap; align-items: center; gap: 0.45rem; }
  .asc-presets { display: inline-flex; gap: 0.25rem; }
  .asc-stats-grid { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 0.375rem; }
  @media (min-width: 640px) { .asc-stats-grid { grid-template-columns: repeat(6, minmax(0, 1fr)); } }
  .asc-stat { padding: 0.5rem 0.625rem; border-radius: 4px; border: 1px solid var(--border-subtle); background: color-mix(in srgb, var(--surface-subtle) 55%, transparent); }
  .asc-stat.is-main { border-color: color-mix(in srgb, var(--accent) 60%, transparent); background: color-mix(in srgb, var(--accent-bg) 35%, transparent); }
  .asc-stat-k { display: flex; align-items: center; justify-content: space-between; font-size: 0.65rem; color: var(--ink-muted); }
  .asc-role { font-weight: 700; }
  .asc-stat-v { margin-top: 2px; font-size: 0.9rem; font-weight: 700; color: var(--ink); }
  .asc-two-col { display: grid; grid-template-columns: 1fr; gap: 0.75rem; align-items: start; }
  @media (min-width: 1024px) { .asc-two-col { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
  .asc-stack { display: flex; flex-direction: column; gap: 0.625rem; }
  .asc-sub-card { padding: 0.625rem; border-radius: 4px; border: 1px solid var(--border-subtle); background: color-mix(in srgb, var(--surface-subtle) 45%, transparent); }
  .asc-sub-top { display: flex; flex-wrap: wrap; align-items: center; gap: 0.375rem; font-size: 0.75rem; color: var(--ink); }
  .asc-pre { margin: 0.35rem 0 0; white-space: pre-line; font-size: 0.75rem; line-height: 1.55; color: var(--ink-secondary); }
  .asc-muted { font-size: 0.6875rem; color: var(--ink-muted); }
  .asc-pot-list { display: flex; flex-direction: column; }
  .asc-pot-row { padding: 0.5rem 0; border-bottom: 1px solid var(--border-subtle); }
  .asc-pot-row:first-child { padding-top: 0; }
  .asc-pot-row:last-child { padding-bottom: 0; border-bottom: 0; }
  .asc-pot-lv { display: inline-flex; align-items: center; height: 1.25rem; padding: 0 0.375rem; border-radius: 3px; background: var(--ink); color: var(--surface); font-size: 0.65rem; font-weight: 700; }
  .asc-ship-grid { display: grid; grid-template-columns: 1fr; gap: 0.5rem; }
  @media (min-width: 768px) { .asc-ship-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); } }
  .asc-base-row { display: flex; align-items: flex-start; gap: 0.625rem; padding: 0.625rem; border-radius: 4px; border: 1px solid var(--border-subtle); background: color-mix(in srgb, var(--surface-subtle) 45%, transparent); }
  :global(.asc-base-ic) { width: 1.75rem; height: 1.75rem; border-radius: 4px; background: var(--surface); object-fit: contain; padding: 2px; flex-shrink: 0; }
  .asc-base-meta { flex: 1; min-width: 0; }
</style>
