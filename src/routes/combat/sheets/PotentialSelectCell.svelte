<script lang="ts">
  import { clampInt } from "#lib/utils/math";
  import { Minus, Plus } from "@lucide/svelte";
  import ResponsivePopover from "#lib/components/ui/ResponsivePopover.svelte";
  import { formatWeaponPotentialLabel } from "#lib/domains/operators/progression";

  const WEAPON_POTENTIAL_STEPS = [0, 1, 2, 3, 4, 5] as const;

  let {
    weaponName,
    value,
    isOverridden = false,
    onchange,
  }: {
    weaponName: string;
    value: number;
    isOverridden?: boolean;
    onchange: (nextPotential: number) => void;
  } = $props();

  let open = $state(false);
  const clamped = $derived(clampInt(value, 0, 5, 0));
</script>

<div class="psc-root tabular-nums">
  <button
    type="button"
    disabled={clamped <= 0}
    aria-label="{weaponName} 降低潜能"
    class="psc-step"
    onclick={() => onchange(Math.max(0, clamped - 1))}
  >
    <Minus size={10} />
  </button>

  <ResponsivePopover bind:open title="{weaponName} 对比潜能" align="center" panelClass="psc-panel">
    {#snippet trigger({ props })}
      <button
        {...props}
        type="button"
        aria-label="{weaponName} 选择对比潜能"
        class={["psc-val", isOverridden && "is-overridden"]}
      >
        {formatWeaponPotentialLabel(clamped)}
      </button>
    {/snippet}
    <div class="psc-grid" role="group" aria-label="{weaponName} 对比潜能选项">
      {#each WEAPON_POTENTIAL_STEPS as pot (pot)}
        <button
          type="button"
          aria-pressed={clamped === pot}
          class={["psc-opt", clamped === pot && "is-active"]}
          onclick={() => {
            onchange(pot);
            open = false;
          }}
        >
          {formatWeaponPotentialLabel(pot)}
        </button>
      {/each}
    </div>
  </ResponsivePopover>

  <button
    type="button"
    disabled={clamped >= 5}
    aria-label="{weaponName} 提升潜能"
    class="psc-step psc-step--r"
    onclick={() => onchange(Math.min(5, clamped + 1))}
  >
    <Plus size={10} />
  </button>
</div>

<style>
  .psc-root { display: inline-flex; height: 1.75rem; align-items: center; border-radius: var(--radius-sm); border: 1px solid var(--border); background: var(--surface); }
  @media (min-width: 640px) { .psc-root { height: 1.5rem; } }
  .psc-step { display: inline-flex; height: 100%; width: 1.5rem; align-items: center; justify-content: center; border: 0; border-right: 1px solid var(--border-subtle); background: transparent; color: var(--ink-secondary); }
  .psc-step--r { border-right: 0; border-left: 1px solid var(--border-subtle); }
  .psc-step:hover:not(:disabled) { background: var(--surface-subtle); color: var(--ink); }
  .psc-step:disabled { opacity: 0.3; cursor: not-allowed; }
  .psc-val { display: inline-flex; height: 100%; min-width: 2.75rem; align-items: center; justify-content: center; border: 0; background: transparent; padding: 0 0.375rem; font-size: 0.6875rem; font-weight: 600; color: var(--ink); }
  .psc-val:hover { background: var(--surface-subtle); }
  .psc-val.is-overridden { background: var(--accent-bg); font-weight: 700; }
  :global(.psc-panel) { padding: 0.25rem; }
  .psc-grid { display: grid; grid-template-columns: repeat(6, 1fr); gap: 0.25rem; }
  .psc-opt { height: 2rem; border-radius: var(--radius-sm); border: 1px solid var(--border-subtle); background: transparent; padding: 0 0.4rem; font-size: 0.72rem; font-weight: 500; color: var(--ink-secondary); white-space: nowrap; }
  .psc-opt:hover { background: var(--surface-subtle); color: var(--ink); }
  .psc-opt.is-active { background: var(--ink); border-color: var(--ink); font-weight: 700; color: var(--surface); }
  @media (min-width: 640px) { .psc-opt { height: 1.5rem; border: 0; font-size: 0.6875rem; } }
</style>
