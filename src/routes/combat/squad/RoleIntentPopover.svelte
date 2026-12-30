<script lang="ts">
  import { ChevronDown, Lock, Sparkles } from "@lucide/svelte";
  import ResponsivePopover from "#lib/components/ui/ResponsivePopover.svelte";
  import type { ResolvedRole, RoleIntent, SlotRoleReport } from "#lib/domains/combat/api.gen";
  import { RESOLVED_ROLE_LABELS, ROLE_BADGE_LABELS, ROLE_INTENT_LABELS } from "#lib/i18n/combat-core";
  import { OPERATOR_META, type OperatorId } from "#lib/domains/operators/operators.gen";

  const MANUAL_ROLES: readonly Exclude<RoleIntent, "auto">[] = [
    "primary_core",
    "sub_core",
    "pure_support",
  ];

  let {
    operatorId,
    roleIntent,
    roleReport,
    onchange,
  }: {
    operatorId: OperatorId;
    roleIntent: RoleIntent;
    roleReport?: SlotRoleReport;
    onchange: (next: RoleIntent) => void;
  } = $props();

  let open = $state(false);
  const operatorLabel = $derived(OPERATOR_META[operatorId].name);

  const resolvedRole = $derived<ResolvedRole>(roleReport?.resolved ?? "sub_core");
  const isAuto = $derived(roleIntent === "auto");
  const shortLabel = $derived(
    isAuto ? RESOLVED_ROLE_LABELS[resolvedRole] : RESOLVED_ROLE_LABELS[roleIntent as ResolvedRole],
  );
  const titleText = $derived(
    isAuto
      ? `自动识别定位: ${RESOLVED_ROLE_LABELS[resolvedRole]}${roleReport?.badge ? ` (${ROLE_BADGE_LABELS[roleReport.badge]})` : ""}`
      : `已手动指定定位: ${ROLE_INTENT_LABELS[roleIntent]}`,
  );
</script>

<ResponsivePopover bind:open title="{operatorLabel} 战术定位" align="end" panelClass="rip-pop">
  {#snippet trigger({ props })}
    <button
      {...props}
      type="button"
      aria-label="{operatorLabel} 战术定位"
      title={titleText}
      class={["rip-btn", !isAuto && "ef-state--locked is-manual"]}
    >
      {#if !isAuto}
        <Lock size={10} />
      {:else}
        <span class="rip-auto-dot" aria-hidden="true"></span>
      {/if}
      <span>{shortLabel}</span>
      <ChevronDown size={11} class="rip-chev" />
    </button>
  {/snippet}

  <button
    type="button"
    class={["ef-menu-item", isAuto && "is-selected"]}
    onclick={() => {
      onchange("auto");
      open = false;
    }}
  >
    <span class="rip-opt-auto"><Sparkles size={12} />自动识别定位</span>
    <small class="rip-opt-sub">{RESOLVED_ROLE_LABELS[resolvedRole]}</small>
  </button>

  <div class="rip-sep"></div>

  {#each MANUAL_ROLES as role (role)}
    <button
      type="button"
      class={["ef-menu-item", roleIntent === role && "is-selected"]}
      onclick={() => {
        onchange(role);
        open = false;
      }}
    >
      <span>指定为{ROLE_INTENT_LABELS[role]}</span>
      {#if roleIntent === role}
        <Lock size={11} />
      {/if}
    </button>
  {/each}
</ResponsivePopover>

<style>
  .rip-btn {
    display: inline-flex;
    height: 2.125rem;
    flex-shrink: 0;
    align-items: center;
    gap: 0.2rem;
    border-width: 1px;
    border-radius: var(--radius-sm);
    padding: 0 0.45rem;
    font-size: 0.72rem;
    font-weight: 600;
    color: var(--ink-secondary);
    white-space: nowrap;
    transition: border-color var(--motion-fast) ease, background-color var(--motion-fast) ease, color var(--motion-fast) ease;
  }
  .rip-btn:not(.ef-state--locked) {
    border-style: solid;
    border-color: var(--border);
    background: var(--surface-subtle);
  }
  .rip-btn:hover:not(.ef-state--locked) {
    border-color: var(--border-strong);
    background: var(--surface-raised);
    color: var(--ink);
  }
  .rip-btn.is-manual {
    font-weight: 700;
    color: var(--ink);
  }
  .rip-auto-dot {
    width: 5px;
    height: 5px;
    border-radius: 999px;
    background: var(--auto);
    flex-shrink: 0;
  }
  :global(.rip-chev) { color: var(--ink-muted); }
  :global(.rip-pop) { width: 12.5rem; padding: 0.25rem; }
  .rip-opt-auto { display: inline-flex; align-items: center; gap: 0.3rem; color: var(--ink); }
  .rip-opt-sub { font-size: 0.6875rem; color: var(--ink-muted); }
  .rip-sep { margin: 0.25rem 0; border-top: 1px solid var(--border-subtle); }
</style>
