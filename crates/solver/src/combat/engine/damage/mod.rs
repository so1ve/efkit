mod breakdown;
mod hit_pipeline;
mod zones;

pub use self::hit_pipeline::{
    DamageKind, FixedTrueDamageOrder, deal_hit_damage, settle_fixed_true_damage,
};
pub use self::zones::{BuffOrigin, upsert_buff};

#[derive(Clone, Copy, Debug, Default)]
pub struct SlotDamageSensitivity {
    pub d_flat_atk: f64,
    pub d_atk_pct: f64,
    pub d_ability_scalar: f64,
    pub d_elem_dmg: [f64; 5],
    pub d_spell_dmg: f64,
    pub d_normal_dmg: f64,
    pub d_battle_dmg: f64,
    pub d_combo_dmg: f64,
    pub d_ult_dmg: f64,
    pub d_broken_dmg: f64,
    pub d_crit_rate: f64,
    pub d_crit_dmg: f64,
    pub d_arts_intensity: f64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::combat::api::{
        Elem, ElemResMap, ResolvedRole, RoleIntent, ScenarioMode, SlotLoadoutInput, TargetInput,
    };
    use crate::combat::build::domain::PreCompiledSquadTemplate;
    use crate::combat::build::panel::compute_squad_panels;
    use crate::combat::catalog::CATALOG;
    use crate::combat::engine::observers::{EventLogSink, SensitivitySink, SimSink, Source};
    use crate::combat::engine::world::WorldState;
    use crate::combat::equipment::suits::CompiledSuitPassive;
    use crate::combat::equipment::weapons::CompiledWeaponPassive;
    use crate::combat::operators::{HitOrder, HitSkillKind};

    #[test]
    fn test_broken_dmg_bonus_is_additive_in_dmg_bonus_zone() {
        let cat = &*CATALOG;
        let op = cat
            .resolve_operator(crate::combat::operators::OperatorId::ZhuangFangyi.as_char_id())
            .unwrap();
        let inputs = vec![SlotLoadoutInput {
            operator_id: op.id.clone(),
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
        }];
        let panels = compute_squad_panels(&inputs);
        let tmpl = PreCompiledSquadTemplate::build(&inputs, &panels);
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
            conditions: Default::default(),
        };
        let hit = HitOrder::new(Elem::Pulse, 1.0, HitSkillKind::Other, "test_hit", 0.0);
        let mut facts = crate::combat::operators::FactList::new();

        // Unstaggered: broken_dmg_bonus must have zero effect and zero sensitivity.
        let mut w_un = WorldState::new(&squad, &target, ScenarioMode::Sustained, 0);
        let mut sens_un = [SlotDamageSensitivity::default(); 4];
        let dmg_un = deal_hit_damage(
            &mut w_un,
            0,
            &squad,
            &hit,
            DamageKind::Direct,
            &mut facts,
            &mut SensitivitySink(&mut sens_un),
        );
        assert_eq!(sens_un[0].d_broken_dmg, 0.0);

        // Staggered: stagger_mult stays 1.3 and broken_dmg_bonus adds to dmg_bonus_mult (1.0 + 0.20 + 0.50).
        let mut w_st = WorldState::new(&squad, &target, ScenarioMode::Sustained, 0);
        w_st.target.stagger_until_ms = 10_000;
        let mut trace_st = EventLogSink::new(true);
        trace_st.replace_source(Source {
            program_index: Some(0),
            press_slot: Some(0),
        });
        let mut logged = w_st.clone();
        let mut sens_st = [SlotDamageSensitivity::default(); 4];
        let dmg_st = deal_hit_damage(
            &mut w_st,
            0,
            &squad,
            &hit,
            DamageKind::Direct,
            &mut facts,
            &mut SensitivitySink(&mut sens_st),
        );
        let expected_ratio = 1.3 * (1.0 + 0.20 + 0.50) / (1.0 + 0.20);
        assert!(
            (dmg_st / dmg_un - expected_ratio).abs() < 1e-6,
            "Expected additive broken_dmg_bonus ratio {expected_ratio:.6}, got {:.6}",
            dmg_st / dmg_un
        );
        assert!(sens_st[0].d_broken_dmg > 0.0);
        deal_hit_damage(
            &mut logged,
            0,
            &squad,
            &hit,
            DamageKind::Direct,
            &mut facts,
            &mut trace_st,
        );
        let bd = &trace_st.breakdowns[0];
        assert!((bd.stagger_mult - 1.3).abs() < 1e-9);
        assert!((bd.dmg_bonus_mult - 1.7).abs() < 1e-9);
    }
}
