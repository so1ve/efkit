use super::*;

#[test]
fn golden_age_combo_damage_and_other_ally_healing_are_independent() {
    let t = team("wpn_lance_0016");
    let mut s = sim(&t);
    begin(&mut s, 0, Ultimate);
    emit(&mut s, 0, Combo, heal(Combo, HealTarget::Slot(0)));
    emit(&mut s, 0, Battle, heal(Battle, HealTarget::Slot(1)));
    near(bonus(&s, 1, Battle, Fire), 0.0);
    near(s.world.stat_bonus(0, BuffStat::HealOutput), 0.0);
    emit(&mut s, 0, Combo, Fx::DealHit(hit(Pulse, Combo)));
    near(s.world.stat_bonus(0, BuffStat::HealOutput), 0.04);
    s.world.health_mut(1).missing_hp = 1000.0;
    emit(&mut s, 0, Combo, heal(Combo, HealTarget::Slot(1)));
    near(
        1000.0 - s.world.health(1).missing_hp,
        100.0
            * (1.04 + t[0].panel.report.heal_output_bonus)
            * (1.0 + t[1].panel.report.heal_taken_bonus),
    );
    near(bonus(&s, 1, Battle, Fire), 0.05);
    near(bonus(&s, 1, Battle, Physical), 0.0);
    at(&mut s, 15000);
    near(s.world.stat_bonus(0, BuffStat::HealOutput), 0.0);
    at(&mut s, 20000);
    near(bonus(&s, 1, Battle, Fire), 0.0);
}

#[test]
fn carmine_separates_shared_sp_recovery_from_fire_infliction() {
    let t = team("wpn_lance_0015");
    let mut s = sim(&t);
    begin(&mut s, 0, Ultimate);
    emit(&mut s, 0, Ultimate, Fx::RefundCastSp { sp_milli: 1000 });
    emit(&mut s, 0, Combo, inflict(Pulse));
    near(atk(&s, 0) + bonus(&s, 1, Attack, Fire), 0.0);
    emit(&mut s, 0, Battle, recover());
    near(atk(&s, 1), 0.06);
    near(bonus(&s, 1, Attack, Fire), 0.0);
    emit(&mut s, 0, Battle, inflict(Fire));
    near(bonus(&s, 1, Attack, Fire), 0.06);
    near(bonus(&s, 1, Attack, Pulse), 0.0);
}

#[test]
fn farsight_opens_once_then_heals_the_team_exactly_at_twenty_seconds() {
    let t = team("wpn_sword_0026");
    let mut s = sim(&t);
    for i in 0..3 {
        near(bonus(&s, i, Attack, Physical), 0.05);
        near(arts(&s, i), 10.0);
        near(s.world.stat_bonus(i, BuffStat::DefensePct), 0.03);
        s.world.health_mut(i).missing_hp = 1000.0;
    }
    s.advance_by_combat_ms(19999);
    near(s.world.health(1).missing_hp, 1000.0);
    s.advance_by_combat_ms(1);
    emit(&mut s, 0, Combo, inflict(Cryst));
    for (i, member) in t.iter().enumerate() {
        near(bonus(&s, i, Attack, Physical), 0.0);
        near(arts(&s, i), 0.0);
        near(
            s.world.health(i).missing_hp,
            1000.0 - 122.0 * (1.0 + member.panel.report.heal_taken_bonus),
        );
    }
}

#[test]
fn raid_comet_nature_burst_is_personal_and_skill_sp_grants_team_spell_damage() {
    let t = team("wpn_lance_0018");
    let mut s = sim(&t);
    for _ in 0..2 {
        emit(&mut s, 0, Battle, inflict(Fire));
    }
    near(bonus(&s, 0, Attack, Natural), 0.0);
    emit(&mut s, 0, Combo, anomaly(NaturalBurst));
    near(bonus(&s, 0, Attack, Natural), 0.12);
    near(bonus(&s, 1, Attack, Natural), 0.0);
    emit(&mut s, 0, Combo, recover());
    near(bonus(&s, 1, Attack, Fire), 0.02);
    at(&mut s, 19999);
    near(bonus(&s, 0, Attack, Natural), 0.14);
    at(&mut s, 20000);
    near(bonus(&s, 0, Attack, Natural), 0.0);
}

