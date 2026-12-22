use crate::combat::api::{ComboTriggerKind, Elem};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    ArtsAnomalyKind, AttackChainSpec, BuffRequest, CombatFact, CompileView, DefaultRoleClass, ElemFilter, EnergySourceTag, HitOrder, HitSkillKind, LocalMoveBuilder, MoveDescriptor, OperatorId, OperatorKit, ScopedEffectEmitter, StartView, TargetScope, TeamStaticView, WorldEffect, WorldView,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleSurf,
    ComboSheepHit,
    ComboSheepCorrupt,
    UltStampede,
}

#[derive(Clone)]
pub struct Kit {
    attack_chain: AttackChainSpec,
    battle_mult: f64,
    vuln_rate: f64,
    vuln_dur_ms: u64,
    has_heal_talent: bool,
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

        let ticks = (bb_val(&ubb, "duration", 3.0) / bb_val(&ubb, "interval", 0.3).max(0.1)).round();

        Self {
            attack_chain: view.standard_attack_chain(Elem::Natural),
            battle_mult: bb_val(&bbb, "atk_scale", 3.2),
            vuln_rate: bb_val(&bbb, "rate_vul_base", 0.20),
            vuln_dur_ms: (bb_val(&bbb, "duration_vul", 30.0) * 1000.0).round() as u64,
            has_heal_talent: view.elite >= 1,
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_hit_mult: bb_val(&cbb, "atk_scale", 1.0),
            combo_boom_mult: bb_val(&cbb, "atk_scale_boom", 2.5),
            combo_corrupt_dur_ms: (bb_val(&cbb, "duration_corrupt", 7.0) * 1000.0).round() as u64,
            combo_usp: bb_val(&cbb, "usp", 10.0),
            ult_cd_ms: view.ult_cd_ms(),
            ult_mult: bb_val(&ubb, "atk_scale", 1.65) * ticks.max(1.0),
        }
    }

    fn default_role_class(&self, _view: TeamStaticView) -> DefaultRoleClass {
        DefaultRoleClass::PureSupport
    }

    fn combo_trigger(&self) -> ComboTriggerKind {
        ComboTriggerKind::FinalStrikeCleanTarget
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
            1100,
            [(380, Cue::UltStampede)],
            view.ult_block(),
        );
        ult.cue_hint_key = "multi_natural_strike";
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
            Cue::BattleSurf => {
                if view.target_corrupt {
                    fx.emit(WorldEffect::ConsumeArtsAnomalies {
                        burning: false,
                        conduct: false,
                        frozen: false,
                        corrupt: true,
                    });
                    fx.emit(WorldEffect::ApplyBuff(BuffRequest::enemy_vuln("ardelia_all_vuln",
                        ElemFilter::All,
                        self.vuln_rate,
                        self.vuln_dur_ms,
                    )));
                }
                if self.has_heal_talent {
                    fx.emit(WorldEffect::TriggerHealProc {
                        is_combo: false,
                        target_controller_only: true,
                    });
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
                    flat: false,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::ComboSheepCorrupt => {
                fx.emit(WorldEffect::TriggerForcedArtsAnomaly {
                    kind: ArtsAnomalyKind::Corrupt,
                    dur_ms: self.combo_corrupt_dur_ms,
                    enh_rate: 1.0,
                    extra_levels: 0,
                    from_battle: false,
                    scope: TargetScope::Aoe,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Natural,
                    self.combo_boom_mult,
                    HitSkillKind::Combo,
                    "ardelia_combo_corrupt",
                    5.0,
                )));
            }
            Cue::UltStampede => {
                let mut hit = HitOrder::new(
                    Elem::Natural,
                    self.ult_mult,
                    HitSkillKind::Ultimate,
                    "ultimate",
                    15.0,
                );
                hit.hit_segments = 6;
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
}
