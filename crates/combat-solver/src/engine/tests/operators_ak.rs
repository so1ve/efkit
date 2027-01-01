use super::super::damage::{DamageKind, deal_hit_damage};
use super::*;
use crate::rules::EnergySourceTag;

#[test]
fn standard_attack_uses_catalog_stages_and_only_one_projectile_variant() {
    for (op, count, expected) in [
        ("alesh", 5, 3.1),
        ("ardelia", 4, 4.0),
        ("fluorite", 4, 3.21),
        ("endministrator", 5, 3.48),
    ] {
        let team = squad(&[op]);
        let step = SimStepper::new(&team, &target(), HotBurst, None, 0);
        let spec = attack_chain(&team, &step.world, 0);
        assert_eq!(spec.stage_count, count, "{op}");
        let stages = &spec.stages[..usize::from(count)];
        near(stages.iter().map(|s| s.mult).sum(), expected);
        assert_eq!(stages.iter().filter(|s| s.is_final_strike).count(), 1);
        assert!(stages.last().unwrap().is_final_strike);
        if op == "endministrator" {
            for (s, (scale, hits)) in
                stages
                    .iter()
                    .zip([(0.51, 1), (0.61, 1), (0.68, 2), (0.78, 4), (0.90, 1)])
            {
                near(s.mult, scale);
                assert_eq!(s.hit_segments, hits);
            }
        }
    }
}

#[test]
fn skill_final_strike_emits_one_impact_only_for_controller() {
    let team = squad(&["ardelia", "chen_qianyu"]);
    let mut step = SimStepper::new(&team, &target(), HotBurst, None, 0);
    let mut hit = HitOrder::new(Elem::Physical, 2.0, HitSkillKind::Ultimate, "ultimate", 0.0);
    hit.hit_segments = 5;
    hit.is_final_strike = true;
    for slot in [1, 0] {
        let mut facts = EventList::new();
        deal_hit_damage(
            &mut step.world,
            slot,
            &team,
            &hit,
            DamageKind::Direct,
            &mut NoopDispatcher,
            &mut facts,
            &mut NoopSink,
        );
        assert_eq!(
            facts
                .iter()
                .filter(|f| f.kind == EventKind::FinalStrikeImpact
                    && f.header.controller == 0
                    && f.flag_a)
                .count(),
            usize::from(slot == 0)
        );
    }
}

#[test]
fn akekuri_two_thrusts_and_three_pulses_stack_with_distinct_expiries() {
    let team = compile(&[potential("akekuri", 5), input("endministrator")]);
    let mut target = target();
    target.poise = 10.0;
    let (sim, trace) = run(
        &team,
        &target,
        None,
        &[press(1, Battle), press(0, Combo), press(0, Ultimate)],
    );
    assert_eq!(sim.executed_mask, [true; 3]);
    assert_eq!(
        trace.hits.iter().filter(|h| h.hit_key == "combo").count(),
        2
    );
    let started = trace.cue_records[2].press_combat_ms;
    let atk = sim
        .world
        .buffs
        .iter()
        .find(|b| b.key == "akekuri_recovery_atk")
        .unwrap();
    near(atk.value, 0.5);
    assert_eq!(atk.stacks, 5);
    assert_eq!(u64::from(sim.world.link_expiries[0]), started + 5900);
    let (_, trace) = run(&team, &target, Some(1200), &[press(0, Ultimate)]);
    assert!(
        trace
            .buff_spans
            .iter()
            .any(|b| b.buff_key == "akekuri_ult_team_atk" && b.end_combat_ms == 900)
    );
}

#[test]
fn alesh_freeze_energy_obeys_source_and_icd_and_only_consumption_unlocks_combo() {
    let team = squad(&["alesh", "estella"]);
    let mut step = SimStepper::new(&team, &target(), Sustained, None, 0);
    let make_hdr = |actor: u8| EventHeader {
        actor: Some(actor),
        instigator: Some(actor),
        controller: 0,
        phase: EventPhase::DeferredReaction,
        program_index: None,
    };
    // ArtsInflictionConsumed alone must NOT unlock Alesh's combo or grant energy.
    let mut inf_cons = BattleEvent::simple(make_hdr(0), EventKind::ArtsInflictionConsumed);
    inf_cons.elem = Some(Elem::Cryst);
    inf_cons.secondary_count = 1;
    step.broadcast_test_events(smallvec::smallvec![inf_cons], &mut NoopSink);
    assert_eq!(step.world.active_slots()[0].energy_milli, 0);
    assert!(step.world.active_prompt_for_slot(0).is_none());

    // Self freeze at t=0 -> +12 energy (12000 milli).
    let mut frz0 = BattleEvent::simple(make_hdr(0), EventKind::ArtsAnomalyApplied);
    frz0.arts_kind = Some(ArtsAnomalyKind::Frozen);
    frz0.count = 1;
    frz0.flag_a = true;
    step.broadcast_test_events(smallvec::smallvec![frz0], &mut NoopSink);
    assert_eq!(step.world.active_slots()[0].energy_milli, 12_000);

    // Ally freeze at t=2999 -> within 3s ICD, no extra energy.
    step.world.advance_combat_time(2999);
    let mut frz1 = BattleEvent::simple(make_hdr(1), EventKind::ArtsAnomalyApplied);
    frz1.arts_kind = Some(ArtsAnomalyKind::Frozen);
    frz1.count = 1;
    frz1.flag_a = true;
    step.broadcast_test_events(smallvec::smallvec![frz1], &mut NoopSink);
    assert_eq!(step.world.active_slots()[0].energy_milli, 12_000);

    // Ally freeze at t=3000 -> off ICD, +4 energy (4000 milli).
    step.world.advance_combat_time(1);
    step.broadcast_test_events(smallvec::smallvec![frz1], &mut NoopSink);
    assert_eq!(step.world.active_slots()[0].energy_milli, 16_000);

    // Consuming Frozen at t=3001 unlocks Alesh's combo.
    step.world.advance_combat_time(1);
    let mut anom_cons = BattleEvent::simple(make_hdr(0), EventKind::ArtsAnomalyConsumed);
    anom_cons.arts_kind = Some(ArtsAnomalyKind::Frozen);
    step.broadcast_test_events(smallvec::smallvec![anom_cons], &mut NoopSink);
    assert!(step.world.active_prompt_for_slot(0).is_some());
}

