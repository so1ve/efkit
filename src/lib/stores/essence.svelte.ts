import { snapshotClone } from "#lib/utils/snapshot.svelte";
import { PersistedState } from "runed";
import { toast } from "svelte-sonner";
import {
  defaultEssenceState,
  getEssenceCatalog,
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
  private readonly persisted = new PersistedState<EssencePlannerState>(
    "efkit:essence",
    defaultEssenceState(),
    {
      serializer: createMemoizedJsonSerializer<EssencePlannerState>({
        label: "基质联刷",
        fallback: () => defaultEssenceState(),
        sanitize: sanitizeEssenceState,
      }),
    },
  );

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
      return getEssenceCatalog().weapons[weaponId]?.name ?? weaponId;
    }
    return weaponId;
  }

  ensureInitialized(fallbackCandidates: readonly string[]): void {
    if (this.persisted.current.initialized) return;
    const valid = isEssenceCatalogLoaded()
      ? fallbackCandidates.filter((id) => Boolean(getEssenceCatalog().weapons[id]))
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
    if (this.persisted.current.selectedWeaponIds.includes(weaponId)) return;
    if (isEssenceCatalogLoaded() && !getEssenceCatalog().weapons[weaponId]) return;
    this.mutate((prev) => ({
      ...prev,
      selectedWeaponIds: [weaponId, ...prev.selectedWeaponIds],
      initialized: true,
    }));
  }

  toggleSelected(weaponId: string): boolean {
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
      (id) => (!catalog || Boolean(catalog.weapons[id])) && !cur.includes(id),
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
