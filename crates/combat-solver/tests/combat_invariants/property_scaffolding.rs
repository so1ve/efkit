use endfield_combat_solver::{self as combat, api::*};
use proptest::prelude::*;
use proptest::sample::{Index, select};
use proptest::test_runner::FileFailurePersistence;

use super::archetypes::{
    ARCHETYPE_IDS,
    presets::{query_slots, query_slots_mut, tiers_of},
    query,
};
use super::checked_dps;

fn replay_request(q: &SolveQuery, tier: &TierSolutionReport) -> CombatReplayRequest {
    let team = &q.teams[0];
    let mut squad = query_slots(q).to_vec();
    for choice in &tier.squad_loadout {
        let slot = &mut squad[choice.slot as usize];
        slot.weapon_id.clone_from(&choice.weapon_id);
        slot.equip_ids.clone_from(&choice.equip_ids);
        slot.tactical_item_id.clone_from(&choice.tactical_item_id);
        slot.prebattle_potion_id
            .clone_from(&choice.prebattle_potion_id);
    }
    CombatReplayRequest {
        tier: Some(tier.tier),
        squad,
        target: team.target.clone(),
        scenario: team.scenario,
        timed_seconds: team.timed_seconds,
        main_control_operator_id: tier.main_control_operator_id.clone(),
        pinned_combo_priority: None,
        program: tier.program.clone(),
        benchmark_program: None,
    }
}

fn replay(req: &CombatReplayRequest) -> TierSolutionReport {
    let resp = combat::replay(req);
    assert!(resp.ok, "{:?}", resp.error);
    let report = resp.report.unwrap();
    assert_eq!(report.cues.len(), req.program.len());
    assert!(report.cues.iter().all(|c| c.blocked_reason.is_none()));
    report
}

fn assert_same_replay(a: &TierSolutionReport, b: &TierSolutionReport) {
    assert_eq!(a.total_damage.to_bits(), b.total_damage.to_bits());
    assert_eq!(a.elapsed_dps.to_bits(), b.elapsed_dps.to_bits());
    assert_eq!(a.elapsed_ms, b.elapsed_ms);
    assert_eq!(a.combat_ms, b.combat_ms);
    assert_eq!(a.button_press_count, b.button_press_count);
    assert_eq!(a.cues.len(), b.cues.len());
}

fn property_config() -> ProptestConfig {
    ProptestConfig {
        cases: 4,
        ..ProptestConfig::with_failure_persistence(FileFailurePersistence::WithSource(
            "proptest-regressions",
        ))
    }
}

proptest! {
    #![proptest_config(property_config())]

    #[test]
    fn prop_replay_deterministic_invariance(id in select(&ARCHETYPE_IDS), cut in any::<Index>()) {
        let q = query(id);
        let resp = combat::solve_query(&q);
        checked_dps(id, &resp);
        for tier in tiers_of(&resp) {
            let mut input = replay_request(&q, tier);
            assert_same_replay(&replay(&input), tier);

            input.program.truncate(cut.index(input.program.len() + 1));
            let first = replay(&input);
            let second = replay(&input);
            assert_same_replay(&first, &second);
        }
    }

    #[test]
    fn prop_tier_and_gear_scope_monotonicity(id in select(&ARCHETYPE_IDS)) {
        let mut q = query(id);
        let mut solve = |scope, auto| {
            q.teams[0].gear_scope = scope;
            q.teams[0].auto_consumables = auto;
            let dps = checked_dps(id, &combat::solve_query(&q));
            assert!(dps[2] >= dps[1] && dps[1] >= dps[0],"{id} {scope:?} auto={auto}: {dps:?}");
            dps
        };
        let locked = solve(GearScope::LockedOnly, false);
        let keep = solve(GearScope::KeepWeapons, false);
        let open = solve(GearScope::WeaponsAndEquips, false);
        let assisted = solve(GearScope::WeaponsAndEquips, true);
        for i in 0..3 {
            prop_assert!(keep[i] >= locked[i], "{id}: {keep:?} below locked {locked:?}");
            prop_assert!(open[i] >= keep[i], "{id}: {open:?} below keep {keep:?}");
            prop_assert!(assisted[i] >= open[i], "{id}: {assisted:?} below open {open:?}");
        }
    }
}

#[test]
fn auto_consumables_preserves_unlocked_incumbent() {
    let id = "mifu_skill_chain";
    let mut q = query(id);
    {
        let slots = query_slots_mut(&mut q);
        slots[0].tactical_item_id = Some("item_inkbiter_1_wgshoal_1_1".into());
        slots[0].prebattle_potion_id = Some("item_inn_drink_10".into());
        assert!(!slots[0].tactical_item_locked && !slots[0].prebattle_potion_locked);
    }
    let base = checked_dps(id, &combat::solve_query(&q));
    q.teams[0].auto_consumables = true;
    let assisted = checked_dps(id, &combat::solve_query(&q));
    for i in 0..3 {
        assert!(assisted[i] >= base[i], "{assisted:?} below {base:?}");
    }
}
