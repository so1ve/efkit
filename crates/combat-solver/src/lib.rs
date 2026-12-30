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
use self::plan::solve::solve_combat;
use self::report::replay::replay_combat;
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

pub(crate) fn par_map_with_init<T, S, R, Init, F>(items: Vec<T>, init: Init, f: F) -> Vec<R>
where
    T: Send,
    R: Send,
    Init: Fn() -> S + Sync + Send,
    F: Fn(&mut S, T) -> R + Sync + Send,
{
    use rayon::prelude::*;

    if items.len() <= 1 || !parallel_enabled() {
        let mut state = init();
        return items.into_iter().map(|item| f(&mut state, item)).collect();
    }
    items.into_par_iter().map_init(init, f).collect()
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
        resolved_roles: Vec::new(),
        palette_by_slot: Vec::new(),
    })
}

#[wasm_bindgen]
pub fn solve_combat_json(input_json: &str) -> String {
    json_ffi(input_json, solve, CombatSolveResponse::err)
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

#[cfg(any(test, feature = "bench-support"))]
fn compile_tier_squad(
    req: &CombatSolveRequest,
    tier: &api::TierSolutionReport,
) -> Vec<engine::world::SquadSlotStatic> {
    assert_eq!(req.scenario, api::ScenarioMode::Sustained);
    let mut inputs = req.squad.clone();
    for gear in &tier.squad_loadout {
        let slot = &mut inputs[gear.slot as usize];
        slot.apply_weapon_candidate(&gear.weapon_id);
        slot.equip_ids.clone_from(&gear.equip_ids);
        slot.tactical_item_id.clone_from(&gear.tactical_item_id);
        slot.prebattle_potion_id
            .clone_from(&gear.prebattle_potion_id);
    }
    let panels = compute_squad_panels(&inputs);
    let roles: Vec<api::ResolvedRole> = tier.resolved_roles.iter().map(|r| r.resolved).collect();
    let mut squad = engine::world::compile_squad_static(&inputs, &panels, &roles);
    engine::world::apply_pinned_combo_priority(&mut squad, req.pinned_combo_priority.as_deref());
    squad
}

#[cfg(feature = "bench-support")]
#[doc(hidden)]
pub mod bench_support {
    use super::api::*;
    use super::compile_tier_squad;
    use super::engine::observers::NoopSink;
    use super::engine::scheduler::SimStepper;
    use super::engine::world::SquadSlotStatic;
    use super::operators::MoveList;

    pub struct BenchSquad {
        squad: Vec<SquadSlotStatic>,
        target: TargetInput,
        scenario: ScenarioMode,
        main_control_slot: u8,
    }

    impl BenchSquad {
        pub fn new(req: &CombatSolveRequest, tier: &TierSolutionReport) -> Self {
            Self {
                squad: compile_tier_squad(req, tier),
                target: req.target.clone(),
                scenario: req.scenario,
                main_control_slot: tier.main_control_slot,
            }
        }

        pub fn stepper_after_steps(
            &self,
            program: &[ProgramInstruction],
            step_count: usize,
        ) -> BenchStepper<'_> {
            let ctrl = self.main_control_slot;
            let mut sim = SimStepper::new(&self.squad, &self.target, self.scenario, None, ctrl);
            let mut moves = MoveList::default();
            let mut observers = NoopSink;
            for (i, inst) in program.iter().take(step_count).enumerate() {
                assert!(sim.step_instruction_observed(i, inst, &mut moves, &mut observers));
            }
            BenchStepper(sim)
        }
    }

    pub struct BenchStepper<'a>(SimStepper<'a>);

    impl Clone for BenchStepper<'_> {
        fn clone(&self) -> Self {
            Self(self.0.clone())
        }

        fn clone_from(&mut self, source: &Self) {
            self.0.clone_from(&source.0);
        }
    }

    impl BenchStepper<'_> {
        pub fn combat_ms(&self) -> u64 {
            self.0.world.clock.combat_ms
        }

        pub fn total_damage(&self) -> f64 {
            self.0.world.total_damage
        }
    }
}

#[cfg(test)]
mod equivalence_tests {
    use std::sync::LazyLock;

    use proptest::prelude::*;
    use proptest::sample::{Index, select};
    use proptest::test_runner::FileFailurePersistence;
    use serde::Deserialize;

