pub mod api;
pub(crate) mod build;
pub mod catalog;
pub(crate) mod engine;
pub(crate) mod equipment;
pub mod operators;
pub(crate) mod plan;
pub(crate) mod report;

use self::api::{
    CombatReplayRequest, CombatReplayResponse, CombatSolveRequest, CombatSolveResponse,
    CombatTablesRequest, CombatTablesResponse, ComputePanelsRequest, ComputePanelsResponse,
};
use self::build::panel::{compute_squad_panels, populate_panel_gear_contributions};
use self::build::roles::resolve_squad_roles;
use self::plan::contract::build_squad_palettes;
use self::plan::solve::{replay_combat, solve_combat};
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
