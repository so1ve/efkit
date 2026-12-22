<script lang="ts">
  import { Clock, Layers, Package } from "@lucide/svelte";
  import {
    buildOperatorPaletteMoves,
    resolveCueSkillIcon,
    type HoldKind,
    type InstructionActionKind,
    type OperatorPaletteReport,
    type TimelineActionKind,
  } from "#lib/combat";
  import { efDraggable, OperatorAvatar } from "#ui/index";

  let {
    squadNames,
    paletteBySlot,
    mainControlOp,
    onInsertMove,
    onInsertHold,
  }: {
    squadNames: readonly string[];
    paletteBySlot?: readonly OperatorPaletteReport[];
    mainControlOp: string;
    onInsertMove: (operatorName: string, action: InstructionActionKind, formId?: string) => void;
    onInsertHold: (holdKind: HoldKind, holdMs?: number) => void;
  } = $props();

  const hasDamagePool = $derived((paletteBySlot ?? []).some((p) => p.hasDamagePool));

  function chipKindClass(kind: TimelineActionKind): string {
    if (kind === "ultimate_skill" || kind === "ultimate_p2") return "is-ult";
    if (kind === "combo_skill") return "is-combo";
    if (kind === "plunging_attack" || kind === "liino_toggle" || kind === "stance_cancel" || kind === "field_pickup") return "is-spec";
    if (kind === "wait_sp") return "is-wait";
    return "is-bat";
  }
</script>

<div class="csp-root">
  {#each squadNames.filter(Boolean) as opName (`palette-${opName}`)}
    {const palReport = $derived(paletteBySlot?.find((p) => p.operatorName === opName))}
    {const moves = $derived(buildOperatorPaletteMoves(opName, opName === mainControlOp, squadNames, palReport))}
    <div class="csp-op-row">
      <span class="csp-op-lbl">
        <OperatorAvatar name={opName} size="xs" />
        <span class="ef-trunc">{opName}</span>
      </span>
      <div class="csp-chips">
        {#each moves as m (`${opName}-${m.action}-${m.formId ?? "base"}`)}
          {const iconSrc = $derived(resolveCueSkillIcon(opName, m.action, m.formId, m.label))}
          <button
            type="button"
            class={["csp-chip", chipKindClass(m.visualKind)]}
            title="插入 {opName} {m.label}（主控普攻与重击会自动补齐）"
            {@attach efDraggable({
              payload: {
                channel: "combat-step",
                mode: "new",
                operatorName: opName,
                kind: m.visualKind,
                action: m.action,
                formId: m.formId,
              },
              ghost: { kind: "orb", actionKind: m.visualKind },
            })}
            onclick={() => onInsertMove(opName, m.action, m.formId)}
          >
            {#if m.action === "pickup"}
              <Package size={13} />
            {:else}
              <img src={iconSrc} alt="" loading="lazy" draggable="false" />
            {/if}
            <span>{m.label}</span>
          </button>
        {/each}
      </div>
    </div>
  {/each}

  <div class="csp-holds">
    <button type="button" class="csp-hold-btn" title="刻意憋技能直到敌方叠满 4 层法术附着或破防" onclick={() => onInsertHold("max_stacks")}>
      <Layers size={12} /><span>等满层</span>
    </button>
    {#if hasDamagePool}
      <button type="button" class="csp-hold-btn is-pool" title="等待当前真伤记录池自然到期结算" onclick={() => onInsertHold("pool_settle")}>
        <Clock size={12} /><span>等笔意结算</span>
      </button>
    {/if}
    <button type="button" class="csp-hold-btn" title="插入自定义停手等待节点" onclick={() => onInsertHold("custom_duration", 1500)}>
      <Clock size={12} /><span>自定义停手</span>
    </button>
  </div>
</div>

<style>
  .csp-root { display: flex; flex-direction: column; gap: 0.375rem; }
  @media (min-width: 640px) { .csp-root { flex-direction: row; flex-wrap: wrap; align-items: center; gap: 0.375rem 0.75rem; } }
  .csp-op-row { display: flex; align-items: center; gap: 0.375rem; }
  .csp-op-lbl { display: inline-flex; width: 4rem; flex-shrink: 0; align-items: center; gap: 0.25rem; font-size: 0.75rem; font-weight: 700; color: var(--ink); }
  @media (min-width: 640px) { .csp-op-lbl { width: auto; } }
  .csp-chips { display: flex; min-width: 0; flex: 1; align-items: center; gap: 0.25rem; overflow-x: auto; padding: 2px 0; }
  .csp-chip {
    display: inline-flex; height: 1.85rem; flex-shrink: 0; align-items: center; gap: 0.25rem;
    border-radius: 999px; border: 1px solid #3b6998; background: #1a2430; color: #93c5fd;
    padding: 0 0.55rem; font-size: 0.6875rem; font-weight: 700; white-space: nowrap; cursor: grab;
  }
  .csp-chip:hover { filter: brightness(1.1); }
  .csp-chip.is-ult { border-color: #d8b11e; background: #211f19; color: #f7db5a; }
  .csp-chip.is-combo { border-color: #26966b; background: #172821; color: #6ee7b7; }
  .csp-chip.is-spec { border-color: #b55e28; background: #281c16; color: #fdba74; }
  .csp-chip.is-wait { border-style: dashed; border-color: var(--border-strong); background: var(--surface-subtle); color: var(--ink-secondary); }
  .csp-chip img { width: 1rem; height: 1rem; object-fit: contain; }
  @media (min-width: 640px) { .csp-chip { height: 1.75rem; padding: 0 0.5rem; } }
  .csp-holds { display: flex; flex-wrap: wrap; align-items: center; gap: 0.375rem; border-top: 1px solid var(--border-subtle); padding-top: 0.375rem; }
  @media (min-width: 640px) { .csp-holds { margin-left: auto; border-top: 0; padding-top: 0; } }
  .csp-hold-btn {
    display: inline-flex; height: 1.75rem; align-items: center; gap: 0.25rem;
    border-radius: 999px; border: 1px dashed var(--border-strong); background: var(--surface);
    padding: 0 0.55rem; font-size: 0.6875rem; font-weight: 600; color: var(--ink-secondary);
  }
  .csp-hold-btn:hover { border-color: var(--ink); color: var(--ink); }
  .csp-hold-btn.is-pool { border-color: color-mix(in srgb, var(--cat-op) 75%, transparent); color: var(--ink); }
</style>
