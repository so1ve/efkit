<script lang="ts">
  import { AlertCircle } from "@lucide/svelte";
  import StageLevelControl from "#lib/components/game/StageLevelControl.svelte";
  import ProgressBar from "#lib/components/ui/ProgressBar.svelte";
  import SegmentedControl, { type SegmentedOption } from "#lib/components/ui/SegmentedControl.svelte";
  import {
    computeAtlasBaseStatsAsync,
    getAtlasMilestoneStats,
    type AtlasBaseStats,
    type AtlasOperator,
  } from "#lib/domains/atlas";
  import type { OperatorProfileEntry } from "#lib/domains/roster/profile";
  import { ATTR_KEY_LABELS } from "#lib/i18n/combat-core";
  import { atlasText as t } from "#lib/i18n/operator-atlas";
  import { ELITE_LABELS } from "#lib/utils/format";

  type PresetKey = "90" | "80" | "roster";

  let { op, rosterEntry }: { op: AtlasOperator; rosterEntry?: OperatorProfileEntry } = $props();

  const labels = { hp: t.hp, atk: t.atk, ...ATTR_KEY_LABELS };
  const keys = ["hp", "atk", "str", "agi", "wisd", "will"] as const;

  let selection = $state<{ elite: number; level: number } | "roster" | null>(null);
  let retryNonce = $state(0);
  let asyncStats = $state<AtlasBaseStats | null>(null);
  let loading = $state(false);
  let loadError = $state<string | null>(null);

  const effectiveSelection = $derived(
    selection ?? (rosterEntry?.owned ? "roster" : { elite: 4, level: 90 }),
  );
  const useRoster = $derived(effectiveSelection === "roster" && Boolean(rosterEntry?.owned));
  const preview = $derived(
    effectiveSelection === "roster"
      ? (rosterEntry?.owned ? rosterEntry : { elite: 4, level: 90 })
      : effectiveSelection,
  );
  const presetOptions = $derived<readonly SegmentedOption<PresetKey>[]>([
    { value: "90", label: t.level90 },
    { value: "80", label: t.level80 },
    { value: "roster", label: t.currentBuild, disabled: !rosterEntry?.owned },
  ]);
  const activePreset = $derived<PresetKey | null>(
    useRoster
      ? "roster"
      : preview.elite === 4 && preview.level === 90
        ? "90"
        : preview.elite === 3 && preview.level === 80
          ? "80"
          : null,
  );

  const milestoneStats = $derived(getAtlasMilestoneStats(op, preview.level, preview.elite));
  const displayStats = $derived(milestoneStats ?? asyncStats);

  function selectPreset(next: PresetKey) {
    if (next === "roster") {
      selection = "roster";
    } else if (next === "90") {
      selection = { elite: 4, level: 90 };
    } else {
      selection = { elite: 3, level: 80 };
    }
  }

  $effect(() => {
    const curOp = op;
    const lv = preview.level;
    const el = preview.elite;
    void retryNonce;
    if (milestoneStats) {
      asyncStats = milestoneStats;
      loading = false;
      loadError = null;
      return;
    }
    let cancelled = false;
    loading = true;
    loadError = null;
    void computeAtlasBaseStatsAsync(curOp, lv, el).then(
      (values) => {
        if (cancelled) return;
        asyncStats = values;
        loading = false;
      },
      (err) => {
        if (cancelled) return;
        loading = false;
        loadError = err instanceof Error && err.message ? err.message : t.statsError;
      },
    );
    return () => {
      cancelled = true;
    };
  });
</script>

<section class="ef-panel ef-panel--clip">
  <ProgressBar active={loading} label="正在计算属性" />
  <header>
    <h2 class="ef-sec-title">
      {t.stats}
      <span class="ef-sec-meta tabular-nums">E{preview.elite} Lv.{preview.level}</span>
    </h2>
    <SegmentedControl
      value={activePreset}
      options={presetOptions}
      size="sm"
      ariaLabel="{op.name} {t.statsPreview}"
      onchange={selectPreset}
    />
    <StageLevelControl
      stageLabels={ELITE_LABELS}
      stage={preview.elite}
      level={preview.level}
      showMilestones={false}
      inline
      fullWidth="mobile"
      ariaLabelPrefix="{op.name} {t.statsPreview}"
      onchange={(elite, level) => (selection = { elite, level })}
    />
  </header>

  <dl class={["metrics tabular-nums", loading && "ef-stale"]} aria-busy={loading}>
    {#each keys as key (key)}
      <div class={{ primary: key === op.mainAttr }}>
        <dt>
          {labels[key]}
          {#if key === op.mainAttr}
            <span class="role">{t.primary}</span>
          {:else if key === op.subAttr}
            <span class="role">{t.secondary}</span>
          {/if}
        </dt>
        <dd class="font-display-num">{displayStats ? displayStats[key].toLocaleString() : "—"}</dd>
      </div>
    {/each}
  </dl>

  {#if loadError}
    <div class="obs-err-wrap">
      <div class="ef-banner ef-banner--danger ef-banner--center obs-err" role="alert">
        <AlertCircle size={14} />
        <span class="obs-err-msg">{loadError}</span>
        <button type="button" class="ef-btn ef-btn--xs" onclick={() => (retryNonce += 1)}>
          重试
        </button>
      </div>
    </div>
  {/if}
</section>

<style>
  header, h2, dt { display: flex; align-items: center; }
  header { flex-wrap: wrap; gap: 0.5rem 0.75rem; padding: 0.5rem 0.875rem; }
  h2 { margin-right: auto; gap: 0.5rem; }
  h2 span { font-weight: 500; }
  .metrics { display: grid; grid-template-columns: repeat(6, minmax(0, 1fr)); margin: 0; border-top: 1px solid var(--border-subtle); }
  .metrics > div {
    display: flex; align-items: center; justify-content: space-between; gap: 0.25rem;
    padding: 0.625rem 0.875rem;
  }
  .metrics > div + div { border-left: 1px solid var(--border-subtle); }
  .metrics > div:nth-child(3) { border-left-color: var(--border-strong); }
  dt { gap: 0.375rem; font-size: 0.75rem; color: var(--ink-muted); }
  dd { margin: 0; font-size: 1.25rem; font-weight: 600; line-height: 1.1; }
  .role { padding: 0 0.25rem; border-radius: var(--radius-xs); background: var(--surface-subtle); font-size: 0.625rem; font-weight: 700; line-height: 1.5; }
  .primary { background: var(--accent-bg); }
  .primary dt { color: var(--ink); font-weight: 600; }
  .primary .role { background: var(--accent); color: var(--accent-ink); }
  .obs-err-wrap { padding: 0.5rem 0.875rem; border-top: 1px solid var(--border-subtle); }
  .obs-err { justify-content: space-between; }
  .obs-err-msg { flex: 1; min-width: 0; }
  @media (max-width: 767px) {
    .metrics { grid-template-columns: repeat(3, minmax(0, 1fr)); }
    .metrics > div:nth-child(3) { border-left-color: var(--border-subtle); }
    .metrics > div:nth-child(4) { border-left: 0; }
    .metrics > div:nth-child(n+4) { border-top: 1px solid var(--border-subtle); }
  }
  @media (max-width: 639px) {
    header { gap: 0.5rem; padding: 0.625rem; justify-content: space-between; }
    .metrics > div { padding: 0.5rem; gap: 0.125rem; }
    dt { gap: 0.25rem; font-size: 0.6875rem; }
    dd { font-size: 1.0625rem; }
    .obs-err-wrap { padding: 0.5rem 0.625rem; }
  }
</style>
