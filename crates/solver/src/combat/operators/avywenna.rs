use crate::combat::api::{ComboTriggerKind, Elem, HudBadgeSpec};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    AttackChainSpec, BuffRequest, CombatFact, CompileView, DefaultRoleClass, ElemFilter,
    EnergySourceTag, FormId, HitOrder, HitSkillKind, LocalMoveBuilder, MoveEntry, MovePresentation, OperatorId, OperatorKit, ScopedEffectEmitter, StartView, TargetScope,
    TeamStaticView, WorldEffect, WorldView,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    batches: [u64; 2],
    strong_until: u64,
}
impl State {
    fn active(&self, now: u64) -> (u8, bool) {
        (
            3 * self.batches.iter().filter(|&&end| end > now).count() as u8,
            self.strong_until > now,
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleRecall,
    ComboDeploy,
    UltDropLance,
}

#[derive(Clone)]
pub struct Kit {
    attack_chain: AttackChainSpec,
    base_mult: f64,
    per_lance_mult: f64,
    strong_lance_mult: f64,
    usp_per_lance: f64,
    combo_cd_ms: u64,
    combo_mult: f64,
    combo_usp: f64,
    ult_cd_ms: u64,
    ult_mult: f64,
    ult_vuln: f64,
    durations: [u64; 2],
    recall_scale: f64,
    poise: [f64; 4],
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Avywenna;
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView) -> Self {
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let usp_per_l = view.modified_talent(0, SkillSlotKey::Battle, "talent0_usp");
        let ult_vul = view.talent_val(1, "pulse_vul_rate", 0.0);

        Self {
            attack_chain: view.standard_attack_chain(Elem::Physical),
            base_mult: bb_val(&bbb, "atk_scale", 1.5),
            per_lance_mult: bb_val(&bbb, "atk_scale_lance", 1.68),
            strong_lance_mult: bb_val(&bbb, "atk_scale_lance_ult", 4.32),
            usp_per_lance: usp_per_l,
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_mult: bb_val(&cbb, "atk_scale", 3.8),
            combo_usp: bb_val(&cbb, "usp", 10.0),
            ult_cd_ms: view.ult_cd_ms(),
            ult_mult: bb_val(&ubb, "atk_scale", 9.5),
            ult_vuln: ult_vul,
            durations: [
                ((cbb["lance_duration"] + bb_val(&cbb, "potential_2", 0.0)) * 1000.0) as u64,
                ((ubb["lance_duration_ult"] + bb_val(&ubb, "potential_2", 0.0)) * 1000.0) as u64,
            ],
            recall_scale: bb_val(&bbb, "potential_5_rate", 1.0),
            poise: [
                bbb["poise"],
                bbb["poise_lance"],
                bbb["poise_lance_ult"],
                ubb["poise"],
            ],
        }
    }

    fn default_role_class(&self, _view: TeamStaticView) -> DefaultRoleClass {
        DefaultRoleClass::SubCore
    }

    fn combo_trigger(&self) -> ComboTriggerKind {
        ComboTriggerKind::FinalStrikePulseInflictOrConduct
    }

    fn attack_chain_spec(&self, _state: &Self::State, _now_ms: u64) -> AttackChainSpec {
        self.attack_chain
    }

    fn initial_state(&self, _start: StartView) -> Self::State {
        State::default()
    }

    fn describe_moves(
        &self,
        _state: &Self::State,
        view: WorldView<'_>,
        out: &mut LocalMoveBuilder<'_, Self::Cue>,
    ) {
        let battle =
            MoveEntry::battle(100_000, 300, 840, Cue::BattleRecall, view.sp_block(100_000));

        out.push(battle);

        let combo_block =
            view.combo_prompt_block(ComboTriggerKind::FinalStrikePulseInflictOrConduct, 1);
        out.push(MoveEntry::combo(
            self.combo_cd_ms,
            260,
            720,
            Cue::ComboDeploy,
            combo_block,
        ));

        out.push(MoveEntry::ultimate(
            self.ult_cd_ms,
            1300,
            880,
            [(320, Cue::UltDropLance)],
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
            FormId::BATTLE => {
                MovePresentation::battle(if state.active(view.combat_ms) != (0, false) {
                    "recall_spears"
                } else {
                    "throw_spear"
                })
            }
            FormId::COMBO => MovePresentation::combo("deploy_spears"),
            FormId::ULTIMATE => MovePresentation {
                visual_tag: "shred",
                elem_hint: Some(Elem::Pulse),
                ..MovePresentation::ultimate("drop_spear_shred")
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
            Cue::BattleRecall => {
                let (ordinary, strong) = state.active(view.combat_ms);
                let total_recalled = ordinary + u8::from(strong);
                if self.usp_per_lance > 0.0 && total_recalled > 0 {
                    fx.emit(WorldEffect::GrantSelfEnergy {
                        amount_milli: ((total_recalled as f64) * self.usp_per_lance * 1000.0)
                            .round() as i64,
                        source: EnergySourceTag::Battle,
                    });
                }
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Pulse,
                    self.base_mult,
                    HitSkillKind::Battle,
                    "battle",
                    self.poise[0],
                )));
                let scale = if view.target_has_vuln(Elem::Pulse) {
                    self.recall_scale
                } else {
                    1.0
                };
                for _ in 0..ordinary {
                    fx.emit(WorldEffect::DealHit(HitOrder::new(
                        Elem::Pulse,
                        self.per_lance_mult * scale,
                        HitSkillKind::Battle,
                        "avywenna_lance",
                        self.poise[1],
                    )));
                }
                if strong {
                    fx.emit(WorldEffect::DealHit(HitOrder::new(
                        Elem::Pulse,
                        self.strong_lance_mult * scale,
                        HitSkillKind::Battle,
                        "avywenna_strong_lance",
                        self.poise[2],
                    )));
                    fx.emit(WorldEffect::ApplyArtsInfliction {
                        reaction_override: None,
                        elem: Elem::Pulse,
                        from_battle: true,
                        scope: TargetScope::PrimaryOnly,
                    });
                }
                *state = State::default();
            }
            Cue::ComboDeploy => {
                state.batches.rotate_left(1);
                state.batches[1] = view.combat_ms + self.durations[0];
                let extra = if self.usp_per_lance > 0.0 {
                    3.0 * self.usp_per_lance
                } else {
                    0.0
                };
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Pulse,
                    self.combo_mult,
                    HitSkillKind::Combo,
                    "combo",
                    10.0,
                )));
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: ((self.combo_usp + extra) * 1000.0).round() as i64,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::UltDropLance => {
                state.strong_until = view.combat_ms + self.durations[1];
                if self.usp_per_lance > 0.0 {
                    fx.emit(WorldEffect::GrantSelfEnergy {
                        amount_milli: (self.usp_per_lance * 1000.0).round() as i64,
                        source: EnergySourceTag::TalentScaled,
                    });
                }
                if self.ult_vuln > 0.0 {
                    fx.emit(WorldEffect::ApplyBuff(BuffRequest::enemy_vuln(
                        "avywenna_pulse_vuln",
                        ElemFilter::Exact(Elem::Pulse),
                        self.ult_vuln,
                        10_000,
                    )));
                }

                let mut hit = HitOrder::new(
                    Elem::Pulse,
                    self.ult_mult,
                    HitSkillKind::Ultimate,
                    "ultimate",
                    self.poise[3],
                );
                hit.is_anchor_payoff = true;
                hit.finishes_ultimate = true;
                fx.emit(WorldEffect::DealHit(hit));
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
        if matches!(fact, CombatFact::FinalStrikeImpact { .. })
            && (view.target_inflict_elem == Some(Elem::Pulse) || view.target_conduct_level > 0)
        {
            fx.emit(WorldEffect::OpenComboOpportunity {
                trigger: ComboTriggerKind::FinalStrikePulseInflictOrConduct,
                dur_combat_ms: 4000,
                consumed_stacks: 1,
                elem: Some(Elem::Pulse),
            });
        }
    }

    fn hud_badges(&self, state: &Self::State, view: WorldView<'_>, out: &mut Vec<HudBadgeSpec>) {
        let (ordinary, strong) = state.active(view.combat_ms);
        let total = ordinary + u8::from(strong);
        if total > 0 {
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                operator_id: Self::OP.as_char_id().to_string(),
                element: Elem::Pulse,
                badge_key: "avywenna_spears".to_string(),
                icon_slot: "combo".to_string(),
                stacks: Some(total),
                max_stacks: Some(7),
                secondary_stacks: None,
                remain_sec: None,
                total_sec: None,
                value: None,
            });
        }
    }
}
