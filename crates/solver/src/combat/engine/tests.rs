mod consumables;
mod operators_ak;
mod operators_lz;

use super::damage::{BuffOrigin, upsert_buff};
use super::observers::{SimObservers, TraceSink};
use super::reactions::*;
use super::scheduler::{SimStepper, SimulationResult, execute_program_observed};
use super::world::{SquadSlotStatic, WorldState, compile_squad_static};
use crate::combat::api::*;
use crate::combat::build::panel::compute_squad_panels;
use crate::combat::catalog::CATALOG;
use crate::combat::equipment::suits::CompiledSuitPassive;
use crate::combat::operators::*;
use InstructionActionKind::{Battle, Combo, Hold, Ultimate};
use ScenarioMode::{HotBurst, Sustained};

pub fn input(key: &str) -> SlotLoadoutInput {
    let op = CATALOG.resolve_operator(key);
    SlotLoadoutInput {
        operator_id: op.map(|o| o.id.clone()).unwrap_or_default(),
        level: 90,
        elite: 4,
        potential: 0,
        skill_levels: [12; 4],
        weapon_id: op.map(|o| o.default_weapon_id.clone()).unwrap_or_default(),
        weapon_level: 90,
        weapon_ranks: [1; 3],
        equip_ids: Default::default(),
        equip_forge: 0,
        role_intent: RoleIntent::Auto,
        weapon_locked: false,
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
}

fn compile(inputs: &[SlotLoadoutInput]) -> Vec<SquadSlotStatic> {
    let panels = compute_squad_panels(inputs);
    let mut team = compile_squad_static(inputs, &panels, &[]);
    for s in &mut team {
        s.panel.weapon_passive = Default::default();
        s.panel.arts_intensity_f64 = 0.0;
        s.panel.report.poise_bonus = 0.0;
        s.panel.report.ult_charge_eff = 1.0;
    }
    team
}

fn squad(names: &[&str]) -> Vec<SquadSlotStatic> {
    compile(&names.iter().map(|key| input(key)).collect::<Vec<_>>())
}

pub fn target() -> TargetInput {
    TargetInput {
        enemy_id: "dummy_standard".into(),
        poise: 10000.0,
        ..Default::default()
    }
}

pub fn press(slot: u8, action: InstructionActionKind) -> ProgramInstruction {
    ProgramInstruction {
        slot,
        action,
        operator_id: String::new(),
        form_id: None,
        cue: CueConditionKind::OnReady,
        cue_value: 0,
        hold_kind: None,
        hold_ms: None,
        section: SectionKind::BurstPayoff,
        loop_round: 0,
    }
}

fn potential(key: &str, potential: u8) -> SlotLoadoutInput {
    SlotLoadoutInput {
        potential,
        ..input(key)
    }
}

fn form(slot: u8, action: InstructionActionKind, id: &str) -> ProgramInstruction {
    ProgramInstruction {
        form_id: Some(id.into()),
        ..press(slot, action)
    }
}

fn multiplier(trace: &TraceSink, index: usize) -> f64 {
    trace.step_buckets[index]
        .primary_breakdown
        .as_ref()
        .unwrap()
        .skill_multiplier
}

fn wait(ms: u32) -> ProgramInstruction {
    ProgramInstruction {
        hold_ms: Some(ms),
        ..press(0, Hold)
    }
}

fn run(
    team: &[SquadSlotStatic],
    target: &TargetInput,
    horizon: Option<u64>,
    program: &[ProgramInstruction],
) -> (SimulationResult, TraceSink) {
    let mut trace = TraceSink::with_program_len(program.len());
    let result = execute_program_observed(
        team,
        target,
        HotBurst,
        horizon,
        0,
        program,
        &mut SimObservers::with_trace(&mut trace),
    );
    (result, trace)
}

pub fn near(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 1e-7,
        "actual {actual}, expected {expected}"
    );
}

fn apply(
    world: &mut WorldState,
    team: &[SquadSlotStatic],
    elem: Elem,
    scope: TargetScope,
    facts: &mut crate::combat::operators::FactList,
    trace: &mut TraceSink,
) {
    apply_arts_infliction(
        world,
        0,
        team,
        ApplyInflictionArgs {
            elem,
            from_battle: true,
            scope,
            duration: None,
            enh_rate: 1.0,
        },
        facts,
        &mut SimObservers::with_trace(trace),
    );
}

fn reaction(
    world: &mut WorldState,
    team: &[SquadSlotStatic],
    elem: Elem,
    level: u8,
) -> (DamageBreakdownReport, crate::combat::operators::FactList) {
    let starter = if elem == Elem::Fire {
        Elem::Pulse
    } else {
        Elem::Fire
    };
    for _ in 0..level {
        world
            .target
            .primary
            .apply_inflict(starter, world.clock.combat_ms);
    }
    let mut trace = TraceSink::with_program_len(1);
    trace.active_program_index = Some(0);
    let mut facts = crate::combat::operators::FactList::new();
    apply(
        world,
        team,
        elem,
        TargetScope::PrimaryOnly,
        &mut facts,
        &mut trace,
    );
    assert_eq!(trace.hits.len(), 1);
    (
        trace.step_buckets[0].reaction_breakdown.take().unwrap(),
        facts,
    )
}

fn physical(
    world: &mut WorldState,
    team: &[SquadSlotStatic],
    kind: PhysAnomalyKind,
) -> (
    Option<DamageBreakdownReport>,
    crate::combat::operators::FactList,
) {
    let mut trace = TraceSink::with_program_len(1);
    trace.active_program_index = Some(0);
    let mut facts = crate::combat::operators::FactList::new();
    apply_phys_anomaly(
        world,
        0,
        team,
        PhysAnomalyArgs {
            kind,
            force_control: false,
            applied_cc: kind == PhysAnomalyKind::Break,
            from_battle: true,
            crush_mult_scale: 1.0,
        },
        &mut facts,
        &mut SimObservers::with_trace(&mut trace),
    );
    (trace.step_buckets[0].reaction_breakdown.take(), facts)
}

#[test]
fn cross_element_hit_uses_consumed_layers_and_arts_level() {
    let team = squad(&["perlica"]);
    for element in [Elem::Fire, Elem::Cryst, Elem::Pulse, Elem::Natural] {
        for level in 1..=4 {
            let mut w = WorldState::new(&team, &target(), Sustained, 0);
            let (hit, facts) = reaction(&mut w, &team, element, level);
            near(hit.skill_multiplier, 0.8 * f64::from(1 + level));
            near(hit.level_coeff, 1.0 + 89.0 / 196.0);
            assert!(facts.iter().any(
                |f| matches!(f,CombatFact::ArtsAnomalyApplied { levels, .. } if *levels == level)
            ));
            assert_eq!(w.target.primary.inflict_stacks, 0);
        }
    }
}

