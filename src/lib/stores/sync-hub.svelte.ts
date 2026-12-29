export type SyncHubTab = "skland" | "import" | "export";

class SyncHubStore {
  open = $state(false);
  activeTab = $state<SyncHubTab>("skland");

  openHub(tab: SyncHubTab = "skland"): void {
    this.activeTab = tab;
    this.open = true;
  }

  close(): void {
    this.open = false;
  }
}

export const syncHubStore = new SyncHubStore();
