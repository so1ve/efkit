use crate::combat::api::{Elem, InstructionActionKind, ResolvedRole};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    ArtsAnomalyKind, AttackChainSpec, CombatFact, ComboTriggerRule, CompileView,
    CompiledSkillLabels, ContractList, DefaultRoleClass, ElemFilter, EnergySourceTag, HitOrder,
    HitSkillKind, LocalMoveBuilder, LocalMoveSpec, OperatorId, OperatorKit, ScopedEffectEmitter, StartView,
    TacticalContract, TeamStaticView, WorldEffect, WorldView, standard_attack_chain,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleHookFreeze,
    ComboReel,
    UltTidalCast,
}

#[derive(Clone)]
pub struct Kit {
    skills: CompiledSkillLabels,
    attack_chain: AttackChainSpec,
    battle_mult: f64,
    layer_atbs: [f64; 4],
    self_freeze_usp: f64,
    ally_freeze_usp: f64,
    combo_cd_ms: u64,
    combo_mult: f64,
    combo_guaranteed_atb: f64,
    combo_usp: f64,
    ult_cd_ms: u64,
    ult_mult: f64,
    ult_atb: f64,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Alesh;
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView<'_>) -> Self {
        let (atk_m, atk_p, atk_atb, segs, _, _) =
            view.op.standard_attack_compile(view.skill_levels[0]);
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let p1_sp = if view.potential >= 1 { 10.0 } else { 0.0 };
        let ally_u = view
            .op
            .talent_bb(0, view.elite)
            .and_then(|t| t.get("usp"))
            .copied()
            .unwrap_or(0.0);
        let self_u = view
            .op
            .talent_bb(0, view.elite)
            .and_then(|t| t.get("usp_self"))
            .copied()
            .unwrap_or(0.0);

