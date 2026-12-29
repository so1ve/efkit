import { toast } from "svelte-sonner";
import {
  buildEfkitArchive,
  inspectExternalImport,
  parseImportedArchive,
  type EfkitArchiveSnapshot,
  type ExternalImportInspection,
} from "#lib/domains/archive";
import { ensureShipCatalog } from "#lib/domains/dijiang/catalog";
import { ensureEssenceCatalog } from "#lib/domains/essence/catalog";
import {
  buildEndfieldIsShare,
  type EndfieldIsShareExport,
} from "#lib/domains/integrations/endfield-is";
import { applyMaaEndGraduationToSnapshot } from "#lib/domains/integrations/maaend-essence";
import {
  buildRiicRosterExport,
  buildRiicWorkspaceExport,
} from "#lib/domains/integrations/riic-export";
import {
  applySklandPreviewToSnapshot,
  type SklandApplyOptions,
  type SklandSyncPreview,
} from "#lib/domains/integrations/skland-parser";
import { ensurePlannerCatalog } from "#lib/domains/planner/catalog";
import { ensureWeaponsMeta } from "#lib/domains/weapons/catalog";
import { downloadJson, pickJsonFile } from "#lib/utils/file";
import { snapshotClone } from "#lib/utils/snapshot.svelte";
import { isRealLocalStorageAvailable } from "#lib/utils/storage";
import { combatStore } from "./combat.svelte";
import { dijiangStore } from "./dijiang.svelte";
import { essenceStore } from "./essence.svelte";
import { inventoryStore } from "./inventory.svelte";
import { plannerStore } from "./planner.svelte";
import { rosterStore } from "./roster.svelte";

const ARCHIVE_STORAGE_KEYS = [
  "efkit:roster",
  "efkit:weapons",
  "efkit:inventory",
  "efkit:dijiang",
  "efkit:planner",
  "efkit:essence",
  "efkit:combat",
] as const;

const PERSISTED_STORES = [
  rosterStore,
  inventoryStore,
  dijiangStore,
  plannerStore,
  essenceStore,
  combatStore,
] as const;

function clearAllLastPersistErrors(): void {
  for (const store of PERSISTED_STORES) {
    store.clearLastPersistError();
  }
}

export function captureCurrentSnapshot(): EfkitArchiveSnapshot {
  return {
    roster: snapshotClone(rosterStore.roster),
    weapons: snapshotClone(rosterStore.weapons),
    inventory: snapshotClone(inventoryStore.items),
    dijiang: snapshotClone(dijiangStore.config),
    planner: snapshotClone(plannerStore.state),
    essence: snapshotClone(essenceStore.state),
    combat: snapshotClone(combatStore.state),
  };
}

function applySnapshotToStores(snapshot: EfkitArchiveSnapshot): void {
  rosterStore.replaceRoster(snapshot.roster, snapshot.weapons);
  inventoryStore.replaceAll(snapshot.inventory);
  dijiangStore.updateConfig(snapshot.dijiang);
  plannerStore.replaceState(snapshot.planner);
  essenceStore.replaceState(snapshot.essence);
  combatStore.replaceState(snapshot.combat);
}

function jsonValuesEqual(a: unknown, b: unknown): boolean {
  if (Object.is(a, b)) return true;
  if (typeof a !== typeof b || a === null || b === null) return false;
  if (Array.isArray(a) || Array.isArray(b)) {
    if (!Array.isArray(a) || !Array.isArray(b) || a.length !== b.length) return false;
    for (let i = 0; i < a.length; i++) {
      if (!jsonValuesEqual(a[i], b[i])) return false;
    }
    return true;
  }
  if (typeof a === "object" && typeof b === "object") {
    const recA = a as Record<string, unknown>;
    const recB = b as Record<string, unknown>;
    const keysA = Object.keys(recA).filter((k) => recA[k] !== undefined);
    const keysB = Object.keys(recB).filter((k) => recB[k] !== undefined);
    if (keysA.length !== keysB.length) return false;
    for (const k of keysA) {
      if (!Object.hasOwn(recB, k) || !jsonValuesEqual(recA[k], recB[k])) return false;
    }
    return true;
  }
  return false;
}

function captureRawStorage(storage: Storage): Record<string, string | null> {
  const out: Record<string, string | null> = {};
  for (const key of ARCHIVE_STORAGE_KEYS) {
    try {
      out[key] = storage.getItem(key);
    } catch {
      out[key] = null;
    }
  }
  return out;
}

function restoreRawStorage(
  storage: Storage,
  prevRaw: Record<string, string | null>,
): void {
  for (const key of ARCHIVE_STORAGE_KEYS) {
    try {
      const val = prevRaw[key];
      if (val === null) storage.removeItem(key);
      else storage.setItem(key, val);
    } catch {
      // Best-effort restore for remaining keys
    }
  }
}