#[test]
fn forced_conduct_has_no_hit_and_perlica_p4_scales_the_debuff() {
    for (potential, expected) in [(0, 1.12), (4, 1.1596)] {
        let team = compile(&[SlotLoadoutInput {
            potential,
            ..input("perlica")
        }]);
        let mut combo = press(0, Combo);
        combo.cue = CueConditionKind::AfterFinalStrike;
        let (sim, trace) = run(&team, &target(), None, &[combo]);
        assert_eq!(sim.executed_mask, [true]);
        assert!(!trace.hits.iter().any(|h| h.is_reaction));
        let hit = trace.step_buckets[0].primary_breakdown.as_ref().unwrap();
        near(hit.vuln_mult, expected);
        assert_eq!(sim.world.target.primary.conduct_level, 1);
    }
}

#[test]
fn conduct_refreshes_without_adding_levels_and_corruption_ramps_from_existing_shred() {
    let team = squad(&["perlica"]);
    for level in 1..=4 {
        let mut w = WorldState::new(&team, &target(), Sustained, 0);
        reaction(&mut w, &team, Elem::Pulse, level);
        let duration = 6000 * u64::from(level + 1);
        assert_eq!(w.target.primary.conduct_until_ms, duration);
        w.advance_combat_time(800);
        reaction(&mut w, &team, Elem::Pulse, level);
        assert_eq!(w.target.primary.conduct_level, level);
        assert_eq!(w.target.primary.conduct_until_ms, 800 + duration);
        near(w.target.conduct_vuln, 0.08 + 0.04 * f64::from(level));
        w.advance_combat_time(duration);
        assert_eq!(w.make_world_view(0, &team).target_conduct_level, 0);
        let start = w.clock.combat_ms;
        reaction(&mut w, &team, Elem::Natural, level);
        let cap = f64::from(8 + 4 * level);
        near(w.target.corrupt_shred(start), 0.3 * cap);
        near(w.target.corrupt_shred(start + 5000), 0.65 * cap);
        near(w.target.corrupt_shred(start + 10_000), cap);
        near(w.target.corrupt_shred(start + 14_999), cap);
        near(w.target.corrupt_shred(start + 15_000), 0.0);
        w.advance_combat_time(5000);
        reaction(&mut w, &team, Elem::Natural, level);
        near(w.target.corrupt_shred(w.clock.combat_ms), 0.65 * cap);
        near(w.target.corrupt_shred(w.clock.combat_ms + 5_000), cap);
    }
}

#[test]
fn burning_ticks_ten_times_and_refresh_or_consume_cancels_old_ticks() {
    let mut team = squad(&["akekuri"]);
    team[0].panel.arts_intensity_f64 = 50.0;
    for level in 1..=4 {
        let mut step = SimStepper::new(&team, &target(), Sustained, Some(10_000), 0);
        let (hit, _) = reaction(&mut step.world, &team, Elem::Fire, level);
        near(hit.vuln_mult, 1.0);
        near(hit.arts_intensity_mult, 1.5);
        let mut trace = TraceSink::default();
        let sim = step.finish_observed(vec![], &mut SimObservers::with_trace(&mut trace));
        assert_eq!(sim.world.clock.combat_ms, 10000);
        let ticks: Vec<_> = trace
            .hits
            .iter()
            .filter(|h| h.hit_key == "reaction_burning_tick")
            .collect();
        assert_eq!(ticks.len(), 10);
        for (i, tick) in ticks.iter().enumerate() {
            assert_eq!(tick.combat_ms, 1000 * (i + 1) as u64);
            near(
                tick.damage,
                hit.expected_damage / hit.skill_multiplier
                    * [0.24, 0.36, 0.48, 0.60][level as usize - 1],
            );
        }
    }
    let mut step = SimStepper::new(&team, &target(), Sustained, None, 0);
    reaction(&mut step.world, &team, Elem::Fire, 1);
    step.advance_by_combat_ms(900);
    let (hit, _) = reaction(&mut step.world, &team, Elem::Fire, 3);
    let before = step.world.active_slots()[0].stats.reaction_damage;
    step.advance_by_combat_ms(1000);
    near(
        step.world.active_slots()[0].stats.reaction_damage - before,
        hit.expected_damage * 0.15,
    );
    consume_arts_anomalies(
        &mut step.world,
        0,
        &team,
        ConsumeAnomaliesArgs {
            burning: true,
            ..Default::default()
        },
        &mut crate::combat::operators::FactList::new(),
        None,
    );
    let before = step.world.active_slots()[0].stats.reaction_damage;
    step.advance_by_combat_ms(12000);
    near(step.world.active_slots()[0].stats.reaction_damage, before);
}

#[test]
fn freeze_retains_level_and_shatter_is_physical_damage_with_arts_scaling() {
    let team = squad(&["chen_qianyu"]);
    for level in 1..=4 {
        let mut w = WorldState::new(&team, &target(), Sustained, 0);
        reaction(&mut w, &team, Elem::Cryst, level);
        assert_eq!(
            w.target.primary.frozen_until_ms,
            u64::from(5 + level) * 1000
        );
        let (hit, _) = physical(&mut w, &team, PhysAnomalyKind::Break);
        let hit = hit.unwrap();
        assert_eq!(hit.element, Elem::Physical);
        near(hit.skill_multiplier, 1.2 * f64::from(1 + level));
        near(hit.level_coeff, 1.0 + 89.0 / 196.0);
        assert!(!w.target.primary.is_frozen(0));
    }
}

#[test]
fn infliction_refresh_and_expiry_apply_to_both_auras() {
    let team = squad(&["perlica"]);
    let mut w = WorldState::new(
        &team,
        &TargetInput {
            target_count: 2,
            ..target()
        },
        Sustained,
        0,
    );
    for _ in 0..2 {
        apply(
            &mut w,
            &team,
            Elem::Pulse,
            TargetScope::AllTargets,
            &mut crate::combat::operators::FactList::new(),
            &mut TraceSink::default(),
        );
        w.advance_combat_time(19999);
    }
    assert_eq!(w.target.primary.inflict_stacks, 2);
    assert_eq!(w.target.secondaries()[0].inflict_stacks, 2);
    w.advance_combat_time(1);
    assert_eq!(w.target.primary.inflict_elem, None);
    assert_eq!(w.target.secondaries()[0].inflict_stacks, 0);
    let mut trace = TraceSink::default();
    apply(
        &mut w,
        &team,
        Elem::Fire,
        TargetScope::AllTargets,
        &mut crate::combat::operators::FactList::new(),
        &mut trace,
    );
    assert!(trace.hits.is_empty());
}

