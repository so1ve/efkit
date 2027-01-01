use super::*;

fn cast(step: &mut SimStepper<'_>, inst: ProgramInstruction) {
    assert!(
        step.step_instruction(0, &inst, &mut MoveList::default()),
        "{inst:?}"
    );
}

fn buff(world: &WorldState, key: &str) -> Option<f64> {
    world
        .buffs
        .iter()
        .find(|b| b.key == key && b.expires_combat_ms > world.clock.combat_ms)
        .map(|b| b.value)
}

fn hits(trace: &ProjectedTrace, key: &str) -> Vec<u64> {
    trace
        .hits
        .iter()
        .filter(|h| h.hit_key == key)
        .map(|h| h.combat_ms)
        .collect()
}

#[test]
fn typhoeus_storm_totals_eight_and_replaces_ground_attacks() {
    let team = squad(&["typhoeus", "perlica"]);
    let (sim, trace) = run(&team, &target(), Some(2250), &[press(0, Ultimate)]);
    let main = trace.hits.iter().find(|h| h.hit_key == "ultimate").unwrap();
    near(multiplier(&trace, 0), 3.0);
    let rain: Vec<_> = trace
        .hits
        .iter()
        .filter(|h| h.hit_key == "typhoeus_ult_rain")
        .map(|h| 3.0 * h.damage / main.damage)
        .collect();
    assert_eq!(rain.len(), 5);
    for (&v, expected) in rain.iter().zip([0.75, 0.75, 0.75, 0.75, 2.0]) {
        near(v, expected);
    }
    near(3.0 + rain.iter().sum::<f64>(), 8.0);
    assert!(!trace.hits.iter().any(|h| h.hit_key.starts_with("attack_")));
    assert_eq!(hits(&trace, "typhoeus_battle_aerial").len(), 4);
    let heavy: Vec<_> = trace.hits.iter().filter(|h| h.is_final_strike).collect();
    assert_eq!(heavy.len(), 1);
    assert_eq!(heavy[0].hit_key, "typhoeus_battle_fifth");
    assert!(sim.world.active_prompt_for_slot(1).is_some());
}

#[test]
fn typhoeus_only_gains_energy_for_actual_nature_consumption() {
    let team = squad(&["typhoeus"]);
    for inflict in [false, true] {
        let mut step = SimStepper::new(&team, &target(), Sustained, None, 0);
        if inflict {
            step.world.target.primary.apply_inflict(Elem::Natural, 0);
        }
        cast(&mut step, press(0, Battle));
        step.advance_by_combat_ms(2120);
        assert_eq!(
            step.world.active_slots()[0].spend_acc.base_battle_milli,
            if inflict { 12000 } else { 0 }
        );
        near(step.world.target.poise_current, 20.0);
    }
}

#[test]
fn yvonne_shots_build_crit_after_impact_and_finish_with_one_heavy() {
    let team = compile(&[potential("yvonne", 5), input("perlica")]);
    let mut step = SimStepper::new(&team, &target(), HotBurst, None, 0);
    cast(&mut step, press(0, Ultimate));
    step.advance_by_combat_ms(500);
    near(buff(&step.world, "yvonne_shooter_atk").unwrap(), 0.10);
    assert_eq!(buff(&step.world, "yvonne_shooter_rate"), None);
    step.advance_by_combat_ms(130);
    near(buff(&step.world, "yvonne_shooter_rate").unwrap(), 0.03);
    assert_eq!(buff(&step.world, "yvonne_max_crit"), None);
    step.advance_by_combat_ms(2000);
    near(buff(&step.world, "yvonne_shooter_rate").unwrap(), 0.30);
    near(buff(&step.world, "yvonne_max_crit").unwrap(), 0.60);
    let (sim, trace) = run(&team, &target(), Some(6600), &[press(0, Ultimate)]);
    let heavy: Vec<_> = trace.hits.iter().filter(|h| h.is_final_strike).collect();
    assert_eq!(heavy.len(), 1);
    assert_eq!(heavy[0].hit_key, "yvonne_ult_finisher");
    assert!(sim.world.active_prompt_for_slot(1).is_some());
}

#[test]
fn yvonne_bomb_needs_an_aura_and_uses_the_catalog_heavy() {
    for elite in [0, 4] {
        let team = compile(&[SlotLoadoutInput {
            elite,
            ..input("yvonne")
        }]);
        let (sim, _) = run(&team, &target(), Some(500), &[press(0, Battle)]);
        assert_eq!(sim.world.target.primary.active_inflict_elem(), None);
        let mut step = SimStepper::new(&team, &target(), HotBurst, None, 0);
        step.world.target.primary.apply_inflict(Elem::Cryst, 0);
        cast(&mut step, press(0, Battle));
        step.advance_by_combat_ms(400);
        let chain = attack_chain(&team, &step.world, 0);
        assert_eq!(chain.stages[0].is_final_strike, elite > 0);
        if elite > 0 {
            near(chain.stages[0].mult, 1.26);
        }
    }
}