        Self {
            skills: view.skill_labels(),
            attack_chain: standard_attack_chain(
                view.op.weapon_type,
                segs,
                atk_m,
                atk_p,
                atk_atb,
                Elem::Physical,
            ),
            battle_mult: bb_val(&bbb, "atk_scale", 4.5),
            layer_atbs: [
                bb_val(&bbb, "atb_1", 15.0) + p1_sp,
                bb_val(&bbb, "atb_2", 25.0) + p1_sp,
                bb_val(&bbb, "atb_3", 35.0) + p1_sp,
                bb_val(&bbb, "atb_4", 45.0) + p1_sp,
            ],
            self_freeze_usp: ally_u + self_u,
            ally_freeze_usp: ally_u,
            combo_cd_ms: view.combo_base_cd_ms(),
            // Separates guaranteed SP from random rewards per engineering design rules!
            combo_mult: bb_val(&cbb, "atk_scale_display", 3.0),
            combo_guaranteed_atb: bb_val(&cbb, "atb", 15.0),
            combo_usp: bb_val(&cbb, "usp_normal", 10.0),
            ult_cd_ms: view.ult_cd_ms(),
            ult_mult: bb_val(&ubb, "atk_scale", 9.8),
            ult_atb: bb_val(&ubb, "atb", 25.0),
        }
    }

    fn default_role_class(&self, _view: TeamStaticView<'_>) -> DefaultRoleClass {
        DefaultRoleClass::PureSupport
    }

    fn attack_chain_spec(&self, _state: &Self::State, _view: WorldView<'_>) -> AttackChainSpec {
        self.attack_chain
    }

    fn initial_state(&self, _start: StartView) -> Self::State {
        State
    }

    fn describe_moves(
        &self,
        _state: &Self::State,
        view: WorldView<'_>,
        out: &mut LocalMoveBuilder<'_, Self::Cue>,
    ) {
        let has_cryst =
            view.target_inflict_elem == Some(Elem::Cryst) && view.target_inflict_stacks > 0;
        let mut battle = LocalMoveSpec::battle(
            "battle",
            self.skills.battle,
            100_000,
            280,
            820,
            Cue::BattleHookFreeze,
            view.sp_block_reason(100_000),
        );
        battle.consumes_team_reaction_for_self = has_cryst;
        battle.cue_hint = if has_cryst {
            "消冰冻结回技"
        } else {
            "物理挥钩"
        };
        out.push(battle);

        let combo_block = if view.my_combo_cd_remain_ms > 0 {
            Some("凿孔底钓术尚在冷却中")
        } else if view.active_combo_prompt.is_none() {
            Some("需消耗附着、异常或源石结晶触发凿孔底钓术")
        } else {
            None
        };
        let mut combo = LocalMoveSpec::combo(
            "combo",
            self.skills.combo,
            self.combo_cd_ms,
            true,
            240,
            660,
            Cue::ComboReel,
            combo_block,
        );
        combo.cue_hint = "消耗触发回技";
        out.push(combo);

        let mut ult = LocalMoveSpec::ultimate(
            "ult",
            self.skills.ultimate,
            self.ult_cd_ms,
            1250,
            840,
            [(300, Cue::UltTidalCast)],
            view.ult_block_reason(),
        );
        ult.cue_hint = "挂冰回技力";
        out.push(ult);
    }

    fn resolve_cue(
        &self,
        _state: &mut Self::State,
        cue: Self::Cue,
        view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    ) {
        match cue {
            Cue::BattleHookFreeze => {
                if view.target_inflict_elem == Some(Elem::Cryst) && view.target_inflict_stacks > 0 {
                    let idx = (view.target_inflict_stacks.clamp(1, 4) - 1) as usize;
                    fx.emit(WorldEffect::ConsumeArtsInfliction {
                        filter: Some(Elem::Cryst),
                        emit_consume_fact: true,
                    });
                    fx.emit(WorldEffect::RecoverSkillSp {
                        sp_milli: (self.layer_atbs[idx] * 1000.0).round() as i64,
                    });
                    if self.self_freeze_usp > 0.0 {
                        fx.emit(WorldEffect::GrantSelfEnergy {
                            amount_milli: (self.self_freeze_usp * 1000.0).round() as i64,
                            flat: false,
                            source: EnergySourceTag::Battle,
                        });
                    }
                    fx.emit(WorldEffect::TriggerForcedArtsAnomaly {
                        kind: ArtsAnomalyKind::Frozen,
                        dur_ms: 6_000,
                        enh_rate: 1.0,
                        extra_levels: 0,
                        from_battle: true,
                    });
                }
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Physical,
                    self.battle_mult,
                    HitSkillKind::Battle,
                    self.skills.battle,
                    10.0,
                )));
            }
            Cue::ComboReel => {
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Physical,
                    self.combo_mult,
                    HitSkillKind::Combo,
                    self.skills.combo,
                    10.0,
                )));
                fx.emit(WorldEffect::RecoverSkillSp {
                    sp_milli: (self.combo_guaranteed_atb * 1000.0).round() as i64,
                });
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: (self.combo_usp * 1000.0).round() as i64,
                    flat: false,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::UltTidalCast => {
                fx.emit(WorldEffect::ApplyArtsInfliction {
                    elem: Elem::Cryst,
                    from_battle: false,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Cryst,
                    self.ult_mult,
                    HitSkillKind::Ultimate,
                    self.skills.ultimate,
                    20.0,
                )));
                fx.emit(WorldEffect::RecoverSkillSp {
                    sp_milli: (self.ult_atb * 1000.0).round() as i64,
                });
            }
        }
    }

    fn on_fact(
        &self,
        _state: &mut Self::State,
        fact: &CombatFact,
        view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    ) {
        match *fact {
            CombatFact::ArtsInflictionConsumed { .. }
            | CombatFact::ArtsAnomalyConsumed { .. }
            | CombatFact::OriginiumCrystalShattered { .. } => {
                fx.emit(WorldEffect::OpenComboOpportunity {
                    reason: "消耗状态或源石结晶触发凿孔底钓术",
                    dur_combat_ms: 4000,
                    consumed_stacks: 1,
                    elem: None,
                });
                if matches!(fact, CombatFact::OriginiumCrystalShattered { .. })
                    && self.ally_freeze_usp > 0.0
                {
                    fx.emit(WorldEffect::GrantSelfEnergy {
                        amount_milli: (self.ally_freeze_usp * 1000.0).round() as i64,
                        flat: false,
                        source: EnergySourceTag::Combo,
                    });
                }
            }
            CombatFact::ArtsAnomalyApplied {
                source_slot,
                kind,
                ..
            } if !matches!(kind, ArtsAnomalyKind::NaturalBurst) => {
                fx.emit(WorldEffect::OpenComboOpportunity {
                    reason: "法术异常触发凿孔底钓术",
                    dur_combat_ms: 4000,
                    consumed_stacks: 1,
                    elem: None,
                });
                if matches!(kind, ArtsAnomalyKind::Frozen)
                    && source_slot != view.my_slot
                    && self.ally_freeze_usp > 0.0
                {
                    fx.emit(WorldEffect::GrantSelfEnergy {
                        amount_milli: (self.ally_freeze_usp * 1000.0).round() as i64,
                        flat: false,
                        source: EnergySourceTag::Combo,
                    });
                }
            }
            _ => {}
        }
    }

    fn declare_contracts(
        &self,
        _role: ResolvedRole,
        _view: TeamStaticView<'_>,
        out: &mut ContractList,
    ) {
        out.push(TacticalContract::ComboTrigger {
            rule: ComboTriggerRule::OnArtsInflictionConsumed {
                elem_filter: ElemFilter::AllSpell,
            },
        });
        out.push(TacticalContract::SpBattery {
            action: InstructionActionKind::Combo,
            net_sp_gain_milli: (self.combo_guaranteed_atb * 1000.0).round() as i64,
        });
        out.push(TacticalContract::ProducesInfliction {
            action: InstructionActionKind::Ultimate,
            elem: Elem::Cryst,
            needs_final_strike_followup: false,
            copies_existing_arts: false,
        });
        out.push(TacticalContract::SpBattery {
            action: InstructionActionKind::Ultimate,
            net_sp_gain_milli: (self.ult_atb * 1000.0).round() as i64,
        });
    }
}
