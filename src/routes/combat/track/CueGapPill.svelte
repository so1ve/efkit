<script lang="ts">
  import { OPERATOR_META, type OperatorId } from "#lib/domains/operators/operators.gen";

  let {
    mainControlOperatorId,
    gapMs,
    heavyCount,
    needsSp,
  }: {
    mainControlOperatorId: OperatorId;
    gapMs: number;
    heavyCount: number;
    needsSp: boolean;
  } = $props();

  const secText = $derived((gapMs / 1000).toFixed(1));
  const topLabel = $derived(
    heavyCount > 0 ? `重击x${heavyCount}` : needsSp ? "驻场攒技" : "驻场走位",
  );
</script>

<div
  class="cgp-root"
  title="{OPERATOR_META[mainControlOperatorId].name} 驻场持续普攻/重击攒技 {secText}s"
>
  <span class="cgp-top">{topLabel}</span>
  <span class="cgp-line" aria-hidden="true"></span>
  <small class="font-display-num">+{secText}s{needsSp ? "攒技" : ""}</small>
</div>

<style>
  .cgp-root {
    display: flex;
    flex-direction: column;
    align-items: center;
    padding: 1.25rem 2px 0;
    user-select: none;
  }
  .cgp-top {
    border-radius: 3px;
    border: 1px dashed color-mix(in srgb, var(--accent) 55%, transparent);
    background: color-mix(in srgb, var(--accent-bg) 30%, transparent);
    padding: 1px 5px;
    font-size: 9.5px;
    font-weight: 700;
    color: var(--ink-secondary);
    white-space: nowrap;
  }
  .cgp-line {
    width: 2rem;
    border-top: 1px dashed var(--border-strong);
    margin: 4px 0;
  }
  .cgp-root small {
    font-size: 9.5px;
    color: var(--ink-muted);
  }
</style>