#[test]
fn weaker_shared_aura_cannot_extend_a_stronger_owner() {
    let mut t = team_with(&[
        ("ardelia", "wpn_funnel_0008"),
        ("perlica", "wpn_funnel_0008"),
    ]);
    let skill = &CATALOG.raw.weapons["wpn_funnel_0008"].skills[2];
    t[0].panel.weapon_passive = CompiledWeaponPassive::compile(&skill.id, &skill.ranks[8]);
    let mut s = sim(&t);
    emit(&mut s, 0, Battle, anomaly(NaturalBurst));
    at(&mut s, 5000);
    emit(&mut s, 1, Battle, anomaly(NaturalBurst));
    near(taken(&s, Fire), skill.ranks[8]["spell_damage_taken_up"]);
    at(&mut s, 15000);
    near(taken(&s, Fire), 0.09);
    at(&mut s, 20000);
    near(taken(&s, Fire), 0.0);
}

#[test]
fn never_rest_and_sweet_deal_limit_sp_pulses_and_keep_independent_expiries() {
    for (id, cap) in [("wpn_sword_0016", 5), ("wpn_lance_0017", 3)] {
        let t = team(id);
        let mut s = sim(&t);
        emit(&mut s, 0, Combo, Fx::RefundCastSp { sp_milli: 1000 });
        for (ms, n) in [
            (0, 0),
            (99, 1),
            (100, 1),
            (200, 2),
            (300, 3),
            (400, 4),
            (500, 5),
        ] {
            at(&mut s, ms);
            let layers = f64::from(n.min(cap));
            if cap == 5 {
                near(bonus(&s, 0, Attack, Physical), 0.05 * layers);
                near(bonus(&s, 1, Attack, Physical), 0.025 * layers);
            } else {
                near(atk(&s, 1), 0.02 * layers);
            }
            emit(&mut s, 0, Combo, recover());
        }
        at(&mut s, 30000 + 100 * (6 - cap) as u64);
        if cap == 5 {
            near(bonus(&s, 0, Attack, Physical), 0.2);
        } else {
            near(atk(&s, 1), 0.04);
            near(bonus(&s, 1, Attack, Fire), 0.0);
            emit(&mut s, 0, Battle, anomaly(NaturalBurst));
            near(bonus(&s, 1, Attack, Fire), 0.06);
        }
    }
}

#[test]
fn thermite_cutter_stacks_both_sp_and_link_but_not_refunds() {
    let t = team("wpn_sword_0012");
    let mut s = sim(&t);
    emit(&mut s, 0, Combo, Fx::RefundCastSp { sp_milli: 2000 });
    near(atk(&s, 1), 0.0);
    emit(&mut s, 0, Battle, recover());
    near(atk(&s, 1), 0.05);
    at(&mut s, 300);
    emit(
        &mut s,
        0,
        Ultimate,
        Fx::GainLink {
            duration_ms: DEFAULT_LINK_DURATION_MS,
        },
    );
    near(atk(&s, 1), 0.1);
    at(&mut s, 20000);
    near(atk(&s, 1), 0.05);
    at(&mut s, 20300);
    near(atk(&s, 1), 0.0);
}

#[test]
fn night_debut_icd_is_shared_per_recipient_and_skips_the_healer() {
    let t = team_with(&[
        ("liino", "wpn_lance_0014"),
        ("avywenna", "wpn_lance_0014"),
        ("akekuri", ""),
    ]);
    let mut s = sim(&t);
    emit(&mut s, 0, Battle, heal(Battle, HealTarget::Team));
    near(atk(&s, 0), 0.0);
    near(atk(&s, 1), 0.035);
    near(atk(&s, 2), 0.035);
    at(&mut s, 99);
    emit(&mut s, 1, Combo, heal(Combo, HealTarget::Team));
    near(atk(&s, 2), 0.035);
    near(atk(&s, 0), 0.035);
    at(&mut s, 100);
    emit(&mut s, 0, Battle, heal(Battle, HealTarget::Slot(2)));
    near(atk(&s, 2), 0.07);
    near(atk(&s, 1), 0.035);
    at(&mut s, 20000);
    near(atk(&s, 2), 0.035);
}

#[test]
fn junction_point_merges_the_best_two_live_layers_for_each_recipient() {
    let t = team_with(&[
        ("antal", "wpn_funnel_0018"),
        ("arcane", "wpn_funnel_0018"),
        ("akekuri", ""),
    ]);
    let mut s = sim(&t);
    emit(&mut s, 0, Battle, inflict(Cryst));
    near(atk(&s, 0), 0.0);
    emit(&mut s, 0, Combo, inflict(Cryst));
    emit(&mut s, 0, Combo, vuln(AllSpell));
    at(&mut s, 5000);
    emit(&mut s, 1, Combo, inflict(Fire));
    near(atk(&s, 0), 0.12);
    near(atk(&s, 1), 0.075);
    near(atk(&s, 2), 0.03);
    at(&mut s, 20000);
    near(atk(&s, 0), 0.015);
    near(atk(&s, 1), 0.06);
}

