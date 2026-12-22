<script lang="ts">
  import { Calculator, Minus, Plus, RotateCcw } from "@lucide/svelte";
  import {
    OPERATOR_ID,
    resolveOperatorId,
    SP_TO_ULT_BASE_PER_BAR,
    type OperatorPanelReport,
    type SlotChargeReport,
    type SlotLoadoutState,
  } from "#lib/combat";
  import { Switch } from "#ui/index";

  const CHARGE_EPS = 1e-4;

  interface CustomChargeInput {
    ultCost: number;
    netSpBars: number;
    battleBase: number;
    comboBase: number;
    flatEnergy: number;
    ignoresTeamSp: boolean;
  }

  function seedFromChargeReport(
    slot: SlotLoadoutState,
    charge?: SlotChargeReport,
    panel?: OperatorPanelReport | null
  ): CustomChargeInput {
    const ignores =
      charge?.acceptsSpConvert === false ||
      (slot.operatorId || resolveOperatorId(slot.operatorName)) === OPERATOR_ID.last_rite;
    return {
      ultCost: charge?.ultCost ?? panel?.effectiveUltCost ?? 100,
      netSpBars: charge
        ? Math.round((charge.baseFromSpConvert / SP_TO_ULT_BASE_PER_BAR) * 10) / 10
        : 4,
      battleBase: charge ? Math.round(charge.baseFromBattle * 10) / 10 : 0,
      comboBase: charge ? Math.round(charge.baseFromCombo * 10) / 10 : 20,
      flatEnergy: charge ? Math.round(charge.flatEnergy * 10) / 10 : 0,
      ignoresTeamSp: ignores,
    };
  }

  let {
    focusSlot,
    focusPanel,
    chargeReport,
  }: {
    focusSlot: SlotLoadoutState;
    focusPanel: OperatorPanelReport | null;
    chargeReport?: SlotChargeReport;
  } = $props();

  let input = $state<CustomChargeInput>({
    ultCost: 100,
    netSpBars: 4,
    battleBase: 0,
    comboBase: 20,
    flatEnergy: 0,
    ignoresTeamSp: false,
  });

  $effect(() => {
    void focusSlot.operatorName;
    void chargeReport?.ultCost;
    void chargeReport?.requiredEff;
    void focusPanel?.effectiveUltCost;
    input = seedFromChargeReport(focusSlot, chargeReport, focusPanel);
  });

  const calc = $derived.by(() => {
    const spBase = input.ignoresTeamSp
      ? 0
      : Math.max(0, input.netSpBars) * SP_TO_ULT_BASE_PER_BAR;
    const scalableBase =
      spBase + Math.max(0, input.battleBase) + Math.max(0, input.comboBase);
    const remainNeed = Math.max(0, input.ultCost - Math.max(0, input.flatEnergy));
    const requiredEff =
      remainNeed <= 1e-6
        ? 1.0
        : scalableBase <= 0.5
          ? 9.999
          : Math.max(1.0, remainNeed / scalableBase);
    return { spBase, scalableBase, requiredEff };
  });
</script>

