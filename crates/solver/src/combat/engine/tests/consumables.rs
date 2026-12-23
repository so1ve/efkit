use super::*;
use crate::combat::build::panel::compute_single_slot_panel;

const STEW: &str = "item_dog_1_slimeml_1_1";
const HERBAL_DRINK: &str = "item_inkbiter_1_wgshoal_1_1";
const PUDDING: &str = "item_slimeml_1_agrange_1_moss_2_1";
const PEAR_TEA: &str = "item_inn_drink_5";

fn equipped_item(operator: &str, item_id: &str) -> SlotLoadoutInput {
    SlotLoadoutInput {
        tactical_item_id: Some(item_id.into()),
        ..input(operator)
    }
}

fn panel(loadout: &SlotLoadoutInput, potion: Option<&str>) -> OperatorPanelReport {
    let mut loadout = loadout.clone();
    loadout.prebattle_potion_id = potion.map(str::to_string);
    compute_single_slot_panel(&loadout, &[]).unwrap().report
}

fn simulate(
    team: &[SquadSlotStatic],
    scenario: ScenarioMode,
    horizon_ms: u64,
    program: &[ProgramInstruction],
) -> (SimulationResult, TraceSink) {
    let mut trace = TraceSink::with_program_len(program.len());
    let sim = execute_program_observed(
        team,
        &target(),
        scenario,
        Some(horizon_ms),
        0,
        program,
        &mut SimObservers::with_trace(&mut trace),
    );
    (sim, trace)
}

#[test]
fn potions_apply_raw_attack_damage_and_charge_stats() {
    let loadout = input("perlica");
    let base = panel(&loadout, None);

    let legacy = panel(&loadout, Some("item_agrange_1_erhound_1_sp_1_1"));
    near(legacy.permanent_atk_pct - base.permanent_atk_pct, 0.27);
    near(
        legacy.panel_atk - base.panel_atk,
        f64::from(base.base_atk_total) * 0.27 * (1.0 + base.ability_atk_scalar),
    );

    let soup = panel(&loadout, Some("item_corp3_animal_1"));
    near(soup.flat_atk - base.flat_atk, 180.0);
    near(soup.crit_rate - base.crit_rate, 0.114439);
    near(
        soup.panel_atk - base.panel_atk,
        180.0 * (1.0 + base.ability_atk_scalar),
    );

    let grape = panel(&loadout, Some("item_inn_drink_8"));
    near(
        grape.elem_dmg_bonus.physical - base.elem_dmg_bonus.physical,
        0.326077,
    );
    near(grape.elem_dmg_bonus.pulse, base.elem_dmg_bonus.pulse);

    let charge = panel(&loadout, Some("item_klcreatures_1_wgthorns_1_1"));
    near(charge.ult_charge_eff - base.ult_charge_eff, 0.489067);

    let arts = panel(&loadout, Some("item_bottled_insec2_2"));
    near(arts.all_dmg_bonus - base.all_dmg_bonus, 0.246531);
}

#[test]
fn pear_tea_raises_each_attribute_and_can_change_stance() {
    let mut loadout = SlotLoadoutInput {
        elite: 0,
        weapon_id: String::new(),
        ..input("arcane")
    };
    let base = panel(&loadout, None);
    let tea = panel(&loadout, Some(PEAR_TEA));
    assert_eq!(tea.str_val - base.str_val, 27);
    assert_eq!(tea.agi_val - base.agi_val, 27);
    assert_eq!(tea.wisd_val - base.wisd_val, 27);
    assert_eq!(tea.will_val - base.will_val, 27);
    assert_eq!(tea.main_stat_val - base.main_stat_val, 27);
    assert_eq!(tea.sub_stat_val - base.sub_stat_val, 27);
    assert!(tea.panel_atk > base.panel_atk);

    loadout.equip_ids[2] = "item_equip_t4_parts_wuling02_edc_01".into();
    loadout.equip_ids[3] = "item_equip_t4_suit_heal01_edc_01".into();
    assert_eq!(panel(&loadout, None).stance_id, StanceId::WisdDominant);
    assert_eq!(
        panel(&loadout, Some(PEAR_TEA)).stance_id,
        StanceId::WillDominant
    );
}

