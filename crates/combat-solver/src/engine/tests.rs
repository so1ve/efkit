mod consumables;
mod operators_ak;
mod operators_lz;

use super::damage::{BuffOrigin, upsert_buff};
use super::interpreter::{resolve_attack_chain, resolve_combo_trigger_key, resolve_presentation};
use super::observers::{EventLogSink, NoopSink, SimSink, Source};
use super::reactions::*;
use super::scheduler::{SimStepper, SimulationResult, execute_program_observed};
use super::types::{BuffRequest, HitOrder, MoveBlock, MoveList, SimMoveList};
use super::world::{SquadSlotStatic, WorldState, compile_squad_static};
use crate::api::*;
use crate::build::panel::compute_squad_panels;
use crate::catalog::CATALOG;
use crate::compile::CompiledSlotProgram;
use crate::kits::{OperatorId, build_operator_ir, compile_suit_ir};
use crate::report::projection::{ProjectedTrace, project_events};
use crate::rules::{
    ArtsAnomalyKind, AttackChainSpec, BattleEvent, BuffConsumeOn, BuffStat, DefinitionContext,
    EventHeader, EventKind, EventPhase, FormId, HitSkillKind, PhysAnomalyKind, StateTags,
    TargetScope,
};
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
        weapon_pool: None,
        equip_ids: Default::default(),
        equip_forge: 0,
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
    let mut bare: Vec<SlotLoadoutInput> = inputs.to_vec();
    for inp in &mut bare {
        inp.weapon_id.clear();
        inp.equip_ids = Default::default();
    }
    let panels = compute_squad_panels(inputs);
    let mut team = compile_squad_static(&bare, &panels);
    for s in &mut team {
        s.panel.arts_intensity_f64 = 0.0;
        s.panel.report.poise_bonus = 0.0;
        s.panel.report.ult_charge_eff = 1.0;
    }
    team
}

fn attach_suit_to_slot(slot: &mut SquadSlotStatic, suit_id: &str) {
    let cat_op = CATALOG.resolve_operator(slot.operator_id).unwrap();
    let op_ir = build_operator_ir(
        slot.panel.op_idx,
        &DefinitionContext {
            op: cat_op,
            elite: 4,
            potential: 0,
            skill_levels: [12; 4],
            wisd: slot.panel.stance_attrs.0,
            will: slot.panel.stance_attrs.1,
        },
    );
    let suit_ir = compile_suit_ir(suit_id, &CATALOG.raw.suits[suit_id].bb);
    slot.program =
        CompiledSlotProgram::compile(&[&op_ir, &suit_ir], None, cat_op.main_attr, cat_op.sub_attr)
            .unwrap();
}

fn attach_suit_with_potential(slot: &mut SquadSlotStatic, potential: u8, suit_id: &str) {
    let cat_op = CATALOG.resolve_operator(slot.operator_id).unwrap();
    let op_ir = build_operator_ir(
        slot.panel.op_idx,
        &DefinitionContext {
            op: cat_op,
            elite: 4,
            potential: potential.min(5),
            skill_levels: [12; 4],
            wisd: slot.panel.stance_attrs.0,
            will: slot.panel.stance_attrs.1,
        },
    );
    let suit_ir = compile_suit_ir(suit_id, &CATALOG.raw.suits[suit_id].bb);
    slot.program =
        CompiledSlotProgram::compile(&[&op_ir, &suit_ir], None, cat_op.main_attr, cat_op.sub_attr)
            .unwrap();
}

fn form_key(slot: &SquadSlotStatic, form: FormId) -> &'static str {
    if form == FormId::PLUNGE {
        return "plunge";
    }
    slot.program
        .ir
        .actions
        .iter()
        .find(|a| a.form == form)
        .map(|a| a.form_key)
        .unwrap_or("")
}

fn open_prompt(
    world: &mut WorldState,
    slot: u8,
    team: &[SquadSlotStatic],
    dur_ms: u64,
    stacks: u8,
) {
    let trig = resolve_combo_trigger_key(&team[slot as usize].program);
    world.open_prompt_for_slot_with_prog(slot, None, None, trig, None, dur_ms, stacks, None);
}

fn attack_chain(team: &[SquadSlotStatic], world: &WorldState, slot: usize) -> AttackChainSpec {
    resolve_attack_chain(
        &team[slot].program,
        &world.active_slots()[slot].regs,
        world,
        team,
        slot,
    )
}

fn has_attachment(world: &WorldState, key: &str) -> bool {
    let now = world.clock.combat_ms;
    world
        .target
        .attachments
        .iter()
        .any(|a| a.key == key && a.expires_combat_ms > now)
}

#[test]
fn static_move_forms_are_unique_and_in_bounds_in_default_and_active_states() {
    let mut moves = SimMoveList::default();
    let mut exec = MoveList::default();
    for op in OperatorId::ALL {
        let team = squad(&[op.as_slug()]);
        let mut seen = std::collections::HashMap::new();
        let mut inspect = |step: &SimStepper<'_>, moves: &mut SimMoveList| {
            step.describe_slot_moves(0, true, moves);
            let mut mask = 0;
            for mv in moves.iter() {
                assert!(mv.form.0 < FormId::MAX_PER_SLOT, "{op:?} {mv:?}");
                let bit = mv.form.mask_bit(3);
                assert_eq!(mask & bit, 0, "{op:?} {mv:?}");
                mask |= bit;
                if let Some(prior) = seen.insert(mv.form, form_key(&team[0], mv.form)) {
                    assert_eq!(prior, form_key(&team[0], mv.form), "{op:?} {:?}", mv.form);
                }
            }
        };
        let mut start = SimStepper::new(&team, &target(), HotBurst, None, 0);
        inspect(&start, &mut moves);
        start.world.target.primary.burning_until_ms = 5000;
        inspect(&start, &mut moves);
        for action in [Battle, Combo, Ultimate] {
            let mut active = SimStepper::new(&team, &target(), HotBurst, None, 0);
            if action == Combo && op == OperatorId::ArgentFlow {
                open_prompt(&mut active.world, 0, &team, 4000, 1);
            }
            if active.step_instruction(0, &press(0, action), &mut exec) {
                active.advance_by_combat_ms(1000);
                inspect(&active, &mut moves);
            }
        }
        for (form, key) in [
            (FormId::BATTLE, "battle"),
            (FormId::COMBO, "combo"),
            (FormId::ULTIMATE, "ult"),
            (FormId::PLUNGE, "plunge"),
        ] {
            assert_eq!(seen.get(&form), Some(&key), "{op:?}");
        }
        let extra: &[&str] = match op {
            OperatorId::Arcane => &["arcane_detonate", "ult_p2"],
            OperatorId::Ardelia | OperatorId::Kay => {
                assert_eq!(seen.get(&FormId::PICKUP), Some(&"pickup"));
                &[]
            }
            OperatorId::ArgentFlow => &["argent_flow_benting"],
            OperatorId::Camille => &["camille_hunt"],
            OperatorId::Liino => &["liino_cancel"],
            OperatorId::Mifu => &["mifu_s2", "mifu_s3"],
            OperatorId::Mimino => &["mimino_cancel"],
            OperatorId::Purrchena => &["purrchena_headbutt"],
            OperatorId::Rossi => &["rossi_combo_p2"],
            OperatorId::Si => &["si_ink_open", "si_ink_close"],
            OperatorId::Wulfgard => &["battle_consume"],
            OperatorId::ZhuangFangyi => &["battle_free"],
            _ => &[],
        };
        for (form, key) in [FormId::DERIVED_0, FormId::DERIVED_1]
            .into_iter()
            .zip(extra)
        {
            assert_eq!(seen.get(&form), Some(key), "{op:?}");
        }
    }
}

