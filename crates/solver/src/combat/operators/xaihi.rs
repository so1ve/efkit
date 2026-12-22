use crate::combat::api::{AttrKey, Elem, HudBadgeSpec};
use crate::combat::catalog::{SkillSlotKey, bb_val};
use crate::combat::operators::{
    AttackChainSpec, BuffRequest, CombatFact, CompileView, CompiledSkillLabels, DefaultRoleClass, ElemFilter, EnergySourceTag, HitOrder, HitSkillKind, KitBuildProfile, LocalMoveBuilder, MoveDescriptor, OperatorId, OperatorKit, ScopedEffectEmitter, StartView, TargetScope, TeamStaticView, WorldEffect, WorldView,
};

#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct State {
    pub crystal_charges: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Cue {
    BattleArmCrystals,
    ComboCrystPulse,
    UltAmpField,
}

#[derive(Clone)]
pub struct Kit {
    skills: CompiledSkillLabels,
    attack_chain: AttackChainSpec,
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
            skills: view.skill_labels(),
            attack_chain: view.standard_attack_chain(Elem::Cryst),
            battle_amp: bb_val(&bbb, "atk_up", 0.15),
            battle_amp_dur_ms: (bb_val(&bbb, "duration", 20.0) * 1000.0).round() as u64,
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

    fn default_role_class(&self, _view: TeamStaticView<'_>) -> DefaultRoleClass {
        DefaultRoleClass::PureSupport
    }

    fn build_profile(&self) -> KitBuildProfile {
        KitBuildProfile {
            support_scaling_attrs: &[AttrKey::Wisd],
            ..Default::default()
        }
    }

    fn attack_chain_spec(&self, _state: &Self::State, _view: WorldView<'_>) -> AttackChainSpec {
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
            self.skills.battle,
            100_000,
            220,
            640,
            Cue::BattleArmCrystals,
            view.sp_block(100_000),
        );
        battle.preserves_controller_chain = true;
        battle.cue_hint = "召唤支援晶";
        out.push(battle);

        let (prompt_hint, unlock_fs) = if state.crystal_charges > 0 {
            ("需主控重击耗尽晶球触发压力测试", state.crystal_charges)
        } else {
            ("需先施放分布式拒绝服务并耗尽晶球触发压力测试", 0)
        };
        let combo_block = view.combo_prompt_block("压力测试尚在冷却中", prompt_hint, unlock_fs);
        let mut combo = MoveDescriptor::combo(
            "combo",
            self.skills.combo,
            self.combo_cd_ms,
            240,
            660,
            Cue::ComboCrystPulse,
            combo_block,
        );
        combo.cue_hint = "追击挂寒冷";
        combo.visual_tag = "inflict";
        combo.elem_hint = Some(Elem::Cryst);
        out.push(combo);

        let mut ult = MoveDescriptor::ultimate(
            "ult",
            self.skills.ultimate,
            self.ult_cd_ms,
            1200,
            640,
            [(200, Cue::UltAmpField)],
            view.ult_block(),
        );
        ult.cue_hint = "寒自然增幅";
        ult.visual_tag = "amp";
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
            Cue::BattleArmCrystals => {
                state.crystal_charges = 2;
            }
            Cue::ComboCrystPulse => {
                if self.combo_cryst_vuln > 0.0
                    && (view.target_inflict_elem == Some(Elem::Cryst) || view.target_frozen)
                {
                    fx.emit(WorldEffect::ApplyBuff(BuffRequest::enemy_vuln("xaihi_cryst_vuln", "启动进程寒冷脆弱",
                        ElemFilter::Exact(Elem::Cryst),
                        self.combo_cryst_vuln,
                        5_000,
                    )));
                }
                fx.emit(WorldEffect::ApplyArtsInfliction {
                    elem: Elem::Cryst,
                    from_battle: false,
                    scope: TargetScope::Single,
                });
                fx.emit(WorldEffect::DealHit(HitOrder::new(
                    Elem::Cryst,
                    self.combo_mult,
                    HitSkillKind::Combo,
                    self.skills.combo,
                    10.0,
                )));
                fx.emit(WorldEffect::GrantSelfEnergy {
                    amount_milli: (self.combo_usp * 1000.0).round() as i64,
                    flat: false,
                    source: EnergySourceTag::Combo,
                });
            }
            Cue::UltAmpField => {
                let amp_v = (self.ult_amp_base
                    + (view.runtime_wisd as f64) * self.ult_amp_per_wisd)
                    .min(self.ult_amp_cap);
                fx.emit(WorldEffect::ApplyBuff(BuffRequest::team_amp("xaihi_ult_cryst_amp", "圣域寒冷增幅",
                    ElemFilter::Exact(Elem::Cryst),
                    amp_v,
                    self.ult_dur_ms,
                )));
                fx.emit(WorldEffect::ApplyBuff(BuffRequest::team_amp("xaihi_ult_nat_amp", "圣域自然增幅",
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
        _view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    ) {
        if matches!(fact, CombatFact::FinalStrikeImpact { .. }) && state.crystal_charges > 0 {
            state.crystal_charges -= 1;
            fx.emit(WorldEffect::ApplyBuff(BuffRequest::team_amp("xaihi_spell_amp", "晶球法术增幅",
                ElemFilter::AllSpell,
                self.battle_amp,
                self.battle_amp_dur_ms,
            )));
            fx.emit(WorldEffect::TriggerHealProc {
                is_combo: false,
                target_controller_only: true,
            });
            if state.crystal_charges == 0 {
                fx.emit(WorldEffect::OpenComboOpportunity {
                    reason: "支援晶体回血耗尽",
                    dur_combat_ms: 4000,
                    consumed_stacks: 2,
                    elem: Some(Elem::Cryst),
                });
            }
        }
    }

    fn hud_badges(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        out: &mut Vec<HudBadgeSpec>,
    ) {
        if state.crystal_charges > 0 {
            out.push(HudBadgeSpec {
                slot: view.my_slot,
                operator_name: Self::OP.zh_name().to_string(),
                element: Elem::Cryst,
                label: "晶球".to_string(),
                value_text: format!("{}/2", state.crystal_charges),
                icon_slot: "battle".to_string(),
                stacks: Some(state.crystal_charges),
                max_stacks: Some(2),
                remain_sec: None,
                total_sec: None,
            });
        }
    }
}
