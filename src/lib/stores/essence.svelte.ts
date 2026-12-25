import { snapshotClone } from "#lib/utils/snapshot.svelte";
import { PersistedState } from "runed";
import { toast } from "svelte-sonner";
import { createSafeLocalStorageWindow } from "#lib/domains/archive";
import {
  defaultEssenceState,
  getEssenceCatalog,
  getEssenceWeapon,
  hasEssenceWeapon,
  isEssenceCatalogLoaded,
  sanitizeEssenceState,
  type EssencePlannerState,
} from "#lib/domains/essence/catalog";
import { createMemoizedJsonSerializer } from "#lib/utils/storage";

const DEFAULT_FALLBACK_WEAPONS = [
  "wpn_lance_0017",
  "wpn_sword_0006",
  "wpn_sword_0021",
];

class EssenceStore {
  private readonly storage = createSafeLocalStorageWindow({
    onStorageUnavailable: () => {
      if (typeof window !== "undefined") {
        toast.warning("本地存储不可用，基质联刷已切换为仅内存模式（刷新后不保留）", {
          id: "efkit-storage-unavailable",
        });
      }
    },
  });

  private readonly persisted = new PersistedState<EssencePlannerState>(
    "efkit:essence",
    defaultEssenceState(),
    {
      window: this.storage.window,
      serializer: createMemoizedJsonSerializer<EssencePlannerState>({
        label: "基质联刷",
        fallback: () => defaultEssenceState(),
        sanitize: sanitizeEssenceState,
      }),
    },
  );

  get isMemoryFallback(): boolean {
    return this.storage.state.memoryFallback;
  }

  get lastPersistError(): unknown {
    return this.storage.state.lastWriteError;
  }

  clearLastPersistError(): void {
    this.storage.state.clearLastWriteError();
  }

  get state(): EssencePlannerState {
    return this.persisted.current;
  }

  get selectedWeaponIds(): readonly string[] {
    return this.persisted.current.selectedWeaponIds;
  }

  get graduatedWeaponIds(): readonly string[] {
    return this.persisted.current.graduatedWeaponIds;
  }

  get pendingCount(): number {
    const grad = new Set(this.persisted.current.graduatedWeaponIds);
    return this.persisted.current.selectedWeaponIds.filter((id) => !grad.has(id)).length;
  }

  get mode(): "engrave" | "raw" {
    return this.persisted.current.mode;
  }

  private mutate(updater: (prev: EssencePlannerState) => EssencePlannerState): void {
    const prev = snapshotClone(this.persisted.current);
    this.persisted.current = sanitizeEssenceState(updater(prev));
  }

  private weaponLabel(weaponId: string): string {
    if (isEssenceCatalogLoaded()) {
      return getEssenceWeapon(getEssenceCatalog(), weaponId)?.name ?? weaponId;
    }
    return weaponId;
  }

  /**
   * Re-sanitizes persisted selections once the essence catalog has loaded so invalid
   * or prototype-key weapon IDs saved prior to catalog hydration are purged cleanly.
   */
  reconcileWithCatalog(): void {
    if (!isEssenceCatalogLoaded()) return;
    const prev = snapshotClone(this.persisted.current);
    const clean = sanitizeEssenceState(prev);
    const sameSelected =
      clean.selectedWeaponIds.length === prev.selectedWeaponIds.length &&
      clean.selectedWeaponIds.every((id, i) => id === prev.selectedWeaponIds[i]);
    const sameGraduated =
      clean.graduatedWeaponIds.length === prev.graduatedWeaponIds.length &&
      clean.graduatedWeaponIds.every((id, i) => id === prev.graduatedWeaponIds[i]);
    if (!sameSelected || !sameGraduated) {
      this.persisted.current = clean;
    }
  }

  ensureInitialized(fallbackCandidates: readonly string[]): void {
    this.reconcileWithCatalog();
    if (this.persisted.current.initialized) return;
    const catalog = isEssenceCatalogLoaded() ? getEssenceCatalog() : null;
    const valid = catalog
      ? fallbackCandidates.filter((id) => hasEssenceWeapon(catalog, id))
      : [...fallbackCandidates];
    const seed = valid.length > 0 ? [...new Set(valid)] : DEFAULT_FALLBACK_WEAPONS;
    this.mutate((prev) => ({
      ...prev,
      selectedWeaponIds: seed,
      initialized: true,
    }));
  }

  setMode(mode: "engrave" | "raw"): void {
    this.mutate((prev) => ({ ...prev, mode, initialized: true }));
  }

  toggleGraduated(weaponId: string): boolean {
    if (isEssenceCatalogLoaded() && !hasEssenceWeapon(getEssenceCatalog(), weaponId)) {
      return false;
    }
    const wasGrad = this.persisted.current.graduatedWeaponIds.includes(weaponId);
    this.mutate((prev) => ({
      ...prev,
      graduatedWeaponIds: wasGrad
        ? prev.graduatedWeaponIds.filter((id) => id !== weaponId)
        : [...prev.graduatedWeaponIds, weaponId],
      initialized: true,
    }));
    const label = this.weaponLabel(weaponId);
    toast.success(wasGrad ? `已取消「${label}」基质毕业标记` : `已将「${label}」标为基质已毕业`);
    return !wasGrad;
  }

  ensureSelected(weaponId: string): void {
    if (isEssenceCatalogLoaded() && !hasEssenceWeapon(getEssenceCatalog(), weaponId)) return;
    if (this.persisted.current.selectedWeaponIds.includes(weaponId)) return;
    this.mutate((prev) => ({
      ...prev,
      selectedWeaponIds: [weaponId, ...prev.selectedWeaponIds],
      initialized: true,
    }));
  }

  toggleSelected(weaponId: string): boolean {
    if (isEssenceCatalogLoaded() && !hasEssenceWeapon(getEssenceCatalog(), weaponId)) {
      return false;
    }
    const wasInList = this.persisted.current.selectedWeaponIds.includes(weaponId);
    this.mutate((prev) => ({
      ...prev,
      selectedWeaponIds: wasInList
        ? prev.selectedWeaponIds.filter((id) => id !== weaponId)
        : [weaponId, ...prev.selectedWeaponIds],
      initialized: true,
    }));
    const label = this.weaponLabel(weaponId);
    toast.info(wasInList ? `已将「${label}」移出基质联刷` : `已将「${label}」并入基质联刷`);
    return !wasInList;
  }

  mergeWeapons(weaponIds: readonly string[]): number {
    const cur = this.persisted.current.selectedWeaponIds;
    const catalog = isEssenceCatalogLoaded() ? getEssenceCatalog() : null;
    const missing = [...new Set(weaponIds)].filter(
      (id) => (!catalog || hasEssenceWeapon(catalog, id)) && !cur.includes(id),
    );
    if (missing.length === 0) return 0;
    this.mutate((prev) => ({
      ...prev,
      selectedWeaponIds: [...missing, ...prev.selectedWeaponIds],
      initialized: true,
    }));
    toast.success(`已将 ${missing.length} 把武器并入基质联刷清单`);
    return missing.length;
  }

  reorderSelected(nextIds: string[]): void {
    this.mutate((prev) => ({ ...prev, selectedWeaponIds: nextIds, initialized: true }));
  }

  clearSelected(): void {
    this.mutate((prev) => ({ ...prev, selectedWeaponIds: [], initialized: true }));
  }

  replaceState(next: EssencePlannerState): void {
    this.persisted.current = sanitizeEssenceState(next);
  }
}

export const essenceStore = new EssenceStore();
