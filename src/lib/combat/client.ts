import init, {
  compute_combat_panels_json,
  compute_combat_tables_json,
  init_combat_catalog_json,
  initSync,
  replay_combat_v2_json,
  solve_combat_v2_json,
  type SyncInitInput,
} from "../../wasm/endfield_solver.js";
import { RAW_COMBAT_CATALOG_JSON } from "./catalog";
import type {
  CombatReplayV2Request,
  CombatReplayV2Response,
  CombatSolveV2Request,
  CombatSolveV2Response,
  CombatTablesV2Request,
  CombatTablesV2Response,
  ComputePanelsResponse,
  SlotLoadoutState,
} from "./types";

let wasmReady = false;
let initPromise: Promise<void> | null = null;
let compiledModule: WebAssembly.Module | null = null;

function ensureCatalogSeeded(): void {
  const raw = init_combat_catalog_json(RAW_COMBAT_CATALOG_JSON);
  const parsed = JSON.parse(raw) as { ok?: boolean; error?: string };
  if (!parsed.ok) {
    throw new Error(parsed.error ?? "Rust combat catalog initialization failed");
  }
}

export function initCombatWasmSync(module: SyncInitInput): void {
  if (module instanceof WebAssembly.Module) {
    compiledModule = module;
  }
  if (wasmReady) return;
  initSync({ module });
  ensureCatalogSeeded();
  wasmReady = true;
}

export async function ensureCombatWasmReady(): Promise<void> {
  if (wasmReady) return;
  if (!initPromise) {
    initPromise = (async () => {
      if (typeof fetch === "function" && typeof WebAssembly !== "undefined") {
        try {
          const wasmUrl = new URL(
            "../../wasm/endfield_solver_bg.wasm",
            import.meta.url
          );
          const mod =
            typeof WebAssembly.compileStreaming === "function"
              ? await WebAssembly.compileStreaming(fetch(wasmUrl)).catch(
                  async () =>
                    WebAssembly.compile(await (await fetch(wasmUrl)).arrayBuffer())
                )
              : await WebAssembly.compile(
                  await (await fetch(wasmUrl)).arrayBuffer()
                );
          compiledModule = mod;
          initSync({ module: mod });
          ensureCatalogSeeded();
          wasmReady = true;
          return;
        } catch {
          // Fall back to default wasm-bindgen init below
        }
      }
      await init();
      ensureCatalogSeeded();
      wasmReady = true;
    })();
  }
  await initPromise;
}

export function getCompiledCombatWasmModule(): WebAssembly.Module | null {
  return compiledModule;
}

export function isCombatWasmReady(): boolean {
  return wasmReady;
}

export function computeCombatPanelsSync(
  squad: readonly SlotLoadoutState[]
): ComputePanelsResponse {
  if (!wasmReady) {
    return {
      ok: false,
      error: "WASM 尚未就绪",
      panels: squad.map(() => null),
      derivedPolicies: [],
      resolvedRoles: [],
      paletteBySlot: [],
    };
  }
  const raw = compute_combat_panels_json(JSON.stringify({ squad }));
  return JSON.parse(raw) as ComputePanelsResponse;
}

export function solveCombatV2Sync(
  req: CombatSolveV2Request
): CombatSolveV2Response {
  if (!wasmReady) {
    return {
      ok: false,
      error: "WASM 尚未就绪",
      tiers: [],
      derivedPolicies: [],
      simsEvaluated: 0,
      searchComplete: false,
    };
  }
  const raw = solve_combat_v2_json(JSON.stringify(req));
  return JSON.parse(raw) as CombatSolveV2Response;
}

export function replayCombatV2Sync(
  req: CombatReplayV2Request
): CombatReplayV2Response {
  if (!wasmReady) {
    return {
      ok: false,
      error: "WASM 尚未就绪",
    };
  }
  const raw = replay_combat_v2_json(JSON.stringify(req));
  return JSON.parse(raw) as CombatReplayV2Response;
}

export function computeCombatTablesSync(
  req: CombatTablesV2Request
): CombatTablesV2Response {
  if (!wasmReady) {
    return {
      ok: false,
      error: "WASM 尚未就绪",
      focusOperatorId: "",
      focusOperator: "",
      requiredChargeEff: 1.0,
      chargeRows: [],
      weaponRows: [],
      suitRows: [],
      potentialRows: [],
    };
  }
  const raw = compute_combat_tables_json(JSON.stringify(req));
  return JSON.parse(raw) as CombatTablesV2Response;
}