#[test]
fn alesh_rare_fish_is_an_expectation_and_execute_requires_low_hp() {
    let team = compile(&[potential("alesh", 5)]);
    let mut step = SimStepper::new(&team, &target(), HotBurst, None, 0);
    open_prompt(&mut step.world, 0, &team, 4000, 1);
    assert!(step.step_instruction(0, &press(0, Combo), &mut MoveList::default()));
    step.advance_by_combat_ms(300);
    assert!(step.world.expected_extra_sp_milli > 0);
    assert!(
        step.world
            .buffs
            .iter()
            .any(|b| b.key == "alesh_rare_fish" && b.target == BuffTarget::AllAllies)
    );
    let mut target = target();
    let (base, before) = run(&team, &target, None, &[press(0, Ultimate)]);
    target.conditions.target_below_half_hp = true;
    target.conditions.allow_target_kill = true;
    let (boost, after) = run(&team, &target, None, &[press(0, Ultimate)]);
    assert!(multiplier(&after, 0) > multiplier(&before, 0));
    assert!(boost.world.sp_recovered_total_milli > base.world.sp_recovered_total_milli);
}

#[test]
fn antal_focus_gates_echo_and_boosts_only_after_twenty_seconds() {
    let team = compile(&[potential("antal", 5), input("akekuri")]);
    for delay in [None, Some(500), Some(61000)] {
        let mut step = SimStepper::new(&team, &target(), HotBurst, None, 0);
        if let Some(delay) = delay {
            assert!(step.step_instruction(0, &press(0, Battle), &mut MoveList::default()));
            step.advance_by_combat_ms(delay);
        }
        assert!(step.step_instruction(1, &press(1, Battle), &mut MoveList::default()));
        step.advance_by_combat_ms(300);
        assert_eq!(
            step.world.active_prompt_for_slot(0).is_some(),
            delay == Some(500)
        );
        if delay == Some(500) {
            assert!(step.step_instruction(2, &press(0, Combo), &mut MoveList::default()));
            step.advance_by_combat_ms(500);
            assert_eq!(step.world.target.primary.inflict_stacks, 2);
            let vuln = |world: &WorldState| {
                world
                    .buffs
                    .iter()
                    .find(|b| b.key.starts_with("antal_") && b.target == BuffTarget::Enemy)
                    .unwrap()
                    .value
            };
            near(vuln(&step.world), 0.1);
            step.advance_by_combat_ms(20_000);
            near(vuln(&step.world), 0.14);
        }
    }
}

fn arcane(wisdom: bool, potential: u8) -> Vec<SquadSlotStatic> {
    let mut team = squad(&["arcane", "gilberta"]);
    let cat_op = CATALOG.resolve_operator("arcane").unwrap();
    let wisd = if wisdom { 500 } else { 0 };
    let will = 300;
    team[0].panel.stance_attrs = (wisd, will);
    let op_ir = build_operator_ir(
        OperatorId::Arcane,
        &DefinitionContext {
            op: cat_op,
            elite: 4,
            potential,
            skill_levels: [12; 4],
            wisd,
            will,
        },
    );
    team[0].program =
        CompiledSlotProgram::compile(&[&op_ir], None, cat_op.main_attr, cat_op.sub_attr).unwrap();
    team
}

#[test]
fn arcane_first_ultimate_keeps_base_scale_and_amp_is_self_only() {
    for wisdom in [false, true] {
        for p in [0, 5] {
            let team = arcane(wisdom, p);
            let (sim, trace) = run(&team, &target(), Some(1000), &[press(0, Ultimate)]);
            near(multiplier(&trace, 0), 1.8);
            let amp = sim
                .world
                .buffs
                .iter()
                .find(|b| b.key == "arcane_wisd_ult_amp");
            assert_eq!(amp.is_some(), wisdom);
            if let Some(b) = amp {
                assert_eq!(b.target, BuffTarget::SelfOnly);
                near(b.value, if p == 5 { 0.4 } else { 0.24 });
            }
            let hit_ms = trace
                .hits
                .iter()
                .find(|h| h.hit_key == "ultimate")
                .unwrap()
                .combat_ms;
            assert_eq!(
                sim.world.target.primary.corrupt_until_ms - hit_ms,
                if p == 5 { 30000 } else { 25000 }
            );
        }
    }
}

