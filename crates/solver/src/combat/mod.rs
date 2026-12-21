pub mod api;
pub mod build;
pub mod catalog;
pub mod engine;
pub mod equipment;
pub mod operators;
pub mod plan;
pub mod report;

use self::api::{
    CombatReplayV2Request, CombatReplayV2Response, CombatSolveV2Request, CombatSolveV2Response,
    CombatTablesV2Request, CombatTablesV2Response, ComputePanelsRequest, ComputePanelsResponse,
    Elem,
};
use self::build::panel::{compute_squad_panels, populate_panel_gear_contributions};
use self::catalog::{global_catalog, init_global_catalog};
use self::plan::contract::{build_squad_palettes, resolve_squad_roles};
use self::plan::solve::{
    CoordinatorStepWire, SolveShardResult, SolveShardTask, exec_worker_shard_v2, replay_combat_v2,
    seed_worker_env_v2, session_resume_v2, session_start_v2, solve_combat_v2,
};
use self::report::tables::compute_theorycraft_tables;

pub fn init_catalog(raw_json: &str) -> Result<(), String> {
    init_global_catalog(raw_json)
}

pub fn compute_panels(req: &ComputePanelsRequest) -> ComputePanelsResponse {
    let cat = match global_catalog() {
        Ok(c) => c,
        Err(e) => {
            return ComputePanelsResponse {
                ok: false,
                error: Some(e),
                panels: Vec::new(),
                derived_policies: Vec::new(),
                resolved_roles: Vec::new(),
                palette_by_slot: Vec::new(),
            };
        }
    };
    let compiled = compute_squad_panels(cat, &req.squad);
    let (raw_roles, resolved_roles, derived_policies) =
        resolve_squad_roles(cat, &req.squad, &compiled);
    let palette_by_slot = build_squad_palettes(cat, &req.squad, &compiled, &raw_roles);
    let slot0_elem = compiled
        .first()
        .and_then(|p| p.as_ref())
        .map(|p| p.report.element)
        .unwrap_or(Elem::Physical);
    let panels = compiled
        .into_iter()
        .enumerate()
        .map(|(idx, opt)| {
            opt.map(|mut p| {
                if let Some(inp) = req.squad.get(idx) {
                    populate_panel_gear_contributions(
                        cat,
                        inp,
                        idx as u8,
                        slot0_elem,
                        p.op_idx,
                        &mut p.report,
                    );
                }
                p.report
            })
        })
        .collect();
    ComputePanelsResponse {
        ok: true,
        error: None,
        panels,
        derived_policies,
        resolved_roles,
        palette_by_slot,
    }
}

pub fn solve_v2(req: &CombatSolveV2Request) -> CombatSolveV2Response {
    let cat = match global_catalog() {
        Ok(c) => c,
        Err(e) => return CombatSolveV2Response::err(e),
    };
    solve_combat_v2(cat, req)
}

pub fn replay_v2(req: &CombatReplayV2Request) -> CombatReplayV2Response {
    let cat = match global_catalog() {
        Ok(c) => c,
        Err(e) => return CombatReplayV2Response::err(e),
    };
    replay_combat_v2(cat, req)
}

pub fn compute_tables_v2(req: &CombatTablesV2Request) -> CombatTablesV2Response {
    let cat = match global_catalog() {
        Ok(c) => c,
        Err(e) => return CombatTablesV2Response::err(e),
    };
    compute_theorycraft_tables(cat, req)
}

pub fn solve_session_start(session_id: u32, req: &CombatSolveV2Request) -> CoordinatorStepWire {
    let cat = match global_catalog() {
        Ok(c) => c,
        Err(e) => return CoordinatorStepWire::err(e),
    };
    session_start_v2(cat, session_id, req)
}

pub fn solve_session_resume(
    session_id: u32,
    results: Vec<SolveShardResult>,
) -> CoordinatorStepWire {
    let cat = match global_catalog() {
        Ok(c) => c,
        Err(e) => return CoordinatorStepWire::err(e),
    };
    session_resume_v2(cat, session_id, results)
}

pub fn seed_worker_solve_env(session_id: u32, req: &CombatSolveV2Request) -> Result<(), String> {
    let cat = global_catalog()?;
    seed_worker_env_v2(cat, session_id, req)
}

pub fn exec_worker_solve_shard(
    session_id: u32,
    task: &SolveShardTask,
) -> Result<SolveShardResult, String> {
    let cat = global_catalog()?;
    exec_worker_shard_v2(cat, session_id, task)
}