#[test]
fn yvonne_device_freezes_only_at_detonation_and_p1_adds_two_ticks() {
    for (p, ticks) in [(0, 4), (1, 6)] {
        let team = compile(&[potential("yvonne", p)]);
        let mut step = SimStepper::new(&team, &target(), HotBurst, None, 0);
        open_prompt(&mut step.world, 0, &team, 4000, 1);
        let (sim, trace) = observed_cast(step, press(0, Combo));
        let times = hits(&trace, "yvonne_combo_tick");
        assert_eq!(times.len(), ticks);
        let boom = hits(&trace, "yvonne_combo_boom")[0];
        assert!(boom > *times.last().unwrap());
        assert!(sim.world.target.primary.is_frozen(boom + 5999));
    }
}

#[test]
fn last_rite_uses_layers_at_slash_for_energy() {
    let team = squad(&["last_rite"]);
    for layers in [0, 3, 4] {
        let mut step = SimStepper::new(&team, &target(), Sustained, None, 0);
        for _ in 0..layers.max(3) {
            step.world.target.primary.apply_inflict(Elem::Cryst, 0);
        }
        step.world.open_prompt_for_slot_with_prog(
            0,
            None,
            None,
            resolve_combo_trigger_key(&team[0].program),
            None,
            4000,
            layers.max(3) as u8,
            Some(Elem::Cryst),
        );
        cast(&mut step, press(0, Combo));
        step.advance_by_combat_ms(400);
        if layers == 0 {
            step.world.target.primary.consume_inflict(None, 0);
        }
        step.advance_by_combat_ms(240);
        assert_eq!(
            step.world.active_slots()[0].spend_acc.base_combo_milli,
            40000 + 15000 * layers
        );
        assert_eq!(step.world.target.primary.active_inflict_elem(), None);
    }
}

#[test]
fn xaihi_crystal_buffs_only_the_controller_for_twenty_five_seconds() {
    let mut team = squad(&["last_rite", "xaihi"]);
    let (sim, trace) = run(&team, &target(), Some(4500), &[press(1, Battle)]);
    let heavy = trace.hits.iter().find(|h| h.is_final_strike).unwrap();
    let amp = sim
        .world
        .buffs
        .iter()
        .find(|b| b.key == "xaihi_spell_amp")
        .unwrap();
    assert_eq!(amp.target, BuffTarget::Slot(0));
    assert_eq!(amp.expires_combat_ms, heavy.combat_ms + 25000);
    team[1].panel.raw_attrs[AttrKey::Wisd.idx()] = 500.0;
    let (sim, _) = run(&team, &target(), Some(450), &[press(1, Ultimate)]);
    near(buff(&sim.world, "xaihi_ult_cryst_amp").unwrap(), 0.39);
}

#[test]
fn zhuang_swords_expire_individually_and_conduct_refunds_only_on_p3() {
    for (p, lifetime) in [(0, 36000), (3, 46000)] {
        let team = compile(&[potential("zhuang_fangyi", p)]);
        // At P3 three old swords prevent generation until they expire.
        for (delay, expected) in [
            (lifetime - 1000, 3),
            (lifetime - 1, usize::from(p == 0)),
            (lifetime, 1),
        ] {
            let mut step = SimStepper::new(&team, &target(), HotBurst, None, 0);
            step.world
                .target
                .primary
                .apply_anomaly(ArtsAnomalyKind::Conduct, 0, 1, None);
            cast(&mut step, press(0, Battle));
            step.advance_by_combat_ms(900);
            assert_eq!(step.world.refunded_sp_milli, if p == 3 { 10000 } else { 0 });
            step.advance_by_combat_ms(delay - 900);
            let (_, trace) = observed_cast(step, press(0, Battle));
            assert_eq!(hits(&trace, "zhuang_fangyi_battle_sword").len(), expected);
        }
    }
    let team = squad(&["zhuang_fangyi"]);
    let (sim, trace) = run(&team, &target(), Some(3200), &[press(0, Ultimate)]);
    assert!(trace.hits.iter().any(|h| h.is_final_strike));
    assert!(sim.world.active_prompt_for_slot(0).is_none());
    assert_eq!(sim.world.target.primary.active_inflict_elem(), None);
}

fn observed_cast(
    mut step: SimStepper<'_>,
    inst: ProgramInstruction,
) -> (SimulationResult, ProjectedTrace) {
    let team = step.squad();
    let mut obs = EventLogSink::new(true);
    assert!(step.step_instruction_observed(0, &inst, &mut MoveList::default(), &mut obs));
    let sim = step.finish_observed(vec![true], &mut obs);
    let trace = project_events(&obs, team, 1, sim.world.clock);
    (sim, trace)
}

