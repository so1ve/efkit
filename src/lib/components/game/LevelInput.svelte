<script lang="ts">
  import UnitNumberInput from "#lib/components/ui/UnitNumberInput.svelte";

  let {
    value,
    min = 1,
    max = 90,
    ariaLabel,
    surface = "raised",
    compact = false,
    warning = false,
    class: className = "",
    onchange,
  }: {
    value: number;
    min?: number;
    max?: number;
    ariaLabel: string;
    surface?: "raised" | "subtle";
    compact?: boolean;
    warning?: boolean;
    class?: string;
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
  class={["lv-box", compact && "is-compact", warning && "is-warn", className]
    .filter(Boolean)
    .join(" ")}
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
  :global(.lv-box.is-warn) {
    border-color: var(--warn);
    background: var(--warn-bg);
  }
  :global(.lv-in) {
    width: 1.75rem;
  }
</style>
