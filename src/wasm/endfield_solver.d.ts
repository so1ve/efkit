/* tslint:disable */
/* eslint-disable */

export function combat_exec_solve_shard_json(session_id: number, task_json: string): string;

export function combat_seed_worker_env_json(session_id: number, input_json: string): string;

export function combat_solve_session_resume_json(session_id: number, results_json: string): string;

export function combat_solve_session_start_json(session_id: number, input_json: string): string;

export function compute_combat_panels_json(input_json: string): string;

export function compute_combat_tables_json(input_json: string): string;

export function evaluate_manual_json(input_json: string): string;

export function init_combat_catalog_json(raw_catalog_json: string): string;

export function replay_combat_v2_json(input_json: string): string;

export function solve_combat_v2_json(input_json: string): string;

export function solve_json(input_json: string): string;

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
    readonly memory: WebAssembly.Memory;
    readonly combat_exec_solve_shard_json: (a: number, b: number, c: number) => [number, number];
    readonly combat_seed_worker_env_json: (a: number, b: number, c: number) => [number, number];
    readonly combat_solve_session_resume_json: (a: number, b: number, c: number) => [number, number];
    readonly combat_solve_session_start_json: (a: number, b: number, c: number) => [number, number];
    readonly compute_combat_panels_json: (a: number, b: number) => [number, number];
    readonly compute_combat_tables_json: (a: number, b: number) => [number, number];
    readonly evaluate_manual_json: (a: number, b: number) => [number, number];
    readonly init_combat_catalog_json: (a: number, b: number) => [number, number];
    readonly replay_combat_v2_json: (a: number, b: number) => [number, number];
    readonly solve_combat_v2_json: (a: number, b: number) => [number, number];
    readonly solve_json: (a: number, b: number) => [number, number];
    readonly __wbindgen_externrefs: WebAssembly.Table;
    readonly __wbindgen_malloc: (a: number, b: number) => number;
    readonly __wbindgen_realloc: (a: number, b: number, c: number, d: number) => number;
    readonly __wbindgen_free: (a: number, b: number, c: number) => void;
    readonly __wbindgen_start: () => void;
}

export type SyncInitInput = BufferSource | WebAssembly.Module;

/**
 * Instantiates the given `module`, which can either be bytes or
 * a precompiled `WebAssembly.Module`.
 *
 * @param {{ module: SyncInitInput }} module - Passing `SyncInitInput` directly is deprecated.
 *
 * @returns {InitOutput}
 */
export function initSync(module: { module: SyncInitInput } | SyncInitInput): InitOutput;

/**
 * If `module_or_path` is {RequestInfo} or {URL}, makes a request and
 * for everything else, calls `WebAssembly.instantiate` directly.
 *
 * @param {{ module_or_path: InitInput | Promise<InitInput> }} module_or_path - Passing `InitInput` directly is deprecated.
 *
 * @returns {Promise<InitOutput>}
 */
export default function __wbg_init (module_or_path?: { module_or_path: InitInput | Promise<InitInput> } | InitInput | Promise<InitInput>): Promise<InitOutput>;