#[test]
fn laevatain_applies_heat_on_the_third_enhanced_stage() {
    let team = squad(&["laevatain"]);
    let (_, trace) = run(&team, &target(), Some(3200), &[press(0, Ultimate)]);
    let third = trace
        .controller_chains
        .iter()
        .find(|h| h.stage_index == 3)
        .unwrap()
        .hit_combat_ms;
    for (at, elem) in [(third - 1, None), (third, Some(Elem::Fire))] {
        let (sim, _) = run(&team, &target(), Some(at), &[press(0, Ultimate)]);
        assert_eq!(sim.world.target.primary.active_inflict_elem(), elem);
        assert_eq!(buff(&sim.world, "laevatain_ignore"), None);
    }
}

#[test]
fn lifeng_knockdown_bonus_has_a_cooldown_and_link_changes_the_last_hit() {
    for (p, extra) in [(4, 0), (5, 1)] {
        let team = compile(&[potential("lifeng", p)]);
        let mut step = SimStepper::new(&team, &target(), HotBurst, Some(870), 0);
        step.world.target.break_stacks = 1;
        let (_, trace) = observed_cast(step, press(0, Ultimate));
        assert_eq!(hits(&trace, "lifeng_knockdown_bonus").len(), extra);
        assert_eq!(hits(&trace, "ultimate"), [240, 780]);
    }
    let team = squad(&["lifeng"]);
    for (delay, linked) in [(20499, true), (20500, false)] {
        let mut step = SimStepper::new(&team, &target(), HotBurst, None, 0);
        open_prompt(&mut step.world, 0, &team, 4000, 1);
        cast(&mut step, press(0, Combo));
        step.advance_by_combat_ms(delay);
        assert_eq!(step.world.link_stacks, u8::from(linked));
        let before = step.world.target.poise_current;
        let (sim, trace) = observed_cast(step, press(0, Ultimate));
        assert_eq!(hits(&trace, "lifeng_link").len(), usize::from(linked));
        let knockdown = 10.0 * hits(&trace, "reaction_lift_knockdown").len() as f64;
        near(
            sim.world.target.poise_current - before - knockdown,
            if linked { 15.0 } else { 10.0 },
        );
    }
}

#[test]
fn liino_song_and_high_notes_follow_their_full_durations() {
    let mut team = compile(&[potential("liino", 5)]);
    team[0].panel.raw_attrs[AttrKey::Will.idx()] = 2500.0;
    let (_, trace) = run(&team, &target(), Some(61000), &[press(0, Battle)]);
    let attacks = hits(&trace, "liino_song_attack");
    assert_eq!(attacks.len(), 6);
    assert!(attacks.windows(2).all(|t| t[1] - t[0] == 10000));
    near(multiplier(&trace, 0), 2.88);
    let (_, trace) = run(&team, &target(), Some(15500), &[press(0, Ultimate)]);
    assert_eq!(
        hits(&trace, "liino_high_note"),
        (1..=10).map(|i| 240 + i * 1500).collect::<Vec<_>>()
    );
    assert_eq!(hits(&trace, "liino_ult_finale"), [15240]);
    let mut step = SimStepper::new(&team, &target(), HotBurst, None, 0);
    cast(&mut step, press(0, Ultimate));
    step.advance_by_combat_ms(659);
    assert!(!step.world.target.primary.is_conduct(659));
    near(buff(&step.world, "liino_ult_nat_amp").unwrap(), 0.72);
    step.advance_by_combat_ms(1);
    assert!(step.world.target.primary.is_conduct(660));
}

#[test]
fn liino_cancelling_removes_team_buffs_and_pending_attacks() {
    for action in [Battle, Ultimate] {
        let team = squad(&["liino"]);
        let (sim, trace) = run(
            &team,
            &target(),
            Some(11000),
            &[
                press(0, action),
                wait(3000),
                form(0, Battle, "liino_cancel"),
            ],
        );
        assert_eq!(sim.executed_mask, [true; 3]);
        for key in ["liino_team_atk", "liino_ult_nat_amp", "liino_ult_pulse_amp"] {
            assert_eq!(buff(&sim.world, key), None);
        }
        assert!(!trace.hits.iter().any(|h| h.combat_ms > 3000
            && matches!(h.hit_key.as_str(), "liino_high_note" | "liino_song_attack")));
    }
}

