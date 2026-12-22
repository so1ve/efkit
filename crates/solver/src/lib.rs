pub mod combat;
pub mod dijiang;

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

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn par_map<T: Sync, R: Send, F: Fn(&T) -> R + Sync + Send>(items: &[T], f: F) -> Vec<R> {
    use rayon::prelude::*;

    if items.len() <= 1 {
        return items.iter().map(f).collect();
    }
    items.par_iter().map(f).collect()
}

#[cfg(target_arch = "wasm32")]
pub(crate) fn par_map<T: Sync, R: Send, F: Fn(&T) -> R + Sync + Send>(items: &[T], f: F) -> Vec<R> {
    use rayon::prelude::*;

    if items.len() <= 1 || !WASM_THREAD_POOL_READY.load(std::sync::atomic::Ordering::Acquire) {
        return items.iter().map(f).collect();
    }
    items.par_iter().map(f).collect()
}

#[wasm_bindgen]
pub fn compute_combat_panels_json(input_json: &str) -> String {
    let out = match serde_json::from_str::<combat::api::ComputePanelsRequest>(input_json) {
        Ok(req) => combat::compute_panels(&req),
        Err(err) => combat::api::ComputePanelsResponse {
            ok: false,
            error: Some(combat::api::CombatError::invalid_input(err.to_string())),
            panels: Vec::new(),
            derived_policies: Vec::new(),
            resolved_roles: Vec::new(),
            palette_by_slot: Vec::new(),
        },
    };
    serde_json::to_string(&out).unwrap()
}

#[wasm_bindgen]
pub fn solve_combat_json(input_json: &str) -> String {
    let out = match serde_json::from_str::<combat::api::CombatSolveRequest>(input_json) {
        Ok(req) => combat::solve(&req),
        Err(err) => combat::api::CombatSolveResponse::err(combat::api::CombatError::invalid_input(
            err.to_string(),
        )),
    };
    serde_json::to_string(&out).unwrap()
}

#[wasm_bindgen]
pub fn replay_combat_json(input_json: &str) -> String {
    let out = match serde_json::from_str::<combat::api::CombatReplayRequest>(input_json) {
        Ok(req) => combat::replay(&req),
        Err(err) => combat::api::CombatReplayResponse::err(
            combat::api::CombatError::invalid_input(err.to_string()),
        ),
    };
    serde_json::to_string(&out).unwrap()
}

#[wasm_bindgen]
pub fn compute_combat_tables_json(input_json: &str) -> String {
    let out = match serde_json::from_str::<combat::api::CombatTablesRequest>(input_json) {
        Ok(req) => combat::compute_tables(&req),
        Err(err) => combat::api::CombatTablesResponse::err(
            combat::api::CombatError::invalid_input(err.to_string()),
        ),
    };
    serde_json::to_string(&out).unwrap()
}

#[wasm_bindgen]
pub fn solve_json(input_json: &str) -> String {
    let out = match serde_json::from_str::<dijiang::types::SolveInput>(input_json) {
        Ok(input) => dijiang::solver::solve(&input),
        Err(err) => dijiang::types::SolveOutput::err(dijiang::types::DijiangError::invalid_input(
            err.to_string(),
        )),
    };

    serde_json::to_string(&out).unwrap()
}

#[wasm_bindgen]
pub fn evaluate_manual_json(input_json: &str) -> String {
    let out = match serde_json::from_str::<dijiang::types::EvaluateInput>(input_json) {
        Ok(input) => dijiang::solver::evaluate_manual(&input),
        Err(err) => dijiang::types::SolveOutput::err(dijiang::types::DijiangError::invalid_input(
            err.to_string(),
        )),
    };

    serde_json::to_string(&out).unwrap()
}
