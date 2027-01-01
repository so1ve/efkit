use endfield_combat_solver::api::{GearScope, SolveQuery};

#[path = "../common/presets.rs"]
pub mod presets;

pub const ARCHETYPE_IDS: [&str; 12] = [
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

pub fn query(id: &str) -> SolveQuery {
    let preset = match id {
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
    let mut q = presets::build_preset_query(presets::preset_by_id(preset), GearScope::KeepWeapons);
    let team = &mut q.teams[0];
    match id {
        "guard_counter_enemy_attacks" => team.target.conditions.enemy_attacks = true,
        "multi_target_spread" => team.target.target_count = 3,
        "full_auto_gear_consumables" => {
            team.gear_scope = GearScope::WeaponsAndEquips;
            team.auto_consumables = true;
        }
        _ => {}
    }
    q
}

#[test]
fn auto_rotations_are_playable_across_all_tiers() {
    use endfield_combat_solver::{self as combat, api::*};
    for id in ARCHETYPE_IDS {
        let resp = combat::solve_query(&query(id));
        assert!(resp.ok, "{id}: {:?}", resp.error);
        let tiers = presets::tiers_of(&resp);
        let mut previous = 0.0;
        for tier in [TierKey::Easy, TierKey::Standard, TierKey::Limit] {
            let report = tiers.iter().find(|t| t.tier == tier).unwrap();
            assert!(
                report.feasible && report.elapsed_dps >= previous,
                "{id} {tier:?}"
            );
            previous = report.elapsed_dps;
            for issue in &report.issues {
                assert!(
                    !matches!(issue.severity, AuditSeverity::Warn | AuditSeverity::Error),
                    "{id} {tier:?}: {issue:?}"
                );
            }
            for inst in &report.program {
                assert!(
                    !(inst.action == InstructionActionKind::Hold
                        && inst.hold_kind == Some(HoldKind::CustomDuration)),
                    "{id} {tier:?}: {inst:?}"
                );
                if inst.cue == CueConditionKind::AfterFinalStrike {
                    assert!(inst.is_derived_ult(), "{id} {tier:?}: {inst:?}");
                }
            }
        }
    }
}
