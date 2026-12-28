use crate::combat::api::{
    ComboTriggerKind, DerivedPolicyMeta, Elem, HudBadgeSpec, InstructionActionKind, TargetStateReq,
};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    AttackChainSpec, BuffRequest, BuffStat, BuffTarget, CombatFact, CompileView, DefaultRoleClass,
    ElemFilter, EnergySourceTag, FormId, HitOrder, HitSkillKind, LocalMoveBuilder, MoveBlock,
    MoveEntry, MoveFlags, MovePresentation, OperatorId, OperatorKit,
    PaletteExtraMove, PhysAnomalyKind, PreciseWindow, ScopedEffectEmitter, StartView, TargetScope,
    TeamStaticView, TimedWindow, WorldEffect, WorldView,
};

const TIMER_CLAW: u8 = 0;
const FIRST_IMPACT_MS: u32 = 220;
const FIRST_RECOVERY_MS: u32 = 620;
const FOLLOWUP_MS: u64 = 4500;

const FORM_COMBO_P2: FormId = FormId::DERIVED_0;

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    combo2: PreciseWindow,
    boil_ready: TimedWindow,
    claw: TimedWindow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleSlash,
    ComboStage1,
    ComboStage2(bool),
    ClawBleedTick,
    UltCrimson(u8),
}