<div class="cc-card">
  <div class="cc-head">
    <span class="cc-title">
      <Calculator size={14} class="cc-ico-accent" />
      <span>自定义循环阈值速算</span>
    </span>
    <button
      type="button"
      class="ef-btn ef-btn--sm cc-sync-btn"
      onclick={() => (input = seedFromChargeReport(focusSlot, chargeReport, focusPanel))}
    >
      <RotateCcw size={12} />
      <span>同步当前轴</span>
    </button>
  </div>

  <div class="cc-body tabular-nums">
    <div class="cc-row2">
      <label class="cc-field">
        <span class="cc-lbl">大招能量</span>
        <input
          type="number"
          min={10}
          max={300}
          step={5}
          value={input.ultCost}
          aria-label="速算大招能量"
          class="cc-num"
          oninput={(e) => {
            const v = Number((e.currentTarget as HTMLInputElement).value);
            input = { ...input, ultCost: Number.isFinite(v) && v > 0 ? v : 80 };
          }}
        />
      </label>

      <label class="cc-field">
        <span class="cc-lbl">不吃耗技</span>
        <Switch
          checked={input.ignoresTeamSp}
          ariaLabel="不吃全队耗技转化"
          onchange={(ignoresTeamSp) => (input = { ...input, ignoresTeamSp })}
        />
      </label>
    </div>

    {#if !input.ignoresTeamSp}
      <div class="cc-field">
        <span class="cc-lbl">全队净耗格数 (+{calc.spBase.toFixed(1)}能)</span>
        <div class="cc-stepper">
          <button
            type="button"
            class="cc-step-btn"
            aria-label="减少净耗格数"
            onclick={() =>
              (input = {
                ...input,
                netSpBars: Math.max(0, Math.round((input.netSpBars - 1) * 10) / 10),
              })}
          >
            <Minus size={12} />
          </button>
          <input
            type="number"
            min={0}
            max={25}
            step={0.5}
            value={input.netSpBars}
            aria-label="全队净耗技力格数"
            class="cc-num cc-num--center"
            oninput={(e) => {
              const v = Number((e.currentTarget as HTMLInputElement).value);
              input = { ...input, netSpBars: Math.max(0, Number.isFinite(v) ? v : 0) };
            }}
          />
          <span class="cc-lbl">格</span>
          <button
            type="button"
            class="cc-step-btn"
            aria-label="增加净耗格数"
            onclick={() =>
              (input = {
                ...input,
                netSpBars: Math.round((input.netSpBars + 1) * 10) / 10,
              })}
          >
            <Plus size={12} />
          </button>
        </div>
      </div>
    {/if}

    <div class="cc-row2">
      <label class="cc-field">
        <span class="cc-lbl">战技基础能</span>
        <input
          type="number"
          min={0}
          max={300}
          step={5}
          value={input.battleBase}
          aria-label="战技基础回能"
          class="cc-num cc-num--sm"
          oninput={(e) => {
            const v = Number((e.currentTarget as HTMLInputElement).value);
            input = { ...input, battleBase: Math.max(0, Number.isFinite(v) ? v : 0) };
          }}
        />
      </label>

      <label class="cc-field">
        <span class="cc-lbl">连携基础能</span>
        <input
          type="number"
          min={0}
          max={300}
          step={5}
          value={input.comboBase}
          aria-label="连携基础回能"
          class="cc-num cc-num--sm"
          oninput={(e) => {
            const v = Number((e.currentTarget as HTMLInputElement).value);
            input = { ...input, comboBase: Math.max(0, Number.isFinite(v) ? v : 0) };
          }}
        />
      </label>
    </div>

    <div class="cc-result">
      <div class="cc-result-top">
        <span class="cc-lbl">总受充能基础能 {calc.scalableBase.toFixed(1)} → 所需充能</span>
        <span class="cc-result-val font-display-num">{(calc.requiredEff * 100).toFixed(1)}%</span>
      </div>

      {#if focusPanel}
        <div class="cc-result-sub">
          <span class="cc-cur">
            {focusSlot.operatorName}当前 {(focusPanel.ultChargeEff * 100).toFixed(1)}%
          </span>
          {#if focusPanel.ultChargeEff + CHARGE_EPS >= calc.requiredEff}
            <span class="cc-ok">
              已超出 +{Math.max(0, (focusPanel.ultChargeEff - calc.requiredEff) * 100).toFixed(1)}%
            </span>
          {:else}
            <span class="cc-warn">
              还差 {((calc.requiredEff - focusPanel.ultChargeEff) * 100).toFixed(1)}%
            </span>
          {/if}
        </div>
      {/if}
    </div>
  </div>
</div>

<style>
  .cc-card {
    border-radius: 4px;
    border: 1px solid var(--border);
    background: color-mix(in srgb, var(--surface-subtle) 55%, transparent);
    padding: 0.75rem;
  }
  @media (min-width: 1024px) {
    .cc-card { grid-column: span 4 / span 4; }
  }
  .cc-head {
    margin-bottom: 0.5rem;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 0.5rem;
  }
  .cc-title {
    display: inline-flex;
    align-items: center;
    gap: 0.375rem;
    font-size: 0.75rem;
    font-weight: 700;
    color: var(--ink);
  }
  .cc-sync-btn { height: 1.5rem; padding: 0 0.5rem; font-size: 0.6875rem; }
  .cc-body { display: flex; flex-direction: column; gap: 0.5rem; font-size: 0.75rem; }
  .cc-row2 { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 0.5rem; }
  .cc-field {
    display: flex;
    height: 2rem;
    align-items: center;
    justify-content: space-between;
    gap: 0.375rem;
    border-radius: 4px;
    border: 1px solid var(--border);
    background: var(--surface);
    padding: 0 0.5rem;
  }
  .cc-lbl { font-size: 0.6875rem; color: var(--ink-muted); white-space: nowrap; }
  .cc-num {
    width: 3.5rem;
    border: 0;
    background: transparent;
    text-align: right;
    font-size: 0.75rem;
    font-weight: 700;
    color: var(--ink);
  }
  .cc-num--sm { width: 3rem; }
  .cc-num--center { width: 2.75rem; text-align: center; }
  .cc-num:focus { outline: none; }
  .cc-stepper { display: inline-flex; align-items: center; gap: 0.25rem; }
  .cc-step-btn {
    display: inline-flex;
    height: 1.25rem;
    width: 1.25rem;
    align-items: center;
    justify-content: center;
    border-radius: 4px;
    border: 1px solid var(--border);
    background: var(--surface-subtle);
    color: var(--ink);
    padding: 0;
  }
  .cc-result {
    border-radius: 4px;
    border: 1px solid color-mix(in srgb, var(--accent) 55%, transparent);
    background: var(--surface);
    padding: 0.625rem;
  }
  .cc-result-top {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 0.5rem;
  }
  .cc-result-val { font-size: 1.125rem; font-weight: 700; color: var(--ink); }
  .cc-result-sub {
    margin-top: 0.25rem;
    display: flex;
    align-items: center;
    justify-content: space-between;
    border-top: 1px solid var(--border-subtle);
    padding-top: 0.25rem;
    font-size: 0.6875rem;
  }
  .cc-cur { color: var(--ink-secondary); }
  .cc-ok { font-weight: 600; color: var(--ok); }
  .cc-warn { font-weight: 700; color: var(--warn); }
  :global(.cc-ico-accent) { color: var(--accent); flex-shrink: 0; }
</style>