#[test]
fn mifu_open_sky_is_crush_and_p5_adds_five_slam_poise() {
    let team = compile(&[potential("mifu", 5)]);
    let mut step = SimStepper::new(&team, &target(), HotBurst, None, 0);
    step.world.target.break_stacks = 3;
    cast(&mut step, press(0, Battle));
    cast(&mut step, form(0, Battle, "mifu_s2"));
    let (sim, trace) = observed_cast(step, form(0, Battle, "mifu_s3"));
    assert_eq!(sim.world.target.break_stacks, 0);
    assert!(
        trace
            .hits
            .iter()
            .any(|h| h.hit_key == "mifu_s3" && h.is_reaction)
    );
    let mut step = SimStepper::new(&team, &target(), HotBurst, None, 0);
    cast(&mut step, press(0, Ultimate));
    step.advance_by_combat_ms(659);
    let before = step.world.target.poise_current;
    step.advance_by_combat_ms(1);
    near(step.world.target.poise_current - before, 25.0);
}

#[test]
fn mifu_shield_and_attack_share_the_forty_five_second_cooldown() {
    let team = compile(&[potential("mifu", 3)]);
    let mut step = SimStepper::new(&team, &target(), HotBurst, None, 0);
    step.world.target.break_stacks = 3;
    for (at, ready) in [(0, true), (24000, false), (45000, true)] {
        step.advance_by_combat_ms(at - step.world.clock.combat_ms);
        open_prompt(&mut step.world, 0, &team, 4000, 3);
        cast(&mut step, press(0, Combo));
        step.advance_by_combat_ms(260);
        assert_eq!(buff(&step.world, "mifu_p3_atk").is_some(), ready);
        assert_eq!(
            step.world.health(0).shield_until_ms > step.world.clock.combat_ms,
            ready
        );
    }
}

#[test]
fn mimino_snipe_uses_total_scale_and_temporary_zone_lasts_three_seconds() {
    for (p, mult) in [(0, 13.2), (5, 14.52)] {
        let team = compile(&[potential("mimino", p)]);
        let (_, trace) = run(&team, &target(), None, &[press(0, Ultimate)]);
        near(multiplier(&trace, 0), mult);
    }
    let team = compile(&[SlotLoadoutInput {
        elite: 0,
        ..input("mimino")
    }]);
    let (sim, trace) = run(
        &team,
        &target(),
        None,
        &[press(0, Battle), form(0, Battle, "mimino_cancel")],
    );
    let start = hits(&trace, "mimino_cancel")[0];
    for key in ["mimino_phys_amp", "mimino_shelter"] {
        assert_eq!(
            sim.world
                .buffs
                .iter()
                .find(|b| b.key == key)
                .unwrap()
                .expires_combat_ms,
            start + 3000
        );
    }
}

#[test]
fn mimino_needs_control_and_detonates_after_focus_fire() {
    let team = squad(&["mimino", "tangtang", "snowshine"]);
    let mut step = SimStepper::new(&team, &target(), HotBurst, None, 0);
    cast(&mut step, press(0, Battle));
    open_prompt(&mut step.world, 1, &team, 4000, 1);
    cast(&mut step, press(1, Combo));
    step.advance_by_combat_ms(500);
    assert!(
        step.world
            .target
            .slowed_until_ms
            .iter()
            .any(|&t| u64::from(t) > step.world.clock.combat_ms)
    );
    assert!(step.world.active_prompt_for_slot(0).is_none());
    cast(&mut step, press(2, Ultimate));
    step.advance_by_combat_ms(1400);
    assert!(step.world.active_prompt_for_slot(0).is_some());
    let (_, trace) = observed_cast(step, press(0, Combo));
    assert_eq!(
        hits(&trace, "mimino_armed")[0] - hits(&trace, "combo")[0],
        1500
    );
}

#[test]
fn perlica_conduct_grants_p3_and_bounces_only_with_break_and_talent() {
    for elite in [2, 3] {
        let team = compile(&[SlotLoadoutInput {
            elite,
            ..potential("perlica", 3)
        }]);
        let target = TargetInput {
            target_count: 2,
            ..target()
        };
        let mut step = SimStepper::new(&team, &target, HotBurst, None, 0);
        step.world.target.primary.apply_inflict(Elem::Fire, 0);
        cast(&mut step, press(0, Battle));
        step.advance_by_combat_ms(900);
        near(buff(&step.world, "perlica_p3_atk").unwrap(), 0.2);
        step.world.target.break_stacks = 1;
        open_prompt(&mut step.world, 0, &team, 4000, 1);
        cast(&mut step, press(0, Combo));
        step.advance_by_combat_ms(300);
        assert_eq!(
            step.world.target.secondaries()[0].is_conduct(step.world.clock.combat_ms),
            elite == 3
        );
    }
}