#[derive(Clone)]
pub struct Kit {
    attack_chain: AttackChainSpec,
    base_mult: f64,
    break_bonus_mult: f64,
    base_usp: f64,
    break_usp: f64,
    sp_return: f64,
    claw_dot_mult: f64,
    claw_dur_ms: u64,
    claw_vuln: f64,
    boil_mult: f64,
    boil_interval: u64,
    boil_heal: f64,
    poise: f64,
    combo_cd_ms: u64,
    combo1_mult: f64,
    combo2_base_mult: f64,
    combo2_per_layer_mult: f64,
    combo2_crit_rate: f64,
    combo2_crit_dmg: f64,
    ult_cd_ms: u64,
    ult_mult: [f64; 3],
    ult_crit_dmg: f64,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Rossi;
    const FORM_POLICIES: &'static [(FormId, super::DerivedPolicyFormMeta)] = &[(
        FORM_COMBO_P2,
        super::DerivedPolicyFormMeta::start("rossi_combo_p2"),
    )];
    const DERIVED_FORMS: &'static [(FormId, &'static str)] = &[(FORM_COMBO_P2, "rossi_combo_p2")];
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView) -> Self {
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let c1 = view.bb(SkillSlotKey::Combo, 0);
        let c2 = view.bb(SkillSlotKey::Combo, 1);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let claw_dot = view.talent_val(0, "atk_scale_bleed", 0.0);
        let claw_dur = view.talent_val(0, "duration_bleed", 15.0);
        let claw_vuln = view.talent_val(0, "damage_up", 0.0);
        let u_p5_scale = bb_val(&ubb, "potential_5_damage_scale", 1.0);

        Self {
            attack_chain: view.standard_attack_chain(Elem::Physical),
            base_mult: bb_val(&bbb, "atk_scale_1", 1.92),
            break_bonus_mult: bb_val(&bbb, "atk_scale_3", 2.88),
            base_usp: bb_val(&bbb, "usp_1", 15.0),
            break_usp: bb_val(&bbb, "usp_2", 10.0),
            sp_return: bb_val(
                &bbb,
                "atb_return",
                if view.potential >= 1 { 10.0 } else { 0.0 },
            ),
            claw_dot_mult: claw_dot,
            claw_dur_ms: (claw_dur * 1000.0).round() as u64,
            claw_vuln,
            boil_mult: view.modified_talent(1, SkillSlotKey::Battle, "bleed_critical_damage_scale"),
            boil_interval: (view.modified_talent(
                1,
                SkillSlotKey::Battle,
                "bleed_critical_damage_interval",
            ) * 1000.0) as u64,
            boil_heal: view.modified_talent(1, SkillSlotKey::Battle, "heal_scale"),
            poise: bbb["poise_2"],
            combo_cd_ms: view.combo_base_cd_ms(),
            combo1_mult: bb_val(&c1, "atk_scale", 1.5),
            combo2_base_mult: bb_val(&c2, "atk_scale_s", 3.0),
            combo2_per_layer_mult: bb_val(&c2, "damage_add", 1.8),
            combo2_crit_rate: bb_val(&c2, "crit_increase_rate", 0.25),
            combo2_crit_dmg: bb_val(&c2, "crit_damage_increase_rate", 0.50),
            ult_cd_ms: view.ult_cd_ms(),
            ult_mult: [
                ubb["display_atk_scale_1_max"],
                ubb["atk_scale_2"],
                ubb["atk_scale_3"],
            ]
            .map(|m| m * u_p5_scale),
            ult_crit_dmg: bb_val(&ubb, "crit_damage_up_to_bleed", 0.60)
                + bb_val(&ubb, "potential_5_critical_damage", 0.0),
        }
    }

    fn default_role_class(&self, _view: TeamStaticView) -> DefaultRoleClass {
        DefaultRoleClass::PrimaryCore
    }

    fn combo_trigger(&self) -> ComboTriggerKind {
        ComboTriggerKind::TargetBreakAndArtsInflict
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
        state.combo2.window.hash_bucket(now_ms, hasher);
        state.claw.hash_bucket(now_ms, hasher);
        state.boil_ready.hash_bucket(now_ms, hasher);
    }

    fn describe_moves(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        out: &mut LocalMoveBuilder<'_, Self::Cue>,
    ) {
        out.push(MoveEntry::battle(
            100_000,
            300,
            840,
            Cue::BattleSlash,
            view.sp_block(100_000),
        ));

        let in_p2 = state.combo2.window.is_active(view.combat_ms);
        let combo_block = if in_p2 {
            Some(MoveBlock::AlreadyInStance {
                key: "rossi_combo_p2",
            })
        } else if let Some(cd) = view.combo_cd_block() {
            Some(cd)
        } else if view.target_break_stacks == 0 || view.target_inflict_stacks == 0 {
            Some(MoveBlock::NeedsTargetState {
                state: TargetStateReq::BreakAndArtsInflict,
                min_stacks: None,
            })
        } else if view.active_combo_prompt.is_none() {
            Some(MoveBlock::MissingComboPrompt {
                unlock_by_final_strikes: 0,
                trigger: ComboTriggerKind::TargetBreakAndArtsInflict,
            })
        } else {
            None
        };
        out.push(MoveEntry::combo(
            self.combo_cd_ms,
            FIRST_IMPACT_MS,
            FIRST_RECOVERY_MS as u16,
            Cue::ComboStage1,
            combo_block,
        ));

        let precise = state.combo2.precise_remain_ms(view.combat_ms);
        let is_precise = precise.is_some();
        let mut c2 = MoveEntry::combo(
            0,
            260,
            740,
            // Allow <= 250ms tolerance window after first action recovery for precise linkage.
            Cue::ComboStage2(is_precise),
            if in_p2 {
                None
            } else {
                Some(MoveBlock::NeedsPriorState {
                    key: "rossi_combo_p1",
                })
            },
        )
        .with_form(FORM_COMBO_P2);
        c2.mv.precise_subwindow_ms = precise;
        c2.mv.flags.remove(MoveFlags::CONSUMES_COMBO_PROMPT);

        out.push(c2);

        out.push(MoveEntry::ultimate(
            self.ult_cd_ms,
            1400,
            1080,
            [
                (300, Cue::UltCrimson(0)),
                (660, Cue::UltCrimson(1)),
                (920, Cue::UltCrimson(2)),
            ],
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
            FormId::BATTLE => MovePresentation {
                visual_tag: "break",
                elem_hint: Some(Elem::Physical),
                ..MovePresentation::battle(if view.target_break_stacks > 0 {
                    "break_apply_scar"
                } else {
                    "apply_break"
                })
            },
            FormId::COMBO => MovePresentation::combo("followup_claw_mark"),
            FORM_COMBO_P2 => MovePresentation {
                variant_key: Some("rossi_combo_p2"),
                followup_parent_action: Some(InstructionActionKind::Combo),
                visual_tag: "break",
                elem_hint: Some(Elem::Physical),
                window_remain_ms: Some((state.combo2.window.remain_ms(view.combat_ms)).min(u64::from(u32::MAX)) as u32),
                followup_window_key: Some("rossi_combo_p2"),
                ..MovePresentation::new("rossi_combo_p2", "combo", "combo_p2_2_break")
            },
            FormId::ULTIMATE => MovePresentation::ultimate("high_crit_fire_burst"),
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
            Cue::BattleSlash => {
                let had_break = view.target_break_stacks > 0;
                let mut usp = self.base_usp;
                fx.emit(WorldEffect::PhysicalControl {
                    kind: super::PhysicalControl::Launch,
                    duration_ms: super::DEFAULT_LAUNCH_AIRBORNE_MS,
                    forced: false,
                    from_battle: true,
                });
                self.skill_hit(
                    state,
                    view,
                    HitOrder::new(
                        Elem::Physical,
                        self.base_mult,
                        HitSkillKind::Battle,
                        "battle",
                        5.0,
                    ),
                    fx,
                );
                if had_break {
                    self.skill_hit(
                        state,
                        view,
                        HitOrder::new(
                            Elem::Fire,
                            self.break_bonus_mult,
                            HitSkillKind::Battle,
                            "rossi_battle_wolf",
                            self.poise,
                        ),
                        fx,
                    );
                    usp += self.break_usp;
                    if self.sp_return > 0.0 {
                        fx.emit(WorldEffect::RefundCastSp {
                            sp_milli: (self.sp_return * 1000.0).round() as i64,
                        });
                    }
                    if self.claw_vuln > 0.0 {
                        state.claw.open(view.combat_ms, self.claw_dur_ms);
                        fx.emit(WorldEffect::ApplyBuff(BuffRequest::enemy_vuln(
                            "rossi_claw_phys_vuln",
                            ElemFilter::Exact(Elem::Physical),
                            self.claw_vuln,
                            self.claw_dur_ms,
                        )));
                        fx.emit(WorldEffect::ApplyBuff(BuffRequest::enemy_vuln(
                            "rossi_claw_fire_vuln",
                            ElemFilter::Exact(Elem::Fire),
                            self.claw_vuln,
                            self.claw_dur_ms,
                        )));
                        if self.claw_dot_mult > 0.0 {
                            fx.schedule_named_passive_cue(TIMER_CLAW, 1000, Cue::ClawBleedTick);
                        }
                    }
                }
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: (usp * 1000.0).round() as i64,
                    source: EnergySourceTag::Battle,
                });
            }
            Cue::ClawBleedTick => {
                if state.claw.expires_ms >= view.combat_ms {
                    fx.emit(WorldEffect::DealHit(HitOrder::new(
                        Elem::Physical,
                        self.claw_dot_mult,
                        HitSkillKind::Other,
                        "rossi_bleed",
                        0.0,
                    )));
                    if view.combat_ms + 1000 <= state.claw.expires_ms {
                        fx.schedule_named_passive_cue(TIMER_CLAW, 1000, Cue::ClawBleedTick);
                    }
                }
            }
            Cue::ComboStage1 => {
                let recovery_ms = u64::from(FIRST_RECOVERY_MS - FIRST_IMPACT_MS);
                state
                    .combo2
                    .open(view.combat_ms, FOLLOWUP_MS, recovery_ms + 250);
                self.skill_hit(
                    state,
                    view,
                    HitOrder::new(
                        Elem::Physical,
                        self.combo1_mult,
                        HitSkillKind::Combo,
                        "combo",
                        0.0,
                    ),
                    fx,
                );
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: 10_000,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::ComboStage2(precise) => {
                state.combo2 = PreciseWindow::default();
                let layers = view.target_inflict_stacks;
                if view.target_inflict_stacks > 0 {
                    fx.emit(WorldEffect::ConsumeArtsInfliction {
                        max_stacks: 0,
                        filter: None,
                        emit_consume_fact: true,
                        scope: TargetScope::PrimaryOnly,
                    });
                }
                fx.emit(WorldEffect::PhysicalControl {
                    kind: super::PhysicalControl::Launch,
                    duration_ms: super::DEFAULT_LAUNCH_AIRBORNE_MS,
                    forced: false,
                    from_battle: false,
                });
                if precise {
                    fx.emit(WorldEffect::AddBreakStacksDirectly { count: 1 });
                }

                let mult = self.combo2_base_mult + (layers as f64) * self.combo2_per_layer_mult;
                self.skill_hit(
                    state,
                    view,
                    HitOrder::new(
                        Elem::Physical,
                        mult,
                        HitSkillKind::Combo,
                        "rossi_combo_p2",
                        if precise { 10.0 } else { 5.0 },
                    ),
                    fx,
                );
                fx.emit(WorldEffect::ApplyBuff(BuffRequest::new(
                    "rossi_combo2_crit",
                    BuffTarget::SelfOnly,
                    BuffStat::CritRate,
                    ElemFilter::All,
                    self.combo2_crit_rate,
                    15_000,
                )));
                fx.emit(WorldEffect::ApplyBuff(BuffRequest::new(
                    "rossi_combo2_crit_dmg",
                    BuffTarget::SelfOnly,
                    BuffStat::CritDmg,
                    ElemFilter::All,
                    self.combo2_crit_dmg,
                    15_000,
                )));
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: 10_000,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::UltCrimson(n) => {
                let mut hit = HitOrder::new(
                    Elem::Fire,
                    self.ult_mult[usize::from(n)],
                    HitSkillKind::Ultimate,
                    "ultimate",
                    if n == 2 { 25.0 } else { 0.0 },
                );
                hit.hit_segments = if n == 0 { 25 } else { 1 };
                hit.is_anchor_payoff = n == 2;
                hit.finishes_ultimate = n == 2;
                hit.extra_crit_dmg = self.ult_crit_dmg;
                self.skill_hit(state, view, hit, fx);
                if n == 2 {
                    fx.emit(WorldEffect::ApplyArtsInfliction {
                        reaction_override: None,
                        elem: Elem::Fire,
                        from_battle: false,
                        scope: TargetScope::PrimaryOnly,
                    });
                }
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
            CombatFact::ArtsInflictionApplied {
                primary: true,
                elem,
                new_stacks,
            } if new_stacks > 0 && view.target_break_stacks > 0 => {
                fx.emit(WorldEffect::OpenComboOpportunity {
                    trigger: ComboTriggerKind::TargetBreakAndArtsInflict,
                    dur_combat_ms: 4000,
                    consumed_stacks: new_stacks,
                    elem: Some(elem),
                });
            }
            CombatFact::PhysAnomalyApplied {
                kind: PhysAnomalyKind::Break,
                new_break_stacks,
                ..
            } if new_break_stacks > 0 && view.target_inflict_stacks > 0 => {
                fx.emit(WorldEffect::OpenComboOpportunity {
                    trigger: ComboTriggerKind::TargetBreakAndArtsInflict,
                    dur_combat_ms: 4000,
                    consumed_stacks: view.target_inflict_stacks,
                    elem: view.target_inflict_elem,
                });
            }
            _ => {}
        }
    }

    fn hud_badges(&self, state: &Self::State, view: WorldView<'_>, out: &mut Vec<HudBadgeSpec>) {
        if state.combo2.window.is_active(view.combat_ms) {
            let rem = state.combo2.window.remain_ms(view.combat_ms) as f64 / 1000.0;
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                operator_id: Self::OP.as_char_id().to_string(),
                element: Elem::Fire,
                badge_key: "rossi_combo_p2".to_string(),
                icon_slot: "combo".to_string(),
                stacks: Some(1),
                max_stacks: Some(1),
                secondary_stacks: None,
                remain_sec: Some(rem),
                total_sec: Some(4.5),
                value: None,
            });
        }
    }

    fn derived_policies(&self, _view: TeamStaticView, out: &mut Vec<DerivedPolicyMeta>) {
        out.push(DerivedPolicyMeta {
            key: "rossi_combo_p2".to_string(),
            operator_id: Self::OP.as_char_id().to_string(),
        });
    }

    fn extra_palette_moves(&self, _view: TeamStaticView, out: &mut Vec<PaletteExtraMove>) {
        out.push(PaletteExtraMove {
            action: InstructionActionKind::Combo,
            form_id: "rossi_combo_p2",
            variant_key: "rossi_combo_p2",
            cue_hint_key: "combo_p2_2_break",
        });
    }
}

impl Kit {
    fn skill_hit(
        &self,
        state: &mut State,
        view: WorldView<'_>,
        hit: HitOrder,
        fx: &mut ScopedEffectEmitter<'_, Cue>,
    ) {
        let segments = hit.hit_segments;
        fx.emit(WorldEffect::DealHit(hit));
        if self.boil_mult == 0.0
            || !state.claw.is_active(view.combat_ms)
            || state.boil_ready.is_active(view.combat_ms)
            || view.runtime_crit_rate == 0.0
        {
            return;
        }
        state.boil_ready.open(view.combat_ms, self.boil_interval);
        let chance = 1.0 - (1.0 - view.runtime_crit_rate).powi(i32::from(segments));
        let weight = chance * if view.target_burning { 1.5 } else { 1.0 };
        fx.emit(WorldEffect::DealHit(HitOrder::new(
            Elem::Fire,
            weight * self.boil_mult,
            HitSkillKind::Other,
            "rossi_boil",
            0.0,
        )));
        fx.emit(WorldEffect::Heal {
            target: super::HealTarget::Slot(view.my_slot),
            amount: weight * self.boil_heal * f64::from(view.runtime_wisd),
            extra_ratio: 0.0,
            source: super::HitSkillKind::Other,
        });
    }
}
