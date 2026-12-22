mod breakdown;
mod hit_pipeline;
mod zones;

pub use self::hit_pipeline::{deal_hit_damage, settle_fixed_true_damage};
pub use self::zones::upsert_buff;
pub(crate) use self::zones::upsert_buff_no_trace;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::combat::api::{
        Elem, ElemResMap, ResolvedRole, RoleIntent, ScenarioMode, SlotLoadoutInput, TargetInput,
    };
    use crate::combat::build::panel::compute_squad_panels;
    use crate::combat::catalog::global_catalog;
    use crate::combat::engine::world::{PreCompiledSquadTemplate, WorldState};
    use crate::combat::equipment::suits::CompiledSuitPassive;
    use crate::combat::equipment::weapons::CompiledWeaponPassive;
    use crate::combat::operators::{HitOrder, HitSkillKind};

    #[test]
    fn test_broken_dmg_bonus_is_additive_in_dmg_bonus_zone() {
        let cat = global_catalog();
        let op = cat.operator_by_name("庄方宜").unwrap();
        let inputs = vec![SlotLoadoutInput {
            operator_id: op.id.clone(),
            operator_name: op.name.clone(),
            level: 90,
            elite: 4,
            potential: 0,
            skill_levels: [12, 12, 12, 12],
            weapon_id: op.default_weapon_id.clone(),
            weapon_level: 90,
            weapon_ranks: [1, 1, 1],
            equip_ids: [String::new(), String::new(), String::new(), String::new()],
            equip_forge: 0,
            role_intent: RoleIntent::Auto,
            weapon_locked: false,
            equip_locked: [false; 4],
            locked_suit_id: None,
            extra_atk_pct: 0.0,
            extra_elem_dmg: 0.0,
            extra_crit_rate: 0.0,
            extra_crit_dmg: 0.0,
            extra_ult_charge: 0.0,
            extra_arts_intensity: 0.0,
        }];
        let panels = compute_squad_panels(cat, &inputs);
        let tmpl = PreCompiledSquadTemplate::build(cat, &inputs, &panels);
        let mut squad = tmpl.instantiate_with_roles(
            &panels,
            &[
                ResolvedRole::PrimaryCore,
                ResolvedRole::SubCore,
                ResolvedRole::PureSupport,
                ResolvedRole::PureSupport,
            ],
        );
        // Zero out all other dmg bonuses and test pure additive behavior of broken_dmg_bonus.
        let r = &mut squad[0].panel.report;
        r.all_dmg_bonus = 0.20;
        r.all_skill_dmg_bonus = 0.0;
        r.normal_attack_dmg_bonus = 0.0;
        r.battle_skill_dmg_bonus = 0.0;
        r.combo_skill_dmg_bonus = 0.0;
        r.ult_skill_dmg_bonus = 0.0;
        r.spell_dmg_bonus = 0.0;
        r.elem_dmg_bonus = Default::default();
        r.broken_dmg_bonus = 0.50;
        squad[0].panel.suit_passive = CompiledSuitPassive::default();
        squad[0].panel.weapon_passive = CompiledWeaponPassive::default();

        let target = TargetInput {
            enemy_id: "dummy_test".to_string(),
            level: 90,
            def: 0.0,
            poise: 300.0,
            res: ElemResMap::default(),
            target_count: 1,
        };
        let hit = HitOrder::new(Elem::Pulse, 1.0, HitSkillKind::Other, "test_hit", 0.0);
        let mut facts = Vec::new();

        // Unstaggered: broken_dmg_bonus must have zero effect and zero sensitivity.
        let mut w_un = WorldState::new(&squad, &target, ScenarioMode::Sustained, 0, false, 0);
        let dmg_un = deal_hit_damage(&mut w_un, 0, &squad, &hit, false, &mut facts);
        assert_eq!(w_un.slots[0].stats.sensitivity.d_broken_dmg, 0.0);

        // Staggered: stagger_mult stays 1.3 and broken_dmg_bonus adds to dmg_bonus_mult (1.0 + 0.20 + 0.50).
        let mut w_st = WorldState::new(&squad, &target, ScenarioMode::Sustained, 0, true, 1);
        w_st.target.stagger_until_ms = 10_000;
        w_st.trace.active_program_index = Some(0);
        w_st.trace.active_press_slot = Some(0);
        let dmg_st = deal_hit_damage(&mut w_st, 0, &squad, &hit, false, &mut facts);
        let expected_ratio = 1.3 * (1.0 + 0.20 + 0.50) / (1.0 + 0.20);
        assert!(
            (dmg_st / dmg_un - expected_ratio).abs() < 1e-6,
            "Expected additive broken_dmg_bonus ratio {expected_ratio:.6}, got {:.6}",
            dmg_st / dmg_un
        );
        assert!(w_st.slots[0].stats.sensitivity.d_broken_dmg > 0.0);
        let bd = w_st.trace.step_buckets[0]
            .primary_breakdown
            .as_ref()
            .unwrap();
        assert!((bd.stagger_mult - 1.3).abs() < 1e-9);
        assert!((bd.dmg_bonus_mult - 1.7).abs() < 1e-9);
    }
}
