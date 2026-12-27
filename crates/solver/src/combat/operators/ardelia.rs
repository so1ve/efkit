use crate::combat::api::{ComboTriggerKind, DerivedPolicyMeta, Elem, InstructionActionKind};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    ArtsAnomalyKind, AttackChainSpec, BuffRequest, CombatFact, CompileView, DefaultRoleClass,
    ElemFilter, EnergySourceTag, HitOrder, HitSkillKind, LocalMoveBuilder, MoveDescriptor,
    MoveExecutionLocus, OperatorId, OperatorKit, PaletteExtraMove, ScopedEffectEmitter, StartView,
    TargetScope, TeamStaticView, WorldEffect, WorldView,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    shadows: Vec<u64>,
    drop_progress: u16,
}
impl State {
    fn drop_shadows(&mut self, now: u64, count: usize) {
        self.shadows.retain(|&expiry| expiry > now);
        self.shadows
            .drain(..(self.shadows.len() + count).saturating_sub(10));
        self.shadows
            .extend(std::iter::repeat_n(now + 10_000, count));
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
        let mut battle = MoveDescriptor::battle(
            "battle",
            "battle",
            100_000,
            300,
            840,
            Cue::BattleSurf,
            view.sp_block(100_000),
        );
        if view.target_corrupt {
            battle.cue_hint_key = "consume_corrupt_vuln";
            battle.visual_tag = "vuln";
        } else {
            battle.cue_hint_key = "natural_strike";
        }
        out.push(battle);

        let combo_block = view.combo_prompt_block(ComboTriggerKind::FinalStrikeCleanTarget, 1);
        let mut combo = MoveDescriptor::combo(
            "combo",
            "combo",
            self.combo_cd_ms,
            240,
            820,
            Cue::ComboSheepHit,
            combo_block,
        );
        combo.cues = [(240, Cue::ComboSheepHit), (680, Cue::ComboSheepCorrupt)].into();
        combo.cue_hint_key = "apply_corrupt_shred";
        combo.visual_tag = "corrupt";
        combo.elem_hint = Some(Elem::Natural);
        out.push(combo);

        let mut ult = MoveDescriptor::ultimate(
            "ult",
            "ultimate",
            self.ult_cd_ms,
            1300,
            self.duration,
            [(self.interval, Cue::UltStampede(self.interval))],
            view.ult_block(),
        );
        ult.cue_hint_key = "multi_natural_strike";
        ult.channeled_duration_ms = Some(self.duration);
        out.push(ult);
        let block = (state
            .shadows
            .last()
            .is_none_or(|&end| end <= view.combat_ms))
        .then_some(super::MoveBlock::NeedsPriorState {
            key: "ardelia_shadow",
        });
        let mut pickup = MoveDescriptor::battle(
            "pickup",
            "ardelia_pickup",
            0,
            160,
            320,
            Cue::Pickup,
            block,
        );
        pickup.action = InstructionActionKind::Pickup;
        pickup.followup_parent_action = Some(InstructionActionKind::Combo);
        pickup.variant_key = Some("ardelia_pickup");
        pickup.icon_kind = "attack";
        pickup.can_off_field = false;
        pickup.preserves_controller_chain = false;
        pickup.cue_hint_key = "emergency_heal";
        pickup.derived_policy_key = Some("ardelia_pickup");
        pickup.ergonomics_cost = 24;
        pickup.execution_locus = MoveExecutionLocus::ActiveControllerFootwork;
        out.push(pickup);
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
                if let Some(i) = state.shadows.iter().position(|&end| end > view.combat_ms) {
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
