import init, {
  combat_exec_solve_shard_json,
  combat_seed_worker_env_json,
  combat_solve_session_resume_json,
  combat_solve_session_start_json,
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

let nextSyncShardSessionId = 1_000_000;

export function solveCombatV2ShardedSync(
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
  const sessionId = ++nextSyncShardSessionId;
  const reqJson = JSON.stringify(req);
  const seedRes = JSON.parse(
    combat_seed_worker_env_json(sessionId, reqJson)
  ) as { ok?: boolean; error?: string };
  if (!seedRes.ok) {
    throw new Error(seedRes.error ?? "Failed to seed sharded solve env");
  }

  let step = JSON.parse(
    combat_solve_session_start_json(sessionId, reqJson)
  ) as {
    ok: boolean;
    error?: string;
    done: boolean;
    tasks?: unknown[];
    response?: CombatSolveV2Response;
  };
  while (step.ok && !step.done) {
    const tasks = step.tasks ?? [];
    const resultsJsonArr = new Array<string>(tasks.length);
    // Execute shards in reverse order to verify completion-order independence
    for (let i = tasks.length - 1; i >= 0; i--) {
      const shardJson = combat_exec_solve_shard_json(
        sessionId,
        JSON.stringify(tasks[i])
      );
      if (shardJson.startsWith('{"error":')) {
        const parsedErr = JSON.parse(shardJson) as { error?: string };
        throw new Error(parsedErr.error ?? "Shard execution error");
      }
      resultsJsonArr[i] = shardJson;
    }
    step = JSON.parse(
      combat_solve_session_resume_json(
        sessionId,
        `[${resultsJsonArr.join(",")}]`
      )
    ) as typeof step;
  }
  if (!step.ok || !step.response) {
    return {
      ok: false,
      error: step.error ?? "WASM 分片求解会话异常结束",
      tiers: [],
      derivedPolicies: [],
      simsEvaluated: 0,
      searchComplete: false,
    };
  }
  return step.response;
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
