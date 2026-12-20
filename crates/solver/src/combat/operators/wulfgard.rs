use crate::combat::api::{Elem, InstructionActionKind, ResolvedRole};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    ArtsAnomalyKind, AttackChainSpec, BuffKind, BuffRequest, CombatFact, ComboTriggerRule,
    CompileView, CompiledSkillLabels, ContractList, DefaultRoleClass, ElemFilter, EnergySourceTag,
    HitOrder, HitSkillKind, LocalMoveBuilder, LocalMoveSpec, OperatorId, OperatorKit, ScopedEffectEmitter,
    StartView, TacticalContract, TeamStaticView, WorldEffect, WorldView, standard_attack_chain,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleShot,
    ComboGrenade,
    UltWolfRage,
}

#[derive(Clone)]
pub struct Kit {
    skills: CompiledSkillLabels,
    battle_consume_label: &'static str,
    attack_chain: AttackChainSpec,
    base_battle_mult: f64,
    consume_battle_mult: f64,
    consume_sp_return: f64,
    fang_fire_dmg: f64,
    combo_cd_ms: u64,
    combo_mult: f64,
    combo_usp: f64,
    ult_cd_ms: u64,
    ult_mult: f64,
    potential: u8,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Wulfgard;
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView<'_>) -> Self {
        let (atk_m, atk_p, atk_atb, segs, _, _) =
            view.op.standard_attack_compile(view.skill_levels[0]);
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let fang_dmg = view
            .op
            .talent_bb(0, view.elite)
            .and_then(|t| t.get("add"))
            .copied()
            .unwrap_or(0.0);
        let ret_sp = view
            .op
            .talent_bb(1, view.elite)
            .and_then(|t| t.get("returnskillpower"))
            .copied()
            .unwrap_or(0.0)
            + bb_val(&bbb, "potential_skillpower", 0.0);

