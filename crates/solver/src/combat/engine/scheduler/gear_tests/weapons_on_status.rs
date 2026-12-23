use super::*;

#[test]
fn break_updates_the_next_hit_in_the_same_cue_without_retriggering_vulnerability_gear() {
    use crate::combat::api::InstructionActionKind;
    use crate::combat::engine::tests::press;

    let mut t = team_with(&[("gilberta", "wpn_funnel_0016"), ("perlica", "")]);
    t[0].panel.report.wisd_val = 200;
    t[0].panel.report.will_val = 100;
    let mut s = sim(&t);
    assert!(s.step_instruction(
        0,
        &press(0, InstructionActionKind::Ultimate),
        &mut MoveList::default()
    ));
    s.advance_by_combat_ms(500);
    near(atk(&s, 0), 0.2);
    let cast = begin(&mut s, 1, Battle);
    let trace = batch(
        &mut s,
        1,
        cast,
        vec![
            phys(PhysAnomalyKind::Break),
            Fx::DealHit(hit(Pulse, Battle)),
        ],
    );
    near(
        trace.step_buckets[0]
            .primary_breakdown
            .as_ref()
            .unwrap()
            .vuln_mult,
        1.33,
    );
    at(&mut s, 20_280);
    near(atk(&s, 0), 0.0);
}

#[test]
fn solemn_phalanx_compares_panel_attributes_and_times_four_events_separately() {
    for wise in [false, true] {
        let mut t = team("wpn_funnel_0016");
        t[0].panel.report.wisd_val = 200;
        t[0].panel.report.will_val = if wise { 200 } else { 201 };
        let mut s = sim(&t);
        begin(&mut s, 0, Ultimate);
        near(
            atk(&s, 0) + taken(&s, Cryst) + bonus(&s, 0, Combo, Natural),
            0.0,
        );
        emit(&mut s, 0, Combo, inflict(Cryst));
        near(bonus(&s, 0, Combo, Natural), if wise { 0.2 } else { 0.0 });
        near(taken(&s, Cryst), 0.0);
        emit(&mut s, 0, Combo, anomaly(NaturalBurst));
        near(taken(&s, Cryst), if wise { 0.0 } else { 0.06 });
        at(&mut s, 1000);
        emit(&mut s, 0, Battle, vuln(Exact(Physical)));
        near(atk(&s, 0), 0.0);
        emit(&mut s, 0, Battle, vuln(Exact(Natural)));
        near(atk(&s, 0), if wise { 0.2 } else { 0.0 });
        near(atk(&s, 1), 0.0);
        near(taken(&s, Cryst), if wise { 0.0 } else { 0.12 });
        at(&mut s, 20000);
        near(bonus(&s, 0, Attack, Natural), 0.0);
        near(atk(&s, 0), if wise { 0.2 } else { 0.0 });
        at(&mut s, 25000);
        near(taken(&s, Cryst), if wise { 0.0 } else { 0.06 });
        at(&mut s, 26000);
        near(taken(&s, Cryst), 0.0);
    }
}

#[test]
fn arts_identifier_needs_combo_burst_or_physical_anomaly() {
    for fx in [anomaly(NaturalBurst), phys(PhysAnomalyKind::Break)] {
        let t = team("wpn_funnel_0014");
        let mut s = sim(&t);
        begin(&mut s, 0, Combo);
        emit(&mut s, 0, Combo, anomaly(Conduct));
        emit(&mut s, 0, Battle, anomaly(NaturalBurst));
        near(bonus(&s, 1, Attack, Fire), 0.0);
        emit(&mut s, 0, Combo, fx);
        for e in [Fire, Pulse] {
            near(bonus(&s, 1, Attack, e), 0.08);
        }
        for e in [Physical, Natural, Cryst] {
            near(bonus(&s, 1, Attack, e), 0.0);
        }
    }
}

#[test]
fn amaranthine_tassel_distinguishes_physical_vulnerability_and_crush_from_fracture() {
    let t = team("wpn_claym_0017");
    let mut s = sim(&t);
    emit(&mut s, 0, Battle, vuln(AllSpell));
    near(arts(&s, 0), 0.0);
    emit(&mut s, 0, Battle, vuln(Exact(Physical)));
    near(arts(&s, 0), 30.0);
    s.world.target.break_stacks = 3;
    emit(&mut s, 0, Battle, phys(PhysAnomalyKind::Fracture));
    near(bonus(&s, 0, Attack, Physical), 0.0);
    s.world.target.break_stacks = 3;
    emit(&mut s, 0, Battle, phys(PhysAnomalyKind::Crush));
    near(bonus(&s, 0, Attack, Physical), 0.18);
    at(&mut s, 20000);
    near(arts(&s, 0), 0.0);
    near(bonus(&s, 0, Attack, Physical), 0.18);
}