#[test]
fn pogranichnik_recovers_ranked_sp_and_only_refunds_against_groups() {
    for count in [1, 2] {
        let team = compile(&[SlotLoadoutInput {
            skill_levels: [1; 4],
            ..potential("pogranichnik", 1)
        }]);
        let mut step = SimStepper::new(
            &team,
            &TargetInput {
                target_count: count,
                ..target()
            },
            HotBurst,
            None,
            0,
        );
        step.world.target.break_stacks = 2;
        cast(&mut step, press(0, Battle));
        step.advance_by_combat_ms(600);
        assert_eq!(
            step.world.refunded_sp_milli,
            if count == 1 { 0 } else { 15000 }
        );
        // The first 600 ms also regenerate 4.8 SP.
        assert_eq!(step.world.sp_recovered_total_milli, 10000 + 4800);
        near(step.world.target.poise_current, 10.0);
    }
}

#[test]
fn pogranichnik_own_fracture_triggers_only_a_live_oath() {
    let team = squad(&["pogranichnik"]);
    for delay in [1000, 31000] {
        let mut step = SimStepper::new(&team, &target(), HotBurst, None, 0);
        cast(&mut step, press(0, Ultimate));
        step.advance_by_combat_ms(delay);
        step.world.target.break_stacks = 1;
        let (_, trace) = observed_cast(step, press(0, Battle));
        assert_eq!(
            hits(&trace, "pogranichnik_oath_hit").len(),
            usize::from(delay == 1000)
        );
    }
}

#[test]
fn purrchena_and_snowshine_only_counter_incoming_attacks() {
    for (key, refund) in [("purrchena", 20000), ("snowshine", 30000)] {
        for enemy_attacks in [false, true] {
            let team = compile(&[potential(key, 5)]);
            let mut t = target();
            t.conditions.enemy_attacks = enemy_attacks;
            let mut step = SimStepper::new(&team, &t, HotBurst, None, 0);
            step.advance_by_combat_ms(2500);
            cast(&mut step, press(0, Battle));
            step.advance_by_combat_ms(600);
            assert_eq!(
                step.world.refunded_sp_milli > refund,
                enemy_attacks,
                "{key}"
            );
            assert_eq!(
                step.world.active_slots()[0].spend_acc.base_battle_milli > 0,
                enemy_attacks,
                "{key}"
            );
            if key == "snowshine" {
                assert_eq!(
                    step.world.target.primary.active_inflict_elem(),
                    enemy_attacks.then_some(Elem::Cryst)
                );
            }
        }
    }
}

#[test]
fn purrchena_headbutt_ends_guard_and_special_gift_applies_spell_vulnerability() {
    let team = squad(&["purrchena"]);
    let (sim, trace) = run(
        &team,
        &target(),
        None,
        &[press(0, Battle), form(0, Battle, "purrchena_headbutt")],
    );
    assert_eq!(hits(&trace, "purrchena_headbutt").len(), 1);
    assert_eq!(
        sim.world.target.primary.active_inflict_elem(),
        Some(Elem::Natural)
    );
    assert_eq!(buff(&sim.world, "purrchena_guard"), None);
    let (sim, _) = run(&team, &target(), None, &[press(0, Ultimate)]);
    near(
        buff(&sim.world, "purrchena_special").unwrap(),
        0.025 * (1.0 - 0.8_f64.powi(3)),
    );
}

#[test]
fn snowshine_freezes_on_tick_two_and_p3_extends_it() {
    for (p, duration) in [(0, 6000), (3, 8000)] {
        let team = compile(&[potential("snowshine", p)]);
        let (sim, trace) = run(&team, &target(), None, &[press(0, Ultimate)]);
        let times = hits(&trace, "snowshine_blizzard");
        assert_eq!(times.len(), 10);
        assert_eq!(times[..2], [820, 1320]);
        assert!(sim.world.target.primary.is_frozen(1320 + duration - 1));
        assert!(!sim.world.target.primary.is_frozen(1320 + duration));
    }
}

#[test]
fn rossi_claw_starts_after_the_wolf_and_only_precise_followups_add_break() {
    let team = squad(&["rossi"]);
    let mut step = SimStepper::new(&team, &target(), HotBurst, Some(800), 0);
    step.world.target.break_stacks = 1;
    let (sim, trace) = observed_cast(step, press(0, Battle));
    assert!(buff(&sim.world, "rossi_claw_fire_vuln").is_some());
    assert!(hits(&trace, "rossi_boil").is_empty());
    let wolf = trace
        .hits
        .iter()
        .find(|h| h.hit_key == "rossi_battle_wolf")
        .unwrap();
    assert!(
        !wolf
            .active_coverages
            .iter()
            .any(|k| k.contains("rossi_claw"))
    );
    for (delay, expected) in [(620, 3), (870, 3), (871, 2), (900, 2)] {
        let mut step = SimStepper::new(&team, &target(), HotBurst, None, 0);
        step.world.target.break_stacks = 1;
        step.world.target.primary.apply_inflict(Elem::Fire, 0);
        step.world.open_prompt_for_slot_with_prog(
            0,
            None,
            None,
            resolve_combo_trigger_key(&team[0].program),
            None,
            4000,
            1,
            Some(Elem::Fire),
        );
        cast(&mut step, press(0, Combo));
        step.advance_by_combat_ms(delay);
        step.world.target.primary.consume_inflict(None, 0);
        let (sim, trace) = observed_cast(step, form(0, Combo, "rossi_combo_p2"));
        assert_eq!(sim.world.target.break_stacks, expected);
        near(multiplier(&trace, 0), 3.0);
    }
}