        Self {
            skills: view.skill_labels(),
            battle_consume_label: view.battle_sub("追加射击"),
            attack_chain: standard_attack_chain(
                view.op.weapon_type,
                segs,
                atk_m,
                atk_p,
                atk_atb,
                Elem::Fire,
            ),
            base_battle_mult: bb_val(&bbb, "display_atk_scale", 2.3),
            consume_battle_mult: bb_val(&bbb, "display_atk_scale", 2.3)
                + bb_val(&bbb, "atk_scale_plus", 8.5),
            consume_sp_return: ret_sp,
            fang_fire_dmg: fang_dmg,
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_mult: bb_val(&cbb, "atk_scale", 1.35),
            combo_usp: bb_val(&cbb, "usp", 10.0),
            ult_cd_ms: view.ult_cd_ms(),
            ult_mult: bb_val(&ubb, "display_atk_scale", 3.6),
            potential: view.potential,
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
        let will_consume = view.target_burning || view.target_conduct_level > 0;
        let mut battle = LocalMoveSpec::battle(
            if will_consume {
                "battle_consume"
            } else {
                "battle"
            },
            self.skills.battle,
            100_000,
            280,
            780,
            Cue::BattleShot,
            view.sp_block_reason(100_000),
        );
        // Critical rule: when target has Burning/Conduct, casting Wolfgard's battle consumes it!
        // Setting consumes_team_reaction_for_self = will_consume guarantees PureSupport Wolfgard never steals team anomalies!
        battle.consumes_team_reaction_for_self = will_consume;
        battle.cue_hint = if will_consume {
            "吞异常爆射"
        } else {
            "满1格挂火"
        };
        out.push(battle);

        let combo_block = if view.my_combo_cd_remain_ms > 0 {
            Some("爆裂手雷 β型尚在冷却中")
        } else if view.active_combo_prompt.is_none() {
            Some("需施加法术附着触发爆裂手雷 β型")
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
            Cue::ComboGrenade,
            combo_block,
        );
        combo.cue_hint = "附着后挂火";
        out.push(combo);

        let mut ult = LocalMoveSpec::ultimate(
            "ult",
            self.skills.ultimate,
            self.ult_cd_ms,
            1250,
            800,
            [(280, Cue::UltWolfRage)],
            view.ult_block_reason(),
        );
        ult.cue_hint = "强制挂燃烧";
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
            Cue::BattleShot => {
                if view.target_burning || view.target_conduct_level > 0 {
                    fx.emit(WorldEffect::ConsumeArtsAnomalies {
                        burning: view.target_burning,
                        conduct: view.target_conduct_level > 0,
                        frozen: false,
                        corrupt: false,
                        from_battle: true,
                    });
                    if self.consume_sp_return > 0.0 {
                        fx.emit(WorldEffect::RefundCastSp {
                            sp_milli: (self.consume_sp_return * 1000.0).round() as i64,
                        });
                    }
                    if self.potential >= 3 && self.fang_fire_dmg > 0.0 {
                        fx.emit(WorldEffect::ApplyBuff(BuffRequest {
                            key: "wulfgard_team_fire",
                            label: "狩猎时刻队友火伤",
                            kind: BuffKind::TeamOthersDmgStack,
                            elem_filter: ElemFilter::Exact(Elem::Fire),
                            value: self.fang_fire_dmg * 0.5,
                            dur_combat_ms: 10_000,
                            triggers_changxi: false,
                            triggers_spell_vuln_wpn: false,
                            triggers_phys_vuln_wpn_from_battle: None,
                        }));
                    }
                    fx.emit(WorldEffect::DealHit(HitOrder::new(
                        Elem::Fire,
                        self.consume_battle_mult,
                        HitSkillKind::Battle,
                        self.battle_consume_label,
                        10.0,
                    )));
                } else {
                    fx.emit(WorldEffect::ApplyArtsInfliction {
                        elem: Elem::Fire,
                        from_battle: true,
                    });
                    fx.emit(WorldEffect::DealHit(HitOrder::new(
                        Elem::Fire,
                        self.base_battle_mult,
                        HitSkillKind::Battle,
                        self.skills.battle,
                        5.0,
                    )));
                }
            }
            Cue::ComboGrenade => {
                fx.emit(WorldEffect::ApplyArtsInfliction {
                    elem: Elem::Fire,
                    from_battle: false,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Fire,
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
            Cue::UltWolfRage => {
        if self.potential >= 5 {
            fx.emit(WorldEffect::ScaleSelfComboCdRemaining { keep_ratio: 0.0 });
        }
                fx.emit(WorldEffect::TriggerForcedArtsAnomaly {
                    kind: ArtsAnomalyKind::Burning,
                    dur_ms: 5_000,
                    enh_rate: 1.0,
                    extra_levels: 0,
                    from_battle: false,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Fire,
                    self.ult_mult,
                    HitSkillKind::Ultimate,
                    self.skills.ultimate,
                    15.0,
                )));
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
            CombatFact::ArtsInflictionApplied { elem, .. } => {
                fx.emit(WorldEffect::OpenComboOpportunity {
                    reason: "法术附着触发爆裂手雷",
                    dur_combat_ms: 4000,
                    consumed_stacks: 1,
                    elem: Some(elem),
                });
            }
            CombatFact::ArtsAnomalyApplied {
                source_slot,
                kind: ArtsAnomalyKind::Burning,
                ..
            } if source_slot == view.my_slot && self.fang_fire_dmg > 0.0 => {
                fx.emit(WorldEffect::ApplyBuff(BuffRequest {
                    key: "wulfgard_self_fire",
                    label: "灼热獠牙火伤",
                    kind: BuffKind::SelfDmg,
                    elem_filter: ElemFilter::Exact(Elem::Fire),
                    value: self.fang_fire_dmg,
                    dur_combat_ms: 10_000,
                    triggers_changxi: false,
                    triggers_spell_vuln_wpn: false,
                    triggers_phys_vuln_wpn_from_battle: None,
                }));
            }
            _ => {}
        }
    }

    fn declare_contracts(
        &self,
        role: ResolvedRole,
        _view: TeamStaticView<'_>,
        out: &mut ContractList,
    ) {
        out.push(TacticalContract::ComboTrigger {
            rule: ComboTriggerRule::OnArtsInflictionApplied {
                elem_filter: ElemFilter::AllSpell,
                min_stacks: 1,
            },
        });
        out.push(TacticalContract::ProducesInfliction {
            action: InstructionActionKind::Battle,
            elem: Elem::Fire,
            needs_final_strike_followup: true,
            copies_existing_arts: false,
        });
        out.push(TacticalContract::ProducesInfliction {
            action: InstructionActionKind::Combo,
            elem: Elem::Fire,
            needs_final_strike_followup: false,
            copies_existing_arts: false,
        });
        if role != ResolvedRole::PureSupport {
            out.push(TacticalContract::PayoffAnchor {
                action: InstructionActionKind::Ultimate,
                form_id: "ult",
                elem: Elem::Fire,
                first_hit_combat_ms: 280,
                last_hit_combat_ms: 280,
                is_takeover_window_ms: None,
                requires_inflict_consume: None,
                requires_anomaly_on_target: None,
                requires_break_stacks: 0,
                prefers_damage_pool: false,
                priority: if role == ResolvedRole::PrimaryCore {
                    905
                } else {
                    835
                },
            });
        }
    }
}
