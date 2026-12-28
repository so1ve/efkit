use crate::combat::api::{
    AttrKey, ComboTriggerKind, DerivedPolicyMeta, Elem, HudBadgeSpec, InstructionActionKind,
    TargetStateReq,
};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    AttackChainSpec, BuffRequest, CombatFact, CompileView, DefaultRoleClass, ElemFilter,
    EnergySourceTag, FormId, HitOrder, HitSkillKind, KitBuildProfile, LocalMoveBuilder, MoveBlock,
    MoveEntry, MoveFlags, MovePresentation, OperatorId, OperatorKit, PaletteExtraMove,
    PhysAnomalyKind, ScopedEffectEmitter, StartView, TeamStaticView, TimedWindow, WorldEffect,
    WorldView,
};

const FORM_CANCEL: FormId = FormId::DERIVED_0;

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    unit: TimedWindow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleDeployUnit,
    BattleCancelUnit,
    ComboFocusFire,
    Detonate,
    UltDirectSnipe,
}

#[derive(Clone)]
pub struct Kit {
    attack_chain: AttackChainSpec,
    shelter: [f64; 2],
    linger: u64,
    det_poise: f64,
    ult_poise: f64,
    cancel_mult: f64,
    cancel_amp: f64,
    cancel_poise: f64,
    combo_cd_ms: u64,
    combo_mult: f64,
    combo_unit_det_mult: f64,
    combo_unit_amp: f64,
    combo_usp: f64,
    ult_cd_ms: u64,
    ult_mult: f64,
    vuln_base: f64,
    vuln_per_will: f64,
    vuln_cap: f64,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Mimino;
    const FORM_POLICIES: &'static [(FormId, super::DerivedPolicyFormMeta)] = &[(
        FORM_CANCEL,
        super::DerivedPolicyFormMeta::start("mimino_unit_detonate"),
    )];
    const DERIVED_FORMS: &'static [(FormId, &'static str)] = &[(FORM_CANCEL, "mimino_cancel")];
    const FORM_ALIASES: &'static [(FormId, &'static [&'static str])] =
        &[(FORM_CANCEL, &["toggle", "cancel", "detonate"])];
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView) -> Self {
        let b1 = view.bb(SkillSlotKey::Battle, 0);
        let b2 = view.bb(SkillSlotKey::Battle, 1);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        Self {
            attack_chain: view.standard_attack_chain(Elem::Physical),
            shelter: [
                b2["Shelter_scale"] + view.talent_val(1, "Shelter_scale", 0.0),
                b1["Shelter_scale2"] + view.talent_val(1, "Shelter_scale2", 0.0),
            ],
            linger: (view.talent_val(1, "delaytime", 0.0) * 1000.0) as u64,
            det_poise: b1["poise2"],
            ult_poise: ubb["poise"],
            cancel_mult: bb_val(&b2, "atk_scale", 1.0),
            cancel_amp: bb_val(&b2, "physical_enhance", 0.07),
            cancel_poise: bb_val(&b2, "poise", 10.0),
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_mult: 22.0 * cbb["atk_scale"] + cbb["atk_scale2"],
            combo_unit_det_mult: bb_val(&b1, "atk_scale2", 2.0),
            combo_unit_amp: bb_val(&b1, "physical_enhance2", 0.10),
            combo_usp: bb_val(&cbb, "usp", 10.0),
            ult_cd_ms: view.ult_cd_ms(),
            ult_mult: ubb["atk_scale"] + 36.0 * ubb["atk_scale2"],
            vuln_base: bb_val(&ubb, "vulnerable_physical", 0.10),
            vuln_per_will: bb_val(&ubb, "will_up", 0.0002),
            vuln_cap: bb_val(&ubb, "vulnerable_physical", 0.10) + bb_val(&ubb, "will_max", 0.12),
        }
    }

    fn default_role_class(&self, _view: TeamStaticView) -> DefaultRoleClass {
        DefaultRoleClass::PureSupport
    }

    fn build_profile(&self) -> KitBuildProfile {
        KitBuildProfile {
            support_scaling_attrs: &[AttrKey::Will],
            ..Default::default()
        }
    }

    fn combo_trigger(&self) -> ComboTriggerKind {
        ComboTriggerKind::TargetControlledInZone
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
        state.unit.hash_bucket(now_ms, hasher);
    }

    fn describe_moves(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        out: &mut LocalMoveBuilder<'_, Self::Cue>,
    ) {
        let unit_live = state.unit.is_active(view.combat_ms);
        out.push(MoveEntry::battle(
            100_000,
            260,
            740,
            Cue::BattleDeployUnit,
            if unit_live {
                Some(MoveBlock::AlreadyInStance {
                    key: "mimino_unit_active",
                })
            } else {
                view.sp_block(100_000)
            },
        ));

        let cancel = MoveEntry::battle(
            50_000,
            260,
            720,
            Cue::BattleCancelUnit,
            if !unit_live {
                Some(MoveBlock::NeedsPriorState {
                    key: "mimino_unit_active",
                })
            } else {
                view.sp_block(50_000)
            },
        )
        .with_form(FORM_CANCEL);


        out.push(cancel);

        let cc_active = view.active_combo_prompt.is_some();
        let combo_block = if let Some(cd) = view.combo_cd_block() {
            Some(cd)
        } else if !unit_live {
            Some(MoveBlock::NeedsPriorState {
                key: "mimino_unit_active",
            })
        } else if !cc_active {
            Some(MoveBlock::NeedsTargetState {
                state: TargetStateReq::Controlled,
                min_stacks: None,
            })
        } else {
            None
        };
        let mut combo =
            MoveEntry::combo(self.combo_cd_ms, 260, 720, Cue::ComboFocusFire, combo_block);
        combo.mv.flags.set(
            MoveFlags::CONSUMES_COMBO_PROMPT,
            view.active_combo_prompt.is_some(),
        );
        out.push(combo);

        out.push(MoveEntry::ultimate(
            self.ult_cd_ms,
            1300,
            880,
            [(300, Cue::UltDirectSnipe)],
            view.ult_block(),
        ));
    }

    fn describe_move_presentation(
        &self,
        _state: &Self::State,
        _view: WorldView<'_>,
        form: FormId,
    ) -> MovePresentation {
        match form {
            FormId::BATTLE => {
                MovePresentation::new("mimino_deploy", "battle", "refund_half_sp_deploy")
            }
            FORM_CANCEL => MovePresentation {
                variant_key: Some("mimino_cancel"),
                ..MovePresentation::new("mimino_cancel", "battle_sub1", "half_sp_phys_amp")
            },
            FormId::COMBO => MovePresentation {
                visual_tag: "vuln",
                elem_hint: Some(Elem::Physical),
                ..MovePresentation::combo("detonate_phys_vuln")
            },
            FormId::ULTIMATE => MovePresentation {
                visual_tag: "break",
                elem_hint: Some(Elem::Physical),
                ..MovePresentation::ultimate("break_phys_vuln")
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
            Cue::BattleDeployUnit => {
                state.unit.open(view.combat_ms, 15_000);
                fx.emit(WorldEffect::RefundCastSp { sp_milli: 50_000 });
            }
            Cue::BattleCancelUnit | Cue::Detonate => {
                let enhanced = cue == Cue::Detonate;
                if !enhanced {
                    state.unit.clear();
                    fx.emit(WorldEffect::CloseComboOpportunity);
                }
                let (mult, poise, amp, duration, key) = if enhanced {
                    (
                        self.combo_unit_det_mult,
                        self.det_poise,
                        self.combo_unit_amp,
                        10000,
                        "mimino_armed",
                    )
                } else {
                    (
                        self.cancel_mult,
                        self.cancel_poise,
                        self.cancel_amp,
                        3000,
                        "mimino_cancel",
                    )
                };
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Physical,
                    mult,
                    HitSkillKind::Battle,
                    key,
                    poise,
                )));
                fx.emit(WorldEffect::ApplyPhysAnomaly {
                    kind: PhysAnomalyKind::Break,
                    applied_cc: false,
                    from_battle: true,
                    crush_mult_scale: 1.0,
                });
                fx.emit(WorldEffect::ApplyBuff(BuffRequest::team_amp(
                    "mimino_phys_amp",
                    ElemFilter::Exact(Elem::Physical),
                    amp,
                    duration + self.linger,
                )));
                fx.emit(WorldEffect::ApplyBuff(BuffRequest::new(
                    "mimino_shelter",
                    super::BuffTarget::AllAllies,
                    super::BuffStat::Shelter,
                    ElemFilter::All,
                    self.shelter[usize::from(enhanced)],
                    duration + self.linger,
                )));
                fx.emit(WorldEffect::ApplyStatusEffect {
                    kind: super::StatusEffectKind::Shelter,
                });
            }
            Cue::ComboFocusFire => {
                if state.unit.is_active(view.combat_ms) {
                    state.unit.clear();
                    fx.schedule_cue(1500, Cue::Detonate);
                }
                let mut shot = HitOrder::new(
                    Elem::Physical,
                    self.combo_mult,
                    HitSkillKind::Combo,
                    "combo",
                    5.0,
                );
                shot.hit_segments = 23;
                fx.emit(WorldEffect::DealHit(shot));
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: (self.combo_usp * 1000.0).round() as i64,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::UltDirectSnipe => {
                let vul = (self.vuln_base + (view.runtime_will as f64) * self.vuln_per_will)
                    .min(self.vuln_cap);
                fx.emit(WorldEffect::ApplyBuff(BuffRequest::enemy_vuln(
                    "mimino_ult_phys_vuln",
                    ElemFilter::Exact(Elem::Physical),
                    vul,
                    12_000,
                )));
                fx.emit(WorldEffect::PhysicalControl {
                    kind: super::PhysicalControl::Launch,
                    duration_ms: 600,
                    forced: true,
                    from_battle: false,
                });
                let mut hit = HitOrder::new(
                    Elem::Physical,
                    self.ult_mult,
                    HitSkillKind::Ultimate,
                    "ultimate",
                    self.ult_poise,
                );
                hit.hit_segments = 37;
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
        if !state.unit.is_active(view.combat_ms) {
            return;
        }
        if matches!(fact, CombatFact::TargetControlApplied) {
            fx.emit(WorldEffect::OpenComboOpportunity {
                trigger: ComboTriggerKind::TargetControlledInZone,
                dur_combat_ms: 4000,
                consumed_stacks: 1,
                elem: None,
            });
        }
    }

    fn hud_badges(&self, state: &Self::State, view: WorldView<'_>, out: &mut Vec<HudBadgeSpec>) {
        if state.unit.is_active(view.combat_ms) {
            let rem = state.unit.remain_ms(view.combat_ms) as f64 / 1000.0;
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                operator_id: Self::OP.as_char_id().to_string(),
                element: Elem::Physical,
                badge_key: "mimino_unit".to_string(),
                icon_slot: "battle".to_string(),
                stacks: Some(1),
                max_stacks: Some(1),
                secondary_stacks: None,
                remain_sec: Some(rem),
                total_sec: Some(15.0),
                value: None,
            });
        }
    }

    fn derived_policies(&self, _view: TeamStaticView, out: &mut Vec<DerivedPolicyMeta>) {
        out.push(DerivedPolicyMeta {
            key: "mimino_unit_detonate".to_string(),
            operator_id: Self::OP.as_char_id().to_string(),
        });
    }

    fn extra_palette_moves(&self, _view: TeamStaticView, out: &mut Vec<PaletteExtraMove>) {
        out.push(PaletteExtraMove {
            action: InstructionActionKind::Battle,
            form_id: "mimino_cancel",
            variant_key: "mimino_cancel",
            cue_hint_key: "half_sp_phys_amp",
        });
    }
}
