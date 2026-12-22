import { toast } from "svelte-sonner";
import { buildEfkitArchive, parseImportedArchive } from "#lib/domains/archive";
import { pickJsonFile } from "#lib/utils/file";
import { downloadJson } from "#lib/utils/format";
import { snapshotClone } from "#lib/utils/snapshot.svelte";
import { combatStore } from "./combat.svelte";
import { dijiangStore } from "./dijiang.svelte";
import { essenceStore } from "./essence.svelte";
import { inventoryStore } from "./inventory.svelte";
import { plannerStore } from "./planner.svelte";
import { rosterStore } from "./roster.svelte";

export function exportFullArchive(): void {
  const archive = buildEfkitArchive({
    roster: snapshotClone(rosterStore.roster),
    inventory: snapshotClone(inventoryStore.items),
    dijiang: snapshotClone(dijiangStore.config),
    planner: snapshotClone(plannerStore.state),
    essence: snapshotClone(essenceStore.state),
    combat: snapshotClone(combatStore.state),
  });
  downloadJson("efkit-profile.json", archive);
  toast.success("已导出 efkit 完整本地档案");
}

export async function importArchiveFile(file: File): Promise<boolean> {
  try {
    const text = await file.text();
    const { snapshot, summary } = parseImportedArchive(text, {
      roster: snapshotClone(rosterStore.roster),
      inventory: snapshotClone(inventoryStore.items),
      dijiang: snapshotClone(dijiangStore.config),
      planner: snapshotClone(plannerStore.state),
      essence: snapshotClone(essenceStore.state),
      combat: snapshotClone(combatStore.state),
    });
    rosterStore.replaceRoster(snapshot.roster);
    inventoryStore.replaceAll(snapshot.inventory);
    dijiangStore.updateConfig(snapshot.dijiang);
    plannerStore.replaceState(snapshot.planner);
    essenceStore.replaceState(snapshot.essence);
    combatStore.replaceState(snapshot.combat);
    toast.success(summary);
    return true;
  } catch (err) {
    toast.error(err instanceof Error ? err.message : "JSON 档案导入失败");
    return false;
  }
}

export async function promptImportArchive(): Promise<boolean> {
  const file = await pickJsonFile();
  if (!file) return false;
  return importArchiveFile(file);
}
