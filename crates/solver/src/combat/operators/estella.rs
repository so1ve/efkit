use crate::combat::api::{TargetStateReq, ComboTriggerKind, Elem};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    ArtsAnomalyKind, AttackChainSpec, BuffRequest, CombatFact, CompileView, DefaultRoleClass, ElemFilter, EnergySourceTag, HitOrder, HitSkillKind, LocalMoveBuilder, MoveBlock, MoveDescriptor, OperatorId, OperatorKit, PhysAnomalyKind, ScopedEffectEmitter, StartView, TargetScope, TeamStaticView, WorldEffect, WorldView,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleIceLance,
    ComboShatterThrust,
    UltPierce,
}

#[derive(Clone)]
pub struct Kit {
    attack_chain: AttackChainSpec,
    battle_mult: f64,
    combo_cd_ms: u64,
    combo_base_mult: f64,
    combo_frozen_bonus_mult: f64,
    combo_vuln: f64,
    combo_vuln_dur_ms: u64,
    combo_usp: f64,
    shatter_sp_gain: f64,
    ult_cd_ms: u64,
    ult_mult: f64,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Estella;
    type State = State;
    type Cue = Cue;

    fn compile(view: CompileView) -> Self {
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let sp_on_shatter = view.talent_val(0, "atb", 0.0);

        Self {
            attack_chain: view.standard_attack_chain(Elem::Physical),
            battle_mult: bb_val(&bbb, "atk_scale", 3.5),
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_base_mult: bb_val(&cbb, "atk_scale", 3.6),
            combo_frozen_bonus_mult: bb_val(&cbb, "atk_scale2", 6.3),
            combo_vuln: bb_val(&cbb, "rate", 0.15),
            combo_vuln_dur_ms: (bb_val(&cbb, "duration", 6.0) * 1000.0).round() as u64,
            combo_usp: bb_val(&cbb, "usp", 10.0),
            shatter_sp_gain: sp_on_shatter,
            ult_cd_ms: view.ult_cd_ms(),
            ult_mult: bb_val(&ubb, "atk_scale", 11.0),
        }
    }

    fn default_role_class(&self, _view: TeamStaticView) -> DefaultRoleClass {
        DefaultRoleClass::SubCore
    }

    fn combo_trigger(&self) -> ComboTriggerKind {
        ComboTriggerKind::TargetFrozen
    }

    fn attack_chain_spec(&self, _state: &Self::State, _view: WorldView<'_>) -> AttackChainSpec {
        self.attack_chain
    }

    fn initial_state(&self, _start: StartView) -> Self::State {
        State
    }

    fn describe_moves(
        &self,
        _state: &Self::State,
        view: WorldView<'_>,
        out: &mut LocalMoveBuilder<'_, Self::Cue>,
    ) {
        let mut battle = MoveDescriptor::battle(
            "battle",
            "battle",
            100_000,
            280,
            800,
            Cue::BattleIceLance,
            view.sp_block(100_000),
        );
        battle.cue_hint_key = "inflict_cryst";
        battle.visual_tag = "inflict";
        battle.elem_hint = Some(Elem::Cryst);
        out.push(battle);

        let can_combo = view.active_combo_prompt.is_some() || view.target_frozen;
        let combo_block = if let Some(cd) = view.combo_cd_block() {
            Some(cd)
        } else if !can_combo {
            Some(MoveBlock::NeedsTargetState {
                state: TargetStateReq::Frozen,
                min_stacks: None,
            })
        } else {
            None
        };
        let mut combo = MoveDescriptor::combo(
            "combo",
            "combo",
            self.combo_cd_ms,
            260,
            720,
            Cue::ComboShatterThrust,
            combo_block,
        );
        combo.consumes_combo_prompt = view.active_combo_prompt.is_some();
        combo.consumes_team_reaction_for_self = true;
        combo.cue_hint_key = "shatter_phys_vuln";
        combo.visual_tag = "shatter";
        combo.elem_hint = Some(Elem::Cryst);
        out.push(combo);

        let mut ult = MoveDescriptor::ultimate(
            "ult",
            "ultimate",
            self.ult_cd_ms,
            1250,
            840,
            [(300, Cue::UltPierce)],
            view.ult_block(),
        );
        ult.cue_hint_key = "phys_launch_pierce";
        out.push(ult);
    }

    fn resolve_cue(
        &self,
        _state: &mut Self::State,
        cue: Self::Cue,
        view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    ) {
        match cue {
            Cue::BattleIceLance => {
                fx.emit(WorldEffect::ApplyArtsInfliction {
                    elem: Elem::Cryst,
                    from_battle: true,
                    scope: TargetScope::Aoe,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Cryst,
                    self.battle_mult,
                    HitSkillKind::Battle,
                    "battle",
                    10.0,
                )));
            }
            Cue::ComboShatterThrust => {
                // Official rule: applies Physical Vulnerability & bonus SP only when hitting a Frozen target!
                let frozen_at_impact = view.target_frozen;
                if frozen_at_impact {
                    fx.emit(WorldEffect::ApplyBuff(BuffRequest::enemy_vuln("estella_phys_vuln",
                        ElemFilter::Exact(Elem::Physical),
                        self.combo_vuln,
                        self.combo_vuln_dur_ms,
                    )));
                    if self.shatter_sp_gain > 0.0 {
                        fx.emit(WorldEffect::RecoverSkillSp {
                            sp_milli: (self.shatter_sp_gain * 1000.0).round() as i64,
                        });
                    }
                }
                fx.emit(WorldEffect::ApplyPhysAnomaly {
                    kind: PhysAnomalyKind::Break,
                    applied_cc: true,
                    from_battle: false,
                    crush_mult_scale: 1.0,
                });
                let mult = self.combo_base_mult
                    + if frozen_at_impact {
                        self.combo_frozen_bonus_mult
                    } else {
                        0.0
                    };
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Physical,
                    mult,
                    HitSkillKind::Combo,
                    "combo",
                    10.0,
                )));
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: (self.combo_usp * 1000.0).round() as i64,
                    flat: false,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::UltPierce => {
                let mut hit = HitOrder::new(
                    Elem::Physical,
                    self.ult_mult,
                    HitSkillKind::Ultimate,
                    "ultimate",
                    20.0,
                );
                hit.is_anchor_payoff = true;
                fx.emit(WorldEffect::DealHit(hit));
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
        if matches!(
            fact,
            CombatFact::ArtsAnomalyApplied {
                kind: ArtsAnomalyKind::Frozen,
                ..
            }
        ) {
            fx.emit(WorldEffect::OpenComboOpportunity {
                trigger: ComboTriggerKind::TargetFrozen,
                dur_combat_ms: 4000,
                consumed_stacks: 1,
                elem: Some(Elem::Cryst),
            });
        }
    }
}