#[test]
fn chivalric_virtues_accepts_noncombo_heals_only_from_the_wielder() {
    let t = team("wpn_funnel_0010");
    let mut s = sim(&t);
    emit(&mut s, 1, Combo, heal(Combo, HealTarget::Team));
    near(atk(&s, 1), 0.0);
    emit(&mut s, 0, Battle, heal(Battle, HealTarget::Controller));
    near(atk(&s, 1), 0.09);
    at(&mut s, 15000);
    near(atk(&s, 1), 0.0);
}

#[test]
fn long_heritage_separates_battle_infliction_and_spell_amp_to_another_ally() {
    let t = team("wpn_claym_0019");
    let mut s = sim(&t);
    emit(&mut s, 0, Combo, inflict(Fire));
    emit(&mut s, 0, Ultimate, amp(AllSpell, BuffTarget::SelfOnly));
    near(bonus(&s, 0, Attack, Cryst), 0.0);
    emit(&mut s, 0, Battle, inflict(Fire));
    near(bonus(&s, 0, Attack, Cryst), 0.06);
    emit(&mut s, 0, Ultimate, amp(AllSpell, BuffTarget::Slot(1)));
    near(bonus(&s, 1, Attack, Fire), 0.04);
    near(bonus(&s, 0, Attack, Cryst), 0.1);
}

#[test]
fn flickers_checks_pulse_amp_recipient_and_one_hundred_ms_icd() {
    let t = team("wpn_funnel_0017");
    let mut s = sim(&t);
    emit(&mut s, 1, Ultimate, amp(Exact(Pulse), BuffTarget::SelfOnly));
    emit(&mut s, 0, Ultimate, amp(AllSpell, BuffTarget::SelfOnly));
    near(bonus(&s, 0, Battle, Pulse), 0.0);
    for (ms, n) in [(0, 1), (99, 1), (100, 2), (200, 3), (300, 3)] {
        at(&mut s, ms);
        emit(
            &mut s,
            1,
            Ultimate,
            amp(Exact(Pulse), BuffTarget::AllAllies),
        );
        near(bonus(&s, 0, Battle, Pulse), 0.055 * f64::from(n));
    }
    at(&mut s, 30100);
    near(bonus(&s, 0, Battle, Pulse), 0.11);
}

#[test]
fn stanza_ultimate_excludes_allies_of_the_same_element() {
    let t = team_with(&[
        ("arcane", "wpn_funnel_0005"),
        ("gilberta", ""),
        ("akekuri", ""),
    ]);
    let mut s = sim(&t);
    begin(&mut s, 0, Combo);
    near(atk(&s, 2), 0.0);
    begin(&mut s, 0, Ultimate);
    near(atk(&s, 0), 0.0);
    near(atk(&s, 1), 0.0);
    near(atk(&s, 2), 0.08);
}

#[test]
fn edge_of_lightness_stacks_three_skill_recoveries_but_never_refunds() {
    let t = team("wpn_sword_0019");
    let mut s = sim(&t);
    emit(&mut s, 0, Combo, Fx::RefundCastSp { sp_milli: 1000 });
    near(bonus(&s, 1, Attack, Fire), 0.0);
    for ms in [0, 50, 100, 150] {
        at(&mut s, ms);
        emit(&mut s, 0, Battle, recover());
    }
    for e in [Pulse, Fire] {
        near(bonus(&s, 1, Battle, e), 0.09);
    }
    near(bonus(&s, 0, Attack, Natural), 0.0);
    at(&mut s, 20050);
    near(bonus(&s, 1, Battle, Pulse), 0.06);
}

#[test]
fn dessert_moment_grants_only_combo_heal_recipients_spell_damage_and_arts() {
    let t = team("wpn_sword_0023");
    let mut s = sim(&t);
    emit(&mut s, 0, Battle, heal(Battle, HealTarget::Slot(2)));
    near(arts(&s, 2), 0.0);
    emit(&mut s, 0, Combo, heal(Combo, HealTarget::Slot(2)));
    near(arts(&s, 2), 5.0);
    near(bonus(&s, 2, Battle, Fire), 0.035);
    near(arts(&s, 1), 0.0);
    near(bonus(&s, 2, Combo, Physical), 0.0);
}