#[test]
fn si_requires_the_paid_ink_stage_and_p1_extends_immobilization() {
    let team = compile(&[potential("si", 1)]);
    let mut step = SimStepper::new(&team, &target(), HotBurst, None, 0);
    cast(&mut step, press(0, Battle));
    step.advance_by_combat_ms(1000);
    assert_eq!(step.world.target.immobilized_until_ms, 1820);
    let close = form(0, Battle, "si_ink_close");
    assert!(!step.step_instruction(
        1,
        &ProgramInstruction {
            cue: CueConditionKind::Immediate,
            ..close.clone()
        },
        &mut MoveList::default()
    ));
    cast(&mut step, form(0, Battle, "si_ink_open"));
    let (sim, trace) = observed_cast(step, close);
    assert_eq!(sim.world.sp_consumed_total_milli, 115000);
    assert_eq!(hits(&trace, "si_ink_close_settle").len(), 1);
}

#[test]
fn tangtang_field_and_tornado_are_periodic_and_plunge_needs_talent() {
    let team = squad(&["tangtang"]);
    let (_, trace) = run(&team, &target(), None, &[press(0, Ultimate)]);
    assert_eq!(
        hits(&trace, "tangtang_ult_field"),
        (1..=8).map(|i| 240 + 500 * i).collect::<Vec<_>>()
    );
    let (_, trace) = run(&team, &target(), None, &[press(0, Battle)]);
    let times = hits(&trace, "tangtang_tornado");
    assert_eq!(times.len(), 12);
    assert!(times.windows(2).all(|t| t[1] - t[0] == 250));
    for elite in [1, 4] {
        let team = compile(&[SlotLoadoutInput {
            elite,
            ..potential("tangtang", 5)
        }]);
        let (_, trace) = run(
            &team,
            &target(),
            None,
            &[press(0, Ultimate), press(0, InstructionActionKind::Plunge)],
        );
        assert_eq!(
            hits(&trace, "tangtang_plunge_tornado").len(),
            if elite == 1 { 0 } else { 12 }
        );
        assert!(hits(&trace, "tangtang_ult_wave").is_empty());
    }
}

#[test]
fn wulfgard_bursts_refresh_only_live_fangs_and_refund_after_elite_two() {
    for elite in [1, 2] {
        let team = compile(&[SlotLoadoutInput {
            elite,
            ..potential("wulfgard", 3)
        }]);
        let mut step = SimStepper::new(&team, &target(), HotBurst, None, 0);
        step.world
            .target
            .primary
            .apply_anomaly(ArtsAnomalyKind::Conduct, 0, 1, None);
        let (sim, trace) = observed_cast(step, press(0, Battle));
        assert_eq!(hits(&trace, "battle").len(), 3);
        assert_eq!(sim.world.refunded_sp_milli > 0, elite == 2);
        assert!(buff(&sim.world, "wulfgard_team_fire").is_none());
    }
    let team = compile(&[potential("wulfgard", 3), input("perlica")]);
    let (sim, trace) = run(
        &team,
        &target(),
        None,
        &[press(0, Ultimate), press(0, Battle)],
    );
    assert_eq!(hits(&trace, "ultimate").len(), 5);
    let own = sim
        .world
        .buffs
        .iter()
        .find(|b| b.key == "wulfgard_self_fire")
        .unwrap();
    let ally = sim
        .world
        .buffs
        .iter()
        .find(|b| b.key == "wulfgard_team_fire")
        .unwrap();
    near(ally.value, own.value / 2.0);
    assert_eq!(ally.expires_combat_ms, own.expires_combat_ms);
}

#[test]
fn si_uses_the_largest_single_target_absorption_and_liino_ignores_it() {
    let team = squad(&["laevatain", "si", "liino"]);
    let t = TargetInput {
        target_count: 2,
        ..target()
    };
    let mut step = SimStepper::new(&team, &t, HotBurst, None, 0);
    for _ in 0..2 {
        step.world.target.primary.apply_inflict(Elem::Fire, 0);
    }
    for _ in 0..3 {
        for sec in step.world.target.secondaries_mut() {
            sec.apply_inflict(Elem::Fire, 0);
        }
    }
    cast(&mut step, press(2, Battle));
    step.advance_by_combat_ms(3600);
    assert_eq!(
        step.world
            .active_prompt_for_slot(1)
            .unwrap()
            .consumed_stacks,
        3
    );
    assert!(step.world.active_prompt_for_slot(2).is_none());
    near(buff(&step.world, "laevatain_ignore").unwrap(), 20.0);
}

