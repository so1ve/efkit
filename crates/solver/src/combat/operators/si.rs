use crate::combat::api::{ComboTriggerKind, DerivedPolicyMeta, Elem, HudBadgeSpec, InstructionActionKind};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    AttackChainSpec, BuffRequest, CombatFact, CompileView, DefaultRoleClass,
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

    fn default_role_class(&self, _view: TeamStaticView) -> DefaultRoleClass {
        DefaultRoleClass::PureSupport
    }

    fn build_profile(&self) -> KitBuildProfile {
        KitBuildProfile {
            slot0_combo_cd_reduce_ms: self.slot0_cd_reduce_ms,
            ..Default::default()
        }
    }

    fn combo_trigger(&self) -> ComboTriggerKind {
        ComboTriggerKind::CrystOrFireInflictConsumed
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
            "battle",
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
        mark_move.cue_hint_key = if mark_elem == Elem::Fire {
            "open_ink_pool_fire"
        } else {
            "open_ink_pool_cryst"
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
            Some(MoveBlock::NeedsDamagePool)
        } else if state.stage >= 2 {
            Some(MoveBlock::AlreadyInStance {
                key: "si_ink_soul",
            })
        } else {
            view.sp_block(15_000)
        };
        let mut open_soul = MoveDescriptor::battle(
            "si_ink_open",
            "si_ink_open",
            15_000,
            200,
            460,
            Cue::BattleInkOpen,
            open_block,
        );
        open_soul.variant_key = Some("si_ink_open");
        open_soul.icon_kind = "battle_sub1";
        open_soul.cue_hint_key = "open_ink_soul";
        open_soul.derived_policy_key = Some("si_ink_soul");
        open_soul.ergonomics_cost = 14;
        out.push(open_soul);

        let close_block = if !mark_alive || state.stage != 2 {
            Some(MoveBlock::NeedsPriorState {
                key: "si_ink_soul",
            })
        } else {
            None
        };
        let mut close_soul = MoveDescriptor::battle(
            "si_ink_close",
            "si_ink_close",
            0,
            180,
            450,
            Cue::BattleInkClose,
            close_block,
        );
        close_soul.variant_key = Some("si_ink_close");
        close_soul.icon_kind = "battle_sub1";
        close_soul.cue_hint_key = "early_settle_pool";
        close_soul.derived_policy_key = Some("si_ink_soul");
        close_soul.ergonomics_cost = 4;
        close_soul.waits_for_inflight_damage = true;
        out.push(close_soul);

        // Combo Skill: 成竹在胸 (strictly requires an unconsumed Cryo/Fire consumption prompt!)
        let combo_block = view.combo_prompt_block(ComboTriggerKind::CrystOrFireInflictConsumed, 0);
        let mut combo = MoveDescriptor::combo(
            "combo",
            "combo",
            self.combo_cd_ms,
            340,
            880,
            Cue::ComboHit,
            combo_block,
        );
        combo.cue_hint_key = "high_mult_followup";
        out.push(combo);

        // Ultimate: 谁都不许扫兴
        let mut ult = MoveDescriptor::ultimate(
            "ult",
            "ultimate",
            self.ult_cd_ms,
            1350,
            920,
            [(240, Cue::UltStroke), (680, Cue::UltFinisher)],
            view.ult_block(),
        );
        ult.cue_hint_key = "amp_reduce_cd";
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
                        hit_key: "si_ink_overwrite_settle",
                    });
                }
                state.stage = 1;
                state.ink_expires_ms = view.combat_ms + self.ink_dur_ms;
                fx.emit(WorldEffect::OpenDamageRecordingPool {
                    rate: self.ink_rate,
                    dur_combat_ms: self.ink_dur_ms,
                    key: "si_ink_pool",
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
                    "battle",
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
                    hit_key: "si_ink_close_settle",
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
                            val,
                            self.p2_dur_ms.max(10_000),
                        )));
                    }
                }
                let mut hit = HitOrder::new(
                    Elem::Cryst,
                    mult,
                    HitSkillKind::Combo,
                    "combo",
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
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Cryst,
                    self.ult_final_mult,
                    HitSkillKind::Ultimate,
                    "si_ult_final",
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
                trigger: ComboTriggerKind::CrystOrFireInflictConsumed,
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
                operator_id: Self::OP.as_char_id().to_string(),
                element: Elem::Cryst,
                badge_key: if state.stage == 2 { "si_ink_soul" } else { "si_ink_pool" }.to_string(),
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