#[test]
fn brigands_calling_checks_skill_on_each_of_two_independent_triggers() {
    for kind in [Battle, Ultimate] {
        let t = team("wpn_pistol_0011");
        let mut s = sim(&t);
        emit(&mut s, 0, Combo, inflict(Cryst));
        emit(&mut s, 0, Combo, spend());
        emit(&mut s, 0, Combo, vuln(AllSpell));
        near(taken(&s, Cryst) + bonus(&s, 0, Battle, Cryst), 0.0);
        emit(&mut s, 0, kind, inflict(Cryst));
        near(bonus(&s, 0, Battle, Cryst), 0.2);
        near(taken(&s, Cryst), 0.0);
        at(&mut s, 1000);
        emit(&mut s, 0, kind, vuln(AllSpell));
        near(taken(&s, Cryst), 0.06);
        at(&mut s, 20000);
        near(bonus(&s, 0, Battle, Cryst), 0.0);
        near(taken(&s, Cryst), 0.06);
    }
}

#[test]
fn lone_barge_battle_consumption_and_ultimate_have_distinct_windows() {
    let t = team("wpn_funnel_0015");
    let mut s = sim(&t);
    emit(&mut s, 0, Battle, inflict(Fire));
    emit(&mut s, 0, Battle, spend());
    emit(&mut s, 0, Combo, anomaly(Conduct));
    emit(&mut s, 0, Combo, consume(Conduct));
    near(bonus(&s, 0, Battle, Pulse), 0.0);
    for (ms, expected) in [(0, 0.2), (99, 0.2), (100, 0.4), (200, 0.4)] {
        at(&mut s, ms);
        emit(&mut s, 0, Battle, anomaly(Conduct));
        emit(&mut s, 0, Battle, consume(Conduct));
        near(bonus(&s, 0, Battle, Pulse), expected);
    }
    begin(&mut s, 0, Ultimate);
    near(bonus(&s, 0, Battle, Pulse), 0.8);
    near(bonus(&s, 0, Combo, Pulse), 0.0);
    near(bonus(&s, 0, Battle, Fire), 0.0);
    at(&mut s, 20100);
    near(bonus(&s, 0, Battle, Pulse), 0.6);
    at(&mut s, 25200);
    near(bonus(&s, 0, Battle, Pulse), 0.0);
}

#[test]
fn clannibal_cooldowns_are_per_element_and_reopen_at_25000ms() {
    let t = team("wpn_pistol_0009");
    let mut s = sim(&t);
    emit(&mut s, 0, Battle, inflict(Fire));
    emit(&mut s, 0, Battle, spend());
    near(taken(&s, Fire), 0.0);
    for (k, e) in [
        (Burning, Fire),
        (Conduct, Pulse),
        (Frozen, Cryst),
        (Corrupt, Natural),
    ] {
        near(taken(&s, e), 0.0);
        emit(&mut s, 0, Battle, anomaly(k));
        emit(&mut s, 0, Battle, consume(k));
        near(taken(&s, e), 0.1);
    }
    for e in [Fire, Pulse, Cryst, Natural] {
        near(taken(&s, e), 0.1);
    }
    near(taken(&s, Physical), 0.0);
    for (ms, v) in [(24999, 0.0), (25000, 0.1)] {
        at(&mut s, ms);
        emit(&mut s, 0, Battle, anomaly(Conduct));
        emit(&mut s, 0, Battle, consume(Conduct));
        near(taken(&s, Pulse), v);
    }
}

#[test]
fn lunar_calling_conduct_grants_team_attack_but_only_infliction_consumption_grants_pulse() {
    let t = team("wpn_sword_0025");
    let mut s = sim(&t);
    emit(&mut s, 0, Combo, anomaly(Conduct));
    emit(&mut s, 0, Battle, consume(Conduct));
    near(atk(&s, 1), 0.075);
    near(bonus(&s, 0, Battle, Pulse), 0.0);
    emit(&mut s, 0, Battle, inflict(Cryst));
    emit(&mut s, 0, Battle, spend());
    near(bonus(&s, 0, Battle, Pulse), 0.12);
    near(bonus(&s, 1, Battle, Pulse), 0.0);
}

