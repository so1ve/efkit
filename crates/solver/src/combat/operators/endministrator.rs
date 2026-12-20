use crate::combat::api::{Elem, HudBadgeSpec, InstructionActionKind, ResolvedRole};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    AttackChainSpec, BuffKind, BuffRequest, CombatFact, ComboTriggerRule, CompileView,
    CompiledSkillLabels, ContractList, DefaultRoleClass, ElemFilter, EnergySourceTag, HitOrder,
    HitSkillKind, LocalMoveBuilder, LocalMoveSpec, OperatorId, OperatorKit, PhysAnomalyKind,
    ScopedEffectEmitter, StartView, TacticalContract, TeamStaticView, WorldEffect, WorldView,
    standard_attack_chain,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    pub crystal_active: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleCrush,
    ComboCrystal,
    UltBombard,
}

#[derive(Clone)]
pub struct Kit {
    skills: CompiledSkillLabels,
    crystal_shatter_label: &'static str,
    attack_chain: AttackChainSpec,
    battle_mult: f64,
    combo_cd_ms: u64,
    combo_mult: f64,
    combo_ally_break_mult: f64,
    combo_usp: f64,
    crystal_break_atk: f64,
    ult_cd_ms: u64,
    ult_mult: f64,
    ult_crystal_bonus_mult: f64,
    potential: u8,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Endministrator;
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView<'_>) -> Self {
        let (atk_m, atk_p, atk_atb, segs, _, _) =
            view.op.standard_attack_compile(view.skill_levels[0]);
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let atk_up = view
            .op
            .talent_bb(0, view.elite)
            .and_then(|t| t.get("atk_up"))
            .copied()
            .unwrap_or(0.30);