#[test]
fn move_scratch_describes_only_the_current_slot() {
    let mut moves = SimMoveList::default();
    for op in OperatorId::ALL {
        let team = squad(&[op.as_slug()]);
        let step = SimStepper::new(&team, &target(), HotBurst, None, 0);
        step.describe_slot_moves(0, true, &mut moves);
        assert_eq!(
            moves.iter().filter(|m| m.form == FormId::ULTIMATE).count(),
            1,
            "{op:?}"
        );
        assert_eq!(
            moves.iter().filter(|m| m.form == FormId::PLUNGE).count(),
            1,
            "{op:?}"
        );
        for mv in moves.iter().filter(|m| m.form != FormId::PLUNGE) {
            let display = resolve_presentation(
                &team[0].program,
                &step.world.active_slots()[0].regs,
                &step.world,
                &team,
                0,
                mv.form,
            );
            assert!(
                !display.action_key.is_empty(),
                "{op:?} {}",
                form_key(&team[0], mv.form)
            );
            assert_eq!(
                mv.tags.contains(StateTags::ENHANCED_BASIC),
                display.opens_enhanced_stance_meta.is_some()
            );
            assert_eq!(
                mv.tags.contains(StateTags::TAKES_CONTROL),
                display
                    .opens_enhanced_stance_meta
                    .is_some_and(|meta| meta.takes_forced_control)
            );
        }
    }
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

fn multiplier(trace: &ProjectedTrace, index: usize) -> f64 {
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
) -> (SimulationResult, ProjectedTrace) {
    let mut trace = EventLogSink::new(true);
    let result = execute_program_observed(team, target, HotBurst, horizon, 0, program, &mut trace);
    let trace = project_events(&trace, team, program.len(), result.world.clock);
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
    facts: &mut EventList,
    trace: &mut EventLogSink,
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
        &mut NoopDispatcher,
        facts,
        trace,
    );
}

fn reaction(
    world: &mut WorldState,
    team: &[SquadSlotStatic],
    elem: Elem,
    level: u8,
) -> (DamageBreakdownReport, EventList) {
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
    let mut trace = EventLogSink::new(true);
    trace.replace_source(Source {
        program_index: Some(0),
        press_slot: None,
    });
    let mut facts = EventList::new();
    apply(
        world,
        team,
        elem,
        TargetScope::PrimaryOnly,
        &mut facts,
        &mut trace,
    );
    let mut trace = project_events(&trace, team, 1, world.clock);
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
) -> (Option<DamageBreakdownReport>, EventList) {
    let mut trace = EventLogSink::new(true);
    trace.replace_source(Source {
        program_index: Some(0),
        press_slot: None,
    });
    let mut facts = EventList::new();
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
        &mut NoopDispatcher,
        &mut facts,
        &mut trace,
    );
    (
        project_events(&trace, team, 1, world.clock).step_buckets[0]
            .reaction_breakdown
            .take(),
        facts,
    )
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
            assert!(
                facts
                    .iter()
                    .any(|f| f.kind == EventKind::ArtsAnomalyApplied && f.count == level)
            );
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
        assert!(!w.target.primary.is_conduct(w.clock.combat_ms));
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
        let mut trace = EventLogSink::new(true);
        let sim = step.finish_observed(vec![], &mut trace);
        let trace = project_events(&trace, &team, 0, sim.world.clock);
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
        &mut NoopDispatcher,
        &mut EventList::new(),
        &mut NoopSink,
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
            &mut EventList::new(),
            &mut EventLogSink::new(true),
        );
        w.advance_combat_time(19999);
    }
    assert_eq!(w.target.primary.inflict_stacks, 2);
    assert_eq!(w.target.secondaries()[0].inflict_stacks, 2);
    w.advance_combat_time(1);
    assert_eq!(w.target.primary.inflict_elem, None);
    assert_eq!(w.target.secondaries()[0].inflict_stacks, 0);
    let mut trace = EventLogSink::new(true);
    apply(
        &mut w,
        &team,
        Elem::Fire,
        TargetScope::AllTargets,
        &mut EventList::new(),
        &mut trace,
    );
    assert!(
        !trace
            .events
            .iter()
            .any(|e| matches!(e, super::observers::SimEvent::HitDealt { .. }))
    );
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
                .any(|f| f.kind == EventKind::TargetControlApplied),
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
        squad: vec![input("endministrator"), input("si")],
        target: target(),
        scenario: Sustained,
        timed_seconds: 0.0,
        main_control_operator_id: String::new(),
        pinned_combo_priority: None,
        program: vec![press(1, Battle)],
        benchmark_program: None,
    };
    let report = crate::replay(&req).report.unwrap();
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
    let report = crate::replay(&req).report.unwrap();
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
    let report = crate::replay(&req).report.unwrap();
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
    assert!(attack_chain(&team, &step.world, slot).is_enhanced_form);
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
    assert_eq!(step.world.link_stacks, 1);
    step.advance_by_combat_ms(1);
    assert_eq!(step.world.link_stacks, 0);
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
            has_attachment(&sim.world, "originium_crystal"),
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
        assert!(!has_attachment(&sim.world, "originium_crystal"));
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
    let mut trace = EventLogSink::new(true);
    trace.replace_source(Source {
        program_index: Some(0),
        press_slot: Some(1),
    });
    super::damage::deal_hit_damage(
        &mut step.world,
        1,
        &team,
        &HitOrder::new(Elem::Physical, 1.0, HitSkillKind::Battle, "battle", 0.0),
        super::damage::DamageKind::Direct,
        &mut NoopDispatcher,
        &mut EventList::new(),
        &mut trace,
    );
    near(trace.breakdowns[0].vuln_mult, 1.32);
}