#[test]
fn starry_beach_and_detonation_unit_coexist_with_separate_triggers_and_expiries() {
    let t = team_with(&[
        ("ardelia", "wpn_funnel_0013"),
        ("perlica", "wpn_funnel_0008"),
    ]);
    let mut s = sim(&t);
    for i in 0..2 {
        emit(&mut s, i, Battle, vuln(AllSpell));
    }
    emit(&mut s, 0, Battle, anomaly(Corrupt));
    near(taken(&s, Fire), 0.0);
    emit(&mut s, 0, Battle, consume(Corrupt));
    near(taken(&s, Fire), 0.10);
    emit(&mut s, 1, Battle, anomaly(NaturalBurst));
    near(taken(&s, Fire), 0.19);
    near(taken(&s, Physical), 0.0);
    at(&mut s, 15000);
    near(taken(&s, Fire), 0.10);
    at(&mut s, 25000);
    near(taken(&s, Fire), 0.0);
}

#[test]
fn frigid_eventide_consumes_four_wind_stacks_only_on_eligible_bursts() {
    let t = team("wpn_funnel_0019");
    let mut s = sim(&t);
    emit(&mut s, 0, Combo, anomaly(NaturalBurst));
    near(arts(&s, 0) + bonus(&s, 0, Battle, Fire), 0.0);
    begin(&mut s, 0, Battle);
    near(arts(&s, 0), 35.0);
    for (ms, n) in [(0, 1), (99, 1), (100, 2), (200, 3), (300, 4), (400, 4)] {
        at(&mut s, ms);
        emit(&mut s, 0, Combo, anomaly(NaturalBurst));
        near(bonus(&s, 0, Battle, Fire), 0.04 * f64::from(n));
    }
    at(&mut s, 15000);
    near(arts(&s, 0), 0.0);
    at(&mut s, 30000);
    near(bonus(&s, 0, Attack, Fire), 0.12);
    begin(&mut s, 0, Battle);
    at(&mut s, 45000);
    emit(&mut s, 0, Combo, anomaly(NaturalBurst));
    near(bonus(&s, 0, Battle, Fire), 0.0);
}

#[test]
fn sufferings_end_accepts_fire_bursts_and_drops_full_bonus_on_first_expiry() {
    let t = team("wpn_funnel_0020");
    let mut s = sim(&t);
    emit(&mut s, 0, Battle, inflict(Fire));
    near(bonus(&s, 0, Battle, Natural), 0.0);
    for (ms, value) in [(0, 0.02), (99, 0.02), (100, 0.04), (200, 0.06), (300, 0.14)] {
        at(&mut s, ms);
        emit(&mut s, 0, Battle, inflict(Fire));
        near(bonus(&s, 0, Battle, Natural), value);
    }
    at(&mut s, 25000);
    near(bonus(&s, 0, Battle, Natural), 0.06);
}

#[test]
fn white_night_nova_accepts_conduct_and_burning_but_not_corruption() {
    for k in [Burning, Conduct] {
        let t = team("wpn_sword_0014");
        let mut s = sim(&t);
        emit(&mut s, 0, Combo, anomaly(Corrupt));
        near(arts(&s, 0), 0.0);
        emit(&mut s, 0, Battle, anomaly(k));
        near(arts(&s, 0), 25.0);
        near(bonus(&s, 0, Attack, Pulse), 0.12);
    }
}

#[test]
fn star_of_tomorrow_needs_break_or_infliction_and_covers_both_damage_types() {
    for fx in [phys(PhysAnomalyKind::Break), inflict(Pulse)] {
        let t = team("wpn_pistol_0013");
        let mut s = sim(&t);
        emit(&mut s, 0, Combo, anomaly(Corrupt));
        near(bonus(&s, 1, Attack, Physical), 0.0);
        emit(&mut s, 0, Combo, fx);
        for e in [Physical, Cryst] {
            near(bonus(&s, 1, Attack, e), 0.065);
        }
    }
}

#[test]
fn etch_figure_counts_nature_targets_only_on_battle_and_excludes_owner() {
    let t = team("wpn_funnel_0006");
    for count in [1, 2, 4] {
        let mut s = SimStepper::new(
            &t,
            &TargetInput {
                target_count: count,
                ..target()
            },
            HotBurst,
            None,
            0,
        );
        emit(&mut s, 0, Combo, inflict(Natural));
        near(bonus(&s, 1, Attack, Fire), 0.0);
        emit(&mut s, 0, Battle, inflict(Natural));
        near(
            bonus(&s, 1, Attack, Fire),
            0.05 + 0.02 * f64::from(count.min(3)),
        );
        near(bonus(&s, 0, Attack, Fire), 0.0);
    }
    let mut s = SimStepper::new(
        &t,
        &TargetInput {
            target_count: 3,
            ..target()
        },
        HotBurst,
        None,
        0,
    );
    emit(
        &mut s,
        1,
        Combo,
        Fx::ApplyArtsInfliction {
            reaction_override: None,
            elem: Fire,
            from_battle: false,
            scope: TargetScope::PrimaryOnly,
        },
    );
    emit(&mut s, 0, Battle, inflict(Natural));
    near(bonus(&s, 1, Attack, Fire), 0.09);
}

