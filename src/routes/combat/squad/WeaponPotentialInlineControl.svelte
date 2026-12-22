<script lang="ts">
  import { Minus, Plus } from "@lucide/svelte";
  import ResponsivePopover from "#lib/components/ui/ResponsivePopover.svelte";
  import { formatWeaponPotentialLabel } from "#lib/domains/combat/loadout";
  import { clampInt } from "#lib/utils/math";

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

<div class="wpi-root tabular-nums">
  <button
    type="button"
    disabled={clamped <= 0}
    aria-label="{weaponName} 降低潜能"
    class="wpi-step"
    onclick={() => onchange(Math.max(0, clamped - 1))}
  >
    <Minus size={10} />
  </button>

  <ResponsivePopover bind:open title="{weaponName} 对比潜能" align="center" panelClass="wpi-panel">
    {#snippet trigger({ props })}
      <button
        {...props}
        type="button"
        aria-label="{weaponName} 选择对比潜能"
        class={["wpi-val", isOverridden && "is-overridden"]}
      >
        {formatWeaponPotentialLabel(clamped)}
      </button>
    {/snippet}
    <div class="wpi-grid">
      {#each WEAPON_POTENTIAL_STEPS as pot (pot)}
        <button
          type="button"
          class={["wpi-opt", clamped === pot && "is-active"]}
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
    class="wpi-step wpi-step--r"
    onclick={() => onchange(Math.min(5, clamped + 1))}
  >
    <Plus size={10} />
  </button>
</div>

<style>
  .wpi-root {
    display: inline-flex;
    height: 1.75rem;
    align-items: center;
    border-radius: 4px;
    border: 1px solid var(--border);
    background: var(--surface);
  }
  @media (min-width: 640px) { .wpi-root { height: 1.5rem; } }
  .wpi-step {
    display: inline-flex;
    height: 100%;
    width: 1.5rem;
    align-items: center;
    justify-content: center;
    border: 0;
    border-right: 1px solid var(--border-subtle);
    background: transparent;
    color: var(--ink-secondary);
  }
  .wpi-step--r { border-right: 0; border-left: 1px solid var(--border-subtle); }
  .wpi-step:hover:not(:disabled) { background: var(--surface-subtle); color: var(--ink); }
  .wpi-step:disabled { opacity: 0.3; }
  @media (min-width: 640px) { .wpi-step { width: 1.25rem; } }
  .wpi-val {
    display: inline-flex;
    height: 100%;
    min-width: 2.75rem;
    align-items: center;
    justify-content: center;
    border: 0;
    background: transparent;
    padding: 0 0.375rem;
    font-size: 0.6875rem;
    font-weight: 600;
    color: var(--ink);
  }
  .wpi-val:hover { background: var(--surface-subtle); }
  .wpi-val.is-overridden { background: var(--accent-bg); font-weight: 700; }
  :global(.wpi-panel) { padding: 0.25rem; }
  .wpi-grid { display: grid; grid-template-columns: repeat(6, 1fr); gap: 0.25rem; }
  .wpi-opt {
    height: 2rem; border-radius: 4px; border: 1px solid var(--border-subtle);
    background: transparent; padding: 0 0.4rem; font-size: 0.72rem; font-weight: 500;
    color: var(--ink-secondary); white-space: nowrap;
  }
  .wpi-opt:hover { background: var(--surface-subtle); color: var(--ink); }
  .wpi-opt.is-active { background: var(--ink); border-color: var(--ink); font-weight: 700; color: var(--surface); }
  @media (min-width: 640px) { .wpi-opt { height: 1.5rem; border: 0; font-size: 0.6875rem; } }
</style>
