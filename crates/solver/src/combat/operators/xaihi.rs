use crate::combat::api::{AttrKey, ComboTriggerKind, Elem, HudBadgeSpec};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    AttackChainSpec, BuffRequest, BuffStat, BuffTarget, CombatFact, CompileView, DefaultRoleClass,
    ElemFilter, EnergySourceTag, FormId, HealTarget, HitOrder, HitSkillKind, KitBuildProfile,
    LocalMoveBuilder, MoveEntry, MovePresentation, OperatorId, OperatorKit, ScenarioRequirements,
    ScopedEffectEmitter, StartView, StateTags, TargetScope, TeamStaticView, WorldEffect, WorldView,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    pub crystal_charges: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleArmCrystals,
    Expire,
    ComboCrystPulse,
    UltAmpField,
}

#[derive(Clone)]
pub struct Kit {
    attack_chain: AttackChainSpec,
    crystal_ms: u64,
    heal: f64,
    heal_will: f64,
    bounce: bool,
    battle_amp: f64,
    battle_amp_dur_ms: u64,
    combo_cd_ms: u64,
    combo_mult: f64,
    combo_usp: f64,
    combo_cryst_vuln: f64,
    ult_cd_ms: u64,
    ult_amp_base: f64,
    ult_amp_per_wisd: f64,
    ult_amp_cap: f64,
    ult_dur_ms: u64,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Xaihi;
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView) -> Self {
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let cryst_vuln = view.talent_val(0, "cryst_up", 0.0);

        Self {
            attack_chain: view.standard_attack_chain(Elem::Cryst),
            battle_amp: bb_val(&bbb, "atk_up", 0.15),
            heal: bbb["heal_value"],
            heal_will: bbb["will_up"],
            bounce: cbb.contains_key("potential_3"),
            crystal_ms: (bbb["duration"] * 1000.0) as u64,
            battle_amp_dur_ms: (bbb["buff_duration"] * 1000.0).round() as u64,
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_mult: bb_val(&cbb, "atk_scale", 4.5),
            combo_usp: bb_val(&cbb, "usp", 10.0),
            combo_cryst_vuln: cryst_vuln,
            ult_cd_ms: view.ult_cd_ms(),
            ult_amp_base: bb_val(&ubb, "atk_up", 0.24),
            ult_amp_per_wisd: bb_val(&ubb, "wisd_up", 0.0003),
            ult_amp_cap: bb_val(&ubb, "wisd_max", 0.36),
            ult_dur_ms: (bb_val(&ubb, "duration", 12.0) * 1000.0).round() as u64,
        }
    }

    fn default_role_class(&self, _view: TeamStaticView) -> DefaultRoleClass {
        DefaultRoleClass::PureSupport
    }

    fn build_profile(&self) -> KitBuildProfile {
        KitBuildProfile {
            support_scaling_attrs: &[AttrKey::Wisd],
            ..Default::default()
        }
    }

    fn scenario_requirements(&self) -> ScenarioRequirements {
        ScenarioRequirements::DEFENSIVE_OR_HEALER
    }

    fn combo_trigger(&self) -> ComboTriggerKind {
        ComboTriggerKind::FinalStrikeDepleteCrystal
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
        let mut battle = MoveEntry::battle(
            100_000,
            220,
            640,
            Cue::BattleArmCrystals,
            view.sp_block(100_000),
        );
        battle.mv.tags.insert(StateTags::PRESERVE_CHAIN);

        out.push(battle);

        let combo_block = view.combo_prompt_block(
            ComboTriggerKind::FinalStrikeDepleteCrystal,
            state.crystal_charges,
        );
        out.push(MoveEntry::combo(
            self.combo_cd_ms,
            240,
            660,
            Cue::ComboCrystPulse,
            combo_block,
        ));

        out.push(MoveEntry::ultimate(
            self.ult_cd_ms,
            1200,
            640,
            [(200, Cue::UltAmpField)],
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
            FormId::BATTLE => MovePresentation {
                opens_final_strike_window_meta: Some(("xaihi_crystal", 2, self.crystal_ms as u32)),
                ..MovePresentation::battle("summon_crystal")
            },
            FormId::COMBO => MovePresentation {
                visual_tag: "inflict",
                elem_hint: Some(Elem::Cryst),
                ..MovePresentation::combo("followup_inflict_cryst")
            },
            FormId::ULTIMATE => MovePresentation {
                visual_tag: "amp",
                ..MovePresentation::ultimate("cryst_natural_amp")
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
            Cue::BattleArmCrystals => {
                state.crystal_charges = 2;
                fx.schedule_named_passive_cue(0, self.crystal_ms, Cue::Expire);
            }
            Cue::Expire => state.crystal_charges = 0,
            Cue::ComboCrystPulse => {
                if self.combo_cryst_vuln > 0.0
                    && (view.target_inflict_elem == Some(Elem::Cryst) || view.target_frozen)
                {
                    fx.emit(WorldEffect::ApplyBuff(BuffRequest::enemy_vuln(
                        "xaihi_cryst_vuln",
                        ElemFilter::Exact(Elem::Cryst),
                        self.combo_cryst_vuln,
                        5_000,
                    )));
                }
                fx.emit(WorldEffect::ApplyArtsInfliction {
                    reaction_override: None,
                    elem: Elem::Cryst,
                    from_battle: false,
                    scope: if self.bounce {
                        TargetScope::AllTargets
                    } else {
                        TargetScope::PrimaryOnly
                    },
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Cryst,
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
            Cue::UltAmpField => {
                let amp_v = self.ult_amp_base
                    + ((view.runtime_wisd as f64) * self.ult_amp_per_wisd).min(self.ult_amp_cap);
                fx.emit(WorldEffect::ApplyBuff(BuffRequest::team_amp(
                    "xaihi_ult_cryst_amp",
                    ElemFilter::Exact(Elem::Cryst),
                    amp_v,
                    self.ult_dur_ms,
                )));
                fx.emit(WorldEffect::ApplyBuff(BuffRequest::team_amp(
                    "xaihi_ult_nat_amp",
                    ElemFilter::Exact(Elem::Natural),
                    amp_v,
                    self.ult_dur_ms,
                )));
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
        if matches!(fact, CombatFact::FinalStrikeImpact { .. }) && state.crystal_charges > 0 {
            state.crystal_charges -= 1;
            if view.controller_hp_ratio == 1.0 {
                fx.emit(WorldEffect::ApplyBuff(BuffRequest::new(
                    "xaihi_spell_amp",
                    BuffTarget::Slot(view.controller_slot),
                    BuffStat::Amp,
                    ElemFilter::AllSpell,
                    self.battle_amp,
                    self.battle_amp_dur_ms,
                )));
            }
            fx.emit(WorldEffect::Heal {
                target: HealTarget::Controller,
                amount: self.heal + self.heal_will * f64::from(view.runtime_will),
                extra_ratio: 0.0,
                source: super::HitSkillKind::Battle,
            });
            if state.crystal_charges == 0 {
                fx.emit(WorldEffect::OpenComboOpportunity {
                    trigger: ComboTriggerKind::FinalStrikeDepleteCrystal,
                    dur_combat_ms: 4000,
                    consumed_stacks: 2,
                    elem: Some(Elem::Cryst),
                });
            }
        }
    }

    fn hud_badges(&self, state: &Self::State, view: WorldView<'_>, out: &mut Vec<HudBadgeSpec>) {
        if state.crystal_charges > 0 {
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                operator_id: Self::OP.as_char_id().to_string(),
                element: Elem::Cryst,
                badge_key: "xaihi_crystal".to_string(),
                icon_slot: "battle".to_string(),
                stacks: Some(state.crystal_charges),
                max_stacks: Some(2),
                secondary_stacks: None,
                remain_sec: None,
                total_sec: None,
                value: None,
            });
        }
    }
}
