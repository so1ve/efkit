use crate::combat::api::{Elem, HudBadgeSpec};
use crate::combat::catalog::{SkillLabel, SkillSlotKey, bb_val};
use crate::combat::operators::{
    ArtsAnomalyKind, AttackChainSpec, BuffConsumeOn, BuffRequest, BuffStat, BuffTarget, CombatFact,
    CompileView, CompiledSkillLabels, DefaultRoleClass, ElemFilter, EnergySourceTag, HitOrder,
    HitSkillKind, LocalMoveBuilder, MoveBlock, MoveDescriptor, OperatorId, OperatorKit,
    PhysAnomalyKind, ScopedEffectEmitter, StartView, TargetScope, TeamStaticView, WorldEffect,
    WorldView, hash_remain_bucket,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    pub enhanced_expires_ms: u64,
    pub sunderization_stacks: u8,
    pub sunderization_expires_ms: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleNormal,
    BattleEnhanced,
    ComboStarShift,
    UltDash,
    UltPulseCrush,
}

#[derive(Clone)]
pub struct Kit {
    skills: CompiledSkillLabels,
    benting_label: SkillLabel,
    ult_dash_label: SkillLabel,
    ult_crush_label: SkillLabel,
    attack_chain: AttackChainSpec,
    battle_mult: f64,
    enhanced_mult: f64,
    conduct_dur_ms: u64,
    sunderization_mult: f64,
    sunderization_crush_scale: f64,
    arts_sunderization_rate: f64,
    team_arts: f64,
    combo_cd_ms: u64,
    combo_mult: f64,
    combo_usp: f64,
    ult_cd_ms: u64,
    ult_dash_mult: f64,
    ult_crush_mult: f64,
    potential: u8,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::ArgentFlow;
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView) -> Self {
        let b1 = view.bb(SkillSlotKey::Battle, 0);
        let b2 = view.bb(SkillSlotKey::Battle, 1);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let dur_add = view.talent_val(0, "duration_add", 0.0);
        let sunderization_m = view.talent_val(0, "atk_scale", 0.0);
        let crush_dmg_up = view.talent_val(0, "crush_damage", 0.0);
        let team_arts = view.talent_val(1, "yuanshi_add", 0.0)
            + if view.potential >= 5 && view.elite >= 2 {
                15.0
            } else {
                0.0
            };
        let arts_rate =
            view.talent_val(1, "damage_up", 0.0) * if view.potential >= 5 { 1.2 } else { 1.0 };

        Self {
            skills: view.skill_labels(),
            benting_label: SkillLabel::plain("奔霆"),
            ult_dash_label: view.ult_sub("澄锋"),
            ult_crush_label: view.ult_sub("猛击"),
            attack_chain: view.standard_attack_chain(Elem::Physical),
            battle_mult: bb_val(&b1, "display_atk_scale", 3.5),
            enhanced_mult: bb_val(&b2, "display_atk_scale", 7.0),
            conduct_dur_ms: ((10.0 + dur_add) * 1000.0).round() as u64,
            sunderization_mult: sunderization_m,
            sunderization_crush_scale: 1.0 + crush_dmg_up,
            arts_sunderization_rate: arts_rate,
            team_arts,
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_mult: bb_val(&cbb, "display_atk_scale", 3.6),
            combo_usp: bb_val(&cbb, "usp", 10.0),
            ult_cd_ms: view.ult_cd_ms(),
            ult_dash_mult: bb_val(&ubb, "display_atk_scale", 1.75) + bb_val(&ubb, "atk_scale2", 5.0),
            ult_crush_mult: bb_val(&ubb, "atk_scale3", 7.5),
            potential: view.potential,
        }
    }

    fn default_role_class(&self, _view: TeamStaticView<'_>) -> DefaultRoleClass {
        DefaultRoleClass::SubCore
    }

    fn attack_chain_spec(&self, _state: &Self::State, _view: WorldView<'_>) -> AttackChainSpec {
        self.attack_chain
    }

    fn initial_state(&self, _start: StartView) -> Self::State {
        State::default()
    }

    fn state_dedup_hash(
        &self,
        state: &Self::State,
        now_ms: u64,
        hasher: &mut rustc_hash::FxHasher,
    ) {
        use std::hash::Hash;
        hash_remain_bucket(state.enhanced_expires_ms, now_ms, hasher);
        let live_sunder = if state.sunderization_expires_ms > now_ms {
            state.sunderization_stacks
        } else {
            0
        };
        live_sunder.hash(hasher);
        hash_remain_bucket(state.sunderization_expires_ms, now_ms, hasher);
    }

    fn describe_moves(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        out: &mut LocalMoveBuilder<'_, Self::Cue>,
    ) {
        if state.enhanced_expires_ms > view.combat_ms {
            let mut enh = MoveDescriptor::battle(
                "argent_flow_benting",
                self.benting_label,
                100_000,
                320,
                880,
                Cue::BattleEnhanced,
                view.sp_block(100_000),
            );
            enh.short_label = "奔霆";
            enh.icon_kind = "battle_sub1";
            enh.cue_hint = "消电全导电";
            enh.visual_tag = "conduct";
            enh.elem_hint = Some(Elem::Pulse);
            out.push(enh);
        } else {
            let mut battle = MoveDescriptor::battle(
                "battle",
                self.skills.battle,
                100_000,
                300,
                840,
                Cue::BattleNormal,
                view.sp_block(100_000),
            );
            battle.cue_hint = "击飞挂破防";
            battle.visual_tag = "airborne";
            battle.elem_hint = Some(Elem::Physical);
            out.push(battle);
        }

        let can_combo = view.active_combo_prompt.is_some() || view.target_break_stacks >= 1;
        let combo_block = if view.my_combo_cd_remain_ms > 0 {
            Some(MoveBlock::Cooldown {
                remain_combat_ms: view.my_combo_cd_remain_ms,
                hint: "星移尚在冷却中",
            })
        } else if !can_combo {
            Some(MoveBlock::NeedsTargetState {
                hint: "需目标处于破防状态触发星移",
            })
        } else {
            None
        };
        let mut combo = MoveDescriptor::combo(
            "combo",
            self.skills.combo,
            self.combo_cd_ms,
            280,
            740,
            Cue::ComboStarShift,
            combo_block,
        );
        combo.consumes_combo_prompt = view.active_combo_prompt.is_some();
        combo.cue_hint = "追击挂电磁";
        combo.visual_tag = "inflict";
        combo.elem_hint = Some(Elem::Pulse);
        out.push(combo);

        let mut ult = MoveDescriptor::ultimate(
            "ult",
            self.skills.ultimate,
            self.ult_cd_ms,
            1350,
            960,
            [(240, Cue::UltDash), (680, Cue::UltPulseCrush)],
            view.ult_block(),
        );
        ult.cue_hint = "挂电接猛击";
        ult.visual_tag = "crush";
        ult.elem_hint = Some(Elem::Physical);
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
            Cue::BattleNormal => {
                fx.emit(WorldEffect::ApplyPhysAnomaly {
                    kind: PhysAnomalyKind::Break,
                    applied_cc: true,
                    from_battle: true,
                    crush_mult_scale: 1.0,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Physical,
                    self.battle_mult,
                    HitSkillKind::Battle,
                    self.skills.battle,
                    10.0,
                )));
            }
            Cue::BattleEnhanced => {
                state.enhanced_expires_ms = 0;
                if self.team_arts > 0.0 {
                    fx.emit(WorldEffect::ApplyBuff(BuffRequest::team_arts(
                        "argent_flow_team_arts",
                        "霆曦技艺加成",
                        self.team_arts,
                        20_000,
                    )));
                }
                let consumed_pulse = if view.target_inflict_elem == Some(Elem::Pulse) {
                    view.target_inflict_stacks
                } else {
                    0
                };
                if consumed_pulse > 0 {
                    fx.emit(WorldEffect::ConsumeArtsInfliction {
                        filter: Some(Elem::Pulse),
                        emit_consume_fact: true,
                        scope: TargetScope::Single,
                    });
                    if self.potential >= 3 {
                        fx.emit(WorldEffect::ApplyBuff(BuffRequest::self_dmg(
                            "argent_flow_p3_pulse",
                            "明河潜能电磁增伤",
                            ElemFilter::Exact(Elem::Pulse),
                            (0.06 * (consumed_pulse as f64)).min(0.36),
                            25_000,
                        )));
                    }
                }
                fx.emit(WorldEffect::ApplyBuff(BuffRequest::new(
                    "argent_flow_conduct_omni",
                    "奔霆全类导电",
                    BuffTarget::Enemy,
                    BuffStat::ConductOmni,
                    ElemFilter::All,
                    1.0,
                    self.conduct_dur_ms,
                )));
                fx.emit(WorldEffect::TriggerForcedArtsAnomaly {
                    kind: ArtsAnomalyKind::Conduct,
                    dur_ms: self.conduct_dur_ms,
                    enh_rate: 1.0,
                    extra_levels: consumed_pulse,
                    from_battle: true,
                    scope: TargetScope::Single,
                });
                if consumed_pulse > 0 {
                    fx.emit(WorldEffect::ApplyPhysAnomaly {
                        kind: PhysAnomalyKind::Break,
                        applied_cc: false,
                        from_battle: true,
                        crush_mult_scale: 1.0,
                    });
                }
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Pulse,
                    self.enhanced_mult,
                    HitSkillKind::Battle,
                    self.benting_label,
                    10.0,
                )));
            }
            Cue::ComboStarShift => {
                state.enhanced_expires_ms = view.combat_ms + 15_000;
                fx.emit(WorldEffect::ApplyArtsInfliction {
                    elem: Elem::Pulse,
                    from_battle: false,
                    scope: TargetScope::Single,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Pulse,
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
            Cue::UltDash => {
                fx.emit(WorldEffect::ApplyArtsInfliction {
                    elem: Elem::Pulse,
                    from_battle: false,
                    scope: TargetScope::Single,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Pulse,
                    self.ult_dash_mult,
                    HitSkillKind::Ultimate,
                    self.ult_dash_label,
                    0.0,
                )));
            }
            Cue::UltPulseCrush => {
                fx.emit(WorldEffect::ApplyPhysAnomaly {
                    kind: PhysAnomalyKind::Crush,
                    applied_cc: false,
                    from_battle: false,
                    crush_mult_scale: 1.0,
                });
                let mut hit = HitOrder::new(
                    Elem::Pulse,
                    self.ult_crush_mult,
                    HitSkillKind::Ultimate,
                    self.ult_crush_label,
                    10.0,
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
            CombatFact::PhysAnomalyApplied {
                kind: PhysAnomalyKind::Break,
                new_break_stacks,
                ..
            } if new_break_stacks > 0 => {
                fx.emit(WorldEffect::OpenComboOpportunity {
                    reason: "敌人进入破防",
                    dur_combat_ms: 4000,
                    consumed_stacks: new_break_stacks,
                    elem: None,
                });
            }
            CombatFact::ArtsAnomalyApplied {
                source_slot,
                kind: ArtsAnomalyKind::Conduct,
                levels,
            } if source_slot == view.my_slot && self.sunderization_mult > 0.0 => {
                let prev = if state.sunderization_expires_ms > view.combat_ms {
                    state.sunderization_stacks
                } else {
                    0
                };
                state.sunderization_stacks = (prev + levels).min(12);
                state.sunderization_expires_ms = view.combat_ms + 60_000;
                fx.emit(WorldEffect::ApplyBuff(
                    BuffRequest::new(
                        "argent_flow_sunderization_crush",
                        "殷雷猛击倍率",
                        BuffTarget::Enemy,
                        BuffStat::CrushScale,
                        ElemFilter::Exact(Elem::Physical),
                        self.sunderization_crush_scale,
                        60_000,
                    )
                    .with_consume_on(BuffConsumeOn::NextCrush),
                ));
            }
            CombatFact::PhysAnomalyApplied {
                kind: PhysAnomalyKind::Crush,
                consumed_break_stacks,
                ..
            } if consumed_break_stacks > 0
                && state.sunderization_stacks > 0
                && state.sunderization_expires_ms > view.combat_ms =>
            {
                let cnt = state.sunderization_stacks;
                state.sunderization_stacks = 0;
                state.sunderization_expires_ms = 0;
                let mult = (cnt as f64)
                    * self.sunderization_mult
                    * (1.0 + view.runtime_arts_intensity * self.arts_sunderization_rate);
                if mult > 0.0 {
                    fx.emit(WorldEffect::DealHit(HitOrder::new(
                        Elem::Pulse,
                        mult,
                        HitSkillKind::Other,
                        "殷雷 猛击引爆",
                        0.0,
                    )));
                }
            }
            _ => {}
        }
    }

    fn hud_badges(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        out: &mut Vec<HudBadgeSpec>,
    ) {
        if state.sunderization_stacks > 0 && state.sunderization_expires_ms > view.combat_ms {
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                operator_name: Self::OP.zh_name().to_string(),
                element: Elem::Pulse,
                label: "殷雷".to_string(),
                value_text: format!("{}/12", state.sunderization_stacks),
                icon_slot: "battle".to_string(),
                stacks: Some(state.sunderization_stacks),
                max_stacks: Some(12),
                remain_sec: None,
                total_sec: None,
            });
        }
    }
}
