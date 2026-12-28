pub mod combat;

use serde::Serialize;
use serde::de::DeserializeOwned;
use wasm_bindgen::prelude::*;

#[cfg(target_arch = "wasm32")]
pub use wasm_bindgen_rayon::init_thread_pool;

#[cfg(target_arch = "wasm32")]
static WASM_THREAD_POOL_READY: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen]
pub fn mark_thread_pool_ready() {
    WASM_THREAD_POOL_READY.store(true, std::sync::atomic::Ordering::Release);
}

fn parallel_enabled() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        WASM_THREAD_POOL_READY.load(std::sync::atomic::Ordering::Acquire)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        true
    }
}

pub(crate) fn par_map<T: Sync, R: Send, F: Fn(&T) -> R + Sync + Send>(items: &[T], f: F) -> Vec<R> {
    use rayon::prelude::*;

    if items.len() <= 1 || !parallel_enabled() {
        return items.iter().map(f).collect();
    }
    items.par_iter().map(f).collect()
}

fn json_ffi<Req, Resp>(
    input_json: &str,
    handler: impl FnOnce(&Req) -> Resp,
    on_err: impl FnOnce(combat::api::CombatError) -> Resp,
) -> String
where
    Req: DeserializeOwned,
    Resp: Serialize,
{
    let out = match serde_json::from_str::<Req>(input_json) {
        Ok(req) => handler(&req),
        Err(err) => on_err(combat::api::CombatError::invalid_input(err.to_string())),
    };
    serde_json::to_string(&out).expect("combat FFI response must serialize")
}

#[wasm_bindgen]
pub fn compute_combat_panels_json(input_json: &str) -> String {
    json_ffi(input_json, combat::compute_panels, |error| {
        combat::api::ComputePanelsResponse {
            ok: false,
            error: Some(error),
            panels: Vec::new(),
            derived_policies: Vec::new(),
            resolved_roles: Vec::new(),
            palette_by_slot: Vec::new(),
        }
    })
}

#[wasm_bindgen]
pub fn solve_combat_json(input_json: &str) -> String {
    json_ffi(
        input_json,
        combat::solve,
        combat::api::CombatSolveResponse::err,
    )
}

#[wasm_bindgen]
pub fn replay_combat_json(input_json: &str) -> String {
    json_ffi(
        input_json,
        combat::replay,
        combat::api::CombatReplayResponse::err,
    )
}

#[wasm_bindgen]
pub fn compute_combat_tables_json(input_json: &str) -> String {
    json_ffi(
        input_json,
        combat::compute_tables,
        combat::api::CombatTablesResponse::err,
    )
}
