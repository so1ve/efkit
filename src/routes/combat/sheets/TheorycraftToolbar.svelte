<script lang="ts">
  import { Check, Copy } from "@lucide/svelte";
  import SegmentedControl from "#lib/components/ui/SegmentedControl.svelte";
  import TabsBar, { type TabItem } from "#lib/components/ui/TabsBar.svelte";
  import { useClipboardCopy } from "#lib/utils/clipboard.svelte";

  export type SheetSubTab = "mastery" | "charge_tiers" | "weapons" | "suits" | "potentials";
  export type MetricBasis = "personal" | "team";

  const SUB_TAB_ITEMS: readonly TabItem<SheetSubTab>[] = [
    { value: "mastery", label: "专精优先级" },
    { value: "charge_tiers", label: "充能速算" },
    { value: "weapons", label: "武器拉表" },
    { value: "suits", label: "套装拉表" },
    { value: "potentials", label: "潜能阶梯" },
  ];

  const BASIS_OPTIONS: readonly { value: MetricBasis; label: string }[] = [
    { value: "personal", label: "个人伤害%" },
    { value: "team", label: "全队秒伤%" },
  ];

  let {
    subTab = $bindable<SheetSubTab>("mastery"),
    metricBasis = $bindable<MetricBasis>("personal"),
    isComputing = false,
    onRequestMarkdown,
  }: {
    subTab: SheetSubTab;
    metricBasis: MetricBasis;
    isComputing?: boolean;
    onRequestMarkdown: () => Promise<string>;
  } = $props();

  const clipboard = useClipboardCopy();
  const showBasisToggle = $derived(
    subTab === "weapons" || subTab === "suits" || subTab === "potentials",
  );

  async function handleCopy() {
    const md = await onRequestMarkdown();
    if (md) await clipboard.copy(md, "已复制 Markdown 拉表到剪贴板");
  }
</script>

<div class="tct-bar">
  <TabsBar
    bind:value={subTab}
    items={SUB_TAB_ITEMS}
    variant="segment"
    size="sm"
    ariaLabel="切换拉表维度"
  />

  <div class="tct-right">
    {#if isComputing}
      <span class="tct-busy" aria-live="polite"><i></i>计算中</span>
    {/if}
    {#if showBasisToggle}
      <SegmentedControl
        value={metricBasis}
        options={BASIS_OPTIONS}
        ariaLabel="拉表对比口径"
        onchange={(v) => (metricBasis = v)}
      />
    {/if}
    <button type="button" class="ef-btn ef-btn--sm" onclick={handleCopy}>
      {#if clipboard.copied}
        <Check size={13} class="tct-ok" /><span class="tct-ok">已复制</span>
      {:else}
        <Copy size={13} /><span>复制 Markdown</span>
      {/if}
    </button>
  </div>
</div>

<style>
  .tct-bar { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 0.5rem; }
  .tct-right { display: flex; flex-wrap: wrap; align-items: center; gap: 0.375rem; }
  .tct-busy { display: inline-flex; align-items: center; gap: 4px; border-radius: 3px; background: var(--auto-bg); padding: 2px 6px; font-size: 0.656rem; font-weight: 600; color: var(--auto); }
  .tct-busy i { width: 6px; height: 6px; border-radius: 999px; background: var(--auto); }
  :global(.tct-ok) { color: var(--ok); }
</style>