#[test]
fn physical_control_requires_break_and_fracture_duration_uses_spent_stacks() {
    let mut team = squad(&["chen_qianyu"]);
    team[0].panel.arts_intensity_f64 = 50.0;
    let mut w = WorldState::new(&team, &target(), Sustained, 0);
    for level in 1u8..=4 {
        let (hit, facts) = physical(&mut w, &team, PhysAnomalyKind::Break);
        assert_eq!(
            facts
                .iter()
                .any(|f| matches!(f, CombatFact::TargetControlApplied)),
            level > 1
        );
        if level == 1 {
            assert!(hit.is_none());
        } else {
            let hit = hit.unwrap();
            near(hit.skill_multiplier, 1.2);
            near(hit.level_coeff, 1.0 + 89.0 / 392.0);
        }
        near(w.target.poise_current, 12.5 * f64::from(level - 1));
        let mut split = w.clone();
        physical(&mut split, &team, PhysAnomalyKind::Fracture);
        assert_eq!(split.target.break_stacks, 0);
        assert_eq!(split.target.fracture_until_ms, 6000 * u64::from(level + 1));
    }
}

#[test]
fn preserving_a_settled_final_strike_restarts_last_rite_at_stage_one() {
    let team = squad(&["last_rite"]);
    let mut battle = press(0, Battle);
    battle.cue = CueConditionKind::AfterFinalStrike;
    let (sim, trace) = run(&team, &target(), None, &[battle, wait(1400)]);
    let strikes: Vec<_> = trace.hits.iter().filter(|h| h.is_final_strike).collect();
    assert_eq!(strikes.len(), 1);
    assert_eq!(strikes[0].combat_ms, trace.cue_records[0].press_combat_ms);
    assert_eq!(trace.controller_chains[4].stage_index, 1);
    assert_eq!(sim.world.active_slots()[0].stats.attack_chains, 1);
    near(sim.world.target.poise_current, 25.0);
    assert_eq!(
        sim.world.sp_recovered_total_milli,
        30000 + 8 * sim.world.clock.combat_ms as i64
    );
    let (_, early) = run(
        &team,
        &target(),
        None,
        &[wait(350), press(0, Battle), wait(800)],
    );
    assert_eq!(early.controller_chains[0].stage_index, 1);
}

#[test]
fn burst_window_includes_delayed_pool_settlement_but_excludes_lead_in() {
    let mut req = CombatReplayRequest {
        tier: None,
        resolved_roles: None,
        squad: vec![input("endministrator"), input("si")],
        target: target(),
        scenario: Sustained,
        timed_seconds: 0.0,
        main_control_operator_id: String::new(),
        program: vec![press(1, Battle)],
        benchmark_program: None,
    };
    let report = crate::combat::replay(&req).report.unwrap();
    assert_eq!(report.elapsed_ms, 20320);
    assert_eq!(report.sections[0].end_elapsed_ms, 20320);
    near(report.burst_damage, report.total_damage);
    near(report.burst_elapsed_dps, report.elapsed_dps);
    req.program.insert(
        0,
        ProgramInstruction {
            section: SectionKind::ChargeLoop,
            ..wait(1800)
        },
    );
    let report = crate::combat::replay(&req).report.unwrap();
    let expected: f64 = report
        .multi_lane
        .hits
        .iter()
        .filter(|h| h.elapsed_ms >= 1800)
        .map(|h| h.damage)
        .sum();
    assert!(expected < report.total_damage);
    near(report.burst_damage, expected);
    near(report.burst_elapsed_dps, expected / 20.32);
    req.program[1] = wait(100);
    let report = crate::combat::replay(&req).report.unwrap();
    assert!(report.total_damage > 0.0);
    near(report.burst_damage, 0.0);
    near(report.burst_elapsed_dps, 0.0);
}

#[test]
fn water_field_expires_once_at_the_exact_wave_frame() {
    let team = squad(&["tangtang"]);
    let mut before = 0.0;
    for horizon in [4239, 4240, 4241] {
        let (sim, trace) = run(&team, &target(), Some(horizon), &[press(0, Ultimate)]);
        let waves: Vec<_> = trace
            .hits
            .iter()
            .filter(|h| h.hit_key == "tangtang_ult_wave")
            .collect();
        assert_eq!(waves.len(), usize::from(horizon >= 4240));
        assert_eq!(sim.world.active_fields.len(), usize::from(horizon < 4240));
        if let Some(wave) = waves.first() {
            assert_eq!(wave.combat_ms, 4240);
            let field = trace.step_buckets[0].primary_breakdown.as_ref().unwrap();
            near(
                wave.damage,
                field.expected_damage / field.skill_multiplier * 4.0,
            );
            near(sim.world.target.poise_current - before, 15.0);
        } else {
            before = sim.world.target.poise_current;
        }
    }
    let (_, trace) = run(
        &team,
        &target(),
        Some(4241),
        &[press(0, Ultimate), press(0, InstructionActionKind::Plunge)],
    );
    assert!(
        trace
            .hits
            .iter()
            .any(|h| h.hit_key == "tangtang_ult_plunge_wave")
    );
    assert!(!trace.hits.iter().any(|h| h.hit_key == "tangtang_ult_wave"));
}

#[test]
fn pool_wait_tracks_a_queued_open_and_sparse_recasts_require_expiry() {
    let mut totals = Vec::new();
    for (names, slot) in [
        (vec!["endministrator", "si"], 1),
        (vec!["endministrator", "", "si"], 2),
    ] {
        let team = squad(&names);
        let pool_wait = ProgramInstruction {
            hold_kind: Some(HoldKind::PoolSettle),
            ..press(0, Hold)
        };
        let (sim, trace) = run(
            &team,
            &target(),
            None,
            &[press(slot, Battle), pool_wait.clone(), press(0, Battle)],
        );
        assert_eq!(sim.executed_mask, [true, true, true]);
        assert_eq!(trace.cue_records[2].press_combat_ms, 20320);
        let (sim, _) = run(&team, &target(), None, &[pool_wait]);
        assert_eq!(sim.executed_mask, [false]);
        for offset in [20319, 20320, 20321] {
            let (_, trace) = run(
                &team,
                &target(),
                None,
                &[
                    press(slot, Battle),
                    wait(10000),
                    wait(10000),
                    wait(offset - 20000),
                    ProgramInstruction {
                        cue: CueConditionKind::Immediate,
                        ..press(slot, Battle)
                    },
                ],
            );
            let settled: Vec<_> = trace.hits.iter().filter(|h| h.is_fixed_true_dmg).collect();
            assert_eq!(settled.len(), if offset < 20320 { 1 } else { 2 });
            assert_eq!(settled[0].slot, slot);
            assert_eq!(settled[0].combat_ms, 20320);
            assert_eq!(settled[0].hit_key, "pool_natural_settle");
            totals.push(settled[0].damage);
        }
        let open = ProgramInstruction {
            form_id: Some("si_ink_open".into()),
            ..press(slot, Battle)
        };
        let (sim, _) = run(&team, &target(), None, &[press(slot, Battle), open]);
        assert_eq!(sim.executed_mask, [true, true]);
    }
    for value in totals.iter().skip(1) {
        near(*value, totals[0]);
    }
}

