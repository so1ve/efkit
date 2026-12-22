<script lang="ts">
  import { LoaderCircle, Lock, RotateCcw, Target } from "@lucide/svelte";
  import type { CluePolicy, ClueSnipeMode, DijiangSolveOutput } from "#lib/domains/dijiang/types";
  import type { OperatorId } from "#lib/domains/operators/operators.gen";
  import { formatDijiangRoom } from "#lib/i18n/dijiang";
  import HelpTip from "#lib/components/ui/HelpTip.svelte";

  let {
    policy,
    keepOtherRooms,
    baseline,
    current,
    solving,
    onToggleSnipeClue,
    onClearSnipe,
    onChangeSnipeMode,
    onToggleKeepOtherRooms,
  }: {
    policy: CluePolicy;
    keepOtherRooms: boolean;
    baseline: DijiangSolveOutput | null;
    current: DijiangSolveOutput | null;
    solving: boolean;
    onToggleSnipeClue: (clueNum: number) => void;
    onClearSnipe: () => void;
    onChangeSnipeMode: (mode: ClueSnipeMode) => void;
    onToggleKeepOtherRooms: (keep: boolean) => void;
  } = $props();

  function countChanges(b: DijiangSolveOutput | null, c: DijiangSolveOutput | null) {
    if (!b?.center || !c?.center) return { changedRooms: 0, changedSlots: 0 };
    let changedRooms = 0;
    let changedSlots = 0;
    const diffPair = (a1: readonly OperatorId[], b1: readonly OperatorId[], h1: number, a2: readonly OperatorId[], b2: readonly OperatorId[], h2: number) => {
      const sA = new Set(a1);
      const sB = new Set(b1);
      let slots = 0;
      for (const n of a2) if (!sA.has(n)) slots += 1;
      for (const n of b2) if (!sB.has(n)) slots += 1;
      if (slots > 0 || h1 !== h2) {
        changedRooms += 1;
        changedSlots += slots;
      }
    };
    diffPair(b.center.a, b.center.b, b.center.hour, c.center.a, c.center.b, c.center.hour);
    for (const r of c.rooms) {
      const br = b.rooms.find((x) => x.room_key === r.room_key);
      if (br) diffPair(br.a, br.b, br.hour, r.a, r.b, r.hour);
    }
    return { changedRooms, changedSlots };
  }

  const snipe = $derived(policy.snipe_clues);
  const active = $derived(snipe.length > 0);
  const baseTargetClues = $derived.by(() => {
    if (!active || !baseline?.clue_distribution) return 0;
    return snipe.reduce((s, c) => s + (baseline.clue_distribution!.per_clue[c - 1] ?? 0), 0);
  });
  const curTargetClues = $derived.by(() => {
    if (!active || !current?.clue_distribution) return 0;
    return snipe.reduce((s, c) => s + (current.clue_distribution!.per_clue[c - 1] ?? 0), 0);
  });
  const targetPct = $derived(
    baseTargetClues > 1e-6 ? ((curTargetClues - baseTargetClues) / baseTargetClues) * 100 : 0,
  );
  const totalClueDelta = $derived(
    baseline && current ? current.production.clue_daily - baseline.production.clue_daily : 0,
  );
  const sanityDelta = $derived(
    baseline && current ? current.production.total_exp_sanity - baseline.production.total_exp_sanity : 0,
  );
  const diff = $derived(active ? countChanges(baseline, current) : { changedRooms: 0, changedSlots: 0 });
</script>