#[test]
fn beacon_of_duty_separates_personal_infliction_from_team_fire_vulnerability() {
    let t = team("wpn_lance_0007");
    let mut s = sim(&t);
    emit(&mut s, 0, Combo, inflict(Cryst));
    emit(&mut s, 0, Combo, vuln(AllSpell));
    near(bonus(&s, 0, Attack, Physical), 0.0);
    emit(&mut s, 0, Combo, inflict(Fire));
    near(bonus(&s, 0, Attack, Physical), 0.08);
    near(bonus(&s, 1, Attack, Fire), 0.0);
    emit(&mut s, 0, Ultimate, vuln(Exact(Fire)));
    near(bonus(&s, 0, Attack, Fire), 0.12);
    near(bonus(&s, 1, Attack, Physical), 0.04);
    near(bonus(&s, 1, Attack, Natural), 0.0);
    at(&mut s, 20000);
    near(bonus(&s, 0, Attack, Physical), 0.04);
}

#[test]
fn navigator_doubles_only_own_freeze_or_corruption() {
    let t = team("wpn_pistol_0005");
    let mut s = sim(&t);
    emit(&mut s, 1, Battle, anomaly(Burning));
    near(bonus(&s, 0, Attack, Natural), 0.0);
    for (slot, k, factor) in [(1, Corrupt, 1.0), (0, Frozen, 2.0)] {
        emit(&mut s, slot, Battle, anomaly(k));
        for e in [Natural, Cryst] {
            near(bonus(&s, 0, Attack, e), 0.035 * factor);
        }
        near(bonus(&s, 0, Attack, Fire), 0.0);
        near(
            s.world.make_world_view(0, &t).runtime_crit_rate - t[0].panel.report.crit_rate,
            0.02 * factor,
        );
    }
}

#[test]
fn umbral_torch_observes_ally_anomalies_with_two_independent_stacks() {
    let t = team("wpn_sword_0010");
    let mut s = sim(&t);
    emit(&mut s, 1, Battle, anomaly(Frozen));
    near(bonus(&s, 0, Battle, Natural), 0.0);
    for (ms, n) in [(0, 1), (99, 1), (100, 2)] {
        at(&mut s, ms);
        emit(
            &mut s,
            1,
            Battle,
            anomaly(if ms == 0 { Corrupt } else { Burning }),
        );
        for e in [Fire, Natural] {
            near(bonus(&s, 0, Attack, e), 0.08 * f64::from(n));
        }
    }
    at(&mut s, 20000);
    near(bonus(&s, 0, Attack, Fire), 0.08);
}

#[test]
fn complexed_industry_requires_combo_pulse_infliction() {
    let t = team("wpn_sword_0024");
    let mut s = sim(&t);
    emit(&mut s, 0, Battle, inflict(Pulse));
    emit(&mut s, 0, Combo, inflict(Cryst));
    near(arts(&s, 0), 0.0);
    emit(&mut s, 0, Combo, inflict(Pulse));
    near(arts(&s, 0), 15.0);
    near(bonus(&s, 0, Attack, Pulse), 0.08);
    at(&mut s, 15000);
    near(arts(&s, 0), 0.0);
}

#[test]
fn seeker_and_living_distinguish_bursts_from_anomalies_and_have_independent_layers() {
    for (id, burst, cap, rate, ms) in [
        ("wpn_claym_0011", true, 3, 0.06, 30000),
        ("wpn_pistol_0006", false, 2, 0.075, 20000),
    ] {
        let t = team(id);
        let mut s = sim(&t);
        emit(
            &mut s,
            0,
            Battle,
            anomaly(if burst { Conduct } else { NaturalBurst }),
        );
        near(atk(&s, 0), 0.0);
        for (time, n) in [(0, 1), (99, 1), (100, 2), (200, 3)] {
            at(&mut s, time);
            emit(
                &mut s,
                0,
                Battle,
                anomaly(if burst { NaturalBurst } else { Conduct }),
            );
            near(atk(&s, 0), rate * f64::from(n.min(cap)));
        }
        at(&mut s, ms + 100);
        near(atk(&s, 0), rate);
    }
}