#[test]
fn arcane_locks_energy_and_blocks_first_ultimate_through_pending_second_ultimate() {
    let team = arcane(false, 0);
    let mut step = SimStepper::new(&team, &target(), HotBurst, None, 1);
    let mut moves = MoveList::default();
    assert!(step.step_instruction(0, &press(0, Ultimate), &mut moves));
    step.advance_by_combat_ms(300);
    let array_end = step.world.active_slots()[0].energy_lock_until_ms;
    assert!(array_end > step.world.clock.combat_ms);

    let mut probe_moves = SimMoveList::default();
    let assert_locked = |step: &mut SimStepper<'_>, moves: &mut SimMoveList| {
        step.world
            .grant_energy(0, &team, 10_000, EnergySourceTag::TalentFlat);
        assert_eq!(step.world.effective_energy_milli(0), 0);
        step.describe_slot_moves(0, false, moves);
        let ult = moves.iter().find(|m| m.form == FormId::ULTIMATE).unwrap();
        assert!(matches!(
            ult.block,
            Some(MoveBlock::AlreadyInStance {
                key: "arcane_matrix"
            })
        ));
    };
    assert_locked(&mut step, &mut probe_moves);

    // Interrupt the opening attack chains so P2 remains pending after the array expires.
    for i in 1..=2 {
        step.advance_by_combat_ms(1_000);
        assert!(step.step_instruction(i, &press(1, Battle), &mut moves));
    }
    step.advance_by_combat_ms(array_end - step.world.clock.combat_ms);
    step.describe_slot_moves(0, false, &mut probe_moves);
    assert!(probe_moves.iter().any(|m| {
        m.is_derived_ult() && form_key(&team[0], m.form) == "ult_p2" && m.block.is_none()
    }));
    assert_locked(&mut step, &mut probe_moves);

    let lock_end = step.world.active_slots()[0].energy_lock_until_ms;
    assert!(lock_end > array_end);
    step.advance_by_combat_ms(lock_end - step.world.clock.combat_ms);
    step.world
        .grant_energy(0, &team, 10_000, EnergySourceTag::TalentFlat);
    assert_eq!(step.world.effective_energy_milli(0), 10_000);
    step.describe_slot_moves(0, false, &mut probe_moves);
    assert!(matches!(
        probe_moves
            .iter()
            .find(|m| m.form == FormId::ULTIMATE)
            .unwrap()
            .block,
        Some(MoveBlock::InsufficientEnergy { .. })
    ));
}

#[test]
fn arcane_second_ultimate_releases_energy_lock_on_its_cue() {
    let team = arcane(false, 0);
    let mut step = SimStepper::new(&team, &target(), HotBurst, None, 1);
    let mut moves = MoveList::default();
    assert!(step.step_instruction(0, &press(0, Ultimate), &mut moves));
    let mut p2 = form(0, Ultimate, "ult_p2");
    p2.cue = CueConditionKind::AfterFinalStrike;
    p2.cue_value = 2;
    assert!(step.step_instruction(1, &p2, &mut moves));
    let lock_end = step.world.active_slots()[0].energy_lock_until_ms;
    step.advance_by_combat_ms(220);
    assert!(step.world.clock.combat_ms < lock_end);
    step.world
        .grant_energy(0, &team, 10_000, EnergySourceTag::TalentFlat);
    assert_eq!(step.world.effective_energy_milli(0), 10_000);
}

#[test]
fn arcane_prison_explodes_on_expiry_or_once_on_early_detonation() {
    let (sim, trace) = run(
        &arcane(false, 1),
        &target(),
        Some(8500),
        &[press(0, Battle), press(0, Combo)],
    );
    assert_eq!(sim.executed_mask, [true; 2]);
    let impact = |key: &str| {
        trace
            .hits
            .iter()
            .find(|h| h.hit_key == key)
            .unwrap()
            .combat_ms
    };
    assert_eq!(
        impact("arcane_combo_collapse") - impact("arcane_combo_pull"),
        6000
    );
    let mut damage = vec![];
    for p in [0, 1] {
        let (sim, trace) = run(
            &arcane(true, p),
            &target(),
            Some(6500),
            &[
                press(0, Battle),
                press(0, Combo),
                form(0, Battle, "arcane_detonate"),
            ],
        );
        assert_eq!(sim.executed_mask, [true; 3]);
        assert_eq!(
            trace
                .hits
                .iter()
                .filter(|h| h.hit_key == "arcane_combo_collapse")
                .count(),
            1
        );
        let lasers: Vec<_> = trace
            .hits
            .iter()
            .filter(|h| h.hit_key == "arcane_prison_laser")
            .collect();
        assert_eq!(lasers.len(), 5);
        damage.push(lasers.iter().map(|h| h.damage).sum::<f64>());
    }
    near(damage[1] / damage[0], 1.3);
}

