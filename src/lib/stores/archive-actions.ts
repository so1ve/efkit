import { goto } from "$app/navigation";
import { toast } from "svelte-sonner";
import { buildEfkitArchive, parseImportedArchive } from "#lib/domains/archive";
import { OPERATOR_META, resolveOperatorId, type OperatorId } from "#lib/domains/operators/operators.gen";
import { downloadJson } from "#lib/utils/format";
import { combatStore } from "./combat.svelte";
import { dijiangStore } from "./dijiang.svelte";
import { essenceStore } from "./essence.svelte";
import { inventoryStore } from "./inventory.svelte";
import { plannerStore } from "./planner.svelte";
import { rosterStore } from "./roster.svelte";

export function exportFullArchive(): void {
  const archive = buildEfkitArchive({
    roster: $state.snapshot(rosterStore.roster),
    inventory: $state.snapshot(inventoryStore.items),
    dijiang: $state.snapshot(dijiangStore.config),
    planner: $state.snapshot(plannerStore.state),
    essence: $state.snapshot(essenceStore.state),
    combat: $state.snapshot(combatStore.state),
  });
  downloadJson("efkit-profile.json", archive);
  toast.success("已导出 efkit 完整本地档案");
}

export async function importArchiveFile(file: File): Promise<boolean> {
  try {
    const text = await file.text();
    const { snapshot, summary } = parseImportedArchive(text, {
      roster: $state.snapshot(rosterStore.roster),
      inventory: $state.snapshot(inventoryStore.items),
      dijiang: $state.snapshot(dijiangStore.config),
      planner: $state.snapshot(plannerStore.state),
      essence: $state.snapshot(essenceStore.state),
      combat: $state.snapshot(combatStore.state),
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

export function inspectOperator(idOrName: string): void {
  const id = resolveOperatorId(idOrName);
  if (!id) return;
  void goto(`/operators/${OPERATOR_META[id].slug}`);
}

export function openCombatWithPresetUrl(presetId: string): void {
  void goto(`/combat?preset=${encodeURIComponent(presetId)}`);
}

export function openCombatWithOperatorUrl(operatorId: OperatorId): void {
  void goto(`/combat?op=${encodeURIComponent(OPERATOR_META[operatorId].slug)}`);
}

export function openPlannerForOperator(operatorId: OperatorId, preferredWeaponId?: string): void {
  if (!plannerStore.plannedOperatorIds.has(operatorId)) {
    plannerStore.addOperator(operatorId, undefined, preferredWeaponId);
  }
  void goto("/planner");
}

export function openRosterForOperator(idOrName: string): void {
  const id = resolveOperatorId(idOrName);
  const q = id ? OPERATOR_META[id].name : idOrName;
  void goto(`/roster?q=${encodeURIComponent(q)}`);
}

export function openEssenceForWeapon(weaponId: string): void {
  if (!essenceStore.selectedWeaponIds.includes(weaponId)) {
    essenceStore.toggleSelected(weaponId);
  }
  void goto(`/essence?focus=${encodeURIComponent(weaponId)}`);
}
