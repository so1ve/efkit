<script lang="ts">
  import { Download, RefreshCw, Share2 } from "@lucide/svelte";
  import ResponsiveModal from "#lib/components/ui/ResponsiveModal.svelte";
  import TabsBar, { type TabItem } from "#lib/components/ui/TabsBar.svelte";
  import { syncHubStore, type SyncHubTab } from "#lib/stores/sync-hub.svelte";
  import ExternalExportPanel from "./sync/ExternalExportPanel.svelte";
  import ExternalImportPanel from "./sync/ExternalImportPanel.svelte";
  import SklandSyncPanel from "./sync/SklandSyncPanel.svelte";

  const TABS: readonly TabItem<SyncHubTab>[] = [
    { value: "skland", label: "森空岛同步", icon: RefreshCw },
    { value: "import", label: "外部工具导入", icon: Download },
    { value: "export", label: "导出与分享", icon: Share2 },
  ];
</script>

<ResponsiveModal
  bind:open={syncHubStore.open}
  maxWidth="44rem"
  title="数据同步与互通"
>
  {#snippet toolbar()}
    <TabsBar
      bind:value={syncHubStore.activeTab}
      items={TABS}
      variant="underline"
      size="md"
      class="sh-tabs"
      ariaLabel="数据同步与互通分类"
    />
  {/snippet}

  {#if syncHubStore.activeTab === "skland"}
    <SklandSyncPanel
      active={syncHubStore.open && syncHubStore.activeTab === "skland"}
      onApplied={() => syncHubStore.close()}
    />
  {:else if syncHubStore.activeTab === "import"}
    <ExternalImportPanel onApplied={() => syncHubStore.close()} />
  {:else}
    <ExternalExportPanel />
  {/if}
</ResponsiveModal>

<style>
  :global(.sh-tabs) {
    margin: -0.25rem -0.25rem -0.55rem;
  }
  :global(.sh-tabs .ef-tabs-list--underline) {
    border-bottom-color: transparent;
  }
</style>
