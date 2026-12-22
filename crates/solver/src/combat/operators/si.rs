use crate::combat::api::{DerivedPolicyMeta, Elem, HudBadgeSpec, InstructionActionKind};
use crate::combat::catalog::{SkillLabel, SkillSlotKey, bb_val};
use crate::combat::operators::{
    AttackChainSpec, BuffRequest, CombatFact, CompileView, CompiledSkillLabels, DefaultRoleClass,
    ElemFilter, EnergySourceTag, HitOrder, HitSkillKind, KitBuildProfile, LocalMoveBuilder,
    MoveBlock, MoveDescriptor, MoveTacticalRole, OperatorId, OperatorKit, PaletteExtraMove,
    ScopedEffectEmitter, StartView, TargetScope, TeamStaticView, WorldEffect, WorldView,
    hash_remain_bucket,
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
    ink_open_label: SkillLabel,
    ink_close_label: SkillLabel,
    ult_stroke_label: SkillLabel,
    ult_final_label: SkillLabel,
    attack_chain: AttackChainSpec,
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

    fn compile(view: CompileView) -> Self {
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);
        let cd_reduce_sec = view.talent_val(0, "coolDown", 0.0).abs();

        Self {
            skills: view.skill_labels(),
            ink_open_label: SkillLabel::plain("起墨"),
            ink_close_label: SkillLabel::plain("收笔"),
            ult_stroke_label: view.ult_sub("挥毫"),
            ult_final_label: view.ult_sub("终击"),
            attack_chain: view.standard_attack_chain(Elem::Cryst),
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

    fn build_profile(&self) -> KitBuildProfile {
        KitBuildProfile {
            slot0_combo_cd_reduce_ms: self.slot0_cd_reduce_ms,
            ..Default::default()
        }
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
        let live_stage = if state.ink_expires_ms > now_ms {
            state.stage
        } else {
            0
        };
        live_stage.hash(hasher);
        hash_remain_bucket(state.ink_expires_ms, now_ms, hasher);
        state.last_combo_layers.hash(hasher);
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
        let mut mark_move = MoveDescriptor::battle(
            "battle",
            self.skills.battle,
            100_000,
            320,
            920,
            Cue::BattleMark,
            view.sp_block(100_000),
        );
        let mark_elem = if view.slot0_elem == Elem::Fire {
            Elem::Fire
        } else {
            Elem::Cryst
        };
        mark_move.cue_hint = if mark_elem == Elem::Fire {
            "铺笔意挂火"
        } else {
            "铺笔意挂冰"
        };
        mark_move.visual_tag = "inflict";
        mark_move.elem_hint = Some(mark_elem);
        mark_move.tactical_role = MoveTacticalRole::OpeningSetup {
            priority: 2,
            active: mark_alive,
        };
        out.push(mark_move);

        // Derived Ink Soul forms (always described with explicit MoveBlock when prerequisites are missing)
        let open_block = if !mark_alive {
            Some(MoveBlock::Prerequisite {
                hint: "需目标存在笔意状态方可施放起墨",
            })
        } else if state.stage >= 2 {
            Some(MoveBlock::AlreadyActive {
                hint: "已拉出墨魂，请施放收笔结算或重铺河山共影",
            })
        } else {
            view.sp_block(15_000)
        };
        let mut open_soul = MoveDescriptor::battle(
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
        open_soul.cue_hint = "起墨拉墨魂";
        open_soul.derived_policy_key = Some("si_ink_soul");
        open_soul.ergonomics_cost = 14;
        out.push(open_soul);

        let close_block = if !mark_alive || state.stage != 2 {
            Some(MoveBlock::Prerequisite {
                hint: "需先在笔意期间施放起墨拉出墨魂方可收笔",
            })
        } else {
            None
        };
        let mut close_soul = MoveDescriptor::battle(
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
        close_soul.cue_hint = "提前结真伤";
        close_soul.derived_policy_key = Some("si_ink_soul");
        close_soul.ergonomics_cost = 4;
        close_soul.waits_for_inflight_damage = true;
        out.push(close_soul);

        // Combo Skill: 成竹在胸 (strictly requires an unconsumed Cryo/Fire consumption prompt!)
        let combo_block = view.combo_prompt_block(
            "成竹在胸尚在冷却中",
            "需先消耗寒冷或灼热附着触发成竹在胸",
            0,
        );
        let mut combo = MoveDescriptor::combo(
            "combo",
            self.skills.combo,
            self.combo_cd_ms,
            340,
            880,
            Cue::ComboHit,
            combo_block,
        );
        combo.cue_hint = "高倍追击";
        out.push(combo);

        // Ultimate: 谁都不许扫兴
        let mut ult = MoveDescriptor::ultimate(
            "ult",
            self.skills.ultimate,
            self.ult_cd_ms,
            1350,
            920,
            [(240, Cue::UltStroke), (680, Cue::UltFinisher)],
            view.ult_block(),
        );
        ult.cue_hint = "增幅减冷却";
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
                    scope: TargetScope::Single,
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
                        fx.emit(WorldEffect::ApplyBuff(BuffRequest::self_atk(
                            "si_p2_atk",
                            "祀潜能攻刃",
                            val,
                            self.p2_dur_ms.max(10_000),
                        )));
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
                fx.emit(WorldEffect::ApplyBuff(BuffRequest::team_amp(
                    "si_ult_cryst_amp",
                    "流华寒冷增幅",
                    ElemFilter::Exact(Elem::Cryst),
                    self.ult_amp,
                    self.ult_amp_dur_ms,
                )));
                fx.emit(WorldEffect::ApplyBuff(BuffRequest::team_amp(
                    "si_ult_fire_amp",
                    "流华灼热增幅",
                    ElemFilter::Exact(Elem::Fire),
                    self.ult_amp,
                    self.ult_amp_dur_ms,
                )));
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
