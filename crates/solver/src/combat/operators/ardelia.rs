use crate::combat::api::{ComboTriggerKind, DerivedPolicyMeta, Elem, InstructionActionKind};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    ArtsAnomalyKind, AttackChainSpec, BuffRequest, CombatFact, CompileView, DefaultRoleClass,
    ElemFilter, EnergySourceTag, FormId, HitOrder, HitSkillKind, LocalMoveBuilder, MoveEntry,
    MovePresentation, OperatorId, OperatorKit, PaletteExtraMove, ScenarioRequirements,
    ScopedEffectEmitter, StartView, StateTags, TargetScope, TeamStaticView, WorldEffect, WorldView,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    shadows: arrayvec::ArrayVec<u32, 10>,
    drop_progress: u16,
}
impl State {
    fn drop_shadows(&mut self, now: u64, count: usize) {
        self.shadows.retain(|expiry| u64::from(*expiry) > now);
        self.shadows
            .drain(..(self.shadows.len() + count).saturating_sub(10));
        self.shadows.extend(std::iter::repeat_n(
            u32::try_from(now.saturating_add(10_000)).unwrap_or(u32::MAX),
            count,
        ));
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleSurf,
    ComboSheepHit,
    ComboSheepCorrupt,
    UltStampede(u32),
    Pickup,
}

#[derive(Clone)]
pub struct Kit {
    attack_chain: AttackChainSpec,
    battle_mult: f64,
    vuln_rate: f64,
    vuln_dur_ms: u64,
    heal: f64,
    heal_scale: f64,
    extra_heal: f64,
    followup: bool,
    shadow_count: usize,
    drop_rate: u16,
    duration: u32,
    interval: u32,
    tick_poise: f64,
    combo_cd_ms: u64,
    combo_hit_mult: f64,
    combo_boom_mult: f64,
    combo_corrupt_dur_ms: u64,
    combo_usp: f64,
    ult_cd_ms: u64,
    ult_mult: f64,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Ardelia;
    const FORM_POLICIES: &'static [(FormId, super::DerivedPolicyFormMeta)] = &[(
        FormId::PICKUP,
        super::DerivedPolicyFormMeta::start("ardelia_pickup"),
    )];
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView) -> Self {
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let combo_scale = bb_val(&cbb, "potential5_dmg_rate", 1.0);

        Self {
            attack_chain: view.standard_attack_chain(Elem::Natural),
            battle_mult: bb_val(&bbb, "atk_scale", 3.2),
            vuln_rate: bb_val(&bbb, "rate_vul_base", 0.20),
            vuln_dur_ms: (bb_val(&bbb, "duration_vul", 30.0) * 1000.0).round() as u64,
            heal: view.talent_val(0, "heal_value", 0.0),
            heal_scale: view.talent_val(0, "heal_scale", 0.0),
            extra_heal: if view.potential >= 2 { 0.5 } else { 0.0 },
            followup: view.talent_val(1, "talent1", 0.0) > 0.0,
            shadow_count: view.talent_val(0, "sheep_num", 0.0) as usize,
            drop_rate: (ubb["effect_prob"] * 1000.0).round() as u16,
            duration: ((ubb["duration"] + bb_val(&ubb, "potential3_duration", 0.0)) * 1000.0)
                as u32,
            interval: (ubb["interval"] * 1000.0).round() as u32,
            tick_poise: ubb["poise"],
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_hit_mult: cbb["atk_scale"] * combo_scale,
            combo_boom_mult: cbb["atk_scale_boom"] * combo_scale,
            combo_corrupt_dur_ms: ((cbb["duration_corrupt"]
                + bb_val(&cbb, "potential5_duration", 0.0))
                * 1000.0)
                .round() as u64,
            combo_usp: bb_val(&cbb, "usp", 10.0),
            ult_cd_ms: view.ult_cd_ms(),
            ult_mult: bb_val(&ubb, "atk_scale", 1.65),
        }
    }

    fn default_role_class(&self, _view: TeamStaticView) -> DefaultRoleClass {
        DefaultRoleClass::PureSupport
    }

    fn scenario_requirements(&self) -> ScenarioRequirements {
        ScenarioRequirements::MULTI_TARGET | ScenarioRequirements::DEFENSIVE_OR_HEALER
    }

    fn combo_trigger(&self) -> ComboTriggerKind {
        ComboTriggerKind::FinalStrikeCleanTarget
    }

    fn attack_chain_spec(&self, _state: &Self::State, _now_ms: u64) -> AttackChainSpec {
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
        out.push(MoveEntry::battle(
            100_000,
            300,
            840,
            Cue::BattleSurf,
            view.sp_block(100_000),
        ));

        let combo_block = view.combo_prompt_block(ComboTriggerKind::FinalStrikeCleanTarget, 1);
        let mut combo =
            MoveEntry::combo(self.combo_cd_ms, 240, 820, Cue::ComboSheepHit, combo_block);
        combo.cues = [(240, Cue::ComboSheepHit), (680, Cue::ComboSheepCorrupt)]
            .into_iter()
            .collect();
        out.push(combo);

        let mut ult = MoveEntry::ultimate(
            self.ult_cd_ms,
            1300,
            u16::try_from(self.duration).expect("channel duration"),
            [(self.interval, Cue::UltStampede(self.interval))],
            view.ult_block(),
        );
        ult.mv.tags.insert(StateTags::CHANNELING);
        out.push(ult);
        let block = (state
            .shadows
            .last()
            .is_none_or(|&end| u64::from(end) <= view.combat_ms))
        .then_some(super::MoveBlock::NeedsPriorState {
            key: "ardelia_shadow",
        });
        let pickup = MoveEntry::pickup(Cue::Pickup, block);


        out.push(pickup);
    }

    fn describe_move_presentation(
        &self,
        _state: &Self::State,
        view: WorldView<'_>,
        form: FormId,
    ) -> MovePresentation {
        match form {
            FormId::BATTLE => {
                if view.target_corrupt {
                    MovePresentation {
                        visual_tag: "vuln",
                        ..MovePresentation::battle("consume_corrupt_vuln")
                    }
                } else {
                    MovePresentation::battle("natural_strike")
                }
            }
            FormId::COMBO => MovePresentation {
                visual_tag: "corrupt",
                elem_hint: Some(Elem::Natural),
                ..MovePresentation::combo("apply_corrupt_shred")
            },
            FormId::ULTIMATE => MovePresentation {
                channeled_duration_ms: Some(self.duration),
                ..MovePresentation::ultimate("multi_natural_strike")
            },
            FormId::PICKUP => MovePresentation {
                followup_parent_action: Some(InstructionActionKind::Combo),
                variant_key: Some("ardelia_pickup"),
                ..MovePresentation::new("ardelia_pickup", "attack", "emergency_heal")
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
            Cue::BattleSurf => {
                if view.target_corrupt {
                    fx.emit(WorldEffect::ConsumeArtsAnomalies {
                        scope: TargetScope::PrimaryOnly,
                        burning: false,
                        conduct: false,
                        frozen: false,
                        corrupt: true,
                    });
                    fx.emit(WorldEffect::ApplyBuff(BuffRequest::enemy_vuln(
                        "ardelia_all_vuln",
                        ElemFilter::All,
                        self.vuln_rate,
                        self.vuln_dur_ms,
                    )));
                }
                state.drop_shadows(view.combat_ms, self.shadow_count);
                if self.followup
                    && view.target_corrupt
                    && view.secondaries().iter().any(|a| a.corrupt)
                {
                    // The repeat hits a different enemy and cannot add damage to the primary.
                    fx.emit(WorldEffect::ConsumeArtsAnomalies {
                        scope: TargetScope::SecondaryOnly,
                        burning: false,
                        conduct: false,
                        frozen: false,
                        corrupt: true,
                    });
                    state.drop_shadows(view.combat_ms, self.shadow_count);
                }
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Natural,
                    self.battle_mult,
                    HitSkillKind::Battle,
                    "battle",
                    10.0,
                )));
            }
            Cue::ComboSheepHit => {
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Natural,
                    self.combo_hit_mult,
                    HitSkillKind::Combo,
                    "combo",
                    5.0,
                )));
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: (self.combo_usp * 1000.0).round() as i64,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::ComboSheepCorrupt => {
                fx.emit(WorldEffect::TriggerForcedArtsAnomaly {
                    kind: ArtsAnomalyKind::Corrupt,
                    duration: Some(self.combo_corrupt_dur_ms),
                    enh_rate: 1.0,
                    level: 1,
                    from_battle: false,
                    scope: TargetScope::AllTargets,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Natural,
                    self.combo_boom_mult,
                    HitSkillKind::Combo,
                    "ardelia_combo_corrupt",
                    5.0,
                )));
            }
            Cue::UltStampede(elapsed) => {
                let mut hit = HitOrder::new(
                    Elem::Natural,
                    self.ult_mult,
                    HitSkillKind::Ultimate,
                    "ultimate",
                    self.tick_poise,
                );
                hit.finishes_ultimate = elapsed + self.interval > self.duration;
                fx.emit(WorldEffect::DealHit(hit));
                state.drop_progress += self.drop_rate;
                if state.drop_progress >= 1000 {
                    state.drop_progress -= 1000;
                    state.drop_shadows(view.combat_ms, 1);
                }
                if elapsed + self.interval <= self.duration {
                    fx.schedule_cue(
                        u64::from(self.interval),
                        Cue::UltStampede(elapsed + self.interval),
                    );
                }
            }
            Cue::Pickup => {
                if let Some(i) = state
                    .shadows
                    .iter()
                    .position(|&end| u64::from(end) > view.combat_ms)
                {
                    state.shadows.drain(..=i);
                    fx.emit(WorldEffect::Heal {
                        target: super::HealTarget::ControllerOrLowest,
                        amount: self.heal + self.heal_scale * f64::from(view.runtime_will),
                        extra_ratio: self.extra_heal,
                        source: super::HitSkillKind::Other,
                    });
                }
            }
        }
    }

    fn on_fact(
        &self,
        _state: &mut Self::State,
        fact: &CombatFact,
        _view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    ) {
        if let CombatFact::FinalStrikeImpact {
            target_was_clean: true,
            ..
        } = *fact
        {
            fx.emit(WorldEffect::OpenComboOpportunity {
                trigger: ComboTriggerKind::FinalStrikeCleanTarget,
                dur_combat_ms: 4000,
                consumed_stacks: 1,
                elem: Some(Elem::Natural),
            });
        }
    }

    fn derived_policies(&self, _view: TeamStaticView, out: &mut Vec<DerivedPolicyMeta>) {
        out.push(DerivedPolicyMeta {
            key: "ardelia_pickup".to_string(),
            operator_id: Self::OP.as_char_id().to_string(),
        });
    }

    fn extra_palette_moves(&self, _view: TeamStaticView, out: &mut Vec<PaletteExtraMove>) {
        out.push(PaletteExtraMove {
            action: InstructionActionKind::Pickup,
            form_id: "pickup",
            variant_key: "ardelia_pickup",
            cue_hint_key: "emergency_heal",
        });
    }
}