#[test]
fn refund_is_spent_before_ordinary_sp_on_the_following_cast() {
    let team = squad(&["mifu", "perlica"]);
    let mut step = SimStepper::new(&team, &target(), Sustained, None, 0);
    let mut moves = MoveList::default();
    assert!(step.step_instruction(0, &press(0, Battle), &mut moves));
    step.advance_by_combat_ms(260);
    assert_eq!(step.world.refunded_sp_milli, 50000);
    assert_eq!(
        step.world.active_slots()[1].spend_acc.base_sp_convert_milli,
        6500
    );
    assert!(step.step_instruction(1, &press(1, Battle), &mut moves));
    assert_eq!(step.world.refunded_sp_milli, 0);
    step.advance_by_combat_ms(280);
    assert_eq!(
        step.world.active_slots()[1].spend_acc.base_sp_convert_milli,
        9750
    );
    step.world.sp_milli = 290000;
    step.world.refund_sp(50000);
    assert_eq!(step.world.refunded_sp_milli, 10000);
    assert_eq!(step.world.spend_sp(25000), 15000);
}

#[test]
fn natural_takeover_expiry_discards_inflight_attacks() {
    let team = squad(&["endministrator", "laevatain"]);
    let mut step = SimStepper::new(&team, &target(), HotBurst, None, 0);
    assert!(step.step_instruction(0, &press(1, Ultimate), &mut MoveList::default()));
    step.advance_by_combat_ms(2_000);
    let (controller, expiry) = step.world.forced_controller.unwrap();
    assert_eq!(controller, 1);
    step.advance_by_combat_ms(expiry - step.world.clock.combat_ms - 1);
    assert!(step.controller_chain_progress().2);

    let (sim, trace) = run(
        &team,
        &target(),
        Some(expiry + 1_300),
        &[press(1, Ultimate)],
    );
    assert_eq!(sim.world.forced_controller, None);
    assert_eq!(sim.world.current_controller_slot(), 1);
    assert!(
        trace
            .controller_chains
            .iter()
            .any(|c| c.slot == 1 && c.is_enhanced_form && c.damage > 0.0)
    );
    assert!(
        !trace
            .controller_chains
            .iter()
            .any(|c| c.slot == 1 && c.is_enhanced_form && c.hit_combat_ms >= expiry)
    );
    let first = trace
        .controller_chains
        .iter()
        .find(|c| c.slot == 1 && !c.is_enhanced_form && c.hit_combat_ms >= expiry)
        .unwrap();
    assert_eq!(first.stage_index, 1);
}

#[test]
fn enhanced_form_drains_in_sustained_without_taking_control() {
    let team = squad(&["endministrator", "zhuang_fangyi"]);
    let mut step = SimStepper::new(&team, &target(), Sustained, None, 0);
    let slot = 1;
    let sw = &mut step.world.active_slots_mut()[slot];
    sw.energy_milli = sw.ult_cost_milli;
    assert!(step.step_instruction(0, &press(slot as u8, Ultimate), &mut MoveList::default()));
    step.advance_by_combat_ms(2_000);

    let sw = &step.world.active_slots()[slot];
    assert!(
        team[slot]
            .kit
            .attack_chain_spec(&sw.local_state, step.world.clock.combat_ms)
            .is_enhanced_form
    );
    let expiry = sw.energy_lock_until_ms;
    assert!(expiry > step.world.clock.combat_ms);
    assert_eq!(step.world.forced_controller, None);
    assert_eq!(step.world.current_controller_slot(), 0);

    let sim = step.finish(vec![true]);
    assert_eq!(sim.world.clock.combat_ms, expiry);
    assert_eq!(sim.world.current_controller_slot(), 0);
    assert!(!sim.any_blocked);
}

#[test]
fn cinematic_advances_only_combo_work_and_shifts_previous_release_records() {
    let team = squad(&["endministrator", "perlica"]);
    let (_, trace) = run(
        &team,
        &target(),
        None,
        &[press(0, Battle), press(1, Ultimate)],
    );
    let record = &trace.cue_records[0];
    assert_eq!(record.release_combat_ms, 840);
    assert_eq!(record.release_elapsed_ms, 2090);
    assert_eq!(
        record.release_elapsed_ms,
        trace.actor_spans[0].end_elapsed_ms
    );
    let mut w = WorldState::new(&team, &target(), Sustained, 0);
    let sw = &mut w.active_slots_mut()[0];
    sw.combo_cd_work_remain_x100 = 1_000_000;
    sw.combo_cd_rate_x100 = 200;
    sw.combo_cd_rate_until_ms = 2_000;
    assert_eq!(w.combo_cd_remain_ms(0), 8000);
    w.apply_cinematic_stop(1000);
    assert_eq!(w.clock.combat_ms, 0);
    assert_eq!(w.sp_milli, 200_000);
    assert_eq!(w.combo_cd_remain_ms(0), 6000);
    w.advance_combat_time(2001);
    assert_eq!(w.combo_cd_remain_ms(0), 3999);
    w.advance_combat_time(3999);
    assert_eq!(w.combo_cd_remain_ms(0), 0);
}

#[test]
fn timed_horizon_blocks_a_new_press_at_exactly_three_seconds() {
    let team = squad(&["endministrator"]);
    let (sim, trace) = run(
        &team,
        &target(),
        Some(3000),
        &[wait(2160), press(0, Battle), press(0, Battle)],
    );
    assert_eq!(sim.executed_mask, [true, true, false]);
    assert_eq!(sim.world.active_slots()[0].stats.battle_casts, 1);
    assert_eq!(sim.world.sp_consumed_total_milli, 100000);
    assert!(matches!(
        trace.cue_records[2].blocked_reason,
        Some(MoveBlockReason::HorizonExceeded)
    ));
    assert_eq!(trace.actor_spans.len(), 1);
}