    use super::api::*;
    use super::catalog::CATALOG;
    use super::compile_tier_squad;
    use super::engine::observers::EventLogSink;
    use super::engine::scheduler::{SimulationResult, execute_program, execute_program_observed};
    use super::engine::world::SquadSlotStatic;
    use super::operators::{MoveList, OperatorId};
    use super::plan::solve::prefix_tape::PrefixTape;

    const RAW_PRESETS_JSON: &str = include_str!("../../../src/lib/data/combat-presets.json");

    const ARCHETYPE_IDS: [&str; 12] = [
        "mifu_skill_chain",
        "arcane_p2_ult",
        "typhoeus_aerial_volley",
        "si_damage_pool",
        "rossi_precise_combo",
        "tangtang_plunge_field",
        "laevatain_enhanced_basic",
        "zhuang_fangyi_enhanced_basic",
        "yvonne_enhanced_basic",
        "guard_counter_enemy_attacks",
        "multi_target_spread",
        "full_auto_gear_consumables",
    ];

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct RawPresetSlot {
        slug: String,
        #[serde(default)]
        override_weapon_id: Option<String>,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct RawPresetDef {
        id: String,
        slots: [RawPresetSlot; 4],
    }

    static PRESETS: LazyLock<Vec<RawPresetDef>> = LazyLock::new(|| {
        serde_json::from_str(RAW_PRESETS_JSON).expect("parse combat-presets.json")
    });

    fn archetype_request(id: &str) -> CombatSolveRequest {
        let preset_id = match id {
            "mifu_skill_chain" => "phys_mifu_argent_flow_crush",
            "arcane_p2_ult" => "natural_arcane_main",
            "typhoeus_aerial_volley" => "natural_typhoeus_super",
            "si_damage_pool" => "cryst_si_last_rite",
            "rossi_precise_combo" => "hybrid_si_rossi_arcane_gilberta",
            "tangtang_plunge_field" => "cryst_si_tangtang_arcane_xaihi",
            "laevatain_enhanced_basic" | "full_auto_gear_consumables" => "fire_laevatain_si",
            "zhuang_fangyi_enhanced_basic" => "pulse_zhuang_fangyi_conduct",
            "yvonne_enhanced_basic" => "cryst_si_yvonne_tangtang",
            "guard_counter_enemy_attacks" => "cryst_budget_estella_snowshine",
            "multi_target_spread" => "pulse_zhuang_fangyi_arclight_gilberta",
            _ => panic!("unknown archetype: {id}"),
        };
        let preset = PRESETS
            .iter()
            .find(|p| p.id == preset_id)
            .unwrap_or_else(|| panic!("preset {preset_id} not found"));
        let cat = &*CATALOG;
        let default_equips = [
            cat.raw.t4_equips[cat.equips_by_part[0][0]].id.clone(),
            cat.raw.t4_equips[cat.equips_by_part[1][0]].id.clone(),
            cat.raw.t4_equips[cat.equips_by_part[2][0]].id.clone(),
            cat.raw.t4_equips[cat.equips_by_part[2][1]].id.clone(),
        ];
        let squad = preset
            .slots
            .iter()
            .map(|s| {
                let op_id = OperatorId::from_id_or_alias(&s.slug)
                    .unwrap_or_else(|| panic!("unknown slug {}", s.slug));
                let op = cat.resolve_operator(op_id.as_char_id()).unwrap();
                let override_valid = s
                    .override_weapon_id
                    .as_deref()
                    .filter(|wid| cat.raw.weapons.contains_key(*wid));
                let weapon_id = if let Some(wid) = override_valid {
                    wid.to_string()
                } else if let Some(rec) = op.recommended_weapons.first() {
                    rec.clone()
                } else {
                    cat.raw
                        .weapons
                        .values()
                        .filter(|w| w.weapon_type == op.weapon_type)
                        .max_by_key(|w| w.rarity)
                        .map(|w| w.id.clone())
                        .unwrap_or_else(|| op.default_weapon_id.clone())
                };
                SlotLoadoutInput {
                    operator_id: op.id.clone(),
                    level: 90,
                    elite: 4,
                    potential: 0,
                    skill_levels: [12, 12, 12, 12],
                    weapon_id,
                    weapon_level: 90,
                    weapon_ranks: [9, 9, 4],
                    weapon_pool: None,
                    equip_ids: default_equips.clone(),
                    equip_forge: 3,
                    role_intent: RoleIntent::Auto,
                    weapon_locked: override_valid.is_some(),
                    equip_locked: [false; 4],
                    locked_suit_id: None,
                    tactical_item_id: None,
                    tactical_item_locked: false,
                    prebattle_potion_id: None,
                    prebattle_potion_locked: false,
                    extra_atk_pct: 0.0,
                    extra_elem_dmg: 0.0,
                    extra_crit_rate: 0.0,
                    extra_crit_dmg: 0.0,
                    extra_ult_charge: 0.0,
                    extra_arts_intensity: 0.0,
                }
            })
            .collect();
        let enemy = &cat.raw.enemies[0];
        let mut req = CombatSolveRequest {
            squad,
            target: TargetInput {
                enemy_id: enemy.id.clone(),
                level: 90,
                def: enemy.def,
                poise: enemy.poise,
                res: enemy.res.clone(),
                target_count: 1,
                conditions: Default::default(),
            },
            scenario: ScenarioMode::Sustained,
            timed_seconds: 0.0,
            gear_scope: GearScope::KeepWeapons,
            pinned_main_control: None,
            pinned_combo_priority: None,
            weapon_copy_limits: None,
            derived_policies: Vec::new(),
            auto_consumables: false,
            pinned_program: None,
        };
        match id {
            "guard_counter_enemy_attacks" => req.target.conditions.enemy_attacks = true,
            "multi_target_spread" => req.target.target_count = 3,
            "full_auto_gear_consumables" => {
                req.gear_scope = GearScope::WeaponsAndEquips;
                req.auto_consumables = true;
            }
            _ => {}
        }
        req
    }

    struct SnapshotSquad {
        squad: Vec<SquadSlotStatic>,
        target: TargetInput,
        scenario: ScenarioMode,
        main_control_slot: u8,
    }

    impl SnapshotSquad {
        fn new(req: &CombatSolveRequest, tier: &TierSolutionReport) -> Self {
            Self {
                squad: compile_tier_squad(req, tier),
                target: req.target.clone(),
                scenario: req.scenario,
                main_control_slot: tier.main_control_slot,
            }
        }

        fn sink_snapshots(
            &self,
            program: &[ProgramInstruction],
        ) -> [impl PartialEq + std::fmt::Debug; 2] {
            let ordinary = execute_program(
                &self.squad,
                &self.target,
                self.scenario,
                None,
                self.main_control_slot,
                program,
            );
            let logged = execute_program_observed(
                &self.squad,
                &self.target,
                self.scenario,
                None,
                self.main_control_slot,
                program,
                &mut EventLogSink::new(true),
            );
            [ordinary, logged].map(Self::snapshot)
        }

        fn prefix_snapshots<'a>(
            &'a self,
            program: &[ProgramInstruction],
            k: usize,
            suffix: &[ProgramInstruction],
        ) -> [impl PartialEq + std::fmt::Debug; 3] {
            let mut tape = PrefixTape::build(
                &self.squad,
                &self.target,
                self.scenario,
                None,
                self.main_control_slot,
                program.to_vec(),
            );
            let mut edited = program[..k].to_vec();
            edited.extend_from_slice(suffix);
            let full = execute_program(
                &self.squad,
                &self.target,
                self.scenario,
                None,
                self.main_control_slot,
                &edited,
            );
            let mut scratch = Some(tape.checkpoints[program.len()].clone());
            let mut moves = MoveList::default();
            let mut evaluate = |tape: &PrefixTape<'a>, cut: usize| {
                let steps = tape.eval_from(cut, &edited[cut..], &mut scratch, &mut moves);
                let sim = scratch.as_ref().unwrap();
                SimulationResult {
                    world: sim.world.clone(),
                    button_press_count: sim.button_press_count,
                    any_blocked: sim.any_blocked,
                    executed_mask: steps.iter().map(|step| step.executed).collect(),
                }
            };
            let trial = evaluate(&tape, k);
            tape.commit(k, suffix.to_vec());
            assert_eq!(tape.checkpoints.len(), edited.len() + 1);
            [full, trial, evaluate(&tape, edited.len())].map(Self::snapshot)
        }

