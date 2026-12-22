<script lang="ts">
  import {
    COMBAT_CATALOG,
    ELEMENT_COLORS,
    ELEMENT_LABELS,
    formatSpBars,
    RESISTANCE_GRADES,
    resistanceToGrade,
    type CombatElement,
    type CombatPlannerState,
    type EnemyTargetConfig,
    type TierSolutionReport,
  } from "#lib/combat";
  import {
    EnemyAvatar,
    formatWan,
    LevelInput,
    OperatorAvatar,
    resolveEnemyAvatar,
    SelectMenu,
  } from "#ui/index";

  const ELEMENTS: readonly CombatElement[] = [
    "Physical",
    "Fire",
    "Pulse",
    "Cryst",
    "Natural",
  ];

  let {
    combatState,
    solution,
    onChangeTarget,
  }: {
    combatState: CombatPlannerState;
    solution: TierSolutionReport;
    onChangeTarget: (nextTarget: EnemyTargetConfig) => void;
  } = $props();

  const enemyOptions = $derived(
    COMBAT_CATALOG.enemies.map((e) => ({
      value: e.id,
      label: `${e.tier === "boss" ? "[首领] " : e.tier === "dummy" ? "[木桩] " : "[精英] "}${e.name}`,
      icon: resolveEnemyAvatar(e.id),
    }))
  );

  const selectedEnemy = $derived(
    COMBAT_CATALOG.enemies.find((e) => e.id === combatState.target.enemyId) ??
      COMBAT_CATALOG.enemies[0]
  );

  const enemyMaxHp = $derived.by(() => {
    const lvIdx = Math.max(
      0,
      Math.min(selectedEnemy.hpByLevel.length - 1, Math.round(combatState.target.level) - 1)
    );
    return selectedEnemy.hpByLevel[lvIdx] ?? 1_500_000;
  });

  function handleSelectEnemy(enemyId: string) {
    const found =
      COMBAT_CATALOG.enemies.find((e) => e.id === enemyId) ??
      COMBAT_CATALOG.enemies[0];
    onChangeTarget({
      ...combatState.target,
      enemyId: found.id,
      def: found.def,
      poise: found.poise,
      res: { ...found.res },
    });
  }

  function handleApplyUniformGrade(resVal: number) {
    onChangeTarget({
      ...combatState.target,
      res: {
        Physical: resVal,
        Fire: resVal,
        Pulse: resVal,
        Cryst: resVal,
        Natural: resVal,
      },
    });
  }
</script>

