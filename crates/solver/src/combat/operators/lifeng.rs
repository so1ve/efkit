use crate::combat::api::{AttrKey, ComboTriggerKind, Elem, HudBadgeSpec};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    AttackChainSpec, BuffRequest, CombatFact, CompileView, DefaultRoleClass, ElemFilter,
    EnergySourceTag, FormId, HitOrder, HitSkillKind, KitBuildProfile, LocalMoveBuilder, MoveEntry,
    MovePresentation, OperatorId, OperatorKit, PanelAccum, ScopedEffectEmitter, SelfPanelView,
    StartView, TeamStaticView, WorldEffect, WorldView,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    next_bonus_ms: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    Swing,
    BattleSweep,
    Thrust,
    UltFirst,
    ComboLink,
    UltStrike,
}

#[derive(Clone)]
pub struct Kit {
    attack_chain: AttackChainSpec,
    swing: f64,
    thrust: f64,
    bonus: bool,
    ult_first: f64,
    ult_poise: [f64; 3],
    battle_poise: f64,
    combo_poise: f64,
    battle_mult: f64,
    vuln_rate: f64,
    vuln_max_break: u8,
    knockdown_proc_mult: f64,
    combo_cd_ms: u64,
    combo_mult: f64,
    combo_usp: f64,
    ult_cd_ms: u64,
    ult_base_mult: f64,
    ult_link_bonus_mult: f64,
}

impl OperatorKit for Kit {
    const OP: OperatorId = OperatorId::Lifeng;
    type State = State;
    type Cue = Cue;

    fn modify_panel(view: SelfPanelView<'_>, accum: &mut PanelAccum) {
        if view.elite >= 1 {
            let base_rate = view
                .catalog_op
                .talent_bb(0, view.elite)
                .and_then(|t| t.get("atk_up"))
                .copied()
                .unwrap_or(0.001);
            let rate = base_rate + if view.potential >= 3 { 0.0005 } else { 0.0 };
            accum.permanent_atk_pct += ((view.wisd_val + view.will_val) as f64) * rate;
        }
    }

    fn compile(view: CompileView) -> Self {
        let bbb = view.bb(SkillSlotKey::Battle, 0);
        let cbb = view.bb(SkillSlotKey::Combo, 0);
        let ubb = view.bb(SkillSlotKey::Ultimate, 0);

        let kd_proc = view.talent_val(1, "atk_scale_talent2", 0.0);

        Self {
            attack_chain: view.standard_attack_chain(Elem::Physical),
            bonus: view.potential >= 5,
            swing: bbb["atk_scale"],
            thrust: cbb["atk_scale"],
            ult_first: ubb["atk_scale1"],
            ult_poise: [ubb["poise"], ubb["poise2"], ubb["poise3"]],
            battle_poise: bbb["poise"],
            combo_poise: cbb["poise"],
            battle_mult: bb_val(&bbb, "atk_scale2", 2.68),
            vuln_rate: bb_val(&bbb, "phy_resist_down", 0.12),
            vuln_max_break: bb_val(&bbb, "num", if view.potential >= 1 { 2.0 } else { 0.0 }).round()
                as u8,
            knockdown_proc_mult: kd_proc,
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_mult: bb_val(&cbb, "atk_scale2", 3.75),
            combo_usp: bb_val(&cbb, "usp", 10.0),
            ult_cd_ms: view.ult_cd_ms(),
            ult_base_mult: bb_val(&ubb, "atk_scale2", 4.0),
            ult_link_bonus_mult: bb_val(&ubb, "atk_scale3", 6.0),
        }
    }

    fn default_role_class(&self, _view: TeamStaticView) -> DefaultRoleClass {
        DefaultRoleClass::SubCore
    }

    fn build_profile(&self) -> KitBuildProfile {
        KitBuildProfile {
            support_scaling_attrs: &[AttrKey::Wisd, AttrKey::Will],
            ..Default::default()
        }
    }

    fn combo_trigger(&self) -> ComboTriggerKind {
        ComboTriggerKind::FinalStrikePhysVulnOrFracture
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
        let mut battle =
            MoveEntry::battle(100_000, 300, 840, Cue::BattleSweep, view.sp_block(100_000));
        battle.cues = [
            (180, Cue::Swing),
            (380, Cue::Swing),
            (660, Cue::BattleSweep),
        ]
        .into_iter()
        .collect();
        out.push(battle);

        let combo_block =
            view.combo_prompt_block(ComboTriggerKind::FinalStrikePhysVulnOrFracture, 1);
        let mut combo = MoveEntry::combo(self.combo_cd_ms, 260, 720, Cue::ComboLink, combo_block);
        combo.cues = [(240, Cue::Thrust), (500, Cue::ComboLink)]
            .into_iter()
            .collect();
        out.push(combo);

        out.push(MoveEntry::ultimate(
            self.ult_cd_ms,
            1300,
            880,
            [(240, Cue::UltFirst), (780, Cue::UltStrike)],
            view.ult_block(),
        ));
    }

