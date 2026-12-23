import { expect, it, vi } from "vitest";
import { createDefaultCombatState } from "../state";

vi.mock("$app/env", () => ({ browser: false }));
vi.mock("#lib/domains/combat/combat-worker-client", () => ({}));
vi.mock("svelte-sonner", () => ({ toast: {} }));

vi.mock("runed", async (importOriginal) => {
  const runed = await importOriginal<typeof import("runed")>();
  return {
    ...runed,
    PersistedState: class<T> extends runed.PersistedState<T> {
      constructor(key: string, initial: T, options?: ConstructorParameters<typeof runed.PersistedState<T>>[2]) {
        super(key, initial, { ...options, connected: false });
      }
    },
  };
});

it("syncs or clears consumables across the squad in one state edit", async () => {
  const { combatStore } = await import("#lib/stores/combat.svelte");
  const tacticalItemId = "item_dog_1_slimeml_1_1";
  const potionId = "item_agrange_1_erhound_1_sp_1_1";
  const state = createDefaultCombatState();
  state.squad[0].tacticalItemId = tacticalItemId;
  state.squad[0].extraAtkPct = 5;
  combatStore.replaceState(state);

  const beforeSync = combatStore.revision;
  combatStore.applyPrebattlePotionToSquad(potionId);
  expect(combatStore.revision).toBe(beforeSync + 1);
  expect(combatStore.state.squad.map((slot) => slot.prebattlePotionId)).toEqual(Array(4).fill(potionId));
  expect(combatStore.state.squad[0].tacticalItemId).toBe(tacticalItemId);

  combatStore.applyPrebattlePotionToSquad(null);
  expect(combatStore.state.squad.map((slot) => slot.prebattlePotionId)).toEqual(Array(4).fill(null));
  expect(combatStore.state.squad[0].tacticalItemId).toBe(tacticalItemId);

  combatStore.applyPrebattlePotionToSquad(potionId);
  const beforeClear = combatStore.revision;
  combatStore.clearAllConsumables();
  expect(combatStore.revision).toBe(beforeClear + 1);
  for (const slot of combatStore.state.squad) expect(slot).toMatchObject({ tacticalItemId: null, prebattlePotionId: null });
  expect(combatStore.state.squad[0].extraAtkPct).toBe(5);
});