#[test]
fn zhuang_free_swords_ignore_conduct_and_amplification_follows_hits() {
    let team = compile(&[potential("zhuang_fangyi", 3)]);
    let mut step = SimStepper::new(&team, &target(), HotBurst, None, 0);
    cast(&mut step, press(0, Ultimate));
    step.advance_by_combat_ms(700);
    step.world
        .target
        .primary
        .apply_anomaly(ArtsAnomalyKind::Conduct, 700, 2, None);
    cast(&mut step, press(0, Battle));
    step.advance_by_combat_ms(319);
    let key = "zhuang_fangyi_self_pulse_amp";
    near(buff(&step.world, key).unwrap(), 0.18);
    step.advance_by_combat_ms(1);
    near(buff(&step.world, key).unwrap(), 0.20);
    step.advance_by_combat_ms(180);
    near(buff(&step.world, key).unwrap(), 0.26);
    assert!(
        step.world
            .target
            .primary
            .is_conduct(step.world.clock.combat_ms)
    );
    assert_eq!(step.world.refunded_sp_milli, 0);
    assert_eq!(step.world.sp_consumed_total_milli, 0);
    let team = compile(&[SlotLoadoutInput {
        elite: 0,
        ..input("zhuang_fangyi")
    }]);
    let mut step = SimStepper::new(&team, &target(), HotBurst, None, 0);
    step.world
        .target
        .primary
        .apply_anomaly(ArtsAnomalyKind::Conduct, 0, 1, None);
    let (sim, trace) = observed_cast(step, press(0, Battle));
    assert_eq!(buff(&sim.world, key), None);
    near(multiplier(&trace, 0), 6.0 * (0.45 + 0.09));
}

#[test]
fn xaihi_unused_crystals_expire_without_opening_a_combo() {
    let team = squad(&["last_rite", "xaihi"]);
    let mut step = SimStepper::new(&team, &target(), HotBurst, None, 0);
    step.world.active_slots_mut()[0].actor_busy_until_ms = 20220;
    cast(&mut step, press(1, Battle));
    step.advance_by_combat_ms(24000);
    assert!(step.world.active_slots()[0].stats.attack_chains > 0);
    assert!(step.world.active_prompt_for_slot(1).is_none());
    assert_eq!(buff(&step.world, "xaihi_spell_amp"), None);
}

#[test]
fn last_rite_p1_boosts_the_controller_instead_of_the_mirage() {
    let run_with = |p| {
        let team = compile(&[input("perlica"), potential("last_rite", p)]);
        let (sim, trace) = run(&team, &target(), Some(3500), &[press(1, Battle)]);
        let heavy = trace.hits.iter().find(|h| h.is_final_strike).unwrap();
        let mirage = trace
            .hits
            .iter()
            .find(|h| h.hit_key == "last_rite_battle_mirage")
            .unwrap();
        assert_eq!((heavy.slot, mirage.slot), (0, 1));
        (heavy.damage, mirage.damage, sim.world.target.poise_current)
    };
    let base = run_with(0);
    let upgraded = run_with(1);
    assert!(upgraded.0 > base.0);
    near(upgraded.1, base.1);
    near(upgraded.2 - base.2, 5.0);
}

#[test]
fn yvonne_frozen_finisher_consumes_after_the_bonus_and_still_opens_combo() {
    let team = squad(&["yvonne"]);
    let mut step = SimStepper::new(&team, &target(), HotBurst, Some(6600), 0);
    step.world
        .target
        .primary
        .apply_anomaly(ArtsAnomalyKind::Frozen, 0, 1, Some(10000));
    let (sim, trace) = observed_cast(step, press(0, Ultimate));
    let keys: Vec<_> = trace
        .hits
        .iter()
        .filter(|h| h.hit_key.starts_with("yvonne_ult_"))
        .map(|h| h.hit_key.as_str())
        .collect();
    assert_eq!(keys, ["yvonne_ult_finisher", "yvonne_ult_frozen"]);
    assert!(!sim.world.target.primary.is_frozen(6600));
    assert!(sim.world.active_prompt_for_slot(0).is_some());
}

#[test]
fn snowshine_low_hp_healing_is_checked_per_recipient() {
    let team = squad(&["snowshine", "perlica"]);
    let mut t = target();
    t.conditions.enemy_attacks = true;
    let mut step = SimStepper::new(&team, &t, HotBurst, None, 0);
    let missing = [
        f64::from(team[0].panel.report.hp) * 0.6,
        f64::from(team[1].panel.report.hp) * 0.4,
    ];
    for (i, &amount) in missing.iter().enumerate() {
        step.world.health_mut(i).missing_hp = amount;
    }
    open_prompt(&mut step.world, 0, &team, 4000, 1);
    cast(&mut step, press(0, Combo));
    step.advance_by_combat_ms(240);
    let healed = |i: usize| {
        (missing[i] - step.world.health(i).missing_hp)
            / (1.0 + team[i].panel.report.heal_taken_bonus)
    };
    near(healed(0), healed(1) * 1.25);
}