#[test]
fn secondary_conduct_and_forced_nature_burst_unlock_team_combos() {
    let team = squad(&["si", "akekuri", "perlica", "arclight"]);
    let (sim, trace) = run(
        &team,
        &TargetInput {
            target_count: 2,
            ..target()
        },
        Some(10_000),
        &[
            press(1, Battle),
            press(0, Battle),
            press(2, Battle),
            press(3, Combo),
        ],
    );
    assert!(sim.world.target.secondaries()[0].is_conduct(sim.world.clock.combat_ms));
    assert!(!trace.hits.iter().any(|h| h.hit_key == "reaction_conduct"));
    assert_eq!(sim.executed_mask, [true; 4]);
    let team = squad(&["kay", "tangtang"]);
    let (sim, trace) = run(
        &team,
        &target(),
        None,
        &[press(0, Battle), press(0, Combo), press(1, Combo)],
    );
    assert!(
        trace
            .hits
            .iter()
            .any(|h| h.hit_key == "reaction_spell_burst")
    );
    assert_eq!(sim.executed_mask, [true; 3]);
}

#[test]
fn link_is_shared_consumed_once_and_expires_after_channel() {
    let mut team = squad(&["akekuri", "endministrator"]);
    team[1].panel.report.all_dmg_bonus = 1.0;
    for (action, factor) in [(Battle, 1.30), (Ultimate, 1.20)] {
        let (_, trace) = run(
            &team,
            &target(),
            None,
            &[
                press(0, Ultimate),
                wait(160),
                press(1, action),
                press(1, Battle),
            ],
        );
        let hit = trace.step_buckets[2].primary_breakdown.as_ref().unwrap();
        near(hit.link_mult, factor);
        let (_, base) = run(&team, &target(), None, &[press(1, action)]);
        let plain = base.step_buckets[0].primary_breakdown.as_ref().unwrap();
        near(hit.dmg_bonus_mult, plain.dmg_bonus_mult);
        near(hit.expected_damage, plain.expected_damage * factor);
        near(
            trace.step_buckets[3]
                .primary_breakdown
                .as_ref()
                .unwrap()
                .link_mult,
            1.0,
        );
        assert!(trace.buff_spans.iter().any(|s| s.buff_key == "link"
            && s.start_combat_ms == 0
            && s.end_combat_ms == trace.cue_records[2].press_combat_ms));
    }
    let mut step = SimStepper::new(&team, &target(), HotBurst, None, 0);
    assert!(step.step_instruction(0, &press(0, Ultimate), &mut MoveList::default()));
    step.advance_by_combat_ms(899);
    assert_eq!(step.world.make_world_view(1, &team).link_stacks, 1);
    step.advance_by_combat_ms(1);
    assert_eq!(step.world.make_world_view(1, &team).link_stacks, 0);
}

#[test]
fn crystal_starts_on_ally_combo_impact_and_consumption_notifies_alesh_once() {
    let team = squad(&["chen_qianyu", "endministrator", "alesh"]);
    let mut program = vec![press(0, Battle), press(0, Combo), press(1, Combo)];
    for horizon in [6259, 6260] {
        let (sim, trace) = run(&team, &target(), Some(horizon), &program);
        assert_eq!(sim.executed_mask, [true; 3]);
        assert_eq!(trace.cue_records[2].press_combat_ms, 1000);
        assert_eq!(
            sim.world
                .make_world_view(1, &team)
                .has_target_attachment("originium_crystal"),
            horizon < 6260
        );
        assert_eq!(
            sim.world.target_vuln_elem_mask() & (1 << Elem::Physical.idx()),
            0
        );
    }
    for slot in [0, 1] {
        program.truncate(3);
        program.extend([wait(700), press(slot, Battle), press(2, Combo)]);
        let (sim, trace) = run(&team, &target(), None, &program);
        assert_eq!(sim.executed_mask, [true; 6]);
        assert!(
            !sim.world
                .make_world_view(1, &team)
                .has_target_attachment("originium_crystal")
        );
        assert_eq!(
            trace
                .hits
                .iter()
                .filter(|h| h.hit_key == "endministrator_crystal_shatter")
                .count(),
            1
        );
    }
    let mut step = SimStepper::new(&team, &target(), HotBurst, None, 0);
    for (i, p) in program[..3].iter().enumerate() {
        assert!(step.step_instruction(i, p, &mut MoveList::default()));
    }
    step.advance_by_combat_ms(260);
    step.world.target.fracture_until_ms = 5000;
    step.world.target.fracture_vuln = 0.12;
    let mut trace = TraceSink::with_program_len(1);
    trace.active_program_index = Some(0);
    trace.active_press_slot = Some(1);
    super::damage::deal_hit_damage(
        &mut step.world,
        1,
        &team,
        &HitOrder::new(Elem::Physical, 1.0, HitSkillKind::Battle, "battle", 0.0),
        super::damage::DamageKind::Direct,
        &mut crate::combat::operators::FactList::new(),
        &mut SimObservers::with_trace(&mut trace),
    );
    near(
        trace.step_buckets[0]
            .primary_breakdown
            .as_ref()
            .unwrap()
            .vuln_mult,
        1.32,
    );
}

