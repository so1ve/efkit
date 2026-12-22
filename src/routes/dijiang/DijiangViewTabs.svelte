<script lang="ts">
  import { Activity, PieChart, Table2 } from "@lucide/svelte";
  import TabsBar, { type TabItem } from "#lib/components/ui/TabsBar.svelte";

  export type DijiangTab = "schedule" | "mood" | "clues";

  let {
    value = $bindable<DijiangTab>("schedule"),
    onchange,
  }: {
    value: DijiangTab;
    onchange?: (next: DijiangTab) => void;
  } = $props();

  const TAB_ITEMS: readonly TabItem<DijiangTab>[] = [
    { value: "schedule", label: "两班排班表", icon: Table2 },
    { value: "mood", label: "24h 心情曲线", icon: Activity },
    { value: "clues", label: "线索分布与策略", icon: PieChart },
  ];
</script>

<TabsBar
  bind:value
  items={TAB_ITEMS}
  ariaLabel="排班视图切换"
  variant="underline"
  size="md"
  {onchange}
/>