#[test]
fn pogranichnik_morale_goes_to_the_operator_who_triggered_the_oath() {
    let team = squad(&["pogranichnik", "rossi", "lifeng"]);
    let (sim, trace) = run(
        &team,
        &target(),
        Some(2000),
        &[press(0, Ultimate), press(1, Battle)],
    );
    let at = hits(&trace, "pogranichnik_oath_hit")[0];
    for (key, value) in [
        ("pogranichnik_ally_arts", 8.0),
        ("pogranichnik_ally_atk", 0.08),
    ] {
        let entry = sim.world.buffs.iter().find(|b| b.key == key).unwrap();
        assert_eq!(entry.target, BuffTarget::Slot(1));
        near(entry.value, value);
        assert_eq!(entry.expires_combat_ms, at + 10000);
    }
}

#[test]
fn liino_heal_scales_with_agility_and_tags_ultimate_separately_from_battle_and_combo() {
    use crate::kits::compile_weapon_ir;

    let run_ult_heal = |extra_agi: f64, extra_will: f64, with_proselytize: bool| -> f64 {
        let mut team = squad(&["liino"]);
        team[0].panel.raw_attrs[AttrKey::Agi.idx()] += extra_agi;
        team[0].panel.raw_attrs[AttrKey::Will.idx()] += extra_will;
        if with_proselytize {
            let cat_op = CATALOG.resolve_operator("liino").unwrap();
            let op_ir = build_operator_ir(
                OperatorId::Liino,
                &DefinitionContext {
                    op: cat_op,
                    elite: 4,
                    potential: 0,
                    skill_levels: [12; 4],
                    wisd: team[0].panel.stance_attrs.0,
                    will: team[0].panel.stance_attrs.1,
                },
            );
            let wpn_ir = compile_weapon_ir(&CATALOG.raw.weapons["wpn_funnel_0012"], &[1, 1, 1]);
            team[0].program = CompiledSlotProgram::compile(
                &[&op_ir, &wpn_ir],
                None,
                cat_op.main_attr,
                cat_op.sub_attr,
            )
            .unwrap();
        }
        let mut t = target();
        t.conditions.enemy_attacks = true;
        let mut step = SimStepper::new(&team, &t, HotBurst, None, 0);
        let init_missing = f64::from(team[0].panel.report.hp) * 0.5;
        step.world.health_mut(0).missing_hp = init_missing;
        cast(&mut step, press(0, Ultimate));
        step.advance_by_combat_ms(2_000);
        init_missing - step.world.health(0).missing_hp
    };

    let base_heal = run_ult_heal(0.0, 0.0, false);
    let base_with_pros = run_ult_heal(0.0, 0.0, true);
    let will_heal = run_ult_heal(0.0, 500.0, true);
    let agi_heal = run_ult_heal(500.0, 0.0, true);
    assert!(base_heal > 0.0, "Liino Ultimate should heal");
    near(base_with_pros, base_heal);
    near(will_heal, base_heal);
    assert!(
        agi_heal > base_heal + 100.0,
        "Liino heal must scale with AGI (base={base_heal}, +500 AGI={agi_heal})"
    );
}

#[test]
fn si_and_tangtang_ultimate_finishers_trigger_target_defeated_under_kill_condition() {
    for (op, plunge_after) in [("si", false), ("tangtang", false), ("tangtang", true)] {
        let team = squad(&[op, "antal"]);
        let mut t = target();
        t.conditions.allow_target_kill = true;
        let mut step = SimStepper::new(&team, &t, HotBurst, None, 0);
        cast(&mut step, press(1, Battle));
        step.advance_by_combat_ms(1_000);
        assert!(
            step.world.buffs.iter().any(|b| b.key == "antal_pulse_vuln"),
            "Antal Battle should apply antal_pulse_vuln before {op} Ult"
        );
        cast(&mut step, press(0, Ultimate));
        if plunge_after {
            step.advance_by_combat_ms(500);
            cast(&mut step, press(0, InstructionActionKind::Plunge));
            step.advance_by_combat_ms(2_000);
        } else {
            step.advance_by_combat_ms(12_000);
        }
        assert!(
            !step.world.buffs.iter().any(|b| b.key == "antal_pulse_vuln"),
            "{op} (plunge={plunge_after}) Ultimate finisher must set finishes_ultimate=true and trigger TargetDefeated"
        );
    }
}