#[test]
fn target_conditions_default_off_and_drive_enemy_attacks_guards_and_overheal() {
    let dummy: TargetInput = serde_json::from_str("{}").unwrap();
    assert_eq!(dummy.conditions, TargetConditions::default());
    let mut team = squad(&["snowshine", "ember"]);
    team[1].panel.suit_passive = CompiledSuitPassive::compile("suit_heal01", &Default::default());
    let active:TargetInput=serde_json::from_str(r#"{"conditions":{"enemyAttacks":true,"allowTargetKill":true,"targetBelowHalfHp":true,"assumeOverheal":true}}"#).unwrap();
    assert!(!active.conditions.enable_finisher);
    assert!(active.conditions.target_below_half_hp && active.conditions.allow_target_kill);
    for (target, red) in [(&dummy, 0.15), (&active, 0.30)] {
        let mut step = SimStepper::new(&team, target, HotBurst, None, 0);
        assert_eq!(
            step.world.make_world_view(1, &team).conditions,
            target.conditions
        );
        assert_eq!(step.world.gear_event().conditions, target.conditions);
        on_heal_proc_gear_hooks(
            &mut step.world,
            1,
            &team,
            Some(HitSkillKind::Combo),
            0,
            None,
        );
        near(
            step.world
                .buffs
                .iter()
                .find(|b| b.stat == BuffStat::DmgReduction)
                .unwrap()
                .value,
            red,
        );
        step.advance_by_combat_ms(2999);
        assert!(step.world.active_prompt_for_slot(1).is_none());
        step.advance_by_combat_ms(1);
        assert_eq!(
            step.world.active_prompt_for_slot(1).is_some(),
            target.conditions.enemy_attacks
        );
        let (sim, trace) = run(&team, target, None, &[press(1, Combo)]);
        assert_eq!(sim.executed_mask[0], target.conditions.enemy_attacks);
        if target.conditions.enemy_attacks {
            assert_eq!(trace.cue_records[0].press_combat_ms, 3000);
        }
    }
    let mut step = SimStepper::new(&team, &active, HotBurst, None, 0);
    step.advance_by_combat_ms(2500);
    assert!(step.step_instruction(0, &press(0, Battle), &mut MoveList::default()));
    step.advance_by_combat_ms(500);
    assert!(step.world.active_prompt_for_slot(1).is_none());
    step.advance_by_combat_ms(3000);
    assert!(step.world.active_prompt_for_slot(1).is_some());
}

#[test]
fn stagger_nodes_unlock_combo_and_full_stagger_allows_only_one_optional_finisher() {
    let team = squad(&["endministrator", "akekuri"]);
    near(team[0].finisher_mult.unwrap(), 9.0);
    let node_target = TargetInput {
        enemy_id: "eny_0051_rodin".into(),
        poise: 20.0,
        ..target()
    };
    let (sim, trace) = run(
        &team,
        &node_target,
        Some(600),
        &[press(0, Battle), press(1, Combo)],
    );
    assert_eq!(sim.executed_mask, [true, true]);
    assert_eq!(trace.cue_records[1].press_combat_ms, 300);
    assert_eq!(sim.world.target.stagger_until_ms, 0);
    for enable_finisher in [false, true] {
        let t = TargetInput {
            poise: 10.0,
            conditions: TargetConditions {
                enable_finisher,
                ..Default::default()
            },
            ..target()
        };
        let (sim, trace) = run(&team, &t, Some(8299), &[press(0, Battle), press(1, Combo)]);
        assert_eq!(
            trace
                .hits
                .iter()
                .filter(|h| h.hit_key == "attack_finisher")
                .count(),
            usize::from(enable_finisher)
        );
        let (short, _) = run(&team, &t, Some(1700), &[press(0, Battle)]);
        assert_eq!(
            short.world.sp_recovered_total_milli,
            13600 + if enable_finisher { 100000 } else { 0 }
        );
        assert_eq!(sim.world.target.stagger_until_ms, 8300);
        near(sim.world.target.poise_current, 10.0);
        let mut w = sim.world;
        w.advance_combat_time(1);
        near(w.target.poise_current, 0.0);
        assert_eq!(w.target.stagger_until_ms, 0);
    }
}

#[test]
fn runtime_attributes_floor_each_stat_and_refresh_replaces_buff_metadata() {
    let team = squad(&["endministrator"]);
    let mut w = WorldState::new(&team, &target(), Sustained, 0);
    let panel = &team[0].panel;
    let attr = BuffRequest::new(
        "refresh",
        BuffTarget::SelfOnly,
        BuffStat::AllAttrPct,
        ElemFilter::All,
        0.167,
        5000,
    );
    upsert_buff(&mut w, 0, BuffOrigin::Operator, &attr, None);
    let rates = &CATALOG.raw.battle_const;
    let scalar = |key: AttrKey| (panel.raw_attrs[key.idx()] * 1.167).floor();
    near(
        panel.ability_scalar(w.runtime_all_attr_pct(0)),
        scalar(panel.report.main_attr) * rates.atk_rate_of_main
            + scalar(panel.report.sub_attr) * rates.atk_rate_of_sub,
    );
    assert_eq!(
        w.runtime_wisd_will(0, &team),
        (scalar(AttrKey::Wisd) as i32, scalar(AttrKey::Will) as i32)
    );
    let refreshed = BuffRequest::self_atk("refresh", 0.12, 5000)
        .with_consume_on(BuffConsumeOn::NextCast(HitSkillKind::Battle));
    upsert_buff(&mut w, 0, BuffOrigin::Operator, &refreshed, None);
    near(w.runtime_all_attr_pct(0), 0.0);
    assert_eq!(w.buffs.len(), 1);
    assert_eq!(w.buffs[0].stat, refreshed.stat);
    assert_eq!(w.buffs[0].consume_on, refreshed.consume_on);
}

#[test]
fn bleed_continues_until_its_declared_expiry() {
    let team = squad(&["chen_qianyu", "rossi"]);
    let (_, trace) = run(
        &team,
        &target(),
        Some(27_000),
        &[press(0, Battle), wait(260), press(1, Battle)],
    );
    let ticks: Vec<_> = trace
        .hits
        .iter()
        .filter(|h| h.hit_key == "rossi_bleed")
        .collect();
    assert_eq!(ticks.len(), 25);
    assert_eq!(ticks.last().unwrap().combat_ms - ticks[0].combat_ms, 24000);

    // Without a fixed horizon, passive bleed and burning DoTs must not stall finish() for 10-25s.
    let (short_sim, _) = run(
        &team,
        &target(),
        None,
        &[press(0, Battle), wait(260), press(1, Battle)],
    );
    assert!(
        short_sim.world.clock.combat_ms < 4_000,
        "passive bleed must not stall rotation end, got {}ms",
        short_sim.world.clock.combat_ms
    );
}

#[test]
fn next_cast_suits_apply_to_the_correct_whole_skill_once() {
    let t = TargetInput {
        poise: 10.0,
        ..target()
    };
    let mut team = squad(&["endministrator", "akekuri"]);
    let program = [
        press(0, Battle),
        press(1, Combo),
        press(1, Battle),
        press(1, Battle),
    ];
    let (_, base) = run(&team, &t, None, &program);
    for (suit, combo_up, battle_up) in [("suit_atk02", 0.2, 0.0), ("suit_attri01", 0.0, 0.3)] {
        team[1].panel.suit_passive = CompiledSuitPassive::compile(suit, &Default::default());
        let (sim, trace) = run(&team, &t, None, &program);
        assert_eq!(sim.executed_mask, [true; 4]);
        for (i, bonus) in [(1, combo_up), (2, battle_up), (3, 0.0)] {
            let a = base.step_buckets[i].primary_breakdown.as_ref().unwrap();
            let b = trace.step_buckets[i].primary_breakdown.as_ref().unwrap();
            near(b.dmg_bonus_mult - a.dmg_bonus_mult, bonus);
        }
        let hits: Vec<_> = trace
            .hits
            .iter()
            .filter(|h| h.slot == 1 && h.hit_key == "combo")
            .collect();
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[1].combat_ms - hits[0].combat_ms, 240);
        near(hits[0].damage, hits[1].damage);
    }
}

