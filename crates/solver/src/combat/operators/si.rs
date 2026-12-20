use crate::combat::api::{
    DerivedPolicyMeta, Elem, HudBadgeSpec, InstructionActionKind, ResolvedRole,
};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    AttackChainSpec, BuffKind, BuffRequest, CombatFact, ComboTriggerRule, CompileView,
    CompiledSkillLabels, ContractList, DefaultRoleClass, ElemFilter, EnergySourceTag, HitOrder,
    HitSkillKind, LocalMoveBuilder, LocalMoveSpec, OperatorId, OperatorKit, PaletteExtraMove,
    ScopedEffectEmitter, StartView, TacticalContract, TeamStaticView, WorldEffect, WorldView,
    standard_attack_chain,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    /// 0 = no mark, 1 = mark open (battle offers 起墨 15 SP), 2 = soul out (battle offers 收笔 0 SP)
    pub stage: u8,
    pub ink_expires_ms: u64,
    pub last_combo_layers: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleMark,
    BattleInkOpen,
    BattleInkClose,
    ComboHit,
    UltStroke,
    UltFinisher,
}

#[derive(Clone)]
pub struct Kit {
    skills: CompiledSkillLabels,
    ink_open_label: &'static str,
    ink_close_label: &'static str,
    ult_stroke_label: &'static str,
    ult_final_label: &'static str,
    attack_chain: AttackChainSpec,
    plunge_mult: f64,
    battle_mult: f64,
    ink_rate: f64,
    ink_dur_ms: u64,
    combo_cd_ms: u64,
    combo_base_mult: f64,
    combo_per_layer_mult: f64,
    combo_usp: f64,
    p2_base_atk: f64,
    p2_per_layer_atk: f64,
    p2_dur_ms: u64,
    potential: u8,
    ult_cd_ms: u64,
    ult_stroke_mult: f64,
    ult_final_mult: f64,
    ult_amp: f64,
    ult_amp_dur_ms: u64,
    slot0_cd_reduce_ms: u64,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Si;
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView<'_>) -> Self {
        let (atk_m, atk_p, atk_atb, segs, plunge_m, _) =
            view.op.standard_attack_compile(view.skill_levels[0]);
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let cd_reduce_sec = view
            .op
            .talent_bb(0, view.elite)
            .and_then(|t| t.get("coolDown"))
            .copied()
            .unwrap_or(0.0)
            .abs();

