pub mod api;
pub(crate) mod build;
pub mod catalog;
pub(crate) mod engine;
pub(crate) mod equipment;
pub mod operators;
pub(crate) mod plan;
pub(crate) mod report;

pub use self::plan::solve::{CoordinatorStepWire, SolveShardResult, SolveShardTask};

use self::api::{
    CombatReplayRequest, CombatReplayResponse, CombatSolveRequest, CombatSolveResponse,
    CombatTablesRequest, CombatTablesResponse, ComputePanelsRequest, ComputePanelsResponse,
};
use self::build::panel::{compute_squad_panels, populate_panel_gear_contributions};
use self::catalog::global_catalog;
use self::plan::contract::{build_squad_palettes, resolve_squad_roles};
use self::plan::solve::{
    exec_worker_shard, replay_combat, seed_worker_env, session_resume, session_start, solve_combat,
};
use self::report::tables::compute_theorycraft_tables;

pub fn compute_panels(req: &ComputePanelsRequest) -> ComputePanelsResponse {
    let cat = global_catalog();
    let compiled = compute_squad_panels(cat, &req.squad);
    let (raw_roles, resolved_roles, derived_policies) =
        resolve_squad_roles(cat, &req.squad, &compiled);
    let palette_by_slot = build_squad_palettes(cat, &req.squad, &compiled, &raw_roles);
    let panels = compiled
        .into_iter()
        .enumerate()
        .map(|(idx, opt)| {
            opt.map(|mut p| {
                if let Some(inp) = req.squad.get(idx) {
                    populate_panel_gear_contributions(cat, inp, p.op_idx, &mut p.report);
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

pub fn solve(req: &CombatSolveRequest) -> CombatSolveResponse {
    let cat = global_catalog();
    solve_combat(cat, req)
}

pub fn replay(req: &CombatReplayRequest) -> CombatReplayResponse {
    let cat = global_catalog();
    replay_combat(cat, req)
}

pub fn compute_tables(req: &CombatTablesRequest) -> CombatTablesResponse {
    let cat = global_catalog();
    compute_theorycraft_tables(cat, req)
}

pub fn solve_session_start(session_id: u32, req: &CombatSolveRequest) -> CoordinatorStepWire {
    let cat = global_catalog();
    session_start(cat, session_id, req)
}

pub fn solve_session_resume(
    session_id: u32,
    results: Vec<SolveShardResult>,
) -> CoordinatorStepWire {
    let cat = global_catalog();
    session_resume(cat, session_id, results)
}

pub fn seed_worker_solve_env(session_id: u32, req: &CombatSolveRequest) -> Result<(), String> {
    let cat = global_catalog();
    seed_worker_env(cat, session_id, req)
}

pub fn exec_worker_solve_shard(
    session_id: u32,
    task: &SolveShardTask,
) -> Result<SolveShardResult, String> {
    let cat = global_catalog();
    exec_worker_shard(cat, session_id, task)
}