#[test]
fn lifeng_and_akekuri_stack_link_for_an_ally_and_scope_it_to_one_cast() {
    let team = compile(&[
        input("lifeng"),
        SlotLoadoutInput {
            potential: 5,
            ..input("akekuri")
        },
        input("chen_qianyu"),
    ]);
    let combo = ProgramInstruction {
        cue: CueConditionKind::AfterFinalStrike,
        ..press(0, Combo)
    };
    let (sim, trace) = run(
        &team,
        &target(),
        None,
        &[
            press(0, Battle),
            press(1, Ultimate),
            combo,
            wait(700),
            press(2, Ultimate),
        ],
    );
    assert_eq!(sim.executed_mask, [true; 5]);
    near(
        trace.step_buckets[4]
            .primary_breakdown
            .as_ref()
            .unwrap()
            .link_mult,
        1.30,
    );
    assert_eq!(sim.world.link_stacks, 0);
    assert!(
        trace
            .buff_spans
            .iter()
            .any(|s| s.stat == BuffStatKind::Link && s.value == 2.0)
    );
}

#[test]
fn link_follows_a_water_field_through_expiry_or_plunge() {
    let team = squad(&["tangtang", "akekuri"]);
    for plunge in [false, true] {
        let mut program = vec![press(0, Ultimate)];
        if plunge {
            program.push(press(0, InstructionActionKind::Plunge));
        }
        let (_, plain) = run(&team, &target(), None, &program);
        program.splice(0..0, [press(1, Ultimate), wait(200)]);
        let (_, linked) = run(&team, &target(), None, &program);
        let wave = |trace: &TraceSink| {
            trace
                .hits
                .iter()
                .find(|h| h.hit_key.ends_with("_wave"))
                .unwrap()
                .damage
        };
        near(wave(&linked), wave(&plain) * 1.20);
    }
}

#[test]
fn controller_switching_stance_locks_and_edge_combo_invariants() {
    // 1. SwitchController blocks redundant self-switch, forced-takeover lock, and <1000ms immediate switch CD;
    //    Yvonne shooter stance blocks Battle and Plunge while active.
    let yv_team = squad(&["tangtang", "yvonne"]);
    let mut imm_yv_battle = press(1, Battle);
    imm_yv_battle.cue = CueConditionKind::Immediate;
    let (yv_sim, yv_trace) = run(
        &yv_team,
        &target(),
        Some(12_000),
        &[
            press(0, InstructionActionKind::SwitchController), // blocked: already active controller
            press(0, Ultimate), // Tangtang opens 4s plunge water field
            press(1, Ultimate), // Yvonne enters 7s forced shooter stance
            wait(550),
            press(0, InstructionActionKind::SwitchController), // blocked: forced_controller_lock
            imm_yv_battle,                                     // blocked: yvonne_ult stance
            press(1, InstructionActionKind::Plunge),           // blocked: yvonne_ult stance
            wait(7_000),
            press(0, InstructionActionKind::SwitchController), // succeeds after lock expires
        ],
    );
    assert_eq!(
        yv_trace.cue_records[0].blocked_reason,
        Some(MoveBlockReason::AlreadyInStance {
            key: "active_controller".into(),
        })
    );
    assert!(yv_sim.executed_mask[1] && yv_sim.executed_mask[2]);
    assert_eq!(
        yv_trace.cue_records[4].blocked_reason,
        Some(MoveBlockReason::AlreadyInStance {
            key: "forced_controller_lock".into(),
        })
    );
    assert_eq!(
        yv_trace.cue_records[5].blocked_reason,
        Some(MoveBlockReason::AlreadyInStance {
            key: "yvonne_ult".into(),
        })
    );
    assert_eq!(
        yv_trace.cue_records[6].blocked_reason,
        Some(MoveBlockReason::AlreadyInStance {
            key: "yvonne_ult".into(),
        })
    );
    assert!(yv_sim.executed_mask[8]);
    assert_eq!(yv_trace.cue_records[8].controller_slot_at_press, 1);
    assert_eq!(yv_trace.cue_records[8].controller_slot_after, 0);

    let mut imm_cd = press(0, InstructionActionKind::SwitchController);
    imm_cd.cue = CueConditionKind::Immediate;
    let (_, cd_trace) = run(
        &yv_team,
        &target(),
        Some(5_000),
        &[
            press(1, InstructionActionKind::SwitchController),
            wait(400),
            imm_cd,
        ],
    );
    assert!(matches!(
        cd_trace.cue_records[2].blocked_reason,
        Some(MoveBlockReason::StanceSwitchCooldown { .. })
    ));

    // 2. Laevatain edge-triggered Combo records combo_source_slot, cannot double-dip the same
    //    Corrupt anomaly after cooldown, and Laevatain Final Strike Fire consume gives Si + Camille
    //    identical trigger_event_seq.
    let fire_team = squad(&["laevatain", "si", "camille", "gilberta"]);
    let (fire_sim, fire_trace) = run(
        &fire_team,
        &target(),
        Some(24_000),
        &[
            press(2, Battle),   // Camille applies Fire infliction (100 SP)
            press(1, Combo),    // Si Combo unlocked via Laevatain Final Strike Fire consume
            press(2, Combo),    // Camille Combo unlocked by the same Final Strike event
            press(2, Ultimate), // Camille Ultimate (0 SP) applies Fire infliction
            press(3, Battle), // Gilberta Natural (100 SP) onto Fire triggers 15s Corrupt -> opens Laevatain prompt once
            press(0, Combo),  // Laevatain consumes that prompt (combo_source_slot == Some(3))
            wait(12_500),     // Wait out Laevatain 12s Combo CD while 15s Corrupt is still active
            press(0, Combo),  // Must NOT fire a 2nd Combo off the same old Corrupt!
        ],
    );
    assert!(fire_sim.executed_mask[1] && fire_sim.executed_mask[2]);
    let seq_si = match &fire_trace.cue_records[1].linkage {
        Some(CueLinkageKind::ComboFromTrigger {
            trigger_event_seq, ..
        }) => *trigger_event_seq,
        other => panic!("expected ComboFromTrigger on Si, got {other:?}"),
    };
    let seq_cam = match &fire_trace.cue_records[2].linkage {
        Some(CueLinkageKind::ComboFromTrigger {
            trigger_event_seq, ..
        }) => *trigger_event_seq,
        other => panic!("expected ComboFromTrigger on Camille, got {other:?}"),
    };
    assert_eq!(
        seq_si, seq_cam,
        "concurrent dual combos from one Final Strike must share trigger_event_seq"
    );
    assert!(fire_sim.executed_mask[5]);
    assert_eq!(fire_trace.cue_records[5].combo_source_slot, Some(3));
    assert!(!fire_sim.executed_mask[7]);
    assert!(matches!(
        fire_trace.cue_records[7].blocked_reason,
        Some(MoveBlockReason::MissingComboPrompt { .. })
    ));

    // 3. Zhuang Fangyi Battle delays Conduct consumption until +240ms windup (Conduct still active at +100ms).
    let zf_team = squad(&["zhuang_fangyi", "perlica", "camille"]);
    let mut zf_step = SimStepper::new(&zf_team, &target(), HotBurst, Some(10_000), 0);
    let mut mv_scratch = MoveList::default();
    assert!(zf_step.step_instruction(0, &press(2, Ultimate), &mut mv_scratch));
    assert!(zf_step.step_instruction(1, &press(1, Battle), &mut mv_scratch));
    zf_step.advance_by_combat_ms(600);
    assert!(
        zf_step
            .world
            .target
            .primary
            .is_conduct(zf_step.world.clock.combat_ms)
    );
    assert!(zf_step.step_instruction(2, &press(0, Battle), &mut mv_scratch));
    zf_step.advance_by_combat_ms(100);
    assert!(
        zf_step
            .world
            .target
            .primary
            .is_conduct(zf_step.world.clock.combat_ms),
        "Conduct must remain active at +100ms before +240ms BattleWindup"
    );
    zf_step.advance_by_combat_ms(200);
    assert!(
        !zf_step
            .world
            .target
            .primary
            .is_conduct(zf_step.world.clock.combat_ms),
        "Conduct must be consumed at +240ms BattleWindup"
    );
}