<section data-tour="quick-tweak" aria-label="临时缺口线索调班" class={["ef-panel qt-bar", active && "is-active"]}>
  <div class="qt-row">
    <div class="qt-label">
      <Target size={14} color="var(--cat-clue)" />
      <span>临时捞线索</span>
      <HelpTip title="临时缺线索怎么用？">
        <p>缺哪几条线索直接点选对应编号，系统会标出黄色「换入」角标方便照抄调人，补齐后点「恢复日常」一键切回。</p>
        <p><strong>零损</strong>：不掉制造产出。<strong>轻倾 / 强捞</strong>：逐步提高目标线索概率。<strong>只动会客室</strong>：锁定其他舱室不动。</p>
      </HelpTip>
    </div>

    <div class="qt-pills no-scrollbar">
      <button type="button" class={["qt-pill", !active && "is-dark"]} onclick={onClearSnipe}>日常均衡</button>
      {#each [1, 2, 3, 4, 5, 6, 7] as num (num)}
        {const picked = $derived(snipe.includes(num))}
        <button type="button" aria-pressed={picked} class={["qt-pill tabular-nums", picked && "is-accent"]} onclick={() => onToggleSnipeClue(num)}>
          缺{num}
        </button>
      {/each}
    </div>

    {#if active}
      <div class="qt-extra">
        {#if solving}
          <span class="qt-busy"><span class="ef-spin"><LoaderCircle size={12} /></span>计算中</span>
        {/if}
        <div class="qt-modes">
          {#each [["zero_loss", "零损"], ["light", "轻倾"], ["strong", "强捞"]] as const as [m, label] (m)}
            <button type="button" class={["qt-mode-btn", policy.snipe_mode === m && "is-sel"]} onclick={() => onChangeSnipeMode(m)}>
              {label}
            </button>
          {/each}
        </div>
        <button
          type="button"
          aria-pressed={keepOtherRooms}
          class={["ef-btn ef-btn--sm", keepOtherRooms && "ef-btn--dark"]}
          onclick={() => onToggleKeepOtherRooms(!keepOtherRooms)}
        >
          <Lock size={12} />只动{formatDijiangRoom("reception")}
        </button>
        <button type="button" class="ef-btn ef-btn--sm" onclick={onClearSnipe}>
          <RotateCcw size={12} />恢复日常
        </button>
      </div>
    {/if}
  </div>

  {#if active && baseline && current}
    <div class="qt-delta tabular-nums">
      <span>
        <strong>目标线索 {snipe.join("+")}：</strong>{baseTargetClues.toFixed(3)} → {curTargetClues.toFixed(3)} 条/日
        <span class={[targetPct > 0.5 && "is-ok"]}>({targetPct >= 0 ? "+" : ""}{targetPct.toFixed(1)}%)</span>
      </span>
      <span>总线索 <strong class={[totalClueDelta < -0.01 && "is-warn"]}>{totalClueDelta >= 0 ? "+" : ""}{totalClueDelta.toFixed(3)}</strong></span>
      <span>
        制造理智
        <strong class={[sanityDelta < -0.05 && "is-warn", sanityDelta >= -0.05 && "is-ok"]}>
          {Math.abs(sanityDelta) < 0.05 ? "0.00（零损）" : `${sanityDelta >= 0 ? "+" : ""}${sanityDelta.toFixed(2)}`}
        </strong>
      </span>
      <span class="qt-delta-end">需调整 <strong>{diff.changedRooms} 舱 / {diff.changedSlots} 人次</strong></span>
    </div>
  {/if}
</section>

<style>
  .qt-bar.is-active { border-color: var(--accent); box-shadow: inset 3px 0 0 var(--accent-bright); }
  .qt-row { display: flex; flex-wrap: wrap; align-items: center; gap: 0.5rem; padding: 0.625rem 0.9rem; }
  .qt-label { display: inline-flex; align-items: center; gap: 0.35rem; font-size: 0.75rem; font-weight: 600; flex-shrink: 0; }
  .qt-pills { display: flex; align-items: center; gap: 0.3rem; overflow-x: auto; max-width: 100%; }
  .qt-pill {
    height: 1.75rem; min-width: 2rem; padding: 0 0.55rem; flex-shrink: 0;
    border-radius: 4px; border: 0; background: var(--surface-subtle);
    color: var(--ink-secondary); font-size: 0.75rem; font-weight: 600;
  }
  .qt-pill:hover { color: var(--ink); }
  .qt-pill.is-dark { background: var(--ink); color: var(--surface); }
  .qt-pill.is-accent { background: var(--accent-bright); color: var(--accent-ink); }
  .qt-extra { display: flex; flex-wrap: wrap; align-items: center; gap: 0.375rem; margin-left: auto; }
  .qt-busy { display: inline-flex; align-items: center; gap: 0.25rem; font-size: 0.6875rem; color: var(--ink-muted); }
  .qt-modes { display: inline-flex; padding: 2px; border-radius: 4px; background: var(--surface-subtle); }
  .qt-mode-btn { padding: 0.25rem 0.55rem; border: 0; border-radius: 3px; background: transparent; color: var(--ink-muted); font-size: 0.75rem; font-weight: 500; }
  .qt-mode-btn.is-sel { background: var(--surface); color: var(--ink); box-shadow: var(--shadow-xs); }
  .qt-delta {
    display: flex; flex-wrap: wrap; gap: 0.25rem 1.25rem;
    padding: 0.5rem 0.9rem; border-top: 1px solid var(--border-subtle);
    background: color-mix(in srgb, var(--surface-subtle) 70%, transparent);
    font-size: 0.75rem; color: var(--ink-muted);
  }
  .qt-delta strong { color: var(--ink); }
  .qt-delta .is-ok { color: var(--ok); }
  .qt-delta .is-warn { color: var(--warn); }
  .qt-delta-end { margin-left: auto; }
</style>