#[test]
fn yinglung_covers_arcane_prison_on_expiry_and_early_detonation() {
    for early in [false, true] {
        let mut program = vec![press(0, Battle), press(0, Combo)];
        if early {
            program.push(form(0, Battle, "arcane_detonate"));
        }
        let mut team = arcane(early, 1);
        let (_, base) = run(&team, &target(), Some(8500), &program);
        attach_suit_with_potential(&mut team[0], 1, "suit_atk02");
        let (_, boosted) = run(&team, &target(), Some(8500), &program);
        assert_eq!(base.hits.len(), boosted.hits.len());
        let mut improved = 0;
        for (a, b) in base.hits.iter().zip(boosted.hits) {
            match a.hit_key.as_str() {
                "combo" | "arcane_combo_pull" | "arcane_combo_collapse" | "arcane_prison_laser" => {
                    assert!(b.damage > a.damage, "{}", a.hit_key);
                    improved += 1;
                }
                _ => near(a.damage, b.damage),
            }
        }
        assert_eq!(improved, if early { 7 } else { 2 });
    }
}

#[test]
fn arclight_slashes_twice_and_cannot_force_conduct_without_pulse() {
    let team = squad(&["arclight"]);
    let (_, trace) = run(&team, &target(), None, &[press(0, Battle)]);
    let hits: Vec<_> = trace
        .hits
        .iter()
        .filter(|h| h.program_index == Some(0))
        .collect();
    assert_eq!(hits.len(), 2);
    assert!(hits.iter().all(|h| h.element == Elem::Physical));
    near(multiplier(&trace, 0), 1.01);
    let mut step = SimStepper::new(&team, &target(), HotBurst, None, 0);
    assert!(step.step_instruction(0, &press(0, Ultimate), &mut MoveList::default()));
    step.advance_by_combat_ms(300);
    assert_eq!(step.world.target.primary.inflict_elem, Some(Elem::Pulse));
    step.world
        .target
        .primary
        .consume_inflict(Some(Elem::Pulse), 4);
    step.advance_by_combat_ms(300);
    assert_eq!(step.world.target.primary.conduct_level, 0);
}

#[test]
fn ardelia_channel_has_real_tick_spacing_and_extended_duration() {
    for (p, n) in [(0, 10), (3, 13)] {
        let team = compile(&[potential("ardelia", p)]);
        let (_, trace) = run(&team, &target(), Some(4500), &[press(0, Ultimate)]);
        let times: Vec<_> = trace
            .hits
            .iter()
            .filter(|h| h.hit_key == "ultimate")
            .map(|h| h.combat_ms)
            .collect();
        assert_eq!(times.len(), n);
        assert!(times.windows(2).all(|w| w[1] - w[0] == 300));
    }
}

#[test]
fn argent_flow_enhanced_window_and_stacks_cover_secondary_targets() {
    let team = compile(&[potential("argent_flow", 3)]);
    let mut target = target();
    target.target_count = 2;
    let mut step = SimStepper::new(&team, &target, HotBurst, None, 0);
    open_prompt(&mut step.world, 0, &team, 4000, 1);
    assert!(step.step_instruction(0, &press(0, Combo), &mut MoveList::default()));
    step.advance_by_combat_ms(15_000);
    step.world.target.primary.apply_inflict(Elem::Pulse, 15000);
    for sec in step.world.target.secondaries_mut() {
        sec.apply_inflict(Elem::Pulse, 15000);
    }
    assert!(step.step_instruction(
        1,
        &form(0, Battle, "argent_flow_benting"),
        &mut MoveList::default()
    ));
    step.advance_by_combat_ms(500);
    assert!(step.world.target.secondaries()[0].conduct_level >= 2);
    assert!(
        step.world
            .buffs
            .iter()
            .any(|b| b.key == "argent_flow_conduct_omni")
    );
    assert!(
        step.world
            .buffs
            .iter()
            .filter(|b| b.key == "argent_flow_p3_pulse")
            .count()
            >= 2
    );
}

#[test]
fn avywenna_empty_recall_and_lance_expiry_are_distinct() {
    let team = squad(&["avywenna"]);
    let (_, empty) = run(&team, &target(), None, &[press(0, Battle)]);
    near(multiplier(&empty, 0), 1.5);
    assert_eq!(empty.hits.len(), 1);
    for p in [0, 2] {
        let team = compile(&[potential("avywenna", p)]);
        let (_, trace) = run(
            &team,
            &target(),
            None,
            &[
                press(0, Ultimate),
                wait(15000),
                wait(15000),
                wait(5000),
                press(0, Battle),
            ],
        );
        assert_eq!(
            trace
                .hits
                .iter()
                .any(|h| h.hit_key == "avywenna_strong_lance"),
            p == 2
        );
    }
}