        Self {
            skills: view.skill_labels(),
            crystal_shatter_label: view.combo_sub("源石结晶"),
            attack_chain: standard_attack_chain(
                view.op.weapon_type,
                segs,
                atk_m,
                atk_p,
                atk_atb,
                Elem::Physical,
            ),
            battle_mult: bb_val(&bbb, "atk_scale", 3.5),
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_mult: bb_val(&cbb, "atk_scale", 1.0),
            combo_ally_break_mult: bb_val(&cbb, "atk_scale_trigger", 4.0),
            combo_usp: bb_val(&cbb, "usp", 10.0),
            crystal_break_atk: atk_up,
            ult_cd_ms: view.ult_cd_ms(),
            ult_mult: bb_val(&ubb, "atk_scale", 8.0),
            ult_crystal_bonus_mult: bb_val(&ubb, "originum_ult_break_scale", 6.0),
            potential: view.potential,
        }
    }

    fn default_role_class(&self, _view: TeamStaticView<'_>) -> DefaultRoleClass {
        DefaultRoleClass::PrimaryCore
    }

    fn attack_chain_spec(&self, _state: &Self::State, _view: WorldView<'_>) -> AttackChainSpec {
        self.attack_chain
    }

    fn initial_state(&self, _start: StartView) -> Self::State {
        State::default()
    }

    fn describe_moves(
        &self,
        _state: &Self::State,
        view: WorldView<'_>,
        out: &mut LocalMoveBuilder<'_, Self::Cue>,
    ) {
        let mut battle = LocalMoveSpec::battle(
            "battle",
            self.skills.battle,
            100_000,
            300,
            840,
            Cue::BattleCrush,
            view.sp_block_reason(100_000),
        );
        battle.consumes_team_reaction_for_self = true;
        battle.cue_hint = if view.target_has_originium_crystal {
            "碎结晶猛击"
        } else {
            "猛击消破防"
        };
        out.push(battle);

        let combo_block = if view.my_combo_cd_remain_ms > 0 {
            Some("锁闭序列尚在冷却中")
        } else if view.active_combo_prompt.is_none() {
            Some("需队友施放连携技后触发锁闭序列")
        } else {
            None
        };
        let mut combo = LocalMoveSpec::combo(
            "combo",
            self.skills.combo,
            self.combo_cd_ms,
            true,
            260,
            700,
            Cue::ComboCrystal,
            combo_block,
        );
        combo.cue_hint = "连携后结晶";
        out.push(combo);

        let mut ult = LocalMoveSpec::ultimate(
            "ult",
            self.skills.ultimate,
            self.ult_cd_ms,
            1350,
            900,
            [(340, Cue::UltBombard)],
            view.ult_block_reason(),
        );
        ult.cue_hint = "碎结晶核爆";
        out.push(ult);
    }

    fn resolve_cue(
        &self,
        state: &mut Self::State,
        cue: Self::Cue,
        view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    ) {
        match cue {
            Cue::BattleCrush => {
                let mut mult = self.battle_mult;
                if view.target_has_originium_crystal {
                    state.crystal_active = false;
                    fx.emit(WorldEffect::SetTargetOriginiumCrystal { active: false });
                    self.emit_crystal_break_atk(fx);
                    mult += 4.0;
                    if self.potential >= 1 {
                        fx.emit(WorldEffect::RefundCastSp { sp_milli: 50_000 });
                    }
                }
                fx.emit(WorldEffect::ApplyPhysAnomaly {
                    kind: PhysAnomalyKind::Crush,
                    applied_cc: false,
                    from_battle: true,
                    crush_mult_scale: 1.0,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Physical,
                    mult,
                    HitSkillKind::Battle,
                    self.skills.battle,
                    10.0,
                )));
            }
            Cue::ComboCrystal => {
                state.crystal_active = true;
                fx.emit(WorldEffect::SetTargetOriginiumCrystal { active: true });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Physical,
                    self.combo_mult,
                    HitSkillKind::Combo,
                    self.skills.combo,
                    10.0,
                )));
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: (self.combo_usp * 1000.0).round() as i64,
                    flat: false,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::UltBombard => {
                let mut mult = self.ult_mult;
                if view.target_has_originium_crystal {
                    state.crystal_active = false;
                    fx.emit(WorldEffect::SetTargetOriginiumCrystal { active: false });
                    self.emit_crystal_break_atk(fx);
                    mult += self.ult_crystal_bonus_mult;
                    if self.potential >= 3 {
                        fx.emit(WorldEffect::GrantSelfEnergy {
                            amount_milli: 15_000,
                            flat: true,
                            source: EnergySourceTag::TalentFlat,
                        });
                    }
                }
                let mut hit = HitOrder::new(
                    Elem::Physical,
                    mult,
                    HitSkillKind::Ultimate,
                    self.skills.ultimate,
                    25.0,
                );
                hit.is_anchor_payoff = true;
                fx.emit(WorldEffect::DealHit(hit));
            }
        }
    }

    fn on_fact(
        &self,
        state: &mut Self::State,
        fact: &CombatFact,
        view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    ) {
        match *fact {
            CombatFact::AllyComboExecuted { source_slot } if source_slot != view.my_slot => {
                fx.emit(WorldEffect::OpenComboOpportunity {
                    reason: "队友连携触发锁闭序列",
                    dur_combat_ms: 4000,
                    consumed_stacks: 1,
                    elem: None,
                });
            }
            CombatFact::OriginiumCrystalShattered { breaker_slot } => {
                state.crystal_active = false;
                self.emit_crystal_break_atk(fx);
                if breaker_slot != view.my_slot {
                    fx.emit(WorldEffect::DealHit(HitOrder::new(
                        Elem::Physical,
                        self.combo_ally_break_mult,
                        HitSkillKind::Combo,
                        self.crystal_shatter_label,
                        0.0,
                    )));
                }
            }
            _ => {}
        }
    }

    fn hud_badges(
        &self,
        _state: &Self::State,
        view: WorldView<'_>,
        out: &mut Vec<HudBadgeSpec>,
    ) {
        if view.target_has_originium_crystal {
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                operator_name: Self::OP.zh_name().to_string(),
                element: Elem::Physical,
                label: "结晶".to_string(),
                value_text: "+20%易伤".to_string(),
                icon_slot: "combo".to_string(),
                stacks: Some(1),
                max_stacks: Some(1),
                remain_sec: None,
                total_sec: None,
            });
        }
    }

    fn declare_contracts(
        &self,
        role: ResolvedRole,
        _view: TeamStaticView<'_>,
        out: &mut ContractList,
    ) {
        out.push(TacticalContract::ComboTrigger {
            rule: ComboTriggerRule::OnAllyCombo,
        });
        out.push(TacticalContract::ProvidesTimedBuff {
            action: InstructionActionKind::Combo,
            form_id: "combo",
            elem_filter: ElemFilter::Exact(Elem::Physical),
            dur_combat_ms: 15_000,
            is_damage_pool: false,
            value_weight: 200,
        });
        if role != ResolvedRole::PureSupport {
            out.push(TacticalContract::ConsumesPhysBreak {
                action: InstructionActionKind::Battle,
                form_id: "battle",
                min_stacks: 2,
                kind: PhysAnomalyKind::Crush,
            });
            out.push(TacticalContract::PayoffAnchor {
                action: InstructionActionKind::Ultimate,
                form_id: "ult",
                elem: Elem::Physical,
                first_hit_combat_ms: 340,
                last_hit_combat_ms: 340,
                is_takeover_window_ms: None,
                requires_inflict_consume: None,
                requires_anomaly_on_target: None,
                requires_break_stacks: 0,
                prefers_damage_pool: false,
                priority: 940,
            });
        }
    }
}

impl Kit {
    fn emit_crystal_break_atk(&self, fx: &mut ScopedEffectEmitter<'_, Cue>) {
        fx.emit(WorldEffect::ApplyBuff(BuffRequest {
            key: "endministrator_crystal_atk",
            label: "本质瓦解攻刃",
            kind: BuffKind::SelfAtk,
            elem_filter: ElemFilter::All,
            value: self.crystal_break_atk,
            dur_combat_ms: 15_000,
            triggers_changxi: false,
            triggers_spell_vuln_wpn: false,
            triggers_phys_vuln_wpn_from_battle: None,
        }));
        if self.potential >= 2 {
            fx.emit(WorldEffect::ApplyBuff(BuffRequest {
                key: "endministrator_p2_others_atk",
                label: "权能映射队友攻刃",
                kind: BuffKind::TeamOthersAtk,
                elem_filter: ElemFilter::All,
                value: self.crystal_break_atk * 0.5,
                dur_combat_ms: 15_000,
                triggers_changxi: false,
                triggers_spell_vuln_wpn: false,
                triggers_phys_vuln_wpn_from_battle: None,
            }));
        }
    }
}
