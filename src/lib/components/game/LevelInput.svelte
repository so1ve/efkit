<script lang="ts">
  import UnitNumberInput from "#lib/components/ui/UnitNumberInput.svelte";

  let {
    value,
    min = 1,
    max = 90,
    ariaLabel,
    surface = "raised",
    compact = false,
    onchange,
  }: {
    value: number;
    min?: number;
    max?: number;
    ariaLabel: string;
    surface?: "raised" | "subtle";
    compact?: boolean;
    onchange: (nextLevel: number) => void;
  } = $props();
</script>

<UnitNumberInput
  {value}
  {min}
  {max}
  integer
  prefix="Lv."
  {surface}
  {ariaLabel}
  commitMode="immediate"
  class={compact ? "lv-box is-compact" : "lv-box"}
  inputClass="lv-in"
  {onchange}
/>

<style>
  :global(.lv-box) {
    width: 4.25rem;
    padding: 0 0.5rem;
  }
  :global(.lv-box.is-compact) {
    width: 3.65rem;
    padding: 0 0.375rem;
  }
  :global(.lv-in) {
    width: 1.75rem;
  }
</style>