#[test]
fn camille_hunt_is_a_combo_with_one_bat_burst_and_separate_ally_buff() {
    let team = compile(&[potential("camille", 3), input("akekuri")]);
    let (sim, trace) = run(
        &team,
        &target(),
        None,
        &[
            press(0, Battle),
            press(0, Ultimate),
            form(0, Battle, "hunt"),
        ],
    );
    assert_eq!(sim.executed_mask, [true; 3]);
    assert_eq!(trace.cue_records[2].form_id, "camille_hunt");
    let stats = &sim.world.active_slots()[0].stats;
    assert_eq!((stats.battle_casts, stats.combo_casts), (1, 1));
    near(multiplier(&trace, 2), 6.5);
    assert_eq!(
        trace
            .hits
            .iter()
            .filter(|h| h.hit_key == "camille_bat_burst")
            .count(),
        1
    );
    assert!(
        sim.world
            .buffs
            .iter()
            .any(|b| b.key == "camille_team_fire" && b.target == BuffTarget::OtherAllies)
    );
    assert_eq!(sim.world.link_stacks, 1);
}

#[test]
fn catcher_requires_an_attack_inside_guard_and_charge_for_intercept() {
    let team = compile(&[potential("catcher", 5)]);
    for (enabled, delay, counter) in [(false, 2500, false), (true, 500, false), (true, 2500, true)]
    {
        let mut target = target();
        target.conditions.enemy_attacks = enabled;
        let (sim, trace) = run(&team, &target, Some(3600), &[wait(delay), press(0, Battle)]);
        assert_eq!(
            trace
                .hits
                .iter()
                .any(|h| h.program_index == Some(1) && h.hit_key == "battle"),
            counter
        );
        assert_eq!(
            trace.hits.iter().any(|h| h.hit_key == "catcher_defense"),
            counter
        );
        assert_eq!(sim.world.target.break_stacks, u8::from(counter));
        assert_eq!(sim.world.refunded_sp_milli, 30_000);
    }
    let mut target = target();
    target.conditions.enemy_attacks = true;
    target.conditions.enemy_charge_ms = Some(500);
    target.conditions.enemy_hit_damage = Some(0);
    let (sim, _) = run(&team, &target, Some(3200), &[press(0, Combo)]);
    assert_eq!(sim.executed_mask, [true]);
    assert!(sim.world.health(0).shield > 0.0);
}

#[test]
fn chen_low_hp_damage_is_conditional_and_slash_stacks_follow_hits() {
    let team = compile(&[potential("chen_qianyu", 1)]);
    let mut target = target();
    let (_, base) = run(&team, &target, None, &[press(0, Ultimate)]);
    let hits: Vec<_> = base
        .hits
        .iter()
        .filter(|h| h.hit_key == "chen_qianyu_ult_flurry")
        .collect();
    assert_eq!(hits.len(), 6);
    assert!(hits.windows(2).all(|pair| pair[0].damage < pair[1].damage));
    target.conditions.target_below_half_hp = true;
    let (_, low) = run(&team, &target, None, &[press(0, Ultimate)]);
    let bonus = |tr: &ProjectedTrace| {
        tr.step_buckets[0]
            .primary_breakdown
            .as_ref()
            .unwrap()
            .dmg_bonus_mult
    };
    near(bonus(&low) - bonus(&base), 0.2);
    let (sim, _) = run(
        &team,
        &target,
        Some(6000),
        &[press(0, Battle), wait(4500), press(0, Combo)],
    );
    assert!(sim.world.target.break_stacks > 0);
    assert_eq!(sim.executed_mask, [true, true, false]);
}

#[test]
fn da_pan_kill_toggle_and_prep_cooldown_are_settled_on_impact() {
    let team = compile(&[potential("da_pan", 1)]);
    for enabled in [false, true] {
        let mut target = target();
        target.conditions.allow_target_kill = enabled;
        let (sim, trace) = run(&team, &target, None, &[press(0, Ultimate)]);
        assert_eq!(
            trace
                .hits
                .iter()
                .filter(|h| h.hit_key == "ultimate")
                .count(),
            7
        );
        assert_eq!(
            sim.world
                .buffs
                .iter()
                .any(|b| b.key == "da_pan_kill" && (b.value - 0.3).abs() < 1e-7),
            enabled
        );
    }
    let mut step = SimStepper::new(&team, &target(), HotBurst, None, 0);
    step.world.target.break_stacks = 2;
    assert!(step.step_instruction(0, &press(0, Ultimate), &mut MoveList::default()));
    step.advance_by_combat_ms(1100);
    assert_eq!(step.world.target.break_stacks, 4);
    assert!(step.step_instruction(1, &press(0, Combo), &mut MoveList::default()));
    let cd = step.world.combo_cd_remain_ms(0);
    step.advance_by_combat_ms(299);
    assert_eq!(step.world.combo_cd_remain_ms(0), cd - 299);
    step.advance_by_combat_ms(1);
    assert!(step.world.combo_cd_remain_ms(0) < cd - 300);
}

