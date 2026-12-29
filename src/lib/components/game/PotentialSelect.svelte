<script lang="ts">
  import SelectMenu, { type SelectOption } from "#lib/components/ui/SelectMenu.svelte";
  import {
    clampPotential,
    formatPotentialLabel,
    type OperatorPotential,
  } from "#lib/domains/operators/progression";

  const POTENTIAL_OPTIONS: readonly SelectOption<OperatorPotential>[] = (
    [0, 1, 2, 3, 4, 5] as const
  ).map((p) => ({
    value: p,
    label: p === 5 ? "5潜 (满潜)" : `${p}潜`,
    triggerLabel: formatPotentialLabel(p),
  }));

  let {
    value,
    ariaLabel = "潜能",
    size = "sm",
    surface = "raised",
    highlighted = false,
    compact = false,
    align = "end",
    class: className = "",
    onchange,
  }: {
    value: number;
    ariaLabel?: string;
    size?: "sm" | "md";
    surface?: "raised" | "subtle";
    highlighted?: boolean;
    compact?: boolean;
    align?: "start" | "end";
    class?: string;
    onchange: (next: OperatorPotential) => void;
  } = $props();

  const normalized = $derived(clampPotential(value, 0));
</script>

<SelectMenu
  value={normalized}
  options={POTENTIAL_OPTIONS}
  {ariaLabel}
  {size}
  {surface}
  {highlighted}
  {compact}
  {align}
  class={className}
  {onchange}
/>