#[test]
fn potion_combo_cooldown_stacks_multiplicatively_and_defense_penalty_applies() {
    let mut loadout = input("perlica");
    let potion = Some("item_ethillu_1_wgslime_1_wgthorns_1_1");
    near(1.0 - panel(&loadout, potion).combo_cd_reduction, 0.742094);

    loadout.equip_ids = [
        "item_equip_t4_suit_combo_cd01_body_01".into(),
        "item_equip_t4_suit_combo_cd01_hand_01".into(),
        "item_equip_t4_suit_combo_cd01_edc_01".into(),
        String::new(),
    ];
    let base = panel(&loadout, None);
    near(base.combo_cd_reduction, 0.15);
    near(
        1.0 - panel(&loadout, potion).combo_cd_reduction,
        0.85 * 0.742094,
    );

    let bamboo = panel(&loadout, Some("item_jzmonk_1_hsmob_1_1"));
    assert_eq!(
        bamboo.def,
        (f64::from(base.def) * (1.0 - 0.049298)).round() as i32
    );
    near(bamboo.crit_rate - base.crit_rate, 0.254706);
}

#[test]
fn stew_triggers_on_combat_clock_and_restores_flat_energy_until_threshold() {
    let mut team = compile(&[equipped_item("perlica", STEW)]);
    team[0].panel.report.ult_charge_eff = 3.0;
    let cost = team[0].panel.ult_cost_milli;
    let (sim, trace) = simulate(&team, Sustained, 20_000, &[]);
    let timings: Vec<_> = trace
        .tactical_item_events
        .iter()
        .map(|event| {
            (
                event.trigger_combat_ms,
                event.land_combat_ms,
                event.charge_index,
            )
        })
        .collect();
    assert_eq!(timings, [(0, 2000, 1), (5000, 7000, 2), (10000, 12000, 3)]);
    let slot = &sim.world.active_slots()[0];
    assert_eq!(slot.stats.tactical_item_uses, 3);
    assert_eq!(sim.world.tactical_items().unwrap()[0].charges_left, 1);
    assert_eq!(slot.energy_milli, cost * 3 / 5);
    assert_eq!(slot.spend_acc.tactical_item_milli, slot.energy_milli);
    assert_eq!(slot.spend_acc.flat_milli, slot.energy_milli);

    team[0].panel.report.ult_charge_eff = 8.0 / 6.5;
    let (sim, trace) = simulate(&team, Sustained, 11_000, &[press(0, Battle)]);
    assert_eq!(trace.tactical_item_events.len(), 2);
    assert_eq!(sim.world.active_slots()[0].stats.tactical_item_uses, 2);
    assert_eq!(sim.world.active_slots()[0].energy_milli, cost / 2);
}

#[test]
fn stew_restores_one_charge_sixty_seconds_after_the_fourth_use() {
    let mut team = compile(&[equipped_item("perlica", STEW)]);
    team[0].panel.report.ult_charge_eff = 5.0;
    let (sim, trace) = simulate(
        &team,
        Sustained,
        79_000,
        &[wait(12_000), press(0, Battle), press(0, Ultimate)],
    );
    assert_eq!(sim.executed_mask, [true, true, true]);
    let lands: Vec<_> = trace
        .tactical_item_events
        .iter()
        .map(|event| event.land_combat_ms)
        .collect();
    assert_eq!(lands, [2_000, 7_000, 12_000, 17_000, 79_000]);
    assert_eq!(sim.world.tactical_items().unwrap()[0].charges_left, 0);
}

#[test]
fn herbal_drink_restores_forty_percent_and_has_three_charges() {
    let team = compile(&[equipped_item("perlica", HERBAL_DRINK)]);
    let (sim, trace) = simulate(&team, Sustained, 2_000, &[]);
    let event = &trace.tactical_item_events[0];
    near(event.energy_ratio, 0.4);
    assert_eq!(event.charges_max, 3);
    let slot = &sim.world.active_slots()[0];
    assert_eq!(sim.world.tactical_items().unwrap()[0].charges_left, 2);
    assert_eq!(slot.energy_milli, slot.ult_cost_milli * 2 / 5);
}