#[test]
fn ember_extra_poise_requires_a_real_hit_during_the_charge() {
    let team = compile(&[potential("ember", 5)]);
    for (enabled, delay, extra) in [
        (false, 2800, false),
        (true, 2500, false),
        (true, 2800, true),
    ] {
        let mut target = target();
        target.conditions.enemy_attacks = enabled;
        let (sim, _) = run(&team, &target, Some(3200), &[wait(delay), press(0, Battle)]);
        near(
            sim.world.target.poise_current,
            if extra { 20.0 } else { 10.0 },
        );
        assert_eq!(
            sim.world.buffs.iter().any(|b| b.key == "ember_hit_atk"),
            enabled
        );
    }
    let (sim, _) = run(&team, &target(), None, &[press(0, Ultimate)]);
    near(
        sim.world.health(0).shield,
        0.3 * f64::from(team[0].panel.report.hp),
    );
    near(sim.world.health(0).shield_atk, 0.1);
}

#[test]
fn endministrator_own_battle_shatters_for_combo_damage_and_refunds_once() {
    let team = compile(&[input("chen_qianyu"), potential("endministrator", 2)]);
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
    assert_eq!(
        trace
            .hits
            .iter()
            .filter(|h| h.hit_key == "endministrator_crystal_shatter")
            .count(),
        1
    );
    assert!(sim.world.buffs.iter().any(|b|b.key=="endministrator_p2_others_atk"&&b.target==BuffTarget::OtherAllies));
    let (plain, trace) = run(&team, &target(), None, &[press(1, Battle)]);
    near(multiplier(&trace, 0), 3.5);
    assert_eq!(plain.world.refunded_sp_milli, 0);
}

#[test]
fn estella_frozen_thrust_replaces_base_and_shatter_refunds_the_next_battle() {
    let team = squad(&["estella", "alesh"]);
    let mut program = vec![
        press(0, Battle),
        wait(400),
        press(1, Battle),
        press(0, Combo),
    ];
    let (sim, trace) = run(&team, &target(), None, &program);
    assert_eq!(sim.executed_mask, [true; 4]);
    near(multiplier(&trace, 3), 6.3);
    assert_eq!(sim.world.refunded_sp_milli, 0);
    program.extend([press(0, Ultimate), press(0, Battle)]);
    let (sim, _) = run(&team, &target(), None, &program);
    assert_eq!(sim.executed_mask, [true; 6]);
    assert!(sim.world.refunded_sp_milli > 0);
    assert_eq!(sim.world.target.break_stacks, 2);
}

#[test]
fn fluorite_bomb_has_no_stick_hit_and_the_barrage_reads_live_stacks() {
    let team = compile(&[potential("fluorite", 5)]);
    let (_, trace) = run(
        &team,
        &target(),
        Some(5000),
        &[press(0, Battle), press(0, Ultimate)],
    );
    assert!(!trace.hits.iter().any(|h| h.hit_key == "battle"));
    assert_eq!(
        trace
            .hits
            .iter()
            .filter(|h| h.hit_key == "fluorite_battle_explode")
            .count(),
        1
    );
    assert_eq!(
        trace
            .hits
            .iter()
            .filter(|h| h.hit_key == "ultimate")
            .count(),
        4
    );
    let mut step = SimStepper::new(&team, &target(), HotBurst, None, 0);
    assert!(step.step_instruction(0, &press(0, Ultimate), &mut MoveList::default()));
    step.advance_by_combat_ms(600);
    for _ in 0..2 {
        step.world.target.primary.apply_inflict(Elem::Cryst, 600);
    }
    step.advance_by_combat_ms(200);
    assert_eq!(step.world.target.primary.inflict_stacks, 3);
    assert_eq!(step.world.target.primary.inflict_elem, Some(Elem::Cryst));
}

#[test]
fn gilberta_gravity_tracks_break_gain_and_consumption_and_heals_only_on_multiple_targets() {
    let team = compile(&[
        input("gilberta"),
        potential("da_pan", 5),
        input("chen_qianyu"),
    ]);
    let mut step = SimStepper::new(&team, &target(), HotBurst, None, 0);
    for (slot, action, layers, vuln) in [
        (0, Ultimate, 0, 1.30),
        (1, Battle, 2, 1.36),
        (2, Battle, 3, 1.39),
        (2, Combo, 4, 1.42),
        (1, Combo, 0, 1.30),
    ] {
        assert!(step.step_instruction(0, &press(slot, action), &mut MoveList::default()));
        step.advance_by_combat_ms(500);
        assert_eq!(step.world.target.break_stacks, layers);
        if layers == 4 {
            let field = step
                .world
                .buffs
                .iter()
                .find(|b| b.key == "gilberta_gravity_vuln")
                .unwrap();
            assert_eq!(step.world.target.airborne_until_ms, field.expires_combat_ms);
        }
        let mut trace = EventLogSink::new(true);
        trace.replace_source(Source {
            program_index: Some(0),
            press_slot: Some(0),
        });
        deal_hit_damage(
            &mut step.world,
            0,
            &team,
            &HitOrder::new(Elem::Natural, 1.0, HitSkillKind::Battle, "battle", 0.0),
            DamageKind::Direct,
            &mut NoopDispatcher,
            &mut EventList::new(),
            &mut trace,
        );
        near(trace.breakdowns[0].vuln_mult, vuln);
    }
    step.advance_by_combat_ms(6000);
    assert!(step.world.target.can_attack(step.world.clock.combat_ms));
    let team = squad(&["gilberta"]);
    for count in [1, 2] {
        let mut target = target();
        target.target_count = count;
        let mut step = SimStepper::new(&team, &target, HotBurst, None, 0);
        step.world.health_mut(0).missing_hp = 1000.0;
        assert!(step.step_instruction(0, &press(0, Battle), &mut MoveList::default()));
        step.advance_by_combat_ms(1600);
        assert_eq!(step.world.health(0).missing_hp < 1000.0, count == 2);
    }
}

