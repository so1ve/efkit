use crate::combat::api::{ComboTriggerKind, Elem, HudBadgeSpec, TargetStateReq};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    AttackChainSpec, BuffRequest, BuffStat, BuffTarget, CombatFact, CompileView, DefaultRoleClass,
    ElemFilter, EnergySourceTag, FinalStrikeCapability, HitOrder, HitSkillKind, LocalMoveBuilder,
    MoveBlock, MoveDescriptor, OperatorId, OperatorKit, ScopedEffectEmitter, StartView,
    TargetScope, TeamStaticView, WorldEffect, WorldView, hash_remain_bucket,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    pub infusion_expires_ms: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleArm,
    ComboSpike,
    ComboShatter,
    UltGuard,
    UltSlash1,
    UltSlash2,
    UltSlash3,
}

#[derive(Clone)]
pub struct Kit {
    attack_chain: AttackChainSpec,
    battle_mirage_mult: f64,
    battle_sp_refund: f64,
    battle_usp: f64,
    infuse_dur_ms: u64,
    combo_cd_ms: u64,
    combo_spike: f64,
    combo_base_mult: f64,
    combo_per_layer_mult: f64,
    combo_usp_base: f64,
    combo_usp_per_layer: f64,
    vuln_per_layer: f64,
    vuln_dur_ms: u64,
    ult_vuln_rate: f64,
    ult_cd_ms: u64,
    ult_slash12_mult: f64,
    ult_slash3_mult: f64,
    ult_poise12: f64,
    ult_poise3: f64,
    heavy_bonus: f64,
    heavy_poise: u8,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::LastRite;
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView) -> Self {
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let vuln_per_layer = view.talent_val(0, "crystal_up", 0.0);
        let vuln_dur_sec = view.talent_val(0, "duration", 15.0);
        let ult_vuln_rate = view.talent_val(1, "rate", 1.0);

        Self {
            attack_chain: view.standard_attack_chain(Elem::Cryst),
            battle_mirage_mult: bb_val(&bbb, "atk_scale", 3.2),
            battle_sp_refund: bb_val(&bbb, "atb", 30.0),
            battle_usp: bb_val(&bbb, "usp", 16.0),
            infuse_dur_ms: (bb_val(&bbb, "duration", 15.0) * 1000.0).round() as u64,
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_spike: bb_val(&cbb, "atk_scale", 1.6),
            combo_base_mult: bb_val(&cbb, "atk_scale2", 1.6),
            combo_per_layer_mult: bb_val(&cbb, "atk_scale3", 2.4),
            combo_usp_base: bb_val(&cbb, "usp_base", 40.0),
            combo_usp_per_layer: bb_val(&cbb, "usp", 15.0),
            vuln_per_layer,
            vuln_dur_ms: (vuln_dur_sec * 1000.0).round() as u64,
            ult_vuln_rate,
            ult_cd_ms: view.ult_cd_ms(),
            ult_slash12_mult: bb_val(&ubb, "atk_scale", 4.0),
            ult_slash3_mult: bb_val(&ubb, "atk_scale2", 8.0),
            ult_poise12: bb_val(&ubb, "poise1", 5.0),
            ult_poise3: bb_val(&ubb, "poise2", 10.0),
            heavy_bonus: bb_val(&bbb, "atk_up", 0.0),
            heavy_poise: bb_val(&bbb, "poise", 0.0) as u8,
        }
    }

    fn accepts_team_sp_convert(&self) -> bool {
        false
    }

    fn default_role_class(&self, _view: TeamStaticView) -> DefaultRoleClass {
        DefaultRoleClass::PrimaryCore
    }

    fn combo_trigger(&self) -> ComboTriggerKind {
        ComboTriggerKind::TargetCrystThreeStacks
    }

    fn attack_chain_spec(&self, _state: &Self::State, _now_ms: u64) -> AttackChainSpec {
        self.attack_chain
    }

    fn controller_final_strike_effects(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
    ) -> FinalStrikeCapability {
        if state.infusion_expires_ms > view.combat_ms {
            FinalStrikeCapability::APPLIES_CRYST_INFLICTION
        } else {
            FinalStrikeCapability::NONE
        }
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
        hash_remain_bucket(state.infusion_expires_ms, now_ms, hasher);
    }

    fn describe_moves(
        &self,
        _state: &Self::State,
        view: WorldView<'_>,
        out: &mut LocalMoveBuilder<'_, Self::Cue>,
    ) {
        let occupy = if view.is_controlled() { 380 } else { 620 };
        let mut battle = MoveDescriptor::battle(
            "battle",
            "battle",
            100_000,
            160,
            occupy,
            Cue::BattleArm,
            view.sp_block(100_000),
        );
        battle.preserves_controller_chain = true;
        battle.continues_controller_swing = true;
        battle.cue_hint_key = "infused_inflict_cryst";
        battle.visual_tag = "inflict";
        battle.elem_hint = Some(Elem::Cryst);
        out.push(battle);

        let combo_block = if let Some(cd) = view.combo_cd_block() {
            Some(cd)
        } else if !view.any_target_inflict_at_least(Elem::Cryst, 3) {
            Some(MoveBlock::NeedsTargetState {
                state: TargetStateReq::CrystInflict,
                min_stacks: Some(3),
            })
        } else if view.active_combo_prompt.is_none() {
            Some(MoveBlock::MissingComboPrompt {
                unlock_by_final_strikes: 0,
                trigger: ComboTriggerKind::TargetCrystThreeStacks,
            })
        } else {
            None
        };
        let mut combo = MoveDescriptor::combo(
            "combo",
            "combo",
            self.combo_cd_ms,
            320,
            840,
            Cue::ComboSpike,
            combo_block,
        );
        combo.consumes_combo_prompt = true;
        combo.cue_hint_key = "consume_cryst_energy";
        out.push(combo);

        // 3 distinct slash impacts across post-cutscene greatsword combo!
        let mut ult = MoveDescriptor::ultimate(
            "ult",
            "ultimate",
            self.ult_cd_ms,
            1500,
            2020,
            [
                (0, Cue::UltGuard),
                (360, Cue::UltSlash1),
                (960, Cue::UltSlash2),
                (1720, Cue::UltSlash3),
            ],
            view.ult_block(),
        );
        ult.cue_hint_key = "high_cryst_slash";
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
            Cue::BattleArm => {
                state.infusion_expires_ms = view.combat_ms + self.infuse_dur_ms;
                fx.preserve_cast(self.infuse_dur_ms);
                if self.heavy_bonus > 0.0 {
                    fx.emit(WorldEffect::ApplyBuff(BuffRequest::new(
                        "last_rite_infusion",
                        BuffTarget::AllAllies,
                        BuffStat::FinalStrike {
                            poise: self.heavy_poise,
                        },
                        ElemFilter::All,
                        self.heavy_bonus,
                        self.infuse_dur_ms,
                    )));
                }
                fx.emit(WorldEffect::RefundCastSp {
                    sp_milli: (self.battle_sp_refund * 1000.0).round() as i64,
                });
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: (self.battle_usp * 1000.0).round() as i64,
                    source: EnergySourceTag::Battle,
                });
            }
            Cue::UltGuard => fx.emit(WorldEffect::ApplyBuff(BuffRequest::new(
                "last_rite_guard",
                BuffTarget::SelfOnly,
                BuffStat::DmgReduction,
                ElemFilter::All,
                1.0,
                2020,
            ))),
            Cue::ComboSpike => {
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Cryst,
                    self.combo_spike,
                    HitSkillKind::Combo,
                    "last_rite_spike",
                    0.0,
                )));
                fx.schedule_cue(320, Cue::ComboShatter);
            }
            Cue::ComboShatter => {
                let primary_layers = if view.target_inflict_elem == Some(Elem::Cryst) {
                    view.target_inflict_stacks
                } else {
                    0
                };
                let layers = view.max_target_inflict_stacks(Elem::Cryst);
                let consume_scope = if primary_layers >= layers {
                    TargetScope::PrimaryOnly
                } else {
                    TargetScope::SecondaryOnly
                };
                fx.emit(WorldEffect::ConsumeArtsInfliction {
                    max_stacks: 0,
                    filter: Some(Elem::Cryst),
                    emit_consume_fact: true,
                    scope: consume_scope,
                });
                if layers > 0 && self.vuln_per_layer > 0.0 {
                    fx.emit(WorldEffect::ApplyBuff(BuffRequest::enemy_vuln(
                        "last_rite_cryst_vuln",
                        ElemFilter::Exact(Elem::Cryst),
                        self.vuln_per_layer * (layers as f64),
                        self.vuln_dur_ms,
                    )));
                }
                let mult = self.combo_base_mult + self.combo_per_layer_mult * (layers as f64);
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Cryst,
                    mult,
                    HitSkillKind::Combo,
                    "combo",
                    15.0,
                )));
                let usp = self.combo_usp_base + f64::from(layers) * self.combo_usp_per_layer;
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: (usp * 1000.0).round() as i64,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::UltSlash1 | Cue::UltSlash2 | Cue::UltSlash3 => {
                let (mult, poise, label) = match cue {
                    Cue::UltSlash1 => (
                        self.ult_slash12_mult,
                        self.ult_poise12,
                        "last_rite_ult_slash_1",
                    ),
                    Cue::UltSlash2 => (
                        self.ult_slash12_mult,
                        self.ult_poise12,
                        "last_rite_ult_slash_2",
                    ),
                    Cue::UltSlash3 => (
                        self.ult_slash3_mult,
                        self.ult_poise3,
                        "last_rite_ult_slash_3",
                    ),
                    _ => unreachable!(),
                };
                let mut hit =
                    HitOrder::new(Elem::Cryst, mult, HitSkillKind::Ultimate, label, poise);
                hit.is_anchor_payoff = true;
                hit.finishes_ultimate = cue == Cue::UltSlash3;
                if self.ult_vuln_rate > 1.0 {
                    hit.elem_vuln_amp = Some((Elem::Cryst, self.ult_vuln_rate));
                }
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
        if let CombatFact::ArtsInflictionApplied {
            primary: _,
            elem: Elem::Cryst,
            new_stacks,
        } = *fact
            && new_stacks >= 3
        {
            fx.emit(WorldEffect::OpenComboOpportunity {
                trigger: ComboTriggerKind::TargetCrystThreeStacks,
                dur_combat_ms: 4000,
                consumed_stacks: new_stacks,
                elem: Some(Elem::Cryst),
            });
        }
        if matches!(fact, CombatFact::FinalStrikeImpact { .. })
            && state.infusion_expires_ms > view.combat_ms
        {
            state.infusion_expires_ms = 0;
            if self.heavy_bonus > 0.0 {
                fx.emit(WorldEffect::RemoveBuff {
                    key: "last_rite_infusion",
                });
            }
            fx.with_preserved_cast(HitSkillKind::Battle, true, |fx| {
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Cryst,
                    self.battle_mirage_mult,
                    HitSkillKind::Battle,
                    "last_rite_battle_mirage",
                    0.0,
                )));
                fx.emit(WorldEffect::ApplyArtsInfliction {
                    reaction_override: None,
                    elem: Elem::Cryst,
                    from_battle: true,
                    scope: TargetScope::PrimaryOnly,
                });
            });
            if self.vuln_per_layer > 0.0
                && view.target_inflict_elem.is_some_and(|e| e != Elem::Cryst)
            {
                fx.emit(WorldEffect::ApplyBuff(BuffRequest::enemy_vuln(
                    "last_rite_cryst_vuln",
                    ElemFilter::Exact(Elem::Cryst),
                    self.vuln_per_layer * f64::from(view.target_inflict_stacks),
                    self.vuln_dur_ms,
                )));
            }
        }
    }

    fn hud_badges(&self, state: &Self::State, view: WorldView<'_>, out: &mut Vec<HudBadgeSpec>) {
        if state.infusion_expires_ms > view.combat_ms {
            let rem = (state.infusion_expires_ms - view.combat_ms) as f64 / 1000.0;
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                operator_id: Self::OP.as_char_id().to_string(),
                element: Elem::Cryst,
                badge_key: "last_rite_infusion".to_string(),
                icon_slot: "battle".to_string(),
                stacks: Some(1),
                max_stacks: Some(1),
                secondary_stacks: None,
                remain_sec: Some(rem),
                total_sec: Some(self.infuse_dur_ms as f64 / 1000.0),
                value: None,
            });
        }
    }
}
