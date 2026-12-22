use crate::combat::api::{ComboTriggerKind, AttrKey, Elem, HudBadgeSpec};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    AttackChainSpec, BuffRequest, CombatFact, CompileView, DefaultRoleClass, ElemFilter, EnergySourceTag, HitOrder, HitSkillKind, KitBuildProfile, LocalMoveBuilder, MoveDescriptor, OperatorId, OperatorKit, PanelAccum, PhysAnomalyKind, ScopedEffectEmitter, SelfPanelView, StartView, TeamStaticView, WorldEffect, WorldView,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    pub link_buff_active: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleSweep,
    ComboLink,
    UltStrike,
}

#[derive(Clone)]
pub struct Kit {
    attack_chain: AttackChainSpec,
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
            battle_mult: bb_val(&bbb, "atk_scale", 0.86) * 2.0 + bb_val(&bbb, "atk_scale2", 2.68),
            vuln_rate: bb_val(&bbb, "phy_resist_down", 0.12),
            vuln_max_break: bb_val(&bbb, "num", if view.potential >= 1 { 2.0 } else { 0.0 }).round()
                as u8,
            knockdown_proc_mult: kd_proc,
            combo_cd_ms: view.combo_base_cd_ms(),
            combo_mult: bb_val(&cbb, "atk_scale", 1.05) + bb_val(&cbb, "atk_scale2", 3.75),
            combo_usp: bb_val(&cbb, "usp", 10.0),
            ult_cd_ms: view.ult_cd_ms(),
            ult_base_mult: bb_val(&ubb, "atk_scale1", 4.0) + bb_val(&ubb, "atk_scale2", 4.0),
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

    fn attack_chain_spec(&self, _state: &Self::State, _view: WorldView<'_>) -> AttackChainSpec {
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
        let mut battle = MoveDescriptor::battle(
            "battle",
            "battle",
            100_000,
            300,
            840,
            Cue::BattleSweep,
            view.sp_block(100_000),
        );
        battle.cue_hint_key = if view.target_break_stacks <= self.vuln_max_break {
            "apply_phys_vuln_break"
        } else {
            "knockdown_stack_break"
        };
        battle.visual_tag = "break";
        battle.elem_hint = Some(Elem::Physical);
        out.push(battle);

        let combo_block = view.combo_prompt_block(ComboTriggerKind::FinalStrikePhysVulnOrFracture, 1);
        let mut combo = MoveDescriptor::combo(
            "combo",
            "combo",
            self.combo_cd_ms,
            260,
            720,
            Cue::ComboLink,
            combo_block,
        );
        combo.cue_hint_key = "followup_gain_link";
        out.push(combo);

        let mut ult = MoveDescriptor::ultimate(
            "ult",
            "ultimate",
            self.ult_cd_ms,
            1300,
            880,
            [(340, Cue::UltStrike)],
            view.ult_block(),
        );
        ult.cue_hint_key = "link_stack_2_break";
        ult.visual_tag = "break";
        ult.elem_hint = Some(Elem::Physical);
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
            Cue::BattleSweep => {
                if view.target_break_stacks <= self.vuln_max_break {
                    fx.emit(WorldEffect::ApplyBuff(BuffRequest::enemy_vuln("lifeng_phys_vuln",
                        ElemFilter::Exact(Elem::Physical),
                        self.vuln_rate,
                        12_000,
                    )));
                }
                fx.emit(WorldEffect::ApplyPhysAnomaly {
                    kind: PhysAnomalyKind::Break,
                    applied_cc: true,
                    from_battle: true,
                    crush_mult_scale: 1.0,
                });
                let mut hit = HitOrder::new(
                    Elem::Physical,
                    self.battle_mult + self.knockdown_proc_mult,
                    HitSkillKind::Battle,
                    "battle",
                    10.0,
                );
                if state.link_buff_active {
                    state.link_buff_active = false;
                    hit.extra_dmg_bonus = 0.30;
                }
                fx.emit(WorldEffect::DealHit(hit));
            }
            Cue::ComboLink => {
                state.link_buff_active = true;
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Physical,
                    self.combo_mult,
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
            Cue::UltStrike => {
                let had_link = state.link_buff_active;
                state.link_buff_active = false;
                fx.emit(WorldEffect::ApplyPhysAnomaly {
                    kind: PhysAnomalyKind::Break,
                    applied_cc: true,
                    from_battle: false,
                    crush_mult_scale: 1.0,
                });
                fx.emit(WorldEffect::ApplyPhysAnomaly {
                    kind: PhysAnomalyKind::Break,
                    applied_cc: true,
                    from_battle: false,
                    crush_mult_scale: 1.0,
                });
                let mult = self.ult_base_mult
                    + if had_link {
                        self.ult_link_bonus_mult
                    } else {
                        0.0
                    }
                    + self.knockdown_proc_mult * 2.0;
                let mut hit = HitOrder::new(
                    Elem::Physical,
                    mult,
                    HitSkillKind::Ultimate,
                    "ultimate",
                    15.0,
                );
                hit.is_anchor_payoff = true;
                if had_link {
                    hit.extra_dmg_bonus = 0.20;
                }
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
            && (view.target_fracture || view.target_has_phys_vuln)
        {
            fx.emit(WorldEffect::OpenComboOpportunity {
                trigger: ComboTriggerKind::FinalStrikePhysVulnOrFracture,
                dur_combat_ms: 4000,
                consumed_stacks: 1,
                elem: None,
            });
        }
    }

    fn hud_badges(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        out: &mut Vec<HudBadgeSpec>,
    ) {
        if state.link_buff_active {
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                operator_id: Self::OP.as_char_id().to_string(),
                element: Elem::Physical,
                badge_key: "lifeng_link".to_string(),
                icon_slot: "combo".to_string(),
                stacks: Some(1),
                max_stacks: Some(1),
                secondary_stacks: None,
                remain_sec: None,
                total_sec: None,
                value: None,
            });
        }
    }
}