#[test]
fn kay_weapon_recovery_buffs_both_damage_types_once_and_honey_needs_elite_two() {
    let team = squad(&["kay", "gilberta"]);
    let (sim, trace) = run(
        &team,
        &target(),
        None,
        &[
            press(1, Ultimate),
            press(0, Combo),
            press(0, InstructionActionKind::Pickup),
            press(0, Battle),
        ],
    );
    assert_eq!(sim.executed_mask, [true; 4]);
    near(multiplier(&trace, 3), 4.0);
    for key in ["kay_team_spell_dmg", "kay_team_natural_dmg"] {
        let buff = sim.world.buffs.iter().find(|b| b.key == key).unwrap();
        assert_eq!(buff.stacks, 1);
        near(buff.value, 0.015);
    }
    for elite in 0..=2 {
        let team = compile(&[
            SlotLoadoutInput {
                elite,
                ..input("kay")
            },
            input("endministrator"),
        ]);
        let mut target = target();
        target.poise = 10.0;
        let (sim, _) = run(
            &team,
            &target,
            Some(1500),
            &[
                press(1, Battle),
                wait(500),
                press(0, InstructionActionKind::Pickup),
            ],
        );
        assert_eq!(sim.executed_mask[2], elite >= 2);
    }
}

#[test]
fn arclight_enhancement_count_and_scaling_use_the_modified_talent() {
    for p in [0, 3, 5] {
        let team = compile(&[potential("arclight", p)]);
        let mut step = SimStepper::new(&team, &target(), HotBurst, None, 0);
        for i in 0..if p == 5 { 2 } else { 3 } {
            let now = step.world.clock.combat_ms;
            step.world
                .target
                .primary
                .apply_anomaly(ArtsAnomalyKind::Conduct, now, 1, None);
            assert!(step.step_instruction(i, &press(0, Battle), &mut MoveList::default()));
            step.advance_by_combat_ms(800);
            assert_eq!(step.world.target.primary.conduct_level, 0);
            let buff = step
                .world
                .buffs
                .iter()
                .find(|b| b.key == "arclight_wild_pulse_dmg");
            assert_eq!(buff.is_some(), i == if p == 5 { 1 } else { 2 });
            if let Some(b) = buff {
                near(
                    b.value,
                    f64::from(team[0].panel.report.wisd_val)
                        * if p >= 3 { 0.00104 } else { 0.0008 },
                );
            }
        }
    }
}

#[test]
fn ardelia_potential_changes_both_combo_hits_and_corrosion_duration() {
    let mut totals = vec![];
    for p in [0, 5] {
        let team = compile(&[potential("ardelia", p)]);
        let (sim, trace) = run(&team, &target(), None, &[press(0, Combo)]);
        assert_eq!(sim.executed_mask, [true]);
        let hits: Vec<_> = trace
            .hits
            .iter()
            .filter(|h| h.program_index == Some(0) && !h.is_reaction)
            .collect();
        assert_eq!(hits.len(), 2);
        totals.push((
            multiplier(&trace, 0),
            sim.world.target.primary.corrupt_until_ms - hits[1].combat_ms,
        ));
    }
    near(totals[1].0, totals[0].0 * 1.2);
    assert_eq!(totals[1].1, totals[0].1 + 4000);
}

#[test]
fn ardelia_pickups_use_the_lowest_hp_and_expire() {
    let team = compile(&[potential("ardelia", 2), input("alesh"), input("antal")]);
    let mut step = SimStepper::new(&team, &target(), HotBurst, None, 0);
    step.world.health_mut(1).missing_hp = 1000.0;
    step.world.health_mut(2).missing_hp = 300.0;
    assert!(step.step_instruction(0, &press(0, Battle), &mut MoveList::default()));
    step.advance_by_combat_ms(1000);
    let pickup = press(0, InstructionActionKind::Pickup);
    assert!(step.step_instruction(1, &pickup, &mut MoveList::default()));
    step.advance_by_combat_ms(1100);
    let healed = 1000.0 - step.world.health(1).missing_hp;
    near(
        healed,
        (90.0 + 0.75 * f64::from(team[0].panel.report.will_val))
            * (1.0 + team[0].panel.report.heal_output_bonus)
            * (1.0 + team[1].panel.report.heal_taken_bonus),
    );
    near(
        300.0 - step.world.health(2).missing_hp,
        healed * 0.5 / (1.0 + team[1].panel.report.heal_taken_bonus)
            * (1.0 + team[2].panel.report.heal_taken_bonus),
    );
    step.advance_by_combat_ms(10_000);
    assert!(!step.step_instruction(2, &pickup, &mut MoveList::default()));
}

