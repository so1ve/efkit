use crate::combat::api::{
    ComboTriggerKind, DerivedPolicyMeta, Elem, HudBadgeSpec, InstructionActionKind,
};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    AttackChainSpec, BuffRequest, CombatFact, CompileView, DefaultRoleClass, ElemFilter,
    EnergySourceTag, FormId, HitOrder, HitSkillKind, KitBuildProfile, LocalMoveBuilder, MoveBlock,
    MoveEntry, MoveFlags, MovePresentation, OperatorId,
    OperatorKit, PaletteExtraMove, ScenarioRequirements, ScopedEffectEmitter, StartView,
    TargetScope, TeamStaticView, TimedWindow, WorldEffect, WorldView,
};

const FORM_INK_OPEN: FormId = FormId::DERIVED_0;
const FORM_INK_CLOSE: FormId = FormId::DERIVED_1;

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    pub stage: u8,
    ink: TimedWindow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleMark,
    BattleInkOpen,
    BattleInkClose,
    ComboHit(u8),
    UltStroke,
    UltFinisher,
}

#[derive(Clone)]
pub struct Kit {
    attack_chain: AttackChainSpec,
    battle_mult: f64,
    ink_rate: f64,
    immobilize_ms: u64,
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
    const FORM_POLICIES: &'static [(FormId, super::DerivedPolicyFormMeta)] = &[
        (
            FORM_INK_OPEN,
            super::DerivedPolicyFormMeta::start("si_ink_soul"),
        ),
        (
            FORM_INK_CLOSE,
            super::DerivedPolicyFormMeta::continuation("si_ink_soul"),
        ),
    ];
    const DERIVED_FORMS: &'static [(FormId, &'static str)] = &[
        (FORM_INK_OPEN, "si_ink_open"),
        (FORM_INK_CLOSE, "si_ink_close"),
    ];
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView) -> Self {
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);
        let cd_reduce_sec = view.talent_val(0, "coolDown", 0.0).abs();

        Self {
            attack_chain: view.standard_attack_chain(Elem::Cryst),
            battle_mult: bbb["atk_scale"],
            immobilize_ms: (bbb["static_duration"] * 1000.0) as u64,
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

    fn default_role_class(&self, _view: TeamStaticView) -> DefaultRoleClass {
        DefaultRoleClass::PureSupport
    }

    fn build_profile(&self) -> KitBuildProfile {
        KitBuildProfile {
            slot0_combo_cd_reduce_ms: self.slot0_cd_reduce_ms,
            ..Default::default()
        }
    }

    fn scenario_requirements(&self) -> ScenarioRequirements {
        ScenarioRequirements::ALLOW_TARGET_KILL
    }

    fn combo_trigger(&self) -> ComboTriggerKind {
        ComboTriggerKind::CrystOrFireInflictConsumed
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
        let live_stage = if state.ink.is_active(now_ms) {
            state.stage
        } else {
            0
        };
        live_stage.hash(hasher);
        state.ink.hash_bucket(now_ms, hasher);
    }

    fn describe_moves(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        out: &mut LocalMoveBuilder<'_, Self::Cue>,
    ) {
        let mark_alive =
            view.target_damage_pool_remain_ms > 0 && state.ink.is_active(view.combat_ms);

        let mut mark_move = MoveEntry::battle(
            100_000,
            320,
            920,
            Cue::BattleMark,
            if mark_alive {
                Some(MoveBlock::AlreadyInStance { key: "si_ink_pool" })
            } else {
                view.sp_block(100_000)
            },
        );
        mark_move.mv.flags.insert(MoveFlags::OPENS_DAMAGE_POOL);

        out.push(mark_move);

        // Derived Ink Soul forms (always described with explicit MoveBlock when prerequisites are missing)
        let open_block = if !mark_alive {
            Some(MoveBlock::NeedsDamagePool)
        } else if state.stage >= 2 {
            Some(MoveBlock::AlreadyInStance { key: "si_ink_soul" })
        } else {
            view.sp_block(15_000)
        };
        let open_soul = MoveEntry::battle(15_000, 200, 460, Cue::BattleInkOpen, open_block)
            .with_form(FORM_INK_OPEN);


        out.push(open_soul);

        let close_block = if !mark_alive || state.stage != 2 {
            Some(MoveBlock::NeedsPriorState { key: "si_ink_soul" })
        } else {
            None
        };
        let mut close_soul = MoveEntry::battle(0, 180, 450, Cue::BattleInkClose, close_block)
            .with_form(FORM_INK_CLOSE);



        close_soul.mv.flags.insert(MoveFlags::SETTLES_DAMAGE_POOL);
        out.push(close_soul);

        let combo_block = view.combo_prompt_block(ComboTriggerKind::CrystOrFireInflictConsumed, 0);
        out.push(MoveEntry::combo(
            self.combo_cd_ms,
            340,
            880,
            Cue::ComboHit(view.active_combo_prompt.map_or(0, |p| p.consumed_stacks)),
            combo_block,
        ));

        out.push(MoveEntry::ultimate(
            self.ult_cd_ms,
            1350,
            920,
            [(240, Cue::UltStroke), (680, Cue::UltFinisher)],
            view.ult_block(),
        ));
    }

    fn describe_move_presentation(
        &self,
        _state: &Self::State,
        view: WorldView<'_>,
        form: FormId,
    ) -> MovePresentation {
        let mark_elem = if view.slot0_elem == Elem::Fire {
            Elem::Fire
        } else {
            Elem::Cryst
        };
        match form {
            FormId::BATTLE => MovePresentation {
                visual_tag: "inflict",
                elem_hint: Some(mark_elem),
                ..MovePresentation::battle(if mark_elem == Elem::Fire {
                    "open_ink_pool_fire"
                } else {
                    "open_ink_pool_cryst"
                })
            },
            FORM_INK_OPEN => MovePresentation {
                variant_key: Some("si_ink_open"),
                ..MovePresentation::new("si_ink_open", "battle_sub1", "open_ink_soul")
            },
            FORM_INK_CLOSE => MovePresentation {
                variant_key: Some("si_ink_close"),
                followup_parent_action: Some(InstructionActionKind::Battle),
                followup_parent_form: Some("si_ink_open"),
                ..MovePresentation::new("si_ink_close", "battle_sub1", "early_settle_pool")
            },
            FormId::COMBO => MovePresentation::combo("high_mult_followup"),
            FormId::ULTIMATE => MovePresentation::ultimate("amp_reduce_cd"),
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
            Cue::BattleMark => {
                state.stage = 1;
                state.ink.open(view.combat_ms, self.ink_dur_ms);
                fx.emit(WorldEffect::OpenDamageRecordingPool {
                    rate: self.ink_rate,
                    dur_combat_ms: self.ink_dur_ms,
                    key: "si_ink_pool",
                    expiry_hit_key: "pool_natural_settle",
                    expiry_poise: 5.0,
                });
                fx.emit(WorldEffect::SetTargetControl {
                    immobilize_ms: self.immobilize_ms,
                    slow_ms: 0,
                });
                let apply_elem = if view.slot0_elem == Elem::Fire {
                    Elem::Fire
                } else {
                    Elem::Cryst
                };
                fx.emit(WorldEffect::ApplyArtsInfliction {
                    reaction_override: None,
                    elem: apply_elem,
                    from_battle: true,
                    scope: TargetScope::PrimaryOnly,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Cryst,
                    self.battle_mult,
                    HitSkillKind::Battle,
                    "battle",
                    5.0,
                )));
            }
            Cue::BattleInkOpen => {
                if state.ink.is_active(view.combat_ms) {
                    state.stage = 2;
                }
            }
            Cue::BattleInkClose => {
                state.stage = 0;
                state.ink.clear();
                fx.emit(WorldEffect::CloseDamageRecordingPool {
                    poise: 5.0,
                    hit_key: "si_ink_close_settle",
                });
            }
            Cue::ComboHit(base_l) => {
                let eff_l = (base_l + u8::from(self.potential >= 5)).min(5);
                let mult = self.combo_base_mult + self.combo_per_layer_mult * (eff_l as f64);
                if self.p2_base_atk > 0.0 || self.p2_per_layer_atk > 0.0 {
                    let val = self.p2_base_atk + self.p2_per_layer_atk * (eff_l as f64);
                    if val > 0.0 {
                        fx.emit(WorldEffect::ApplyBuff(BuffRequest::self_atk(
                            "si_p2_atk",
                            val,
                            self.p2_dur_ms.max(10_000),
                        )));
                    }
                }
                let mut hit = HitOrder::new(Elem::Cryst, mult, HitSkillKind::Combo, "combo", 10.0);
                hit.hit_segments = 11;
                fx.emit(WorldEffect::DealHit(hit));
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: (self.combo_usp * 1000.0).round() as i64,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::UltStroke => {
                fx.emit(WorldEffect::ApplyBuff(BuffRequest::team_amp(
                    "si_ult_cryst_amp",
                    ElemFilter::Exact(Elem::Cryst),
                    self.ult_amp,
                    self.ult_amp_dur_ms,
                )));
                fx.emit(WorldEffect::ApplyBuff(BuffRequest::team_amp(
                    "si_ult_fire_amp",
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
                    "si_ult_stroke",
                    0.0,
                );
                stroke.hit_segments = 8;
                fx.emit(WorldEffect::DealHit(stroke));
            }
            Cue::UltFinisher => {
                let mut hit = HitOrder::new(
                    Elem::Cryst,
                    self.ult_final_mult,
                    HitSkillKind::Ultimate,
                    "si_ult_final",
                    20.0,
                );
                hit.finishes_ultimate = true;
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
        if matches!(fact, CombatFact::TargetDefeated) && view.target_damage_pool_remain_ms > 0 {
            // The linked soul shares the original pool and its remaining lifetime.
            state.stage = 2;
        }
        if let CombatFact::ArtsInflictionConsumed {
            elem: elem @ (Elem::Cryst | Elem::Fire),
            consumed_stacks,
            ..
        } = *fact
        {
            fx.emit(WorldEffect::OpenComboOpportunity {
                trigger: ComboTriggerKind::CrystOrFireInflictConsumed,
                dur_combat_ms: 4000,
                consumed_stacks,
                elem: Some(elem),
            });
        }
    }

    fn hud_badges(&self, state: &Self::State, view: WorldView<'_>, out: &mut Vec<HudBadgeSpec>) {
        if view.target_damage_pool_remain_ms > 0 {
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                operator_id: Self::OP.as_char_id().to_string(),
                element: Elem::Cryst,
                badge_key: if state.stage == 2 {
                    "si_ink_soul"
                } else {
                    "si_ink_pool"
                }
                .to_string(),
                icon_slot: "battle".to_string(),
                stacks: None,
                max_stacks: None,
                secondary_stacks: None,
                remain_sec: Some(view.target_damage_pool_remain_ms as f64 / 1000.0),
                total_sec: Some(self.ink_dur_ms as f64 / 1000.0),
                value: None,
            });
        }
    }

    fn derived_policies(&self, _view: TeamStaticView, out: &mut Vec<DerivedPolicyMeta>) {
        out.push(DerivedPolicyMeta {
            key: "si_ink_soul".to_string(),
            operator_id: Self::OP.as_char_id().to_string(),
        });
    }

    fn extra_palette_moves(&self, _view: TeamStaticView, out: &mut Vec<PaletteExtraMove>) {
        out.push(PaletteExtraMove {
            action: InstructionActionKind::Battle,
            form_id: "si_ink_open",
            variant_key: "si_ink_open",
            cue_hint_key: "open_ink_soul",
        });
        out.push(PaletteExtraMove {
            action: InstructionActionKind::Battle,
            form_id: "si_ink_close",
            variant_key: "si_ink_close",
            cue_hint_key: "early_settle_pool",
        });
    }
}