#[test]
fn former_finery_needs_damage_during_shelter_and_heals_once_per_fifteen_seconds() {
    let t = team("wpn_claym_0006");
    let mut enemy = target();
    enemy.conditions.enemy_attacks = true;
    enemy.conditions.enemy_hit_damage = Some(500);
    let mut s = SimStepper::new(&t, &enemy, HotBurst, None, 1);
    s.advance_by_combat_ms(3000);
    near(s.world.health(1).missing_hp, 500.0);
    emit(
        &mut s,
        0,
        Battle,
        Fx::ApplyBuff(BuffRequest::new(
            "shelter",
            BuffTarget::Slot(1),
            BuffStat::Shelter,
            All,
            0.1,
            30000,
        )),
    );
    let restored = (84.0 + 0.7 * f64::from(t[0].panel.report.will_val))
        * (1.0 + t[0].panel.report.heal_output_bonus)
        * (1.0 + t[1].panel.report.heal_taken_bonus);
    s.advance_by_combat_ms(3000);
    near(s.world.health(1).missing_hp, 950.0 - restored);
    s.advance_by_combat_ms(12000);
    near(s.world.health(1).missing_hp, 2750.0 - restored);
    s.advance_by_combat_ms(3000);
    near(s.world.health(1).missing_hp, 3200.0 - 2.0 * restored);
}

#[test]
fn thunderberge_shield_uses_owner_hp_on_combo_heal_and_only_protects_controller() {
    let t = team("wpn_claym_0007");
    let mut s = SimStepper::new(&t, &target(), HotBurst, None, 1);
    emit(&mut s, 0, Battle, heal(Battle, HealTarget::Team));
    emit(&mut s, 2, Combo, heal(Combo, HealTarget::Team));
    near(s.world.health(1).shield, 0.0);
    let shield = f64::from(t[0].panel.report.hp) * 0.07 * 1.24;
    emit(&mut s, 0, Combo, heal(Combo, HealTarget::Slot(2)));
    near(s.world.health(0).shield, 0.0);
    near(s.world.health(2).shield, 0.0);
    near(s.world.health(1).shield, shield);
    assert_eq!(s.world.health(1).shield_until_ms, 15000);
    s.world.health_mut(1).shield = 0.0;
    for (ms, expected) in [(14999, 0.0), (15000, shield)] {
        at(&mut s, ms);
        emit(&mut s, 0, Combo, heal(Combo, HealTarget::Team));
        near(s.world.health(1).shield, expected);
    }
}

#[test]
fn heavy_burden_requires_successful_knockdown_or_weaken_and_reduces_damage_for_owner() {
    let mut t = team("wpn_claym_0015");
    t[0].panel.report.def = 100;
    for fx in [
        control(PhysicalControl::Knockdown),
        Fx::Weaken {
            rate: 0.1,
            duration_ms: 1000,
        },
    ] {
        let mut s = sim(&t);
        emit(&mut s, 0, Battle, control(PhysicalControl::Knockdown));
        emit(&mut s, 0, Battle, control(PhysicalControl::Launch));
        near(s.world.stat_bonus(0, BuffStat::DefensePct), 0.0);
        emit(&mut s, 0, Battle, fx);
        near(s.world.stat_bonus(1, BuffStat::DefensePct), 0.0);
        near(s.world.stat_bonus(0, BuffStat::DefensePct), 0.18);
        at(&mut s, 14999);
        s.world.target.conditions.enemy_hit_damage = Some(109);
        assert!(
            s.world
                .take_enemy_hit(&t, &mut crate::combat::operators::FactList::new())
        );
        near(s.world.health(0).missing_hp, 100.0);
        at(&mut s, 15000);
        near(s.world.stat_bonus(0, BuffStat::DefensePct), 0.0);
    }
}

#[test]
fn proselytize_heals_controller_once_per_fifteen_seconds_after_battle_healing() {
    let t = team("wpn_funnel_0012");
    let mut s = SimStepper::new(&t, &target(), HotBurst, None, 1);
    s.world.health_mut(1).missing_hp = 1000.0;
    emit(&mut s, 0, Combo, heal(Combo, HealTarget::Slot(2)));
    emit(&mut s, 2, Battle, heal(Battle, HealTarget::Slot(2)));
    near(s.world.health(1).missing_hp, 1000.0);
    let restored = (60.0 + 0.5 * f64::from(t[0].panel.report.will_val))
        * (1.0 + t[0].panel.report.heal_output_bonus)
        * (1.0 + t[1].panel.report.heal_taken_bonus);
    for (ms, count) in [(0, 1.0), (14999, 1.0), (15000, 2.0)] {
        at(&mut s, ms);
        emit(&mut s, 0, Battle, heal(Battle, HealTarget::Slot(2)));
        near(s.world.health(1).missing_hp, 1000.0 - restored * count);
    }
}