#[test]
fn expired_early_slow_does_not_remove_another_source() {
    for with_field in [false, true] {
        let team = squad(&["fluorite", "gilberta"]);
        let mut program = vec![press(0, Battle)];
        if with_field {
            program.push(press(1, Ultimate));
        }
        program.push(press(0, Ultimate));
        let (sim, trace) = run(&team, &target(), Some(2200), &program);
        assert_eq!(
            sim.world
                .target
                .slowed_until_ms
                .iter()
                .any(|&t| u64::from(t) > sim.world.clock.combat_ms),
            with_field
        );
        assert_eq!(
            trace
                .hits
                .iter()
                .filter(|h| h.hit_key == "fluorite_battle_explode")
                .count(),
            1
        );
    }
}

#[test]
fn avywenna_potential_five_requires_pulse_vulnerability() {
    let team = compile(&[potential("avywenna", 5)]);
    for (delay, expected) in [(1000, 4.32 * 1.15), (11000, 4.32)] {
        let (_, trace) = run(
            &team,
            &target(),
            None,
            &[press(0, Ultimate), wait(delay), press(0, Battle)],
        );
        near(multiplier(&trace, 2), expected);
    }
}

#[test]
fn endministrator_level_one_crystal_uses_its_own_multiplier_without_locked_talents() {
    let team = compile(&[
        input("chen_qianyu"),
        SlotLoadoutInput {
            elite: 0,
            skill_levels: [1; 4],
            ..input("endministrator")
        },
    ]);
    let (sim, trace) = run(
        &team,
        &target(),
        None,
        &[
            press(0, Battle),
            press(0, Combo),
            press(1, Combo),
            wait(700),
            press(0, Battle),
        ],
    );
    assert_eq!(sim.executed_mask, [true; 5]);
    assert!(
        !sim.world
            .buffs
            .iter()
            .any(|b| b.key == "endministrator_crystal_atk")
    );
    let shatter = trace
        .hits
        .iter()
        .find(|h| h.hit_key == "endministrator_crystal_shatter")
        .unwrap();
    let initial = trace
        .hits
        .iter()
        .find(|h| h.slot == 1 && h.hit_key == "combo")
        .unwrap();
    near(shatter.damage / initial.damage, 1.78 / 0.45);
}

#[test]
fn rounded_basic_hit_scales_do_not_change_segment_count_by_rank() {
    let op = CATALOG.resolve_operator("ardelia").unwrap();
    for level in 1..=12 {
        let (scale, hits, _, _) = op.attack_stages(level).nth(2).unwrap();
        assert_eq!(hits, 15);
        near(
            scale,
            op.skills.attack.sub_skills[2].levels[usize::from(level - 1)]["atk_scale_display"],
        );
    }
}

#[test]
fn focus_defeat_closes_the_echo_window_and_refunds_only_with_the_kill_switch() {
    let team = compile(&[potential("antal", 3), input("alesh")]);
    for enabled in [false, true] {
        let mut t = target();
        t.conditions.allow_target_kill = enabled;
        let (sim, _) = run(
            &team,
            &t,
            Some(1400),
            &[press(0, Battle), wait(400), press(1, Ultimate)],
        );
        assert_eq!(sim.world.active_prompt_for_slot(0).is_some(), !enabled);
        assert_eq!(sim.world.refunded_sp_milli > 0, enabled);
    }
}

#[test]
fn shield_absorption_prevents_damage_stacks_and_unshielded_low_hp_opens_intercept() {
    let team = squad(&["ember", "catcher"]);
    let mut t = target();
    t.conditions.enemy_attacks = true;
    let hp = team[0].panel.report.hp as u32;
    t.conditions.enemy_hit_damage = Some(hp / 8);
    let (sim, _) = run(&team, &t, Some(3100), &[press(0, Ultimate)]);
    near(sim.world.health(0).missing_hp, 0.0);
    assert!(!sim.world.buffs.iter().any(|b| b.key == "ember_hit_atk"));
    t.conditions.enemy_hit_damage = Some(hp * 7 / 10);
    let (sim, _) = run(&team, &t, Some(3100), &[wait(3050)]);
    assert!(sim.world.active_prompt_for_slot(1).is_some());
    assert!(sim.world.buffs.iter().any(|b| b.key == "ember_hit_atk"));
}

#[test]
fn estella_cold_reduction_follows_talent_rank_and_incoming_element() {
    for (elite, element, damage) in [
        (1, Elem::Cryst, 100.0),
        (2, Elem::Cryst, 90.0),
        (3, Elem::Cryst, 80.0),
        (3, Elem::Pulse, 100.0),
    ] {
        let team = compile(&[SlotLoadoutInput {
            elite,
            ..input("estella")
        }]);
        let mut t = target();
        t.conditions.enemy_attacks = true;
        t.conditions.enemy_hit_damage = Some(100);
        t.conditions.enemy_hit_element = Some(element);
        let (sim, _) = run(&team, &t, Some(3100), &[wait(3050)]);
        near(sim.world.health(0).missing_hp, damage);
    }
}