export function commitSnapshotAtomically(
  snapshot: EfkitArchiveSnapshot,
  summary: string,
  prevSnapshot = captureCurrentSnapshot(),
): boolean {
  const storageAvailable = isRealLocalStorageAvailable();
  const realStorage = storageAvailable ? globalThis.window.localStorage : null;
  const prevRaw = realStorage ? captureRawStorage(realStorage) : null;

  clearAllLastPersistErrors();

  try {
    applySnapshotToStores(snapshot);

    if (realStorage) {
      let storeWriteErr: unknown = null;
      for (const store of PERSISTED_STORES) {
        if (store.lastPersistError) {
          storeWriteErr = store.lastPersistError;
          break;
        }
      }
      if (storeWriteErr) {
        throw storeWriteErr;
      }

      const expectedEntries: Array<
        [string, unknown, { readonly isMemoryFallback: boolean }]
      > = [
        ["efkit:roster", snapshot.roster, rosterStore],
        ["efkit:weapons", snapshot.weapons, rosterStore],
        ["efkit:inventory", snapshot.inventory, inventoryStore],
        ["efkit:dijiang", snapshot.dijiang, dijiangStore],
        ["efkit:planner", snapshot.planner, plannerStore],
        ["efkit:essence", snapshot.essence, essenceStore],
        ["efkit:combat", snapshot.combat, combatStore],
      ];

      for (const [key, expected, store] of expectedEntries) {
        if (store.isMemoryFallback) continue;
        const raw = realStorage.getItem(key);
        let persisted = false;
        if (raw !== null) {
          try {
            persisted = jsonValuesEqual(JSON.parse(raw), expected);
          } catch {
            persisted = false;
          }
        }
        if (!persisted) {
          realStorage.setItem(key, JSON.stringify(expected));
          const recheck = realStorage.getItem(key);
          if (recheck === null || !jsonValuesEqual(JSON.parse(recheck), expected)) {
            throw new Error(`本地存储写入校验失败（${key}）`);
          }
        }
      }
    }
  } catch (persistErr) {
    if (realStorage && prevRaw) {
      restoreRawStorage(realStorage, prevRaw);
    }
    applySnapshotToStores(prevSnapshot);
    clearAllLastPersistErrors();
    const isQuota =
      persistErr instanceof Error &&
      (persistErr.name === "QuotaExceededError" || /quota/i.test(persistErr.message));
    toast.error(
      isQuota
        ? "本地存储空间不足，档案导入已回滚，原有数据保持不变"
        : "本地存储写入失败，档案导入已回滚，原有数据保持不变",
    );
    return false;
  }

  if (
    typeof window !== "undefined" &&
    (!storageAvailable || PERSISTED_STORES.some((store) => store.isMemoryFallback))
  ) {
    toast.warning(`${summary}（本地存储不可用，当前仅保存在内存中）`);
  } else {
    toast.success(summary);
  }
  return true;
}

export async function ensureIntegrationCatalogs(): Promise<{
  essenceCatalog: Awaited<ReturnType<typeof ensureEssenceCatalog>>;
  shipCatalog: Awaited<ReturnType<typeof ensureShipCatalog>>;
}> {
  const [essenceCatalog, shipCatalog] = await Promise.all([
    ensureEssenceCatalog(),
    ensureShipCatalog(),
    ensureWeaponsMeta(),
    ensurePlannerCatalog(),
  ]);
  return { essenceCatalog, shipCatalog };
}

export async function inspectExternalInput(
  text: string,
): Promise<ExternalImportInspection> {
  const { essenceCatalog } = await ensureIntegrationCatalogs();
  return inspectExternalImport(text, captureCurrentSnapshot(), {
    essenceCatalog,
    ownedWeaponIds: new Set(rosterStore.ownedWeaponIds),
  });
}

export async function applySklandSync(
  preview: SklandSyncPreview,
  options: SklandApplyOptions,
): Promise<boolean> {
  await ensureIntegrationCatalogs();
  const prev = captureCurrentSnapshot();
  const { snapshot, summary } = applySklandPreviewToSnapshot(prev, preview, options);
  return commitSnapshotAtomically(snapshot, summary, prev);
}

export async function applyMaaEndEssenceGraduation(
  weaponIds: readonly string[],
  syncWeaponRanks = true,
): Promise<boolean> {
  const { essenceCatalog } = await ensureIntegrationCatalogs();
  const prev = captureCurrentSnapshot();
  const { snapshot, summary } = applyMaaEndGraduationToSnapshot(
    prev,
    weaponIds,
    essenceCatalog,
    syncWeaponRanks,
  );
  return commitSnapshotAtomically(snapshot, summary, prev);
}

export function exportFullArchive(): void {
  const archive = buildEfkitArchive(captureCurrentSnapshot());
  downloadJson("efkit-profile.json", archive);
  toast.success("已导出 EFKit 完整本地档案");
}

export async function exportRiicWorkspace(): Promise<void> {
  const shipCatalog = await ensureShipCatalog();
  const payload = buildRiicWorkspaceExport(
    snapshotClone(rosterStore.roster),
    snapshotClone(dijiangStore.config),
    shipCatalog,
  );
  downloadJson("endfield-workspace.json", payload);
  toast.success("已导出 RIIC-Web 完整工作区（endfield-workspace.json）");
}

export async function exportRiicRoster(): Promise<void> {
  const shipCatalog = await ensureShipCatalog();
  const payload = buildRiicRosterExport(
    snapshotClone(rosterStore.roster),
    shipCatalog,
  );
  downloadJson("endfield-roster.json", payload);
  toast.success("已导出 RIIC-Web 干员名册（endfield-roster.json）");
}

export async function buildCurrentEndfieldIsShare(): Promise<EndfieldIsShareExport> {
  const shipCatalog = await ensureShipCatalog();
  return buildEndfieldIsShare(
    snapshotClone(rosterStore.roster),
    snapshotClone(dijiangStore.config),
    shipCatalog,
  );
}

export async function importArchiveFile(file: File): Promise<boolean> {
  const prevSnapshot = captureCurrentSnapshot();
  try {
    const text = await file.text();
    const { snapshot, summary } = parseImportedArchive(text, prevSnapshot);
    return commitSnapshotAtomically(snapshot, summary, prevSnapshot);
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
