<script lang="ts">
  import { clamp, clampInt } from "#lib/utils/math";
  import EnemyAvatar from "#lib/components/game/EnemyAvatar.svelte";
  import LevelInput from "#lib/components/game/LevelInput.svelte";
  import { resolveEnemyAvatar } from "#lib/components/game/enemy-avatar";
  import SelectMenu from "#lib/components/ui/SelectMenu.svelte";
  import type { TierSolutionReport } from "#lib/domains/combat/api.gen";
  import {
    ELEMENT_COLORS,
    ELEMENT_LABELS,
    getCombatCatalog,
    isCombatCatalogLoaded,
    RESISTANCE_GRADES,
    resistanceToGrade,
  } from "#lib/domains/combat/catalog";
  import type { CombatElement } from "#lib/domains/combat/types";
  import { getEnemyPicture } from "#lib/utils/assets/enemies";
  import { formatWan } from "#lib/utils/format";
  import { useCombatUi } from "../context";

  const ELEMENTS: readonly CombatElement[] = ["Physical", "Fire", "Pulse", "Cryst", "Natural"];

  let { solution }: { solution: TierSolutionReport } = $props();

  const ui = useCombatUi();
  const store = ui.store;
  const target = $derived(store.state.target);

  const enemies = $derived(store.catalogReady && isCombatCatalogLoaded() ? getCombatCatalog().enemies : []);
  const enemyOptions = $derived(
    enemies.map((e) => ({
      value: e.id,
      label: `${e.tier === "boss" ? "[首领] " : e.tier === "dummy" ? "[木桩] " : "[精英] "}${e.name}`,
      picture: getEnemyPicture(resolveEnemyAvatar(e.id)),
    })),
  );
  const selectedEnemy = $derived(
    enemies.find((e) => e.id === target.enemyId) ?? enemies[0] ?? null,
  );
  const enemyMaxHp = $derived.by(() => {
    if (!selectedEnemy || selectedEnemy.hpByLevel.length === 0) return 1_500_000;
    const lvIdx = clampInt(target.level - 1, 0, selectedEnemy.hpByLevel.length - 1, 0);
    return selectedEnemy.hpByLevel[lvIdx] ?? 1_500_000;
  });

  function applyUniformGrade(resVal: number) {
    store.patchTarget({
      res: { Physical: resVal, Fire: resVal, Pulse: resVal, Cryst: resVal, Natural: resVal },
    });
  }
</script>

