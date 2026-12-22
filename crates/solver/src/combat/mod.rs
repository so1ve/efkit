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
use self::build::roles::resolve_squad_roles;
use self::plan::contract::build_squad_palettes;
use self::plan::solve::{
    exec_worker_shard, replay_combat, seed_worker_env, session_resume, session_start, solve_combat,
};
use self::report::tables::compute_theorycraft_tables;

pub fn compute_panels(req: &ComputePanelsRequest) -> ComputePanelsResponse {
    let compiled = compute_squad_panels(&req.squad);
    let (raw_roles, resolved_roles, derived_policies) = resolve_squad_roles(&req.squad, &compiled);
    let palette_by_slot = build_squad_palettes(&req.squad, &compiled, &raw_roles);
    let panels = compiled
        .into_iter()
        .enumerate()
        .map(|(idx, opt)| {
            opt.map(|mut p| {
                if let Some(inp) = req.squad.get(idx) {
                    populate_panel_gear_contributions(inp, p.op_idx, &mut p.report);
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
    solve_combat(req)
}

pub fn replay(req: &CombatReplayRequest) -> CombatReplayResponse {
    replay_combat(req)
}

pub fn compute_tables(req: &CombatTablesRequest) -> CombatTablesResponse {
    compute_theorycraft_tables(req)
}

pub fn solve_session_start(session_id: u32, req: &CombatSolveRequest) -> CoordinatorStepWire {
    session_start(session_id, req)
}

pub fn solve_session_resume(
    session_id: u32,
    results: Vec<SolveShardResult>,
) -> CoordinatorStepWire {
    session_resume(session_id, results)
}

pub fn seed_worker_solve_env(session_id: u32, req: &CombatSolveRequest) -> Result<(), String> {
    seed_worker_env(session_id, req)
}

pub fn exec_worker_solve_shard(
    session_id: u32,
    task: &SolveShardTask,
) -> Result<SolveShardResult, String> {
    exec_worker_shard(session_id, task)
}
