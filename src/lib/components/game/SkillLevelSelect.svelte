<script lang="ts">
  import { formatSkillLevel } from "#lib/utils/format";
  import SelectMenu from "#lib/components/ui/SelectMenu.svelte";

  let {
    value,
    minLevel = 1,
    maxLevel,
    ariaLabel,
    compact = false,
    highlightMastery = false,
    surface = "raised",
    class: className = "",
    onchange,
  }: {
    value: number;
    minLevel?: number;
    maxLevel: number;
    ariaLabel: string;
    compact?: boolean;
    highlightMastery?: boolean;
    surface?: "raised" | "subtle";
    class?: string;
    onchange: (nextLevel: number) => void;
  } = $props();

  const options = $derived.by(() => {
    const hi = Math.max(minLevel, maxLevel);
    return Array.from({ length: hi - minLevel + 1 }, (_, i) => {
      const lv = minLevel + i;
      const formatted = formatSkillLevel(lv);
      return {
        value: lv,
        label: formatted,
      };
    });
  });
</script>

<SelectMenu
  {value}
  {options}
  {ariaLabel}
  {surface}
  {compact}
  highlighted={highlightMastery && value >= 10}
  class={className}
  {onchange}
/>