#[test]
fn trace_polish_aerial_volley_tail_cap_and_substantive_wait_priority() {
    // 1A + 1C: 4-target Typhoeus Battle immediately followed by Ultimate suppresses 0-shot Battle
    //          capsule, caps Ultimate volley & next wait pill to <= 5 aerial shots, and reports
    //          actual partial volley duration (~760ms for 2 shots).
    let mut t4 = target();
    t4.target_count = 4;
    let rep_aerial = crate::combat::replay(&CombatReplayRequest {
        tier: None,
        resolved_roles: None,
        squad: vec![input("typhoeus"), input("kay")],
        target: t4.clone(),
        scenario: HotBurst,
        timed_seconds: 0.0,
        main_control_operator_id: input("typhoeus").operator_id,
        program: vec![
            press(0, Battle),
            press(0, Ultimate),
            press(1, Battle),
            press(0, Battle),
        ],
        benchmark_program: None,
    })
    .report
    .unwrap();
    // Battle at #0 was reset at 560ms before its 580ms shot -> 0/1 shots attributed properly;
    // neither player_op nor wait_before may ever exceed 5 shots, nor emit a 0-shot AerialVolleyWindow.
    for cue in &rep_aerial.cues {
        if let Some(PlayerOperationKind::AerialVolleyWindow {
            shots_fired,
            max_shots,
            duration_combat_ms,
            ..
        }) = cue.player_op
        {
            assert!(
                (1..=max_shots).contains(&shots_fired),
                "AerialVolleyWindow must have 1..={max_shots} shots, got {shots_fired}"
            );
            if shots_fired <= 2 {
                assert!(
                    duration_combat_ms <= 1_000,
                    "partial {shots_fired}-shot volley should report actual <1.0s duration, got {duration_combat_ms}ms"
                );
            }
        }
        if let Some(ref wb) = cue.wait_before {
            assert!(
                wb.aerial_attacks <= 5,
                "CueWaitReport aerial_attacks must never exceed 5, got {}",
                wb.aerial_attacks
            );
        }
    }

    // 1B (slot attribution): switching controller to Kay while Typhoeus is mid-airborne must not
    //     attribute Typhoeus's airborne shots to Kay in tail_span.
    let rep_kay_tail = crate::combat::replay(&CombatReplayRequest {
        tier: None,
        resolved_roles: None,
        squad: vec![input("typhoeus"), input("kay")],
        target: t4,
        scenario: HotBurst,
        timed_seconds: 0.0,
        main_control_operator_id: input("typhoeus").operator_id,
        program: vec![
            press(0, Battle),
            press(1, InstructionActionKind::SwitchController),
        ],
        benchmark_program: None,
    })
    .report
    .unwrap();
    if let Some(ref tail) = rep_kay_tail.tail_span {
        assert_eq!(tail.controller_slot, 1);
        assert_eq!(
            tail.aerial_attacks, 0,
            "Kay tail_span must not count Typhoeus airborne shots"
        );
    }

    // 1B (fixed-window idle inflation): Yvonne 7s Ult in a 20s fixed window caps tail_span to her
    //     7s stance end rather than inflating to +19.5s.
    let mut yv = input("yvonne");
    yv.extra_ult_charge = 500.0;
    let rep_yv_fixed = crate::combat::replay(&CombatReplayRequest {
        tier: None,
        resolved_roles: None,
        squad: vec![yv],
        target: target(),
        scenario: HotBurst,
        timed_seconds: 20.0,
        main_control_operator_id: input("yvonne").operator_id,
        program: vec![press(0, Ultimate)],
        benchmark_program: None,
    })
    .report
    .unwrap();
    let yv_tail = rep_yv_fixed.tail_span.as_ref().unwrap();
    assert!(
        (6_000..=8_000).contains(&yv_tail.duration_combat_ms),
        "Yvonne 7s stance tail_span in 20s window should cap around ~6.7s, got {}ms",
        yv_tail.duration_combat_ms
    );

    // 1D: substantive ComboTrigger wait cause is preserved over transient animation/input locks.
    let rep_wait = crate::combat::replay(&CombatReplayRequest {
        tier: None,
        resolved_roles: None,
        squad: vec![input("laevatain"), input("camille")],
        target: target(),
        scenario: HotBurst,
        timed_seconds: 0.0,
        main_control_operator_id: input("laevatain").operator_id,
        program: vec![press(1, Battle), press(1, Combo)],
        benchmark_program: None,
    })
    .report
    .unwrap();
    assert!(matches!(
        rep_wait.cues[1].wait_before.as_ref().map(|w| &w.reason),
        Some(CueWaitKind::ComboTrigger { .. })
    ));
}
