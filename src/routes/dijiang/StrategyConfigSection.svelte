<script lang="ts">
  import { ArrowDown, ArrowUp, Lock } from "@lucide/svelte";
  import type { Category } from "#lib/domains/dijiang/types";
  import { DIJIANG_CATEGORY_LABELS } from "#lib/i18n/dijiang";
  import { dijiangStore } from "#lib/stores/dijiang.svelte";
  import CollapsibleSection from "#lib/components/ui/CollapsibleSection.svelte";
  import SegmentedControl from "#lib/components/ui/SegmentedControl.svelte";
  import Switch from "#lib/components/ui/Switch.svelte";

  const CAT_COLOR: Record<Category, string> = {
    clue: "var(--cat-clue)",
    op_exp: "var(--cat-op)",
    wp_exp: "var(--cat-wp)",
    grow: "var(--cat-grow)",
  };

  let advancedOpen = $state(false);
  const config = $derived(dijiangStore.config);

  const activeLockCount = $derived(
    config.locks.reduce((s, l) => s + l.locked_a.length + l.locked_b.length + (l.hour != null ? 1 : 0), 0),
  );
  const advSummary = $derived(
    `${config.objective === "weighted" ? "自定义权重" : "按优先级"} / ${
      config.cluePolicy.mode === "balanced17" ? "1-7" : config.cluePolicy.mode === "custom" ? "自定线索" : "1-6"
    }`,
  );

  function movePriority(idx: number, dir: -1 | 1) {
    const target = idx + dir;
    if (target < 0 || target >= config.priority.length) return;
    dijiangStore.updateConfig((prev) => {
      const next = [...prev.priority];
      [next[idx], next[target]] = [next[target], next[idx]];
      return { ...prev, priority: next };
    });
  }
</script>

<section data-tour="strategy" class="st-sec">
  <div class="st-row">
    <span>开启好友助力</span>
    <Switch checked={config.assist} ariaLabel="开启好友助力" onchange={(v) => dijiangStore.updateConfig((p) => ({ ...p, assist: v }))} />
  </div>

  <div class="st-prio-list">
    {#each config.priority as cat, idx (cat)}
      <div class="st-prio-row">
        <span class="st-prio-lbl"><i style:background={CAT_COLOR[cat]}></i>{idx + 1}. {DIJIANG_CATEGORY_LABELS[cat]}</span>
        <div class="st-prio-btns">
          <button type="button" class="ef-btn ef-btn--xs ef-btn--icon ef-btn--ghost" aria-label="上移 {DIJIANG_CATEGORY_LABELS[cat]}" disabled={idx === 0} onclick={() => movePriority(idx, -1)}><ArrowUp size={12} /></button>
          <button type="button" class="ef-btn ef-btn--xs ef-btn--icon ef-btn--ghost" aria-label="下移 {DIJIANG_CATEGORY_LABELS[cat]}" disabled={idx === config.priority.length - 1} onclick={() => movePriority(idx, 1)}><ArrowDown size={12} /></button>
        </div>
      </div>
    {/each}
  </div>

  <CollapsibleSection bind:open={advancedOpen} title="进阶策略微调" summary={advSummary}>
    <div class="st-adv-body">
      <SegmentedControl
        fullWidth
        value={config.objective}
        ariaLabel="优化目标模式"
        options={[{ value: "lexicographic", label: "按优先级" }, { value: "weighted", label: "自定义权重" }]}
        onchange={(v) => dijiangStore.updateConfig((p) => ({ ...p, objective: v }))}
      />
      {#if config.objective === "weighted"}
        <div class="st-w-grid">
          {#each (["clue", "op_exp", "wp_exp", "grow"] as const) as cat (cat)}
            <label class="st-w-box">
              <span>{DIJIANG_CATEGORY_LABELS[cat]}</span>
              <input
                type="number"
                min={0}
                step={0.1}
                value={config.weights[cat]}
                class="ef-input st-w-in tabular-nums"
                oninput={(e) => {
                  const v = Math.max(0, Number((e.currentTarget as HTMLInputElement).value) || 0);
                  dijiangStore.updateConfig((p) => ({ ...p, weights: { ...p.weights, [cat]: v } }));
                }}
              />
            </label>
          {/each}
        </div>
      {/if}
      <SegmentedControl
        fullWidth
        value={config.cluePolicy.mode}
        ariaLabel="日常线索策略"
        options={[
          { value: "balanced16", label: "1-6 均衡" },
          { value: "balanced17", label: "1-7 均衡" },
          { value: "custom", label: "自定权重" },
        ]}
        onchange={(mode) =>
          dijiangStore.updateConfig((p) => ({
            ...p,
            cluePolicy: {
              ...p.cluePolicy,
              mode,
              weights:
                mode === "balanced16"
                  ? [1, 1, 1, 1, 1, 1, 0]
                  : mode === "balanced17"
                    ? [1, 1, 1, 1, 1, 1, 1]
                    : p.cluePolicy.weights,
            },
          }))}
      />
      <SegmentedControl
        fullWidth
        value={config.cluePolicy.speed_tolerance}
        ariaLabel="线索产速容忍度"
        options={[{ value: 0, label: "满速 0%" }, { value: 0.02, label: "容忍 2%" }, { value: 0.05, label: "容忍 5%" }]}
        onchange={(tol) =>
          dijiangStore.updateConfig((p) => ({ ...p, cluePolicy: { ...p.cluePolicy, speed_tolerance: tol } }))}
      />
    </div>
  </CollapsibleSection>

  {#if activeLockCount > 0}
    <div class="ef-banner ef-banner--accent st-lock-banner">
      <span><Lock size={12} />已锁定 {activeLockCount} 项约束</span>
      <button type="button" class="st-clear-locks" onclick={() => dijiangStore.updateConfig((p) => ({ ...p, locks: [] }))}>
        全部清除
      </button>
    </div>
  {/if}
</section>

<style>
  .st-sec { display: flex; flex-direction: column; gap: 0.55rem; padding: 0.875rem; font-size: 0.75rem; }
  .st-row { display: flex; align-items: center; justify-content: space-between; gap: 0.5rem; }
  .st-prio-list { display: flex; flex-direction: column; gap: 0.2rem; }
  .st-prio-row {
    display: flex; align-items: center; justify-content: space-between;
    padding: 0.2rem 0.45rem; border-radius: 4px; background: var(--surface-subtle); font-size: 0.72rem;
  }
  .st-prio-lbl { display: inline-flex; align-items: center; gap: 0.35rem; }
  .st-prio-lbl i { width: 7px; height: 7px; border-radius: 999px; display: inline-block; }
  .st-prio-btns { display: inline-flex; gap: 2px; }
  .st-adv-body { display: flex; flex-direction: column; gap: 0.45rem; padding-top: 0.55rem; }
  .st-w-grid { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 0.35rem; }
  .st-w-box { display: flex; flex-direction: column; gap: 2px; font-size: 0.65rem; color: var(--ink-muted); }
  .st-w-in { width: 100%; text-align: right; font-weight: 600; }
  .st-lock-banner { align-items: center; justify-content: space-between; padding: 0.45rem 0.625rem; font-size: 0.72rem; }
  .st-lock-banner span { display: inline-flex; align-items: center; gap: 0.3rem; font-weight: 500; }
  .st-clear-locks { border: 0; background: transparent; color: var(--danger); font-size: 0.7rem; font-weight: 600; }
</style>