#[test]
fn pudding_skips_ineligible_allies_and_recovers_one_charge_after_depletion() {
    let team = compile(&[
        equipped_item("perlica", PUDDING),
        input("akekuri"),
        equipped_item("last_rite", STEW),
    ]);
    let (sim, trace) = simulate(&team, Sustained, 79_000, &[]);
    let lands: Vec<_> = trace
        .tactical_item_events
        .iter()
        .map(|ev| ev.land_combat_ms)
        .collect();
    assert_eq!(lands, [2_000, 7_000, 12_000, 17_000, 79_000]);
    assert!(
        trace
            .tactical_item_events
            .iter()
            .all(|ev| ev.slot == 0 && ev.is_team)
    );
    let [owner, ally, ineligible] = sim.world.active_slots() else {
        panic!("expected three active slots");
    };
    assert_eq!(owner.stats.tactical_item_uses, 5);
    let runtime = &sim.world.tactical_items().unwrap()[0];
    assert_eq!(runtime.charges_left, 0);
    assert_eq!(runtime.recover_at_ms, 139_000);
    assert_eq!(owner.energy_milli, owner.ult_cost_milli * 2 / 5);
    assert_eq!(ally.energy_milli, ally.ult_cost_milli * 2 / 5);
    assert_eq!(ally.stats.tactical_item_uses, 0);
    assert_eq!(ineligible.spend_acc.tactical_item_milli, 0);
    assert_eq!(ineligible.stats.tactical_item_uses, 0);
}

#[test]
fn hot_start_item_triggers_on_spend_and_lands_after_the_cinematic() {
    let team = compile(&[equipped_item("perlica", STEW)]);
    let (sim, trace) = simulate(&team, HotBurst, 3_300, &[wait(1234), press(0, Ultimate)]);
    assert_eq!(sim.executed_mask, [true, true]);
    assert_eq!(trace.tactical_item_events.len(), 1);
    let event = &trace.tactical_item_events[0];
    assert_eq!(event.trigger_combat_ms, 1234);
    assert_eq!(event.trigger_elapsed_ms, 1234);
    assert_eq!(event.land_combat_ms, 3234);
    assert_eq!(
        event.land_elapsed_ms,
        3234 + u64::from(trace.cue_records[1].cinematic_ms)
    );
    assert!(
        trace
            .hud_keyframes
            .iter()
            .any(|frame| frame.elapsed_ms == event.land_elapsed_ms)
    );
}

#[test]
fn ultimate_energy_lock_defers_use_without_consuming_a_charge() {
    let team = compile(&[equipped_item("yvonne", STEW)]);
    let (sim, trace) = simulate(&team, HotBurst, 40_000, &[press(0, Ultimate)]);
    assert_eq!(sim.executed_mask, [true]);
    let slot = &sim.world.active_slots()[0];
    assert!(slot.energy_lock_until_ms > 2_000);
    let first = &trace.tactical_item_events[0];
    assert_eq!(first.trigger_combat_ms, slot.energy_lock_until_ms);
    assert_eq!(first.land_combat_ms, slot.energy_lock_until_ms + 2_000);
    assert_eq!(first.charge_index, 1);
}

#[test]
fn sustained_replay_reports_when_the_limiting_ult_depends_on_tactical_charges() {
    let mut loadout = equipped_item("perlica", HERBAL_DRINK);
    loadout.weapon_id.clear();
    let mut request = CombatReplayRequest {
        tier: None,
        resolved_roles: None,
        squad: vec![loadout],
        target: target(),
        scenario: Sustained,
        timed_seconds: 0.0,
        main_control_operator_id: String::new(),
        program: vec![
            wait(7_000),
            press(0, Battle),
            press(0, Battle),
            press(0, Battle),
            press(0, Ultimate),
        ],
        benchmark_program: None,
    };
    let response = crate::combat::replay(&request);
    let report = response.report.unwrap();
    assert!(report.feasible, "{:?}", report.infeasible_reason);
    let charge = &report.charge_by_slot[0];
    assert_eq!(charge.ult_casts, 1);
    assert_eq!(charge.tactical_item_uses, 3);
    near(charge.tactical_item_energy, 64.0);
    assert_eq!(response.tactical_item_events.len(), 3);
    assert_eq!(report.tactical_item_events.len(), 3);
    let issue = report
        .issues
        .iter()
        .find(|issue| issue.code == AuditIssueCode::TacticalItemFiniteCharges)
        .unwrap();
    assert_eq!(issue.severity, AuditSeverity::Info);
    assert_eq!(issue.value_a, Some(3.0));
    near(issue.value_b.unwrap(), 80.0 / 19.5 * 100.0);

    request.squad[0].tactical_item_id = None;
    let report = crate::combat::replay(&request).report.unwrap();
    assert!(!report.feasible);
    assert!(report.tactical_item_events.is_empty());
    assert!(
        !report
            .issues
            .iter()
            .any(|issue| issue.code == AuditIssueCode::TacticalItemFiniteCharges)
    );
}