#[test]
fn target_conditions_default_off_and_drive_enemy_attacks_guards_and_overheal() {
    let dummy: TargetInput = serde_json::from_str("{}").unwrap();
    assert_eq!(dummy.conditions, TargetConditions::default());
    let mut team = squad(&["snowshine", "ember"]);
    attach_suit_to_slot(&mut team[1], "suit_heal01");
    let active:TargetInput=serde_json::from_str(r#"{"conditions":{"enemyAttacks":true,"allowTargetKill":true,"targetBelowHalfHp":true,"assumeOverheal":true}}"#).unwrap();
    assert!(!active.conditions.enable_finisher);
    assert!(active.conditions.target_below_half_hp && active.conditions.allow_target_kill);
    for (target, red) in [(&dummy, 0.15), (&active, 0.30)] {
        let mut step = SimStepper::new(&team, target, HotBurst, None, 0);
        assert_eq!(step.world.target.conditions, target.conditions);
        let mut ev = BattleEvent::simple(
            EventHeader {
                actor: Some(1),
                instigator: Some(1),
                controller: step.world.current_controller_slot(),
                phase: EventPhase::ImmediateReaction,
                program_index: None,
            },
            EventKind::Healed,
        );
        ev.recipient_slot = Some(0);
        ev.skill_kind = Some(HitSkillKind::Combo);
        ev.flag_b = target.conditions.assume_overheal;
        step.dispatch_test_sync(EventPhase::ImmediateReaction, ev, &mut NoopSink);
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
    upsert_buff(&mut w, 0, BuffOrigin::Operator, &attr, &mut NoopSink);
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
    let mut refreshed = BuffRequest::new(
        "refresh",
        BuffTarget::SelfOnly,
        BuffStat::AtkPct,
        ElemFilter::All,
        0.12,
        5000,
    );
    refreshed.consume_on = BuffConsumeOn::NextCast(HitSkillKind::Battle);
    upsert_buff(&mut w, 0, BuffOrigin::Operator, &refreshed, &mut NoopSink);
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
        attach_suit_to_slot(&mut team[1], suit);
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
        let wave = |trace: &ProjectedTrace| {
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
    // 1. Immediate switches fail during a takeover. OnReady waits for control.
    //    Yvonne shooter stance blocks Battle and Plunge while active.
    let yv_team = squad(&["tangtang", "yvonne"]);
    let mut imm_yv_battle = press(1, Battle);
    imm_yv_battle.cue = CueConditionKind::Immediate;
    let mut imm_switch = press(0, InstructionActionKind::SwitchController);
    imm_switch.cue = CueConditionKind::Immediate;
    let (yv_sim, yv_trace) = run(
        &yv_team,
        &target(),
        Some(12_000),
        &[
            press(0, InstructionActionKind::SwitchController), // blocked: already active controller
            press(0, Ultimate), // Tangtang opens 4s plunge water field
            press(1, Ultimate), // Yvonne enters 7s forced shooter stance
            wait(550),
            imm_switch,
            imm_yv_battle,                           // blocked: yvonne_ult stance
            press(1, InstructionActionKind::Plunge), // blocked: yvonne_ult stance
            press(0, InstructionActionKind::SwitchController),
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
    assert!(yv_sim.executed_mask[7]);
    assert!(yv_trace.cue_records[7].press_combat_ms >= 7_000);
    assert_eq!(yv_trace.cue_records[7].controller_slot_at_press, 1);
    assert_eq!(yv_trace.cue_records[7].controller_slot_after, 0);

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
    let rep_aerial = crate::replay(&CombatReplayRequest {
        tier: None,
        squad: vec![input("typhoeus"), input("kay")],
        target: t4.clone(),
        scenario: HotBurst,
        timed_seconds: 0.0,
        main_control_operator_id: input("typhoeus").operator_id,
        pinned_combo_priority: None,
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
    // neither player_ops nor wait_before may ever exceed 5 shots, nor emit a 0-shot AerialVolleyWindow.
    for cue in &rep_aerial.cues {
        if let Some(&PlayerOperationKind::AerialVolleyWindow {
            shots_fired,
            max_shots,
            duration_combat_ms,
            ..
        }) = cue.player_ops.first()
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
    let rep_kay_tail = crate::replay(&CombatReplayRequest {
        tier: None,
        squad: vec![input("typhoeus"), input("kay")],
        target: t4,
        scenario: HotBurst,
        timed_seconds: 0.0,
        main_control_operator_id: input("typhoeus").operator_id,
        pinned_combo_priority: None,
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

    // 1B + P0-4 (tail_span conservation & idle cap):
    // - Yvonne 7s Ult in a 20s fixed window covers post-stance ground basic attacks without
    //   double-counting her ShooterFinisher payoff hit, conserving total_damage exactly.
    // - Typhoeus Battle in a 2.3s window (no ground basic hit after the 2.12s 5th aerial shot)
    //   caps tail_span at the 2.12s aerial end without idle inflation, while an 8.0s window
    //   retains all 2.12s..8.0s post-volley ground basic attacks.
    let mut yv = input("yvonne");
    yv.extra_ult_charge = 500.0;
    let rep_yv_fixed = crate::replay(&CombatReplayRequest {
        tier: None,
        squad: vec![yv],
        target: target(),
        scenario: HotBurst,
        timed_seconds: 20.0,
        main_control_operator_id: input("yvonne").operator_id,
        pinned_combo_priority: None,
        program: vec![press(0, Ultimate)],
        benchmark_program: None,
    })
    .report
    .unwrap();
    let yv_tail = rep_yv_fixed.tail_span.as_ref().unwrap();
    assert!(yv_tail.basic_stages > 0 && yv_tail.enhanced_attacks > 0);
    near(
        rep_yv_fixed.cues[0].total_damage + yv_tail.tail_damage,
        rep_yv_fixed.total_damage,
    );

    let rep_ty_short = crate::replay(&CombatReplayRequest {
        tier: None,
        squad: vec![input("typhoeus")],
        target: target(),
        scenario: ScenarioMode::Timed,
        timed_seconds: 3.0,
        main_control_operator_id: input("typhoeus").operator_id,
        pinned_combo_priority: None,
        program: vec![wait(700), press(0, Battle)],
        benchmark_program: None,
    })
    .report
    .unwrap();
    let ty_short_tail = rep_ty_short.tail_span.as_ref().unwrap();
    assert!(
        ty_short_tail.end_combat_ms < 3_000,
        "tail_span without post-volley ground hits should cap at last aerial shot, got {}ms",
        ty_short_tail.end_combat_ms
    );

    // 1D: substantive ComboTrigger wait cause is preserved over transient animation/input locks.
    let rep_wait = crate::replay(&CombatReplayRequest {
        tier: None,
        squad: vec![input("laevatain"), input("camille")],
        target: target(),
        scenario: HotBurst,
        timed_seconds: 0.0,
        main_control_operator_id: input("laevatain").operator_id,
        pinned_combo_priority: None,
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

#[test]
fn p0_3_initial_controller_slot_concurrent_takeover_block_and_span_closure() {
    let team = squad(&["tangtang", "laevatain", "yvonne"]);
    let mut step = SimStepper::new(&team, &target(), HotBurst, Some(20_000), 0);
    assert_eq!(step.world.initial_controller_slot, 0);

    // Manual switch mutates base_controller_slot, never initial_controller_slot.
    assert!(step.step_instruction(
        0,
        &press(1, InstructionActionKind::SwitchController),
        &mut MoveList::default()
    ));
    assert_eq!(step.world.base_controller_slot, 1);
    assert_eq!(step.world.initial_controller_slot, 0);

    // Forced takeover mutates base_controller_slot & forced_controller, never initial_controller_slot,
    // and clone_from preserves initial_controller_slot across pool reuse.
    let mut cloned = WorldState::new(&team, &target(), HotBurst, 2);
    assert_eq!(cloned.initial_controller_slot, 2);
    cloned.clone_from(&step.world);
    assert_eq!(cloned.initial_controller_slot, 0);

    // Concurrent forced-control Ultimates block with forced_controller_lock.
    let (sim, trace) = run(
        &team,
        &target(),
        Some(18_000),
        &[
            press(1, Ultimate), // Laevatain 15s forced takeover
            wait(2_000),
            press(2, Ultimate), // Yvonne forced takeover blocked while Laevatain holds lock
        ],
    );
    assert_eq!(sim.executed_mask, [true, true, false]);
    assert_eq!(
        trace.cue_records[2].blocked_reason,
        Some(MoveBlockReason::AlreadyInStance {
            key: "forced_controller_lock".into(),
        })
    );
    assert_eq!(sim.world.initial_controller_slot, 0);

    // ForcedTakeover controller_span closes at stance expiry and transitions to Base.
    let rep = crate::replay(&CombatReplayRequest {
        tier: None,
        squad: vec![input("tangtang"), input("yvonne")],
        target: target(),
        scenario: HotBurst,
        timed_seconds: 15.0,
        main_control_operator_id: input("tangtang").operator_id,
        pinned_combo_priority: None,
        program: vec![press(1, Ultimate)],
        benchmark_program: None,
    })
    .report
    .unwrap();
    let takeover = rep
        .multi_lane
        .controller_spans
        .iter()
        .find(|s| s.kind == ControllerSpanKind::ForcedTakeover)
        .expect("ForcedTakeover span must exist");
    assert!(
        (7_000..=7_500).contains(&takeover.end_combat_ms),
        "Yvonne 7s ForcedTakeover span must close at stance expiry (~7.16s), got {}ms",
        takeover.end_combat_ms
    );
    let post_base = rep
        .multi_lane
        .controller_spans
        .iter()
        .last()
        .expect("post-takeover Base span must exist");
    assert_eq!(post_base.kind, ControllerSpanKind::Base);
    assert_eq!(post_base.slot, 1);
    assert_eq!(post_base.start_combat_ms, takeover.end_combat_ms);
    assert_eq!(post_base.end_combat_ms, 15_000);
}

#[test]
fn p0_4_tail_span_damage_conservation_without_double_count_or_truncation() {
    // 1. Yvonne HotBurst 10s single Ultimate: ShooterFinisher must not be double-counted in tail_damage,
    //    and post-stance ground basic attacks up to 10s must be conserved.
    let rep_yv = crate::replay(&CombatReplayRequest {
        tier: None,
        squad: vec![input("yvonne")],
        target: target(),
        scenario: HotBurst,
        timed_seconds: 10.0,
        main_control_operator_id: input("yvonne").operator_id,
        pinned_combo_priority: None,
        program: vec![press(0, Ultimate)],
        benchmark_program: None,
    })
    .report
    .unwrap();
    let yv_cues_sum: f64 = rep_yv.cues.iter().map(|c| c.total_damage).sum();
    let yv_tail_dmg = rep_yv.tail_span.as_ref().map_or(0.0, |t| t.tail_damage);
    near(yv_cues_sum + yv_tail_dmg, rep_yv.total_damage);

    // 2. Typhoeus Timed 8s single Battle: post-volley ground basic attacks (2.12s..8.0s) must not be truncated.
    let rep_ty = crate::replay(&CombatReplayRequest {
        tier: None,
        squad: vec![input("typhoeus")],
        target: target(),
        scenario: ScenarioMode::Timed,
        timed_seconds: 8.0,
        main_control_operator_id: input("typhoeus").operator_id,
        pinned_combo_priority: None,
        program: vec![press(0, Battle)],
        benchmark_program: None,
    })
    .report
    .unwrap();
    let ty_tail = rep_ty
        .tail_span
        .as_ref()
        .expect("Typhoeus 8s tail_span must exist");
    assert!(
        ty_tail.basic_stages >= 4 && ty_tail.tail_damage > 0.0,
        "post-volley ground basic attacks must be counted in tail_span"
    );
    near(
        rep_ty.cues[0].total_damage + ty_tail.tail_damage,
        rep_ty.total_damage,
    );
}

#[test]
fn p1_1_audit_flags_short_buff_expiring_before_anchor_payoff_despite_enhanced_swings() {
    // Gilberta 5s Ultimate cast before Laevatain 15s Twilight grazes enhanced basic swings,
    // then expires before Laevatain's 4-molten Battle finisher (is_anchor_hit).
    let rep = crate::replay(&CombatReplayRequest {
        tier: Some(TierKey::Standard),
        squad: vec![input("laevatain"), input("gilberta")],
        target: target(),
        scenario: Sustained,
        timed_seconds: 0.0,
        main_control_operator_id: input("laevatain").operator_id,
        pinned_combo_priority: None,
        program: vec![
            press(0, Battle),
            press(0, Battle),
            press(0, Battle),
            press(0, Battle),   // Laevatain reaches 4 molten stacks
            press(1, Ultimate), // Gilberta opens 5s vulnerability field (after waiting energy or swap to HotBurst 45s)
            press(0, Ultimate),
            wait(5_600),
            press(0, Battle),
        ],
        benchmark_program: None,
    });
    let _ = rep;
    let rep = crate::replay(&CombatReplayRequest {
        tier: Some(TierKey::Standard),
        squad: vec![input("laevatain"), input("gilberta")],
        target: target(),
        scenario: HotBurst,
        timed_seconds: 45.0,
        main_control_operator_id: input("laevatain").operator_id,
        pinned_combo_priority: None,
        program: vec![
            press(0, Battle),
            press(0, Battle),
            press(0, Battle),
            press(0, Battle),   // Laevatain reaches 4 molten stacks
            press(1, Ultimate), // Gilberta opens 5s vulnerability field
            press(0, Ultimate), // Laevatain enters 15s Twilight & swings enhanced basics
            wait(5_600),        // 5s field expires during enhanced basics
            press(0, Battle),   // 4-molten anchor finisher misses Gilberta Ult window
        ],
        benchmark_program: None,
    })
    .report
    .unwrap();
    let nuke_cue = rep.cues.last().unwrap();
    assert!(
        nuke_cue.blocked_reason.is_none(),
        "anchor cue should execute cleanly, got {:?}",
        nuke_cue.blocked_reason
    );
    assert!(
        matches!(
            nuke_cue.coverage_warning,
            Some(CoverageWarning::DroppedBuffs { .. })
        ),
        "anchor payoff missing expired short buff must emit DroppedBuffs warning, got {:?}",
        nuke_cue.coverage_warning
    );
}

#[test]
fn p1_3_ground_footwork_blocked_during_yvonne_ult_and_typhoeus_aerial() {
    // 1. Yvonne shooter stance blocks Kay Pickup so ShooterFinisher is never delayed past 7.0s.
    let yv_team = squad(&["kay", "yvonne"]);
    let (yv_sim, yv_trace) = run(
        &yv_team,
        &target(),
        Some(12_000),
        &[
            press(0, Ultimate), // Kay drops 2 snacks
            press(1, Ultimate), // Yvonne enters 7s forced shooter stance
            wait(1_200),
            press(0, InstructionActionKind::Pickup), // blocked by yvonne_ult
            wait(6_200),
            press(0, InstructionActionKind::Pickup), // succeeds after yvonne_ult expires
        ],
    );
    assert_eq!(yv_sim.executed_mask, [true, true, true, false, true, true]);
    assert_eq!(
        yv_trace.cue_records[3].blocked_reason,
        Some(MoveBlockReason::AlreadyInStance {
            key: "yvonne_ult".into(),
        })
    );

    // 2. Typhoeus airborne volley blocks both Kay Pickup and Plunge with typhoeus_aerial.
    let ty_team = squad(&["typhoeus", "kay", "tangtang"]);
    let (ty_sim, ty_trace) = run(
        &ty_team,
        &target(),
        Some(10_000),
        &[
            press(1, Ultimate), // Kay drops 2 snacks
            press(2, Ultimate), // Tangtang opens 4s plunge water field
            press(0, Battle),   // Typhoeus takes off for 5 airborne shots (~1.92s)
            wait(300),
            press(1, InstructionActionKind::Pickup), // blocked while airborne
            press(0, InstructionActionKind::Plunge), // blocked while airborne
            wait(1_800),
            press(1, InstructionActionKind::Pickup), // succeeds after landing
        ],
    );
    assert_eq!(
        ty_sim.executed_mask,
        [true, true, true, true, false, false, true, true]
    );
    assert_eq!(
        ty_trace.cue_records[4].blocked_reason,
        Some(MoveBlockReason::AlreadyInStance {
            key: "typhoeus_aerial".into(),
        })
    );
    assert_eq!(
        ty_trace.cue_records[5].blocked_reason,
        Some(MoveBlockReason::AlreadyInStance {
            key: "typhoeus_aerial".into(),
        })
    );
}

#[test]
fn p1_4_endministrator_crystal_unlocks_grizzled_edge_1_5x_and_talent2_phys_vuln() {
    let mut team = compile(&[input("chen_qianyu"), potential("endministrator", 3)]);
    attach_suit_with_potential(&mut team[1], 3, "suit_crush_fracture");

    // 1. Battle Crush with active originium_crystal:
    //    - endministrator_crystal_shatter benefits from Talent 2 +20% Phys Vuln (1.20x),
    //    - Crush detects originium_crystal (had_phys_vuln = true) unlocking Grizzled Edge 1.5x (0.18),
    //    - P1 refunds 50 SP, and crystal shatters exactly once.
    let (sim, trace) = run(
        &team,
        &target(),
        None,
        &[
            press(0, Battle),
            press(0, Combo),
            press(1, Combo),
            wait(700),
            press(1, Battle),
        ],
    );
    assert_eq!(sim.executed_mask, [true; 5]);
    assert_eq!(sim.world.refunded_sp_milli, 50_000);
    assert!(!has_attachment(&sim.world, "originium_crystal"));
    let shatters: Vec<_> = trace
        .hits
        .iter()
        .filter(|h| h.hit_key == "endministrator_crystal_shatter")
        .collect();
    assert_eq!(shatters.len(), 1);
    assert!(
        shatters[0]
            .active_coverages
            .iter()
            .any(|c| c == "originium_crystal"),
        "Battle crystal shatter must receive Talent 2 +20% Phys Vuln before consumption"
    );
    let suit_buff = sim
        .world
        .buffs
        .iter()
        .find(|b| b.key == "suit_grizzled_edge_phys")
        .expect("suit_crush_fracture must proc on Crush");
    near(suit_buff.value, 0.18);

    // 2. Ultimate Bombard with active originium_crystal:
    //    both crystal_shatter and main ultimate hit receive Talent 2 +20% Phys Vuln before consumption.
    let (ult_sim, ult_trace) = run(
        &team,
        &target(),
        None,
        &[
            press(0, Battle),
            press(0, Combo),
            press(1, Combo),
            wait(700),
            press(1, Ultimate),
        ],
    );
    assert_eq!(ult_sim.executed_mask, [true; 5]);
    assert!(!has_attachment(&ult_sim.world, "originium_crystal"));
    assert_eq!(ult_sim.world.active_slots()[1].energy_milli, 15_000);
    for key in ["endministrator_crystal_shatter", "ultimate"] {
        let h = ult_trace
            .hits
            .iter()
            .find(|h| h.program_index == Some(4) && h.hit_key == key)
            .unwrap_or_else(|| panic!("missing Ult hit {key}"));
        assert!(
            h.active_coverages.iter().any(|c| c == "originium_crystal"),
            "Ult hit {key} must benefit from Talent 2 +20% Phys Vuln"
        );
    }
    near(
        ult_trace.step_buckets[4]
            .primary_breakdown
            .as_ref()
            .unwrap()
            .vuln_mult,
        1.20,
    );
}

#[test]
fn p1_5_multi_target_and_hot_start_combo_prompt_consistency() {
    let mut t2 = target();
    t2.target_count = 2;

    // 1. Secondary target reaching >= 2 / >= 3 Cryst while primary is cleared by Freeze
    //    unlocks Fluorite & Last Rite Combos through real skill execution.
    let cryst_team = squad(&["last_rite", "fluorite", "tangtang", "yvonne"]);
    let (cryst_sim, _) = run(
        &cryst_team,
        &t2,
        Some(15_000),
        &[
            press(2, Battle), // Tangtang AllTargets Cryst -> Primary=1, Secondary=1
            press(3, Battle), // Yvonne PrimaryOnly Freeze -> Primary=0, Secondary=1
            wait(2_500),
            press(2, Battle), // Tangtang AllTargets Cryst -> Primary=1 (<2), Secondary=2 (unlocks Fluorite!)
            press(1, Combo), // Fluorite adds 3rd Cryst to Secondary -> Secondary=3 (unlocks Last Rite!)
            press(0, Combo), // Last Rite shatters all 3 Cryst stacks on Secondary!
        ],
    );
    assert_eq!(cryst_sim.executed_mask, [true; 6]);
    assert_eq!(
        cryst_sim.world.active_slots()[0].spend_acc.base_combo_milli,
        40_000 + 3 * 15_000,
        "Last Rite Combo must consume and score all 3 Cryst stacks from secondary target"
    );
    assert_eq!(cryst_sim.world.target.secondaries()[0].inflict_stacks, 0);

    // 2. Rossi only opens Combo prompt when ArtsInflictionApplied lands on primary target with Break.
    //    When primary holds 1 Break + 1 Fire and Tangtang Battle freezes primary (clearing primary to 0 stacks)
    //    while applying 1 Cryst to secondary, Rossi must NOT open an uncastable Combo prompt.
    let rossi_team = squad(&["rossi", "chen_qianyu", "tangtang"]);
    let (rossi_sim, _) = run(
        &rossi_team,
        &t2,
        Some(12_000),
        &[
            press(0, Ultimate), // Rossi PrimaryOnly 1 Fire (Secondary=0)
            press(1, Battle),   // Chen Primary 1 Break (opens 4s Rossi prompt)
            wait(4_300),        // Let initial 4s prompt expire while 1 Break & 1 Fire remain
            press(2, Battle), // Tangtang AllTargets Cryst -> Primary freezes to 0 stacks, Secondary gets 1 Cryst
        ],
    );
    assert_eq!(rossi_sim.executed_mask, [true; 4]);
    assert_eq!(rossi_sim.world.target.primary.inflict_stacks, 0);
    assert_eq!(rossi_sim.world.target.secondaries()[0].inflict_stacks, 1);
    assert!(
        rossi_sim.world.active_prompt_for_slot(0).is_none(),
        "secondary-only infliction must not open Rossi combo prompt when primary is cleared by Freeze"
    );

    // 3. Typhoeus HotBurst seeds initial combo prompt (valid within 20s, expires after 20s).
    let ty_team = squad(&["typhoeus"]);
    let (hot_ok, hot_ok_trace) = run(&ty_team, &target(), Some(5_000), &[press(0, Combo)]);
    assert_eq!(hot_ok.executed_mask, [true]);
    assert!(matches!(
        hot_ok_trace.cue_records[0].linkage,
        Some(CueLinkageKind::ComboFromTrigger {
            ref trigger_key,
            ..
        }) if trigger_key == "revelation_eight_stacks"
    ));

    let (hot_exp, hot_exp_trace) = run(
        &ty_team,
        &target(),
        Some(25_000),
        &[wait(20_500), press(0, Combo)],
    );
    assert_eq!(hot_exp.executed_mask, [true, false]);
    assert_eq!(
        hot_exp_trace.cue_records[1].blocked_reason,
        Some(MoveBlockReason::MissingComboPrompt {
            trigger_key: "revelation_eight_stacks".to_string(),
        })
    );
}

#[test]
fn p1_6_damage_pool_natural_expiry_attribution_and_derived_followup_linkages() {
    // 1. Si natural 20s DamagePoolExpiry attributes fixed true damage to cues[0].total_damage.
    let rep_si = crate::replay(&CombatReplayRequest {
        tier: None,
        squad: vec![input("si"), input("endministrator")],
        target: target(),
        scenario: ScenarioMode::Timed,
        timed_seconds: 25.0,
        main_control_operator_id: input("endministrator").operator_id,
        pinned_combo_priority: None,
        program: vec![press(0, Battle), press(1, Battle)],
        benchmark_program: None,
    })
    .report
    .unwrap();
    let pool_hit = rep_si
        .multi_lane
        .hits
        .iter()
        .find(|h| h.hit_key == "pool_natural_settle")
        .expect("Si 20s natural pool expiry hit must fire");
    assert_eq!(pool_hit.program_index, Some(0));
    assert!(pool_hit.damage > 100.0);
    let cue0_hits_sum: f64 = rep_si
        .multi_lane
        .hits
        .iter()
        .filter(|h| h.program_index == Some(0))
        .map(|h| h.damage)
        .sum();
    near(rep_si.cues[0].total_damage, cue0_hits_sum);
    assert!(rep_si.cues[0].total_damage > pool_hit.damage);
    let cues_sum: f64 = rep_si.cues.iter().map(|c| c.total_damage).sum();
    let tail_dmg = rep_si.tail_span.as_ref().map_or(0.0, |t| t.tail_damage);
    near(cues_sum + tail_dmg, rep_si.total_damage);

    // 2. argent_flow_benting, zhuang_fangyi_battle_free, and purrchena_headbutt populate DerivedFollowUp linkage.
    let af_team = squad(&["argent_flow", "chen_qianyu"]);
    let (af_sim, af_trace) = run(
        &af_team,
        &target(),
        Some(10_000),
        &[
            press(1, Battle),
            press(0, Combo),
            form(0, Battle, "argent_flow_benting"),
        ],
    );
    assert_eq!(af_sim.executed_mask, [true, true, true]);
    assert!(matches!(
        af_trace.cue_records[2].linkage,
        Some(CueLinkageKind::DerivedFollowUp {
            parent_program_index: Some(1),
            ..
        })
    ));

    let zf_team = squad(&["zhuang_fangyi"]);
    let (zf_sim, zf_trace) = run(
        &zf_team,
        &target(),
        Some(10_000),
        &[press(0, Ultimate), form(0, Battle, "battle_free")],
    );
    assert_eq!(zf_sim.executed_mask, [true, true]);
    assert!(matches!(
        zf_trace.cue_records[1].linkage,
        Some(CueLinkageKind::DerivedFollowUp {
            parent_program_index: Some(0),
            ..
        })
    ));

    let pu_team = squad(&["purrchena"]);
    let (pu_sim, pu_trace) = run(
        &pu_team,
        &target(),
        Some(10_000),
        &[press(0, Battle), form(0, Battle, "purrchena_headbutt")],
    );
    assert_eq!(pu_sim.executed_mask, [true, true]);
    assert!(matches!(
        pu_trace.cue_records[1].linkage,
        Some(CueLinkageKind::DerivedFollowUp {
            parent_program_index: Some(0),
            ..
        })
    ));
}

#[test]
fn p1_7_and_p2_2_tables_solemn_phalanx_will_partition_and_timed_total_damage_ranking() {
    // P1-7: Ardelia wearing wpn_funnel_0016 (Solemn Phalanx) in a spell carry team
    //       must evaluate Will > Wisd tuples so suit_usp02 activates team spell vulnerability.
    let maxed = |key: &str| SlotLoadoutInput {
        weapon_ranks: [9, 9, 9],
        weapon_pool: None,
        equip_forge: 3,
        ..input(key)
    };
    let mut ardelia = maxed("ardelia");
    ardelia.weapon_id = "wpn_funnel_0016".into();
    let cat_ardelia = CATALOG.resolve_operator("ardelia").unwrap();
    let ardelia_idx = OperatorId::from_id_or_alias(&cat_ardelia.id).unwrap();
    let auras_single =
        crate::build::panel::collect_team_panel_auras(std::slice::from_ref(&ardelia));
    let ardelia_ir = build_operator_ir(
        ardelia_idx,
        &DefinitionContext {
            op: cat_ardelia,
            elite: ardelia.elite,
            potential: ardelia.potential,
            skill_levels: ardelia.skill_levels,
            wisd: 0,
            will: 0,
        },
    );
    let ardelia_prog = CompiledSlotProgram::compile(
        &[&ardelia_ir],
        None,
        cat_ardelia.main_attr,
        cat_ardelia.sub_attr,
    )
    .unwrap();
    let ardelia_mono = crate::build::pareto::build_slot_monotonicity_profile(
        cat_ardelia,
        &ardelia_prog.summary,
        true,
        false,
    );
    let mut has_will_gt_wisd_tuple = false;
    crate::build::pareto::SlotEquipUniverse::build(
        cat_ardelia,
        &ardelia,
        &ardelia_mono,
        &[Some("suit_usp02")],
    )
    .groups[0]
        .for_each_tuple(|ids, _, _| {
            if has_will_gt_wisd_tuple {
                return;
            }
            let mut s = ardelia.clone();
            s.equip_ids = ids.map(str::to_string);
            if crate::build::panel::compute_single_slot_panel(&s, &auras_single).is_some_and(|p| {
                p.report.active_suit_id.as_deref() == Some("suit_usp02")
                    && p.report.will_val > p.report.wisd_val
            }) {
                has_will_gt_wisd_tuple = true;
            }
        });
    assert!(
        has_will_gt_wisd_tuple,
        "SlotEquipUniverse must retain Will > Wisd suit_usp02 tuples for Ardelia + wpn_funnel_0016"
    );

    let equip_carry = |key: &str, suit_id: &'static str| -> SlotLoadoutInput {
        let mut s = maxed(key);
        let cat_op = CATALOG.resolve_operator(key).unwrap();
        let idx = OperatorId::from_id_or_alias(&cat_op.id).unwrap();
        let ca = crate::build::panel::collect_team_panel_auras(std::slice::from_ref(&s));
        let op_ir = build_operator_ir(
            idx,
            &DefinitionContext {
                op: cat_op,
                elite: s.elite,
                potential: s.potential,
                skill_levels: s.skill_levels,
                wisd: 0,
                will: 0,
            },
        );
        let prog = CompiledSlotProgram::compile(&[&op_ir], None, cat_op.main_attr, cat_op.sub_attr)
            .unwrap();
        let mono = crate::build::pareto::build_slot_monotonicity_profile(
            cat_op,
            &prog.summary,
            false,
            false,
        );
        let base =
            crate::build::panel::SlotPreGearBase::from_slot(cat_op, &s, &s.weapon_id, &ca).unwrap();
        let suit_static = CATALOG.raw.suits[suit_id].static_bonus;
        let mut best: Option<(f64, [&'static str; 4])> = None;
        crate::build::pareto::SlotEquipUniverse::build(cat_op, &s, &mono, &[Some(suit_id)]).groups
            [0]
        .for_each_tuple(|ids, _, vec| {
            let p = base.eval_fast_equip_vec(false, &suit_static, vec);
            let sc = p.panel_atk * (1.0 + p.crit_rate);
            if best.is_none_or(|(prev, _)| sc > prev) {
                best = Some((sc, ids));
            }
        });
        s.equip_ids = best
            .map(|(_, ids)| ids.map(str::to_string))
            .expect("carry suit tuple");
        s
    };
    let ardelia_combo = ProgramInstruction {
        cue: CueConditionKind::AfterFinalStrike,
        ..press(3, Combo)
    };
    let squad_p1_7 = vec![
        equip_carry("last_rite", "suit_pulse_cryst01"),
        equip_carry("yvonne", "suit_criti01"),
        equip_carry("laevatain", "suit_fire_natr01"),
        ardelia,
    ];
    let prog_p1_7 = vec![
        ardelia_combo,      // clean physical Final Strike from Last Rite -> applies Corrupt
        press(3, Battle), // 100 SP: consumes Corrupt -> ardelia_all_vuln -> SolemnPhalanx (25s window)!
        press(2, Ultimate), // Laevatain Twilight stance
        press(2, Battle), // 100 SP: Laevatain enhanced battle spell nuke
        press(0, Ultimate), // Last Rite 3-slash Cryst spell nuke
    ];
    let tables = crate::compute_tables(&CombatTablesRequest {
        squad: squad_p1_7,
        target: target(),
        scenario: HotBurst,
        timed_seconds: 14.0,
        main_control_operator_id: input("last_rite").operator_id,
        program: prog_p1_7,
        focus_slot: 3,
    });
    assert!(tables.ok, "compute_tables failed: {:?}", tables.error);
    let usp02_row = tables
        .suit_rows
        .iter()
        .find(|r| r.suit_id.as_deref() == Some("suit_usp02"))
        .expect("suit_usp02 row must exist");
    let mut probe_slot = maxed("ardelia");
    probe_slot.weapon_id = "wpn_funnel_0016".into();
    probe_slot.equip_ids = usp02_row.equip_ids.clone();
    let auras = crate::build::panel::collect_team_panel_auras(std::slice::from_ref(&probe_slot));
    let chosen_panel = crate::build::panel::compute_single_slot_panel(&probe_slot, &auras).unwrap();
    assert!(
        chosen_panel.report.will_val > chosen_panel.report.wisd_val,
        "suit_usp02 on wpn_funnel_0016 must pick Will > Wisd tuple (got wisd={}, will={})",
        chosen_panel.report.wisd_val,
        chosen_panel.report.will_val
    );

    // P2-2: In Timed mode, potential_rows step_gain_pct & rel_from_p0r1_team_pct follow total_damage
    //       (even when an energy-gated Ultimate changes cinematic elapsed_ms).
    let mut lr = input("last_rite");
    lr.potential = 0;
    let timed_tables = crate::compute_tables(&CombatTablesRequest {
        squad: vec![lr],
        target: target(),
        scenario: ScenarioMode::Timed,
        timed_seconds: 12.0,
        main_control_operator_id: input("last_rite").operator_id,
        program: vec![press(0, Battle), press(0, Ultimate)],
        focus_slot: 0,
    });
    assert!(timed_tables.ok);
    for w in timed_tables.potential_rows.windows(2) {
        assert!(
            w[1].rel_from_p0r1_team_pct + 1e-6 >= w[0].rel_from_p0r1_team_pct,
            "Timed potential ladder relative team metric must be non-decreasing across potentials: {:?} -> {:?}",
            w[0],
            w[1]
        );
    }
}

#[test]
fn p2_3_charge_ult_pickup_cap() {
    // P2-3: Kay Lv.12 ChargeLoop Ultimate spawns 2 snacks (+20 SP direct + 2*15 SP = 50 SP);
    //       a 3rd Pickup (+15 SP) from Talent 2 stagger honey cake must NOT inflate charge_ult.sp_recovered to 65 SP.
    let mut low_poise_target = target();
    low_poise_target.poise = 15.0;
    let mk_charge = |slot: u8, action: InstructionActionKind| ProgramInstruction {
        section: SectionKind::ChargeLoop,
        ..press(slot, action)
    };
    let rep_kay = crate::replay(&CombatReplayRequest {
        tier: None,
        squad: vec![input("kay"), input("endministrator")],
        target: low_poise_target,
        scenario: HotBurst,
        timed_seconds: 12.0,
        main_control_operator_id: input("endministrator").operator_id,
        pinned_combo_priority: None,
        program: vec![
            mk_charge(0, Ultimate), // +20 SP direct, spawns 2 Ult snacks + triggers stagger (+1 honey cake)
            mk_charge(0, InstructionActionKind::Pickup),
            mk_charge(0, InstructionActionKind::Pickup),
            mk_charge(0, InstructionActionKind::Pickup),
        ],
        benchmark_program: None,
    })
    .report
    .unwrap();
    assert!(rep_kay.cues.iter().all(|c| c.blocked_reason.is_none()));
    let charge_ult = rep_kay.cues[0]
        .charge_ult
        .as_ref()
        .expect("Kay ChargeLoop Ult must carry charge_ult report");
    near(charge_ult.sp_recovered, 50.0);
}

#[test]
fn purrchena_non_damaging_parry_reports_triggered_counter() {
    for attacks in [true, false] {
        let mut t = target();
        t.conditions.enemy_attacks = attacks;
        let report = crate::replay(&CombatReplayRequest {
            tier: None,
            squad: vec![input("purrchena")],
            target: t,
            scenario: HotBurst,
            timed_seconds: 0.0,
            main_control_operator_id: String::new(),
            pinned_combo_priority: None,
            program: vec![wait(2500), press(0, Battle), wait(600)],
            benchmark_program: None,
        })
        .report
        .unwrap();
        let cue = &report.cues[1];
        assert_eq!(cue.direct_damage, 0.0);
        assert!(matches!(
            cue.player_ops.first(),
            Some(PlayerOperationKind::GuardCounterWindow { triggered_counter, .. })
                if *triggered_counter == attacks
        ));
        assert_eq!(
            cue.defense_events
                .iter()
                .any(|ev| matches!(ev.kind, DefenseSupportKind::CounterTriggered)),
            attacks
        );
    }
}

#[test]
fn replay_tracks_global_combo_priority_order_and_flags_contradictions() {
    let squad_inputs = vec![
        input("laevatain"),
        input("si"),
        input("camille"),
        input("gilberta"),
    ];
    let replay_with = |program: Vec<ProgramInstruction>| {
        crate::replay(&CombatReplayRequest {
            tier: None,
            squad: squad_inputs.clone(),
            target: target(),
            scenario: Sustained,
            timed_seconds: 0.0,
            main_control_operator_id: squad_inputs[0].operator_id.clone(),
            pinned_combo_priority: None,
            program,
            benchmark_program: None,
        })
        .report
        .unwrap()
    };

    // Camille (slot 2) fires ahead of Si (slot 1) on the same Final Strike trigger -> 2 > 1.
    let consistent = replay_with(vec![press(2, Battle), press(2, Combo), press(1, Combo)]);
    assert!(consistent.combo_priority_constrained);
    assert!(
        !consistent
            .issues
            .iter()
            .any(|i| i.code == AuditIssueCode::ComboPriorityConflict),
        "consistent order should have no conflict: {:?}",
        consistent.issues
    );
    let pos_cam = consistent
        .combo_priority_slots
        .iter()
        .position(|&s| s == 2)
        .unwrap();
    let pos_si = consistent
        .combo_priority_slots
        .iter()
        .position(|&s| s == 1)
        .unwrap();
    assert!(
        pos_cam < pos_si,
        "expected slot 2 before slot 1: {:?}",
        consistent.combo_priority_slots
    );

    // Next trigger flips to Si (slot 1) ahead of Camille (slot 2) -> flags ComboPriorityConflict.
    let conflicting = replay_with(vec![
        press(2, Battle),
        press(2, Combo),
        press(1, Combo),
        wait(18_000),
        press(2, Battle),
        press(1, Combo),
        press(2, Combo),
    ]);
    assert!(
        conflicting
            .issues
            .iter()
            .any(|i| i.code == AuditIssueCode::ComboPriorityConflict),
        "flipped simultaneous combo order must emit ComboPriorityConflict: {:?}",
        conflicting.issues
    );
}

#[test]
fn pinned_combo_priority_enforces_order_on_replay_and_solve() {
    let squad_inputs = vec![
        input("laevatain"),
        input("si"),
        input("camille"),
        input("gilberta"),
    ];
    let pinned_si_first: Vec<String> = squad_inputs.iter().map(|s| s.operator_id.clone()).collect();

    // Firing Camille (slot 2) ahead of Si (slot 1) on the first trigger violates pinned Si > Camille.
    let rep_conflict = crate::replay(&CombatReplayRequest {
        tier: None,
        squad: squad_inputs.clone(),
        target: target(),
        scenario: Sustained,
        timed_seconds: 0.0,
        main_control_operator_id: squad_inputs[0].operator_id.clone(),
        pinned_combo_priority: Some(pinned_si_first.clone()),
        program: vec![press(2, Battle), press(2, Combo), press(1, Combo)],
        benchmark_program: None,
    })
    .report
    .unwrap();
    assert!(
        rep_conflict
            .issues
            .iter()
            .any(|i| i.code == AuditIssueCode::ComboPriorityConflict),
        "violating pinned combo order must flag ComboPriorityConflict: {:?}",
        rep_conflict.issues
    );
    assert_eq!(rep_conflict.combo_priority_slots, vec![0, 1, 2, 3]);

    // Matching pinned order (Si before Camille) has zero conflict.
    let rep_clean = crate::replay(&CombatReplayRequest {
        tier: None,
        squad: squad_inputs.clone(),
        target: target(),
        scenario: Sustained,
        timed_seconds: 0.0,
        main_control_operator_id: squad_inputs[0].operator_id.clone(),
        pinned_combo_priority: Some(pinned_si_first.clone()),
        program: vec![press(2, Battle), press(1, Combo), press(2, Combo)],
        benchmark_program: None,
    })
    .report
    .unwrap();
    assert!(
        !rep_clean
            .issues
            .iter()
            .any(|i| i.code == AuditIssueCode::ComboPriorityConflict),
        "matching pinned order must not flag conflict: {:?}",
        rep_clean.issues
    );

    // Solving with pinned reverse order [0, 2, 1, 3] produces zero conflicts and honors the order.
    let pinned_cam_first = vec![
        squad_inputs[0].operator_id.clone(),
        squad_inputs[2].operator_id.clone(),
        squad_inputs[1].operator_id.clone(),
        squad_inputs[3].operator_id.clone(),
    ];
    let mut query = SolveQuery::fixed_squad(
        squad_inputs,
        target(),
        ScenarioMode::HotBurst,
        GearScope::KeepWeapons,
    );
    query.teams[0].timed_seconds = 15.0;
    query.teams[0].pinned_combo_priority = Some(pinned_cam_first);
    let solved = crate::solve_query(&query);
    assert!(solved.ok && !solved.raw_top.is_empty() && !solved.raw_top[0].tiers.is_empty());
    for tier in &solved.raw_top[0].tiers {
        assert_eq!(tier.combo_priority_slots, vec![0, 2, 1, 3]);
        assert!(
            !tier
                .issues
                .iter()
                .any(|i| i.code == AuditIssueCode::ComboPriorityConflict),
            "solved tier {:?} violated pinned combo priority: {:?}",
            tier.tier,
            tier.issues
        );
    }
}