        Self {
            skills: view.skill_labels(),
            ink_open_label: crate::combat::catalog::intern_label("起墨"),
            ink_close_label: crate::combat::catalog::intern_label("收笔"),
            ult_stroke_label: view.ult_sub("挥毫"),
            ult_final_label: view.ult_sub("终击"),
            attack_chain: standard_attack_chain(
                view.op.weapon_type,
                segs,
                atk_m,
                atk_p,
                atk_atb,
                Elem::Cryst,
            ),
            plunge_mult: plunge_m,
            battle_mult: bb_val(&bbb, "display_atk_scale", bb_val(&bbb, "atk_scale", 1.0)),
            ink_rate: bb_val(&bbb, "ink_damage_rate", 0.13),
            ink_dur_ms: (bb_val(&bbb, "duration", 20.0) * 1000.0).round() as u64,
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_base_mult: bb_val(&cbb, "atk_scale", 0.4) * 10.0
                + bb_val(&cbb, "atk_scale2", 3.5),
            combo_per_layer_mult: bb_val(&cbb, "atk_scale2_1", 1.0),
            combo_usp: bb_val(&cbb, "usp", 10.0),
            p2_base_atk: bb_val(&cbb, "potential2_base", 0.0),
            p2_per_layer_atk: bb_val(&cbb, "potential2_enhance", 0.0),
            p2_dur_ms: (bb_val(&cbb, "potential2_duration", 10.0) * 1000.0).round() as u64,
            potential: view.potential,
            ult_cd_ms: view.ult_cd_ms(),
            ult_stroke_mult: bb_val(&ubb, "atk_scale", 0.4) * 8.0,
            ult_final_mult: bb_val(&ubb, "atk_scale_2", 1.8),
            ult_amp: bb_val(&ubb, "enhance_final", 0.36),
            ult_amp_dur_ms: (bb_val(&ubb, "enhance_duration", 12.0) * 1000.0).round() as u64,
            slot0_cd_reduce_ms: (cd_reduce_sec * 1000.0).round() as u64,
        }
    }

    fn default_role_class(&self, _view: TeamStaticView<'_>) -> DefaultRoleClass {
        DefaultRoleClass::PureSupport
    }

    fn attack_chain_spec(&self, _state: &Self::State, _view: WorldView<'_>) -> AttackChainSpec {
        self.attack_chain
    }

    fn initial_state(&self, _start: StartView) -> Self::State {
        State::default()
    }

    fn describe_moves(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        out: &mut LocalMoveBuilder<'_, Self::Cue>,
    ) {
        let mark_alive =
            view.target_has_damage_pool_owned_by_me && state.ink_expires_ms > view.combat_ms;

        // Primary Battle Skill: 河山共影 (always available to apply/refresh 20s 笔意)
        let mut mark_move = LocalMoveSpec::battle(
            "battle",
            self.skills.battle,
            100_000,
            320,
            920,
            Cue::BattleMark,
            view.sp_block_reason(100_000),
        );
        mark_move.cue_hint = if view.slot0_elem == Elem::Fire {
            "铺笔意挂火"
        } else {
            "铺笔意挂冰"
        };
        out.push(mark_move);

        // Derived Ink Soul forms (always described with explicit block_reason when prerequisites are missing)
        let open_block = if !mark_alive {
            Some("需目标存在笔意状态方可施放起墨")
        } else if state.stage >= 2 {
            Some("已拉出墨魂，请施放收笔结算或重铺河山共影")
        } else {
            view.sp_block_reason(15_000)
        };
        let mut open_soul = LocalMoveSpec::battle(
            "si_ink_open",
            self.ink_open_label,
            15_000,
            200,
            460,
            Cue::BattleInkOpen,
            open_block,
        );
        open_soul.short_label = "起墨";
        open_soul.icon_kind = "battle_sub1";
        open_soul.cue_hint = "低耗拉墨魂";
        open_soul.derived_policy_key = Some("si_ink_soul");
        open_soul.ergonomics_cost = 14;
        out.push(open_soul);

        let close_block = if !mark_alive || state.stage != 2 {
            Some("需先在笔意期间施放起墨拉出墨魂方可收笔")
        } else {
            None
        };
        let mut close_soul = LocalMoveSpec::battle(
            "si_ink_close",
            self.ink_close_label,
            0,
            180,
            450,
            Cue::BattleInkClose,
            close_block,
        );
        close_soul.short_label = "收笔";
        close_soul.icon_kind = "battle_sub1";
        close_soul.cue_hint = "收笔结真伤";
        close_soul.derived_policy_key = Some("si_ink_soul");
        close_soul.ergonomics_cost = 4;
        out.push(close_soul);

        // Combo Skill: 成竹在胸 (strictly requires an unconsumed Cryo/Fire consumption prompt!)
        let combo_block = if view.my_combo_cd_remain_ms > 0 {
            Some("成竹在胸尚在冷却中")
        } else if view.active_combo_prompt.is_none() {
            Some("需先消耗寒冷或灼热附着触发成竹在胸")
        } else {
            None
        };
        let mut combo = LocalMoveSpec::combo(
            "combo",
            self.skills.combo,
            self.combo_cd_ms,
            true,
            340,
            880,
            Cue::ComboHit,
            combo_block,
        );
        combo.cue_hint = "消冰火后按";
        out.push(combo);

        // Ultimate: 谁都不许扫兴
        let mut ult = LocalMoveSpec::ultimate(
            "ult",
            self.skills.ultimate,
            self.ult_cd_ms,
            1350,
            920,
            [(240, Cue::UltStroke), (680, Cue::UltFinisher)],
            view.ult_block_reason(),
        );
        ult.cue_hint = "挂增幅减CD";
        out.push(ult);

        if view.is_controlled() {
            let mut plunge = LocalMoveSpec::battle(
                "plunge",
                "下落攻击",
                0,
                360,
                820,
                Cue::BattleInkClose, // overridden below
                None,
            );
            plunge.action = InstructionActionKind::Plunge;
            plunge.icon_kind = "plunge";
            plunge.cue_hint = "水阵内跳劈";
            plunge.can_off_field = false;
            plunge.cues.clear();
            let _ = self.plunge_mult;
            out.push(plunge);
        }
    }

    fn resolve_cue(
        &self,
        state: &mut Self::State,
        cue: Self::Cue,
        view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    ) {
        match cue {
            Cue::BattleMark => {
                if view.target_has_damage_pool_owned_by_me {
                    fx.emit(WorldEffect::CloseDamageRecordingPool {
                        poise: 5.0,
                        label: "笔意覆写结算",
                    });
                }
                state.stage = 1;
                state.ink_expires_ms = view.combat_ms + self.ink_dur_ms;
                fx.emit(WorldEffect::OpenDamageRecordingPool {
                    rate: self.ink_rate,
                    dur_combat_ms: self.ink_dur_ms,
                    label: "笔意真伤池",
                });
                fx.emit(WorldEffect::SetTargetControl {
                    immobilize_ms: 1000,
                    slow_ms: 0,
                });
                let apply_elem = if view.slot0_elem == Elem::Fire {
                    Elem::Fire
                } else {
                    Elem::Cryst
                };
                fx.emit(WorldEffect::ApplyArtsInfliction {
                    elem: apply_elem,
                    from_battle: true,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Cryst,
                    self.battle_mult,
                    HitSkillKind::Battle,
                    self.skills.battle,
                    5.0,
                )));
            }
            Cue::BattleInkOpen => {
                if state.ink_expires_ms > view.combat_ms {
                    state.stage = 2;
                }
            }
            Cue::BattleInkClose => {
                state.stage = 0;
                state.ink_expires_ms = 0;
                fx.emit(WorldEffect::CloseDamageRecordingPool {
                    poise: 5.0,
                    label: "收笔真伤结算",
                });
            }
            Cue::ComboHit => {
                let base_l = state.last_combo_layers.clamp(1, 4);
                let eff_l = (base_l + u8::from(self.potential >= 5)).min(5);
                let mult = self.combo_base_mult + self.combo_per_layer_mult * (eff_l as f64);
                if self.p2_base_atk > 0.0 || self.p2_per_layer_atk > 0.0 {
                    let val = self.p2_base_atk + self.p2_per_layer_atk * (eff_l as f64);
                    if val > 0.0 {
                        fx.emit(WorldEffect::ApplyBuff(BuffRequest {
                            key: "si_p2_atk",
                            label: "祀潜能攻刃",
                            kind: BuffKind::SelfAtk,
                            elem_filter: ElemFilter::All,
                            value: val,
                            dur_combat_ms: self.p2_dur_ms.max(10_000),
                            triggers_changxi: false,
                            triggers_spell_vuln_wpn: false,
                            triggers_phys_vuln_wpn_from_battle: None,
                        }));
                    }
                }
                let mut hit = HitOrder::new(
                    Elem::Cryst,
                    mult,
                    HitSkillKind::Combo,
                    self.skills.combo,
                    10.0,
                );
                hit.hit_segments = 3;
                fx.emit(WorldEffect::DealHit(hit));
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: (self.combo_usp * 1000.0).round() as i64,
                    flat: false,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::UltStroke => {
                fx.emit(WorldEffect::ApplyBuff(BuffRequest {
                    key: "si_ult_cryst_amp",
                    label: "流华寒冷增幅",
                    kind: BuffKind::TeamAmp,
                    elem_filter: ElemFilter::Exact(Elem::Cryst),
                    value: self.ult_amp,
                    dur_combat_ms: self.ult_amp_dur_ms,
                    triggers_changxi: true,
                    triggers_spell_vuln_wpn: false,
                    triggers_phys_vuln_wpn_from_battle: None,
                }));
                fx.emit(WorldEffect::ApplyBuff(BuffRequest {
                    key: "si_ult_fire_amp",
                    label: "流华灼热增幅",
                    kind: BuffKind::TeamAmp,
                    elem_filter: ElemFilter::Exact(Elem::Fire),
                    value: self.ult_amp,
                    dur_combat_ms: self.ult_amp_dur_ms,
                    triggers_changxi: false,
                    triggers_spell_vuln_wpn: false,
                    triggers_phys_vuln_wpn_from_battle: None,
                }));
                if self.slot0_cd_reduce_ms > 0 {
                    fx.emit(WorldEffect::ReduceSlotComboCd {
                        target_slot: 0,
                        amount_ms: self.slot0_cd_reduce_ms,
                    });
                }
                let mut stroke = HitOrder::new(
                    Elem::Cryst,
                    self.ult_stroke_mult,
                    HitSkillKind::Ultimate,
                    self.ult_stroke_label,
                    0.0,
                );
                stroke.hit_segments = 8;
                fx.emit(WorldEffect::DealHit(stroke));
            }
            Cue::UltFinisher => {
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Cryst,
                    self.ult_final_mult,
                    HitSkillKind::Ultimate,
                    self.ult_final_label,
                    20.0,
                )));
            }
        }
    }

    fn on_fact(
        &self,
        state: &mut Self::State,
        fact: &CombatFact,
        _view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    ) {
        if let CombatFact::ArtsInflictionConsumed {
            elem: elem @ (Elem::Cryst | Elem::Fire),
            consumed_stacks,
            ..
        } = *fact
        {
            state.last_combo_layers = consumed_stacks.clamp(1, 4);
            fx.emit(WorldEffect::OpenComboOpportunity {
                reason: "消耗寒冷或灼热附着",
                dur_combat_ms: 4000,
                consumed_stacks,
                elem: Some(elem),
            });
        }
    }

    fn hud_badges(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        out: &mut Vec<HudBadgeSpec>,
    ) {
        if view.target_has_damage_pool_owned_by_me && view.target_damage_pool_remain_ms > 0 {
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                operator_name: Self::OP.zh_name().to_string(),
                element: Elem::Cryst,
                label: if state.stage == 2 { "墨魂" } else { "笔意" }.to_string(),
                value_text: format!("{:.1}s", view.target_damage_pool_remain_ms as f64 / 1000.0),
                icon_slot: "battle".to_string(),
                stacks: None,
                max_stacks: None,
                remain_sec: Some(view.target_damage_pool_remain_ms as f64 / 1000.0),
                total_sec: Some(self.ink_dur_ms as f64 / 1000.0),
            });
        }
    }

    fn declare_contracts(
        &self,
        _role: ResolvedRole,
        view: TeamStaticView<'_>,
        out: &mut ContractList,
    ) {
        let apply_elem = if view.slot0_elem == Elem::Fire {
            Elem::Fire
        } else {
            Elem::Cryst
        };
        out.push(TacticalContract::ComboTrigger {
            rule: ComboTriggerRule::OnArtsInflictionConsumed {
                elem_filter: ElemFilter::Exact(apply_elem),
            },
        });
        out.push(TacticalContract::ProducesInfliction {
            action: InstructionActionKind::Battle,
            elem: apply_elem,
            needs_final_strike_followup: false,
            copies_existing_arts: false,
        });
        out.push(TacticalContract::ProvidesTimedBuff {
            action: InstructionActionKind::Battle,
            form_id: "battle",
            elem_filter: ElemFilter::All,
            dur_combat_ms: self.ink_dur_ms,
            is_damage_pool: true,
            value_weight: 220,
        });
        out.push(TacticalContract::ProvidesTimedBuff {
            action: InstructionActionKind::Ultimate,
            form_id: "ult",
            elem_filter: ElemFilter::Exact(apply_elem),
            dur_combat_ms: self.ult_amp_dur_ms,
            is_damage_pool: false,
            value_weight: 360,
        });
        out.push(TacticalContract::DamagePoolManualClose {
            open_form_id: "si_ink_open",
            close_form_id: "si_ink_close",
            policy_key: "si_ink_soul",
            ergonomics_cost: 16,
        });
        if self.slot0_cd_reduce_ms > 0 {
            out.push(TacticalContract::ReducesSlot0ComboCd {
                action: InstructionActionKind::Ultimate,
                reduction_ms: self.slot0_cd_reduce_ms,
            });
        }
    }

    fn derived_policies(&self, _view: TeamStaticView<'_>, out: &mut Vec<DerivedPolicyMeta>) {
        out.push(DerivedPolicyMeta {
            key: "si_ink_soul".to_string(),
            operator_id: Self::OP.as_char_id().to_string(),
            operator_name: Self::OP.zh_name().to_string(),
            title: format!("{} 起墨拉魂与收笔提前结算", Self::OP.zh_name()),
            detail: "笔意期间可穿插 0.15 格起墨与 0 技力收笔提前引爆池内固定真伤，否则在 20s 到期时自然结算。".to_string(),
        });
    }

    fn extra_palette_moves(&self, _view: TeamStaticView<'_>, out: &mut Vec<PaletteExtraMove>) {
        out.push(PaletteExtraMove {
            action: InstructionActionKind::Battle,
            form_id: "si_ink_open",
            label: "起墨",
        });
        out.push(PaletteExtraMove {
            action: InstructionActionKind::Battle,
            form_id: "si_ink_close",
            label: "收笔",
        });
    }
}