        fn snapshot(sim: SimulationResult) -> impl PartialEq + std::fmt::Debug {
            let world = &sim.world;
            let slots = world
                .active_slots()
                .iter()
                .map(|s| {
                    (
                        s.energy_milli,
                        s.combo_cd_work_remain_x100,
                        s.ult_cd_until_ms,
                        format!("{:?}", s.ult_intervals),
                    )
                })
                .collect::<Vec<_>>();
            // Include private kit and gear states, inactive slots and all target timers.
            // Derived Debug visits every field, without reading padding or heap addresses.
            (
                world.total_damage.to_bits(),
                world.clock,
                world.sp_milli,
                slots,
                world.target.primary,
                world.target.secondaries().to_vec(),
                format!("{:?}", world.target.attachments),
                format!("{:?}", world.target.damage_pools),
                sim.executed_mask,
                sim.button_press_count,
                sim.any_blocked,
                format!("{world:?}"),
            )
        }
    }

    fn property_config() -> ProptestConfig {
        ProptestConfig {
            cases: 4,
            ..ProptestConfig::with_failure_persistence(FileFailurePersistence::WithSource(
                "proptest-regressions",
            ))
        }
    }

    fn solve_checked(id: &str) -> (CombatSolveRequest, CombatSolveResponse) {
        let req = archetype_request(id);
        let resp = super::solve(&req);
        assert!(resp.ok, "{id}: {:?}", resp.error);
        assert_eq!(resp.tiers.len(), 3, "{id}");
        for tier in &resp.tiers {
            assert!(
                tier.feasible,
                "{id} {:?}: {:?}",
                tier.tier, tier.infeasible_reason
            );
        }
        (req, resp)
    }

    #[test]
    fn prop_prefix_tape_equivalence() {
        let fixed = ["guard_counter_enemy_attacks", "multi_target_spread"].map(solve_checked);
        proptest!(property_config(), |(
            id in select(&ARCHETYPE_IDS),
            edits in prop::collection::vec((any::<Index>(), any::<Index>(), 0..5u8), 4..10),
        )| {
            let random = solve_checked(id);
            for (req, resp) in fixed.iter().chain([&random]) {
                for tier in &resp.tiers {
                    let squad = SnapshotSquad::new(req, tier);
                    let program = &tier.program;
                    for &(cut, position, edit) in &edits {
                        let k = cut.index(program.len() + 1);
                        let mut suffix = program[k..].to_vec();
                        if !suffix.is_empty() {
                            let i = position.index(suffix.len());
                            match edit {
                                0 => suffix.truncate(i),
                                1 => { suffix.remove(i); }
                                2 if suffix.len() > 1 => {
                                    let j = position.index(suffix.len() - 1);
                                    suffix.swap(j, j + 1);
                                }
                                3 => suffix.insert(i, suffix[i].clone()),
                                _ => {
                                    suffix[i].cue = if suffix[i].cue == CueConditionKind::Immediate {
                                        CueConditionKind::OnReady
                                    } else {
                                        CueConditionKind::Immediate
                                    };
                                    suffix[i].cue_value = 0;
                                }
                            }
                        }
                        let [full, trial, committed] = squad.prefix_snapshots(program, k, &suffix);
                        prop_assert_eq!(&full, &trial, "{:?} cut {} edit {}", tier.tier, k, edit);
                        prop_assert_eq!(full, committed, "{:?} commit {}", tier.tier, k);
                    }
                }
            }
        });
    }

    #[test]
    fn prop_noop_and_event_log_sink_equivalence() {
        // Exercise incoming attacks and secondary auras on every run, even with few cases.
        let fixed = ["guard_counter_enemy_attacks", "multi_target_spread"].map(|id| {
            let (req, resp) = solve_checked(id);
            (id, req, resp)
        });
        proptest!(property_config(), |(
            id in select(&ARCHETYPE_IDS),
            cuts in prop::collection::vec(any::<Index>(), 2..6),
        )| {
            let (req, resp) = solve_checked(id);
            let random = (id, req, resp);
            for (id, req, resp) in fixed.iter().chain([&random]) {
                for tier in &resp.tiers {
                    let squad = SnapshotSquad::new(req, tier);
                    let len = tier.program.len();
                    for end in cuts.iter().map(|cut| cut.index(len + 1)).chain([0, len]) {
                        let [ordinary, logged] = squad.sink_snapshots(&tier.program[..end]);
                        prop_assert_eq!(ordinary, logged, "{} {:?} prefix {}", id, tier.tier, end);
                    }
                }
            }
        });
    }
}