<div class="anl-grid">
  <!-- 1. Target Boss, Level & 5-Element Resistance Panel -->
  <section data-tour="combat-target" class="anl-card">
    <div class="anl-head">
      <div class="anl-head-left">
        <EnemyAvatar enemyId={selectedEnemy.id} name={selectedEnemy.name} size="sm" />
        <h2 class="anl-title">靶场首领与抗性配置</h2>
      </div>
      <div class="anl-meta tabular-nums">
        {#if (combatState.target.targetCount ?? 1) > 1}
          <span class="anl-tc-pill">{combatState.target.targetCount}目标（仅计主目标）</span>
        {/if}
        <span>生命 {formatWan(enemyMaxHp)}</span>
        <span>防御 {combatState.target.def}</span>
      </div>
    </div>

    <div class="anl-controls">
      <div class="anl-enemy-select">
        <SelectMenu
          value={combatState.target.enemyId}
          options={enemyOptions}
          ariaLabel="选择测试首领或靶桩"
          surface="subtle"
          class="anl-sel-full"
          onchange={handleSelectEnemy}
        />
      </div>
      <LevelInput
        value={combatState.target.level}
        min={1}
        max={90}
        surface="subtle"
        ariaLabel="敌方等级"
        onchange={(level) => onChangeTarget({ ...combatState.target, level })}
      />
      <button
        type="button"
        class="ef-btn ef-btn--sm"
        onclick={() =>
          onChangeTarget({
            ...combatState.target,
            def: selectedEnemy.def,
            poise: selectedEnemy.poise,
            res: { ...selectedEnemy.res },
          })}
      >
        原生抗性
      </button>
    </div>

    <div class="anl-grades">
      <span class="anl-grades-lbl">抗性档位：</span>
      {#each RESISTANCE_GRADES as g (g.grade)}
        {const isUniform = $derived(ELEMENTS.every((el) => combatState.target.res[el] === g.value))}
        <button
          type="button"
          class={["anl-grade-btn", isUniform && "is-active"]}
          onclick={() => handleApplyUniformGrade(g.value)}
        >
          {g.label}
        </button>
      {/each}
    </div>

    <div class="anl-res-grid tabular-nums">
      {#each ELEMENTS as el (el)}
        {const val = $derived(combatState.target.res[el])}
        {const grade = $derived(resistanceToGrade(val))}
        <label class="anl-res-cell">
          <div class="anl-res-top">
            <span class="anl-res-el" style={`color:${ELEMENT_COLORS[el]};`}>
              {ELEMENT_LABELS[el]}
            </span>
            <span class="anl-res-grade">{grade}</span>
          </div>
          <input
            type="number"
            min={-80}
            max={90}
            step={5}
            value={val}
            aria-label={`${ELEMENT_LABELS[el]}抗性`}
            class="anl-res-input font-display-num"
            oninput={(e) => {
              const raw = Number((e.currentTarget as HTMLInputElement).value);
              onChangeTarget({
                ...combatState.target,
                res: {
                  ...combatState.target.res,
                  [el]: Math.max(-80, Math.min(90, Number.isFinite(raw) ? raw : 0)),
                },
              });
            }}
          />
        </label>
      {/each}
    </div>

    {#if solution.resistanceCurve.length > 0}
      <div class="anl-curve">
        <div class="anl-curve-title">跨抗性秒伤曲线</div>
        <div class="anl-curve-grid tabular-nums">
          {#each solution.resistanceCurve as r (r.grade)}
            <div class="anl-curve-cell">
              <div class="anl-curve-lbl">
                {r.grade} ({r.resValue > 0 ? `+${r.resValue}` : r.resValue})
              </div>
              <div class="anl-curve-val font-display-num">{formatWan(r.elapsedDps)}/s</div>
            </div>
          {/each}
        </div>
      </div>
    {/if}
  </section>

  <!-- 2. Squad Contribution & Resource Economy Breakdown -->
  <section class="anl-card">
    <div class="anl-head">
      <h2 class="anl-title">干员输出占比与资源循环统计</h2>
      <div class="anl-meta tabular-nums">
        <span>总耗技 {formatSpBars(solution.spConsumedTotal)}</span>
        <span>总回技 {formatSpBars(solution.spRecoveredTotal)}</span>
        {#if solution.spOverflowTotal > 5}
          <span>溢出 {formatSpBars(solution.spOverflowTotal)}</span>
        {/if}
      </div>
    </div>

    <div class="anl-ops tabular-nums">
      {#each solution.byOperator as opRow (`contrib-${opRow.slot}-${opRow.operatorName}`)}
        <div class="anl-op">
          <div class="anl-op-top">
            <div class="anl-op-id">
              <OperatorAvatar name={opRow.operatorName} size="xs" />
              <span class="anl-op-name">{opRow.operatorName}</span>
              <span class="anl-op-counts">
                重击 {opRow.attackChains} / 战技 {opRow.battleCasts} / 连携 {opRow.comboCasts} / 终结 {opRow.ultCasts}
              </span>
            </div>
            <div class="anl-op-dmg-box">
              <span class="anl-op-dmg font-display-num">{formatWan(opRow.totalDamage)}</span>
              <span class="anl-op-share font-display-num">({opRow.sharePct.toFixed(1)}%)</span>
            </div>
          </div>

          <div class="anl-bar-track">
            <div
              class="anl-bar-fill"
              style={`width:${Math.max(2, Math.min(100, opRow.sharePct))}%;background:${ELEMENT_COLORS[opRow.element]};`}
            ></div>
          </div>

          <div class="anl-op-sub">
            <span>直伤 {formatWan(opRow.directDamage)}</span>
            {#if opRow.reactionDamage > 0}
              <span>反应/异常 {formatWan(opRow.reactionDamage)}</span>
            {/if}
            {#if opRow.trueDamage > 0}
              <span>记录真伤 {formatWan(opRow.trueDamage)}</span>
            {/if}
          </div>
        </div>
      {/each}
    </div>
  </section>
</div>

<style>
  .anl-grid {
    display: grid;
    grid-template-columns: 1fr;
    align-items: start;
    gap: 1rem;
  }
  @media (min-width: 1024px) {
    .anl-grid { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  }
  .anl-card {
    border-radius: 6px;
    border: 1px solid var(--border);
    background: var(--surface);
    padding: 0.875rem;
    min-width: 0;
  }
  @media (min-width: 640px) { .anl-card { padding: 1rem; } }
  .anl-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
    border-bottom: 1px solid var(--border-subtle);
    padding-bottom: 0.625rem;
  }
  .anl-head-left { display: flex; align-items: center; gap: 0.5rem; }
  .anl-title { margin: 0; font-size: 0.875rem; font-weight: 700; color: var(--ink); }
  .anl-meta {
    display: flex;
    flex-wrap: wrap;
    column-gap: 0.625rem;
    row-gap: 0.125rem;
    font-size: 0.75rem;
    color: var(--ink-muted);
  }
  .anl-meta span { white-space: nowrap; }
  .anl-tc-pill {
    border-radius: 3px;
    border: 1px solid color-mix(in srgb, var(--accent) 50%, var(--border));
    background: var(--accent-bg);
    padding: 0 0.375rem;
    font-size: 0.6875rem;
    font-weight: 600;
    color: var(--ink);
  }
  .anl-controls {
    margin-top: 0.625rem;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.375rem;
  }
  .anl-enemy-select { min-width: 180px; flex: 1; }
  :global(.anl-sel-full) { width: 100%; }
  .anl-grades {
    margin-top: 0.5rem;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.25rem;
  }
  .anl-grades-lbl { margin-right: 0.25rem; font-size: 0.6875rem; color: var(--ink-muted); }
  .anl-grade-btn {
    border-radius: 4px;
    border: 1px solid var(--border);
    background: var(--surface-subtle);
    padding: 0.125rem 0.375rem;
    font-size: 0.6875rem;
    font-weight: 600;
    color: var(--ink-secondary);
    transition: border-color 0.14s ease, background-color 0.14s ease, color 0.14s ease;
  }
  .anl-grade-btn:hover { color: var(--ink); }
  .anl-grade-btn.is-active {
    border-color: var(--accent);
    background: var(--accent-bg);
    color: var(--ink);
  }
  .anl-res-grid {
    margin-top: 0.625rem;
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 0.375rem;
    font-size: 0.75rem;
  }
  @media (min-width: 640px) {
    .anl-res-grid { grid-template-columns: repeat(5, minmax(0, 1fr)); }
  }
  .anl-res-cell {
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
    border-radius: 4px;
    border: 1px solid var(--border-subtle);
    background: color-mix(in srgb, var(--surface-subtle) 65%, transparent);
    padding: 0.375rem;
  }
  .anl-res-top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    font-size: 0.656rem;
  }
  .anl-res-el { font-weight: 700; }
  .anl-res-grade { color: var(--ink-muted); }
  .anl-res-input {
    height: 1.75rem;
    width: 100%;
    border-radius: 4px;
    border: 1px solid var(--border);
    background: var(--surface);
    padding: 0 0.375rem;
    text-align: right;
    font-size: 0.75rem;
    font-weight: 700;
    color: var(--ink);
  }
  @media (min-width: 640px) { .anl-res-input { height: 1.5rem; padding: 0 0.25rem; } }
  .anl-res-input:focus { outline: none; border-color: var(--border-strong); }
  .anl-curve {
    margin-top: 0.75rem;
    border-top: 1px solid var(--border-subtle);
    padding-top: 0.625rem;
  }
  .anl-curve-title {
    margin-bottom: 0.375rem;
    font-size: 0.75rem;
    font-weight: 700;
    color: var(--ink);
  }
  .anl-curve-grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 0.375rem;
    font-size: 0.6875rem;
  }
  @media (min-width: 640px) {
    .anl-curve-grid { grid-template-columns: repeat(6, minmax(0, 1fr)); }
  }
  .anl-curve-cell {
    border-radius: 4px;
    border: 1px solid var(--border-subtle);
    background: color-mix(in srgb, var(--surface-subtle) 45%, transparent);
    padding: 0.375rem;
    text-align: center;
  }
  .anl-curve-lbl { font-size: 0.625rem; font-weight: 600; color: var(--ink-muted); }
  .anl-curve-val { margin-top: 0.125rem; font-size: 0.75rem; font-weight: 700; color: var(--ink); }
  .anl-ops {
    margin-top: 0.75rem;
    display: flex;
    flex-direction: column;
    gap: 0.625rem;
    font-size: 0.75rem;
  }
  .anl-op {
    display: flex;
    flex-direction: column;
    gap: 0.25rem;
    border-radius: 4px;
    border: 1px solid var(--border-subtle);
    background: color-mix(in srgb, var(--surface-subtle) 45%, transparent);
    padding: 0.5rem;
  }
  .anl-op-top {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    column-gap: 0.5rem;
    row-gap: 0.125rem;
  }
  .anl-op-id {
    display: flex;
    min-width: 0;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.375rem;
  }
  .anl-op-name { font-weight: 700; color: var(--ink); }
  .anl-op-counts { font-size: 0.625rem; color: var(--ink-muted); }
  .anl-op-dmg-box {
    display: flex;
    flex-shrink: 0;
    align-items: baseline;
    gap: 0.375rem;
  }
  .anl-op-dmg { font-size: 0.875rem; font-weight: 700; color: var(--ink); }
  .anl-op-share { font-size: 0.75rem; font-weight: 600; color: var(--ink-secondary); }
  .anl-bar-track {
    height: 0.5rem;
    width: 100%;
    overflow: hidden;
    border-radius: 999px;
    background: var(--surface);
  }
  .anl-bar-fill { height: 100%; border-radius: 999px; }
  .anl-op-sub {
    display: flex;
    flex-wrap: wrap;
    gap: 0.75rem;
    font-size: 0.625rem;
    color: var(--ink-muted);
  }
</style>
