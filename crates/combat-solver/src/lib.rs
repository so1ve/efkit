pub mod analysis;
pub mod api;
pub(crate) mod build;
pub mod catalog;
pub mod compile;
pub mod discovery;
pub(crate) mod engine;
pub mod kits;
pub mod report;
pub mod rules;
pub mod runtime;
pub mod search;

use serde::Serialize;
use serde::de::DeserializeOwned;
use wasm_bindgen::prelude::*;

use self::api::{
    CombatReplayRequest, CombatReplayResponse, CombatTablesRequest, CombatTablesResponse,
    ComputePanelsRequest, ComputePanelsResponse, DerivedPolicyMeta, InstructionActionKind,
    OperatorPaletteReport, PaletteMoveSpecReport,
};
use self::build::panel::{compute_squad_panels, populate_panel_gear_contributions};
use self::engine::world::{SquadSlotStatic, compile_squad_static};
use self::report::replay::{replay_combat, slot_capabilities_for_squad};
use self::report::tables::compute_theorycraft_tables;
use self::rules::StateTags;

pub use self::runtime::parallel::par_map;
#[cfg(target_arch = "wasm32")]
pub use self::runtime::parallel::{init_thread_pool, mark_thread_pool_ready};
pub use self::runtime::{SolveSession, UnifiedSolveSession, solve_query};

fn build_derived_policies_from_ir(squad: &[SquadSlotStatic]) -> Vec<DerivedPolicyMeta> {
    let mut out = Vec::new();
    for s in squad {
        for &key in &s.program.ir.derived_policies {
            out.push(DerivedPolicyMeta {
                key: key.to_string(),
                operator_id: s.operator_id.to_string(),
            });
        }
    }
    out
}

fn build_squad_palettes_from_ir(squad: &[SquadSlotStatic]) -> Vec<OperatorPaletteReport> {
    let any_plunge_field = squad.iter().any(|s| s.program.summary.opens_plunge_field);
    squad
        .iter()
        .map(|s| {
            let mut moves = vec![
                PaletteMoveSpecReport {
                    action: InstructionActionKind::Battle,
                    form_id: None,
                    variant_key: None,
                    cue_hint_key: "spend_1_sp".to_string(),
                    needs_main_control: false,
                },
                PaletteMoveSpecReport {
                    action: InstructionActionKind::Combo,
                    form_id: None,
                    variant_key: None,
                    cue_hint_key: "combo_ready".to_string(),
                    needs_main_control: false,
                },
                PaletteMoveSpecReport {
                    action: InstructionActionKind::Ultimate,
                    form_id: None,
                    variant_key: None,
                    cue_hint_key: "ult_ready".to_string(),
                    needs_main_control: false,
                },
                PaletteMoveSpecReport {
                    action: InstructionActionKind::SwitchController,
                    form_id: None,
                    variant_key: None,
                    cue_hint_key: "switch_controller".to_string(),
                    needs_main_control: false,
                },
            ];
            for extra in &s.program.ir.extra_palette_moves {
                let needs_main_control = s
                    .program
                    .ir
                    .actions
                    .iter()
                    .find(|a| a.form_key == extra.form_id)
                    .is_some_and(|a| !a.tags.contains(StateTags::ALLOW_OFF_FIELD));
                moves.push(PaletteMoveSpecReport {
                    action: extra.action,
                    form_id: (!extra.form_id.is_empty()).then(|| extra.form_id.to_string()),
                    variant_key: (!extra.variant_key.is_empty())
                        .then(|| extra.variant_key.to_string()),
                    cue_hint_key: extra.cue_hint_key.to_string(),
                    needs_main_control,
                });
            }
            if any_plunge_field {
                moves.push(PaletteMoveSpecReport {
                    action: InstructionActionKind::Plunge,
                    form_id: Some("plunge".to_string()),
                    variant_key: Some("plunge".to_string()),
                    cue_hint_key: "plunge_in_field".to_string(),
                    needs_main_control: true,
                });
            }
            OperatorPaletteReport {
                slot: s.slot,
                operator_id: s.operator_id.to_string(),
                moves,
                has_damage_pool: s.program.summary.opens_damage_pool,
                has_plunge_field: s.program.summary.opens_plunge_field,
            }
        })
        .collect()
}

pub fn compute_panels(req: &ComputePanelsRequest) -> ComputePanelsResponse {
    let compiled = compute_squad_panels(&req.squad);
    let squad = compile_squad_static(&req.squad, &compiled);
    let slot_capabilities = slot_capabilities_for_squad(&squad);
    let derived_policies = build_derived_policies_from_ir(&squad);
    let palette_by_slot = build_squad_palettes_from_ir(&squad);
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
        slot_capabilities,
        palette_by_slot,
    }
}

pub fn replay(req: &CombatReplayRequest) -> CombatReplayResponse {
    replay_combat(req)
}

pub fn compute_tables(req: &CombatTablesRequest) -> CombatTablesResponse {
    compute_theorycraft_tables(req)
}

fn json_ffi<Req, Resp>(
    input_json: &str,
    handler: impl FnOnce(&Req) -> Resp,
    on_err: impl FnOnce(api::CombatError) -> Resp,
) -> String
where
    Req: DeserializeOwned,
    Resp: Serialize,
{
    let out = match serde_json::from_str::<Req>(input_json) {
        Ok(req) => handler(&req),
        Err(err) => on_err(api::CombatError::invalid_input(err.to_string())),
    };
    serde_json::to_string(&out).expect("combat FFI response must serialize")
}

#[wasm_bindgen]
pub fn compute_combat_panels_json(input_json: &str) -> String {
    json_ffi(input_json, compute_panels, |error| ComputePanelsResponse {
        ok: false,
        error: Some(error),
        panels: Vec::new(),
        derived_policies: Vec::new(),
        slot_capabilities: Vec::new(),
        palette_by_slot: Vec::new(),
    })
}

#[wasm_bindgen]
pub fn replay_combat_json(input_json: &str) -> String {
    json_ffi(input_json, replay, CombatReplayResponse::err)
}

#[wasm_bindgen]
pub fn compute_combat_tables_json(input_json: &str) -> String {
    json_ffi(input_json, compute_tables, CombatTablesResponse::err)
}

#[wasm_bindgen]
pub fn get_enemy_hp_curve_json(enemy_id: &str) -> String {
    let curve: Vec<f64> = (1..=90)
        .map(|lv| catalog::CATALOG.enemy_hp(enemy_id, lv))
        .collect();
    serde_json::to_string(&curve).expect("enemy HP curve must serialize")
}