<section data-tour="combat-target" class="rcc-card">
  <div class="rcc-head">
    <div class="rcc-head-left">
      {#if selectedEnemy}
        <EnemyAvatar enemyId={selectedEnemy.id} name={selectedEnemy.name} size="sm" />
      {/if}
      <h2 class="rcc-title">靶场首领与抗性配置</h2>
    </div>
    <div class="rcc-meta tabular-nums">
      {#if (target.targetCount ?? 1) > 1}
        <span class="rcc-tc-pill">{target.targetCount}目标（仅计主目标）</span>
      {/if}
      <span>生命 {formatWan(enemyMaxHp)}</span>
      <span>防御 {target.def}</span>
    </div>
  </div>

  <div class="rcc-controls">
    <div class="rcc-enemy-select">
      <SelectMenu
        value={target.enemyId}
        options={enemyOptions}
        ariaLabel="选择测试首领或靶桩"
        surface="subtle"
        class="rcc-sel-full"
        onchange={(enemyId) => store.setEnemy(enemyId)}
      />
    </div>
    <LevelInput
      value={target.level}
      min={1}
      max={90}
      surface="subtle"
      ariaLabel="敌方等级"
      onchange={(level) => store.patchTarget({ level })}
    />
    {#if selectedEnemy}
      <button
        type="button"
        class="ef-btn ef-btn--sm"
        onclick={() =>
          store.patchTarget({
            def: selectedEnemy.def,
            poise: selectedEnemy.poise,
            res: { ...selectedEnemy.res },
          })}
      >
        原生抗性
      </button>
    {/if}
  </div>

  <div class="rcc-grades">
    <span class="rcc-grades-lbl">抗性档位：</span>
    {#each RESISTANCE_GRADES as g (g.grade)}
      {const isUniform = $derived(ELEMENTS.every((el) => target.res[el] === g.value))}
      <button type="button" class={["rcc-grade-btn", isUniform && "is-active"]} onclick={() => applyUniformGrade(g.value)}>
        {g.label}
      </button>
    {/each}
  </div>

  <div class="rcc-res-grid tabular-nums">
    {#each ELEMENTS as el (el)}
      {const val = $derived(target.res[el])}
      {const grade = $derived(resistanceToGrade(val))}
      <label class="rcc-res-cell">
        <div class="rcc-res-top">
          <span class="rcc-res-el" style:color={ELEMENT_COLORS[el]}>{ELEMENT_LABELS[el]}</span>
          <span class="rcc-res-grade">{grade}</span>
        </div>
        <input
          type="number"
          min={-80}
          max={90}
          step={5}
          value={val}
          aria-label="{ELEMENT_LABELS[el]}抗性"
          class="rcc-res-input font-display-num"
          oninput={(e) => {
            const raw = Number((e.currentTarget as HTMLInputElement).value);
            store.patchTarget({
              res: { ...target.res, [el]: clamp(Number.isFinite(raw) ? raw : 0, -80, 90) },
            });
          }}
        />
      </label>
    {/each}
  </div>

  {#if solution.resistanceCurve.length > 0}
    <div class="rcc-curve">
      <div class="rcc-curve-title">跨抗性秒伤曲线</div>
      <div class="rcc-curve-grid tabular-nums">
        {#each solution.resistanceCurve as r (r.grade)}
          <div class="rcc-curve-cell">
            <div class="rcc-curve-lbl">{r.grade} ({r.resValue > 0 ? `+${r.resValue}` : r.resValue})</div>
            <div class="rcc-curve-val font-display-num">{formatWan(r.elapsedDps)}/s</div>
          </div>
        {/each}
      </div>
    </div>
  {/if}
</section>

<style>
  .rcc-card { border-radius: 6px; border: 1px solid var(--border); background: var(--surface); padding: 0.875rem; min-width: 0; }
  @media (min-width: 640px) { .rcc-card { padding: 1rem; } }
  .rcc-head { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.5rem; border-bottom: 1px solid var(--border-subtle); padding-bottom: 0.625rem; }
  .rcc-head-left { display: flex; align-items: center; gap: 0.5rem; }
  .rcc-title { margin: 0; font-size: 0.875rem; font-weight: 700; color: var(--ink); }
  .rcc-meta { display: flex; flex-wrap: wrap; column-gap: 0.625rem; row-gap: 0.125rem; font-size: 0.75rem; color: var(--ink-muted); }
  .rcc-meta span { white-space: nowrap; }
  .rcc-tc-pill { border-radius: 3px; border: 1px solid color-mix(in srgb, var(--accent) 50%, var(--border)); background: var(--accent-bg); padding: 0 0.375rem; font-size: 0.6875rem; font-weight: 600; color: var(--ink); }
  .rcc-controls { margin-top: 0.625rem; display: flex; flex-wrap: wrap; align-items: center; gap: 0.375rem; }
  .rcc-enemy-select { min-width: 180px; flex: 1; }
  :global(.rcc-sel-full) { width: 100%; }
  .rcc-grades { margin-top: 0.5rem; display: flex; flex-wrap: wrap; align-items: center; gap: 0.25rem; }
  .rcc-grades-lbl { margin-right: 0.25rem; font-size: 0.6875rem; color: var(--ink-muted); }
  .rcc-grade-btn { border-radius: 4px; border: 1px solid var(--border); background: var(--surface-subtle); padding: 0.125rem 0.375rem; font-size: 0.6875rem; font-weight: 600; color: var(--ink-secondary); }
  .rcc-grade-btn:hover { color: var(--ink); }
  .rcc-grade-btn.is-active { border-color: var(--accent); background: var(--accent-bg); color: var(--ink); }
  .rcc-res-grid { margin-top: 0.625rem; display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 0.375rem; font-size: 0.75rem; }
  @media (min-width: 640px) { .rcc-res-grid { grid-template-columns: repeat(5, minmax(0, 1fr)); } }
  .rcc-res-cell { display: flex; flex-direction: column; gap: 0.25rem; border-radius: 4px; border: 1px solid var(--border-subtle); background: color-mix(in srgb, var(--surface-subtle) 65%, transparent); padding: 0.375rem; }
  .rcc-res-top { display: flex; align-items: center; justify-content: space-between; font-size: 0.656rem; }
  .rcc-res-el { font-weight: 700; }
  .rcc-res-grade { color: var(--ink-muted); }
  .rcc-res-input { height: 1.75rem; width: 100%; border-radius: 4px; border: 1px solid var(--border); background: var(--surface); padding: 0 0.375rem; text-align: right; font-size: 0.75rem; font-weight: 700; color: var(--ink); }
  @media (min-width: 640px) { .rcc-res-input { height: 1.5rem; padding: 0 0.25rem; } }
  .rcc-curve { margin-top: 0.75rem; border-top: 1px solid var(--border-subtle); padding-top: 0.625rem; }
  .rcc-curve-title { margin-bottom: 0.375rem; font-size: 0.75rem; font-weight: 700; color: var(--ink); }
  .rcc-curve-grid { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 0.375rem; font-size: 0.6875rem; }
  @media (min-width: 640px) { .rcc-curve-grid { grid-template-columns: repeat(6, minmax(0, 1fr)); } }
  .rcc-curve-cell { border-radius: 4px; border: 1px solid var(--border-subtle); background: color-mix(in srgb, var(--surface-subtle) 45%, transparent); padding: 0.375rem; text-align: center; }
  .rcc-curve-lbl { font-size: 0.625rem; font-weight: 600; color: var(--ink-muted); }
  .rcc-curve-val { margin-top: 0.125rem; font-size: 0.75rem; font-weight: 700; color: var(--ink); }
</style>