#[test]
fn razorhorn_checks_cold_or_frozen_and_only_freeze_consumption_grants_attack() {
    let t = team("wpn_lance_0013");
    let mut s = sim(&t);
    emit(&mut s, 0, Combo, inflict(Cryst));
    near(bonus(&s, 0, Attack, Physical), 0.08);
    emit(&mut s, 0, Combo, spend());
    near(bonus(&s, 0, Attack, Physical) + atk(&s, 0), 0.0);
    emit(&mut s, 0, Battle, anomaly(Frozen));
    near(bonus(&s, 0, Attack, Physical), 0.08);
    emit(&mut s, 0, Battle, consume(Frozen));
    near(atk(&s, 0), 0.12);
    near(bonus(&s, 0, Attack, Physical), 0.0);
}

#[test]
fn rational_farewell_requires_combo_burst_or_burning() {
    for k in [NaturalBurst, Burning] {
        let t = team("wpn_pistol_0004");
        let mut s = sim(&t);
        emit(&mut s, 0, Battle, anomaly(k));
        emit(&mut s, 0, Combo, anomaly(Conduct));
        near(atk(&s, 0), 0.0);
        emit(&mut s, 0, Combo, anomaly(k));
        near(atk(&s, 0), 0.16);
    }
}

#[test]
fn velocitous_and_twelve_questions_distinguish_infliction_from_status_consumption() {
    for id in ["wpn_pistol_0012", "wpn_sword_0018"] {
        let t = team(id);
        let mut s = sim(&t);
        for _ in 0..3 {
            emit(&mut s, 0, Combo, inflict(Cryst));
        }
        near(bonus(&s, 0, Attack, Natural), 0.0);
        emit(&mut s, 0, Battle, spend());
        near(atk(&s, 0), 0.0);
        let nature = if id == "wpn_pistol_0012" { 0.15 } else { 0.0 };
        near(bonus(&s, 0, Attack, Natural), nature);
        for _ in 0..3 {
            emit(&mut s, 0, Combo, anomaly(Corrupt));
            emit(&mut s, 0, Combo, consume(Corrupt));
        }
        near(atk(&s, 0), if id == "wpn_sword_0018" { 0.15 } else { 0.0 });
        near(bonus(&s, 0, Attack, Natural), nature);
    }
}

#[test]
fn wild_wanderer_needs_conduct_and_only_grants_physical_and_pulse() {
    let t = team("wpn_funnel_0004");
    let mut s = sim(&t);
    emit(&mut s, 0, Battle, anomaly(Corrupt));
    near(bonus(&s, 1, Attack, Pulse), 0.0);
    emit(&mut s, 0, Combo, anomaly(Conduct));
    for e in [Physical, Pulse] {
        near(bonus(&s, 1, Attack, e), 0.08);
    }
    near(bonus(&s, 1, Attack, Fire), 0.0);
    at(&mut s, 15000);
    near(bonus(&s, 0, Attack, Pulse), 0.0);
}

#[test]
fn mountain_bearer_checks_target_and_two_distinct_battle_effects() {
    let t = team("wpn_lance_0012");
    let mut s = sim(&t);
    near(bonus(&s, 0, Battle, Physical), 0.0);
    emit(&mut s, 0, Combo, phys(PhysAnomalyKind::Break));
    emit(&mut s, 0, Combo, vuln(Exact(Physical)));
    near(s.world.runtime_all_attr_pct(0), 0.0);
    near(bonus(&s, 0, Battle, Physical), 0.2);
    emit(&mut s, 0, Battle, phys(PhysAnomalyKind::Break));
    near(s.world.runtime_all_attr_pct(0), 0.08);
    emit(&mut s, 0, Battle, vuln(Exact(Physical)));
    near(s.world.runtime_all_attr_pct(0), 0.16);
    at(&mut s, 15000);
    near(s.world.runtime_all_attr_pct(0), 0.0);
}

#[test]
fn finchaser_requires_battle_freeze_and_only_increases_cold_damage_taken() {
    let t = team("wpn_sword_0020");
    let mut s = sim(&t);
    emit(&mut s, 0, Combo, anomaly(Frozen));
    near(taken(&s, Cryst), 0.0);
    emit(&mut s, 0, Battle, anomaly(Frozen));
    near(taken(&s, Cryst), 0.07);
    near(taken(&s, Pulse), 0.0);
    at(&mut s, 15000);
    near(taken(&s, Cryst), 0.0);
}
