pub mod combat;
pub mod dijiang;

use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub fn compute_combat_panels_json(input_json: &str) -> String {
    let out = match serde_json::from_str::<combat::api::ComputePanelsRequest>(input_json) {
        Ok(req) => combat::compute_panels(&req),
        Err(err) => combat::api::ComputePanelsResponse {
            ok: false,
            error: Some(format!("面板请求解析失败: {err}")),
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
        Err(err) => combat::api::CombatSolveResponse::err(format!("战斗求解参数解析失败: {err}")),
    };
    serde_json::to_string(&out).unwrap()
}

#[wasm_bindgen]
pub fn combat_solve_session_start_json(session_id: u32, input_json: &str) -> String {
    let out = match serde_json::from_str::<combat::api::CombatSolveRequest>(input_json) {
        Ok(req) => combat::solve_session_start(session_id, &req),
        Err(err) => combat::CoordinatorStepWire::err(format!("分片会话参数解析失败: {err}")),
    };
    serde_json::to_string(&out).unwrap()
}

#[wasm_bindgen]
pub fn combat_solve_session_resume_json(session_id: u32, results_json: &str) -> String {
    let out = match serde_json::from_str::<Vec<combat::SolveShardResult>>(results_json) {
        Ok(results) => combat::solve_session_resume(session_id, results),
        Err(err) => combat::CoordinatorStepWire::err(format!("分片结果解析失败: {err}")),
    };
    serde_json::to_string(&out).unwrap()
}

#[wasm_bindgen]
pub fn combat_seed_worker_env_json(session_id: u32, input_json: &str) -> String {
    let res = serde_json::from_str::<combat::api::CombatSolveRequest>(input_json)
        .map_err(|e| format!("Worker请求解析失败: {e}"))
        .and_then(|req| combat::seed_worker_solve_env(session_id, &req));
    match res {
        Ok(()) => serde_json::json!({ "ok": true }).to_string(),
        Err(e) => serde_json::json!({ "ok": false, "error": e }).to_string(),
    }
}

#[wasm_bindgen]
pub fn combat_exec_solve_shard_json(session_id: u32, task_json: &str) -> String {
    let res = serde_json::from_str::<combat::SolveShardTask>(task_json)
        .map_err(|e| format!("分片任务解析失败: {e}"))
        .and_then(|task| combat::exec_worker_solve_shard(session_id, &task));
    match res {
        Ok(out) => serde_json::to_string(&out).unwrap(),
        Err(e) => serde_json::json!({ "error": e }).to_string(),
    }
}

#[wasm_bindgen]
pub fn replay_combat_json(input_json: &str) -> String {
    let out = match serde_json::from_str::<combat::api::CombatReplayRequest>(input_json) {
        Ok(req) => combat::replay(&req),
        Err(err) => combat::api::CombatReplayResponse::err(format!("手排回放参数解析失败: {err}")),
    };
    serde_json::to_string(&out).unwrap()
}

#[wasm_bindgen]
pub fn compute_combat_tables_json(input_json: &str) -> String {
    let out = match serde_json::from_str::<combat::api::CombatTablesRequest>(input_json) {
        Ok(req) => combat::compute_tables(&req),
        Err(err) => combat::api::CombatTablesResponse::err(format!("拉表参数解析失败: {err}")),
    };
    serde_json::to_string(&out).unwrap()
}

#[wasm_bindgen]
pub fn solve_json(input_json: &str) -> String {
    let out = match serde_json::from_str::<dijiang::types::SolveInput>(input_json) {
        Ok(input) => dijiang::solver::solve(&input),
        Err(err) => dijiang::types::SolveOutput::err(format!("输入参数解析失败: {err}")),
    };

    serde_json::to_string(&out).unwrap()
}

#[wasm_bindgen]
pub fn evaluate_manual_json(input_json: &str) -> String {
    let out = match serde_json::from_str::<dijiang::types::EvaluateInput>(input_json) {
        Ok(input) => dijiang::solver::evaluate_manual(&input),
        Err(err) => dijiang::types::SolveOutput::err(format!("手动方案解析失败: {err}")),
    };

    serde_json::to_string(&out).unwrap()
}
