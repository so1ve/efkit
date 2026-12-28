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

#[doc(hidden)]
pub mod bench_support {
    use super::api::*;
    use super::compute_squad_panels;
    use super::engine::observers::{EventLogSink, NoopSink};
    use super::engine::scheduler::SimStepper;
    use super::engine::world::{SquadSlotStatic, compile_squad_static};
    use super::operators::MoveList;

    pub struct BenchSquad {
        squad: Vec<SquadSlotStatic>,
        target: TargetInput,
        scenario: ScenarioMode,
        main_control_slot: u8,
    }

    impl BenchSquad {
        pub fn new(req: &CombatSolveRequest, tier: &TierSolutionReport) -> Self {
            assert_eq!(req.scenario, ScenarioMode::Sustained);
            let mut inputs = req.squad.clone();
            for gear in &tier.squad_loadout {
                let slot = &mut inputs[gear.slot as usize];
                slot.weapon_id.clone_from(&gear.weapon_id);
                slot.equip_ids.clone_from(&gear.equip_ids);
                slot.tactical_item_id.clone_from(&gear.tactical_item_id);
                slot.prebattle_potion_id
                    .clone_from(&gear.prebattle_potion_id);
            }
            let panels = compute_squad_panels(&inputs);
            let roles = tier.resolved_roles.iter().map(|r| (r.resolved, r.badge));
            Self {
                squad: compile_squad_static(&inputs, &panels, &roles.collect::<Vec<_>>()),
                target: req.target.clone(),
                scenario: req.scenario,
                main_control_slot: tier.main_control_slot,
            }
        }

        pub fn sink_snapshots(
            &self,
            program: &[ProgramInstruction],
        ) -> [impl PartialEq + std::fmt::Debug; 2] {
            use super::engine::scheduler::{execute_program, execute_program_observed};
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

        pub fn prefix_snapshots<'a>(
            &'a self,
            program: &[ProgramInstruction],
            k: usize,
            suffix: &[ProgramInstruction],
        ) -> [impl PartialEq + std::fmt::Debug; 3] {
            use super::engine::scheduler::{SimulationResult, execute_program};
            use super::plan::solve::prefix_tape::PrefixTape;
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

        fn snapshot(
            sim: super::engine::scheduler::SimulationResult,
        ) -> impl PartialEq + std::fmt::Debug {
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