    fn describe_move_presentation(
        &self,
        _state: &Self::State,
        view: WorldView<'_>,
        form: FormId,
    ) -> MovePresentation {
        match form {
            FormId::BATTLE => MovePresentation {
                visual_tag: "break",
                elem_hint: Some(Elem::Physical),
                ..MovePresentation::battle(if view.target_break_stacks <= self.vuln_max_break {
                    "apply_phys_vuln_break"
                } else {
                    "knockdown_stack_break"
                })
            },
            FormId::COMBO => MovePresentation::combo("followup_gain_link"),
            FormId::ULTIMATE => MovePresentation {
                visual_tag: "break",
                elem_hint: Some(Elem::Physical),
                ..MovePresentation::ultimate("link_stack_2_break")
            },
            _ => unreachable!("unknown move form"),
        }
    }

    fn resolve_cue(
        &self,
        _state: &mut Self::State,
        cue: Self::Cue,
        view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    ) {
        match cue {
            Cue::Swing => fx.emit(WorldEffect::DealHit(HitOrder::new(
                Elem::Physical,
                self.swing,
                HitSkillKind::Battle,
                "lifeng_swing",
                0.0,
            ))),
            Cue::Thrust => fx.emit(WorldEffect::DealHit(HitOrder::new(
                Elem::Physical,
                self.thrust,
                HitSkillKind::Combo,
                "lifeng_thrust",
                0.0,
            ))),
            Cue::BattleSweep => {
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Physical,
                    self.battle_mult,
                    HitSkillKind::Battle,
                    "battle",
                    self.battle_poise,
                )));
                if view.target_break_stacks <= self.vuln_max_break {
                    fx.emit(WorldEffect::ApplyBuff(BuffRequest::enemy_vuln(
                        "lifeng_phys_vuln",
                        ElemFilter::Exact(Elem::Physical),
                        self.vuln_rate,
                        12_000,
                    )));
                }
                fx.emit(WorldEffect::PhysicalControl {
                    kind: super::PhysicalControl::Knockdown,
                    duration_ms: 0,
                    forced: false,
                    from_battle: true,
                });
            }
            Cue::ComboLink => {
                fx.emit(WorldEffect::GainLink {
                    duration_ms: super::DEFAULT_LINK_DURATION_MS,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Physical,
                    self.combo_mult,
                    HitSkillKind::Combo,
                    "combo",
                    self.combo_poise,
                )));
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: (self.combo_usp * 1000.0).round() as i64,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::UltFirst | Cue::UltStrike => {
                let last = cue == Cue::UltStrike;
                let linked = view.cast_link_stacks > 0;
                let mut hit = HitOrder::new(
                    Elem::Physical,
                    if last {
                        self.ult_base_mult
                    } else {
                        self.ult_first
                    },
                    HitSkillKind::Ultimate,
                    "ultimate",
                    self.ult_poise[usize::from(last)],
                );
                hit.is_anchor_payoff = true;
                hit.finishes_ultimate = last && !linked;
                fx.emit(WorldEffect::DealHit(hit));
                fx.emit(WorldEffect::PhysicalControl {
                    kind: super::PhysicalControl::Knockdown,
                    duration_ms: 0,
                    forced: false,
                    from_battle: false,
                });
                if last && linked {
                    let mut extra = HitOrder::new(
                        Elem::Physical,
                        self.ult_link_bonus_mult,
                        HitSkillKind::Ultimate,
                        "lifeng_link",
                        self.ult_poise[2],
                    );
                    extra.finishes_ultimate = true;
                    fx.emit(WorldEffect::DealHit(extra));
                }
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
        if let CombatFact::PhysAnomalyApplied {
            source_slot,
            applied_cc: true,
            ..
        } = *fact
            && source_slot == view.my_slot
            && self.knockdown_proc_mult > 0.0
        {
            fx.emit(WorldEffect::DealHit(HitOrder::new(
                Elem::Physical,
                self.knockdown_proc_mult,
                HitSkillKind::Other,
                "lifeng_knockdown",
                0.0,
            )));
            if self.bonus && view.combat_ms >= state.next_bonus_ms {
                state.next_bonus_ms = view.combat_ms + 15000;
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Physical,
                    2.5,
                    HitSkillKind::Other,
                    "lifeng_knockdown_bonus",
                    5.0,
                )));
            }
        }
        if matches!(fact, CombatFact::FinalStrikeImpact { .. })
            && (view.target_fracture || view.target_has_vuln(Elem::Physical))
        {
            fx.emit(WorldEffect::OpenComboOpportunity {
                trigger: ComboTriggerKind::FinalStrikePhysVulnOrFracture,
                dur_combat_ms: 4000,
                consumed_stacks: 1,
                elem: None,
            });
        }
    }

    fn hud_badges(&self, _state: &Self::State, view: WorldView<'_>, out: &mut Vec<HudBadgeSpec>) {
        if view.link_stacks > 0 {
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                operator_id: Self::OP.as_char_id().to_string(),
                element: Elem::Physical,
                badge_key: "lifeng_link".to_string(),
                icon_slot: "combo".to_string(),
                stacks: Some(view.link_stacks),
                max_stacks: Some(4),
                secondary_stacks: None,
                remain_sec: None,
                total_sec: None,
                value: None,
            });
        }
    }
}
