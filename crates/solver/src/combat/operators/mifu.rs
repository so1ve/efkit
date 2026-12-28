use crate::combat::api::{
    ComboTriggerKind, DerivedPolicyMeta, Elem, HudBadgeSpec, InstructionActionKind, TargetStateReq,
};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    AttackChainSpec, BuffRequest, CompileView, DefaultRoleClass, ElemFilter, EnergySourceTag,
    FormId, HitOrder, HitSkillKind, LocalMoveBuilder, MoveBlock, MoveEntry, MovePresentation, OperatorId, OperatorKit, PaletteExtraMove, PhysAnomalyKind,
    ScopedEffectEmitter, StartView, TeamStaticView, WorldEffect, WorldView, hash_remain_bucket,
};

const FORM_S2: FormId = FormId::DERIVED_0;
const FORM_S3: FormId = FormId::DERIVED_1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
enum ChainSource {
    #[default]
    Battle,
    Combo,
    Ultimate,
}

impl ChainSource {
    #[inline]
    const fn policy_key(self) -> &'static str {
        match self {
            Self::Battle => "mifu_battle_chain",
            Self::Combo => "mifu_combo_chain",
            Self::Ultimate => "mifu_ult_chain",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct State {
    shield_ready_ms: u64,
    pub stage: u8,
    pub stage_expires_ms: u64,
    chain_source: ChainSource,
}

impl Default for State {
    fn default() -> Self {
        Self {
            shield_ready_ms: 0,
            stage: 1,
            stage_expires_ms: 0,
            chain_source: ChainSource::Battle,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleStage1,
    BattleStage2,
    BattleStage3,
    ComboPunch,
    UltStrike1,
    UltStrike2,
}

#[derive(Clone)]
pub struct Kit {
    attack_chain: AttackChainSpec,
    s1_mult: f64,
    s2_mult: f64,
    s3_mult: f64,
    s3_vuln_mult: f64,
    combo_cd_ms: u64,
    combo_mult: f64,
    combo_usp: f64,
    vuln_rate: f64,
    vuln_dur_ms: u64,
    p3_atk_up: f64,
    shield_ratio: f64,
    shield_ms: u64,
    shield_cd: u64,
    ult_poise: f64,
    ult_cd_ms: u64,
    ult_hit1_mult: f64,
    ult_hit2_mult: f64,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Mifu;
    const SELF_REACTION_FORMS: u16 = FORM_S2.local_bit();
    fn form_policy(&self, state: &State, now: u64, form: FormId) -> Option<super::DerivedPolicyFormMeta> {
        let key = if state.stage > 1 && state.stage_expires_ms > now {
            state.chain_source.policy_key()
        } else { ChainSource::Battle.policy_key() };
        match form {
            FORM_S2 => Some(super::DerivedPolicyFormMeta::start(key)),
            FORM_S3 => Some(super::DerivedPolicyFormMeta::continuation(key)),
            _ => None,
        }
    }
    const DERIVED_FORMS: &'static [(FormId, &'static str)] =
        &[(FORM_S2, "mifu_s2"), (FORM_S3, "mifu_s3")];
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView) -> Self {
        let b1 = view.bb(SkillSlotKey::Battle, 0);
        let b2 = view.bb(SkillSlotKey::Battle, 1);
        let b3 = view.bb(SkillSlotKey::Battle, 2);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let crush_add = view.talent_val(0, "crushmultiadd_talent", 0.0);

        Self {
            attack_chain: view.standard_attack_chain(Elem::Physical),
            s1_mult: bb_val(&b1, "atk_scale", 1.5),
            s2_mult: 2.0 * b2["atk_scale"] + b2["atk_scale2"],
            s3_mult: bb_val(&b3, "atk_scale", 6.0),
            s3_vuln_mult: 1.0 + crush_add,
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_mult: bb_val(&cbb, "display_atk_scale", 2.5),
            combo_usp: bb_val(&cbb, "usp", 10.0),
            vuln_rate: bb_val(&cbb, "rate", 0.05) + bb_val(&cbb, "extra_effect", 0.0),
            vuln_dur_ms: ((bb_val(&cbb, "duration", 16.0) + bb_val(&cbb, "extra_time", 0.0))
                * 1000.0)
                .round() as u64,
            shield_ratio: view.talent_val(1, "talent_shield_hppercent", 0.0),
            shield_ms: (view.modified_talent(1, SkillSlotKey::Combo, "talent_shield_duration")
                * 1000.0) as u64,
            shield_cd: (view.modified_talent(1, SkillSlotKey::Combo, "talent_shield_cd") * 1000.0)
                as u64,
            ult_poise: ubb["poise2"],
            p3_atk_up: bb_val(
                &cbb,
                "potential_addattack_effect",
                if view.potential >= 3 { 0.06 } else { 0.0 },
            ),
            ult_cd_ms: view.ult_cd_ms(),
            ult_hit1_mult: bb_val(&ubb, "atk_scale", 2.03),
            ult_hit2_mult: bb_val(&ubb, "atk_scale2", 4.97),
        }
    }

    fn default_role_class(&self, _view: TeamStaticView) -> DefaultRoleClass {
        DefaultRoleClass::PrimaryCore
    }

    fn combo_trigger(&self) -> ComboTriggerKind {
        ComboTriggerKind::TargetThreeArmorBreak
    }

    fn attack_chain_spec(&self, _state: &Self::State, _now_ms: u64) -> AttackChainSpec {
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
        let live_stage = if state.stage_expires_ms > now_ms {
            state.stage
        } else {
            0
        };
        live_stage.hash(hasher);
        if live_stage > 1 {
            state.chain_source.hash(hasher);
        }
        hash_remain_bucket(state.shield_ready_ms, now_ms, hasher);
        hash_remain_bucket(state.stage_expires_ms, now_ms, hasher);
    }

    fn describe_moves(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        out: &mut LocalMoveBuilder<'_, Self::Cue>,
    ) {
        let eff_stage = if state.stage > 1 && state.stage_expires_ms > view.combat_ms {
            state.stage
        } else {
            1
        };


        out.push(MoveEntry::battle(
            100_000,
            260,
            720,
            Cue::BattleStage1,
            if eff_stage != 1 {
                Some(MoveBlock::AlreadyInStance {
                    key: "mifu_chain_window",
                })
            } else {
                view.sp_block(100_000)
            },
        ));

        let s2 = MoveEntry::battle(
            50_000,
            280,
            760,
            Cue::BattleStage2,
            if eff_stage != 2 {
                Some(MoveBlock::NeedsPriorState {
                    key: "mifu_s2_window",
                })
            } else {
                view.sp_block(50_000)
            },
        )
        .with_form(FORM_S2);

        out.push(s2);

        let s3 = MoveEntry::battle(
            50_000,
            340,
            880,
            Cue::BattleStage3,
            if eff_stage != 3 {
                Some(MoveBlock::NeedsPriorState {
                    key: "mifu_s3_window",
                })
            } else {
                view.sp_block(50_000)
            },
        )
        .with_form(FORM_S3);

        out.push(s3);

        let combo_block = if let Some(cd) = view.combo_cd_block() {
            Some(cd)
        } else if view.target_break_stacks < 3 {
            Some(MoveBlock::NeedsTargetState {
                state: TargetStateReq::ArmorBreak,
                min_stacks: Some(3),
            })
        } else if view.active_combo_prompt.is_none() {
            Some(MoveBlock::MissingComboPrompt {
                unlock_by_final_strikes: 0,
                trigger: ComboTriggerKind::TargetThreeArmorBreak,
            })
        } else {
            None
        };
        out.push(MoveEntry::combo(
            self.combo_cd_ms,
            260,
            720,
            Cue::ComboPunch,
            combo_block,
        ));

        out.push(MoveEntry::ultimate(
            self.ult_cd_ms,
            1350,
            920,
            [(240, Cue::UltStrike1), (660, Cue::UltStrike2)],
            view.ult_block(),
        ));
    }

    fn describe_move_presentation(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        form: FormId,
    ) -> MovePresentation {
        match form {
            FormId::BATTLE => MovePresentation::new("mifu_s1", "battle", "refund_half_sp_s2"),
            FORM_S2 => MovePresentation {
                variant_key: Some("mifu_s2"),
                followup_parent_action: Some(InstructionActionKind::Battle),
                visual_tag: "crush",
                elem_hint: Some(Elem::Physical),
                window_remain_ms: Some((state.stage_expires_ms.saturating_sub(view.combat_ms)).min(u64::from(u32::MAX)) as u32),
                followup_window_key: Some("mifu_s2"),
                ..MovePresentation::new(
                    "mifu_s2",
                    "battle_sub1",
                    if view.target_break_stacks >= 3 {
                        "consume_3_break_s3"
                    } else {
                        "half_sp_crush"
                    },
                )
            },
            FORM_S3 => MovePresentation {
                variant_key: Some("mifu_s3"),
                followup_parent_action: Some(InstructionActionKind::Battle),
                followup_parent_form: Some("mifu_s2"),
                window_remain_ms: Some((state.stage_expires_ms.saturating_sub(view.combat_ms)).min(u64::from(u32::MAX)) as u32),
                followup_window_key: Some("mifu_s3"),
                ..MovePresentation::new("mifu_s3", "battle_sub2", "half_sp_s3_slash")
            },
            FormId::COMBO => MovePresentation {
                visual_tag: "vuln",
                elem_hint: Some(Elem::Physical),
                ..MovePresentation::combo("apply_phys_vuln_window")
            },
            FormId::ULTIMATE => MovePresentation {
                visual_tag: "break",
                elem_hint: Some(Elem::Physical),
                ..MovePresentation::ultimate("break_open_s2")
            },
            _ => unreachable!("unknown move form"),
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
            Cue::BattleStage1 => {
                state.stage = 2;
                state.stage_expires_ms = view.combat_ms + 12_000;
                state.chain_source = ChainSource::Battle;
                fx.emit(WorldEffect::RefundCastSp { sp_milli: 50_000 });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Physical,
                    self.s1_mult,
                    HitSkillKind::Battle,
                    "mifu_s1",
                    10.0,
                )));
            }
            Cue::BattleStage2 => {
                let can_open_sky = view.target_break_stacks >= 3;
                fx.emit(WorldEffect::ApplyPhysAnomaly {
                    kind: PhysAnomalyKind::Crush,
                    applied_cc: false,
                    from_battle: true,
                    crush_mult_scale: 1.0,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Physical,
                    self.s2_mult,
                    HitSkillKind::Battle,
                    "mifu_s2",
                    5.0,
                )));
                if can_open_sky {
                    state.stage = 3;
                    state.stage_expires_ms = view.combat_ms + 12_000;
                } else {
                    state.stage = 1;
                    state.stage_expires_ms = 0;
                    state.chain_source = ChainSource::Battle;
                }
            }
            Cue::BattleStage3 => {
                state.stage = 1;
                state.stage_expires_ms = 0;
                state.chain_source = ChainSource::Battle;
                let has_vuln = view.target_staggered || view.target_has_vuln(Elem::Physical);
                let mult = self.s3_mult * if has_vuln { self.s3_vuln_mult } else { 1.0 };
                let hit = HitOrder::new(Elem::Physical, mult, HitSkillKind::Other, "mifu_s3", 10.0);
                fx.emit(WorldEffect::DealPhysicalReaction {
                    kind: PhysAnomalyKind::Crush,
                    hit,
                });
            }
            Cue::ComboPunch => {
                state.stage = 2;
                state.stage_expires_ms = view.combat_ms + 12_000;
                state.chain_source = ChainSource::Combo;
                fx.emit(WorldEffect::ApplyBuff(BuffRequest::enemy_vuln(
                    "mifu_phys_vuln",
                    ElemFilter::Exact(Elem::Physical),
                    self.vuln_rate,
                    self.vuln_dur_ms,
                )));
                if self.shield_ratio > 0.0 && view.combat_ms >= state.shield_ready_ms {
                    state.shield_ready_ms = view.combat_ms + self.shield_cd;
                    fx.emit(WorldEffect::Shield {
                        target: super::ShieldTarget::SelfOnly,
                        attack: 0.0,
                        amount: f64::from(view.max_hp) * self.shield_ratio,
                        duration_ms: self.shield_ms,
                    });
                    if self.p3_atk_up > 0.0 {
                        fx.emit(WorldEffect::ApplyBuff(BuffRequest::self_atk(
                            "mifu_p3_atk",
                            self.p3_atk_up,
                            20_000,
                        )));
                    }
                }
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Physical,
                    self.combo_mult,
                    HitSkillKind::Combo,
                    "combo",
                    10.0,
                )));
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: (self.combo_usp * 1000.0).round() as i64,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::UltStrike1 => {
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Physical,
                    self.ult_hit1_mult,
                    HitSkillKind::Ultimate,
                    "mifu_ult_dash",
                    0.0,
                )));
                fx.emit(WorldEffect::PhysicalControl {
                    kind: super::PhysicalControl::Launch,
                    duration_ms: 420,
                    forced: true,
                    from_battle: false,
                });
            }
            Cue::UltStrike2 => {
                state.stage = 2;
                state.stage_expires_ms = view.combat_ms + 12_000;
                state.chain_source = ChainSource::Ultimate;
                let mut hit = HitOrder::new(
                    Elem::Physical,
                    self.ult_hit2_mult,
                    HitSkillKind::Ultimate,
                    "mifu_ult_slam",
                    self.ult_poise,
                );
                hit.finishes_ultimate = true;
                hit.is_anchor_payoff = true;
                fx.emit(WorldEffect::DealHit(hit));
            }
        }
    }

    fn on_fact(
        &self,
        _state: &mut Self::State,
        fact: &super::CombatFact,
        _view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    ) {
        if let super::CombatFact::PhysAnomalyApplied {
            kind: PhysAnomalyKind::Break,
            new_break_stacks,
            ..
        } = *fact
            && new_break_stacks >= 3
        {
            fx.emit(WorldEffect::OpenComboOpportunity {
                trigger: ComboTriggerKind::TargetThreeArmorBreak,
                dur_combat_ms: 4000,
                consumed_stacks: new_break_stacks,
                elem: Some(Elem::Physical),
            });
        }
    }

    fn hud_badges(&self, state: &Self::State, view: WorldView<'_>, out: &mut Vec<HudBadgeSpec>) {
        if state.stage > 1 && state.stage_expires_ms > view.combat_ms {
            let rem = (state.stage_expires_ms - view.combat_ms) as f64 / 1000.0;
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                operator_id: Self::OP.as_char_id().to_string(),
                element: Elem::Physical,
                badge_key: if state.stage == 3 {
                    "mifu_s3"
                } else {
                    "mifu_s2"
                }
                .to_string(),
                icon_slot: "battle".to_string(),
                stacks: Some(state.stage),
                max_stacks: Some(3),
                secondary_stacks: None,
                remain_sec: Some(rem),
                total_sec: Some(12.0),
                value: None,
            });
        }
    }

    fn derived_policies(&self, _view: TeamStaticView, out: &mut Vec<DerivedPolicyMeta>) {
        out.push(DerivedPolicyMeta {
            key: "mifu_battle_chain".to_string(),
            operator_id: Self::OP.as_char_id().to_string(),
        });
        out.push(DerivedPolicyMeta {
            key: "mifu_combo_chain".to_string(),
            operator_id: Self::OP.as_char_id().to_string(),
        });
        out.push(DerivedPolicyMeta {
            key: "mifu_ult_chain".to_string(),
            operator_id: Self::OP.as_char_id().to_string(),
        });
    }

    fn extra_palette_moves(&self, _view: TeamStaticView, out: &mut Vec<PaletteExtraMove>) {
        out.push(PaletteExtraMove {
            action: InstructionActionKind::Battle,
            form_id: "mifu_s2",
            variant_key: "mifu_s2",
            cue_hint_key: "half_sp_crush",
        });
        out.push(PaletteExtraMove {
            action: InstructionActionKind::Battle,
            form_id: "mifu_s3",
            variant_key: "mifu_s3",
            cue_hint_key: "half_sp_s3_slash",
        });
    }
}
