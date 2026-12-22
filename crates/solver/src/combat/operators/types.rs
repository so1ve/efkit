use crate::combat::api::{
    AttrKey, BuffScope, BuffStatKind, ComboTriggerKind, DummyTriggerKind, Elem,
    InstructionActionKind, MoveBlockReason, RoleBadgeKey, SkillSlotKey, StanceId, TargetStateReq,
};
use crate::combat::catalog::CatalogOperator;

use super::helpers::standard_attack_chain;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ElemFilter {
    Exact(Elem),
    AllSpell,
    All,
}

impl ElemFilter {
    #[inline]
    pub const fn matches(self, elem: Elem) -> bool {
        match self {
            ElemFilter::Exact(e) => e as u8 == elem as u8,
            ElemFilter::AllSpell => elem.is_spell(),
            ElemFilter::All => true,
        }
    }

    #[inline]
    pub const fn matches_any_spell(self) -> bool {
        match self {
            ElemFilter::Exact(e) => e.is_spell(),
            ElemFilter::AllSpell | ElemFilter::All => true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HitSkillKind {
    Attack,
    Battle,
    Combo,
    Ultimate,
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum TargetScope {
    #[default]
    Single,
    Aoe,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ArtsAnomalyKind {
    Burning,
    Conduct,
    Frozen,
    Corrupt,
    NaturalBurst,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PhysAnomalyKind {
    Break,
    Crush,
    Fracture,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EnergySourceTag {
    Battle,
    Combo,
    SpConvert,
    TalentFlat,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BuffTarget {
    SelfOnly,
    AllAllies,
    OtherAllies,
    Enemy,
}

impl BuffTarget {
    #[inline]
    pub const fn scope(self) -> BuffScope {
        match self {
            Self::SelfOnly => BuffScope::SelfOnly,
            Self::AllAllies | Self::OtherAllies => BuffScope::Team,
            Self::Enemy => BuffScope::Enemy,
        }
    }

    #[inline]
    pub const fn applies_to_slot(self, owner_slot: u8, slot: u8) -> bool {
        match self {
            Self::SelfOnly => owner_slot == slot,
            Self::AllAllies | Self::Enemy => true,
            Self::OtherAllies => owner_slot != slot,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SkillMask(pub u8);

impl SkillMask {
    pub const ATTACK: Self = Self(1);
    pub const BATTLE: Self = Self(2);
    pub const COMBO: Self = Self(4);
    pub const ULTIMATE: Self = Self(8);
    pub const ALL: Self = Self(15);

    #[inline]
    pub const fn matches(self, kind: HitSkillKind) -> bool {
        if self.0 == Self::ALL.0 {
            return true;
        }
        let bit = match kind {
            HitSkillKind::Attack => Self::ATTACK.0,
            HitSkillKind::Battle => Self::BATTLE.0,
            HitSkillKind::Combo => Self::COMBO.0,
            HitSkillKind::Ultimate => Self::ULTIMATE.0,
            HitSkillKind::Other => 0,
        };
        (self.0 & bit) != 0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BuffStat {
    AtkPct,
    DmgBonus(SkillMask),
    Amp,
    DmgReduction,
    Vuln,
    ResShred,
    CritRate,
    CritDmg,
    ArtsIntensity,
    AllAttrPct,
    ConductOmni,
    CrushScale,
}

impl BuffStat {
    #[inline]
    pub const fn api_kind(self) -> BuffStatKind {
        match self {
            Self::AtkPct => BuffStatKind::AtkPct,
            Self::DmgBonus(_) => BuffStatKind::DmgBonus,
            Self::Amp => BuffStatKind::Amp,
            Self::DmgReduction => BuffStatKind::DmgReduction,
            Self::Vuln => BuffStatKind::Vuln,
            Self::ResShred => BuffStatKind::ResShred,
            Self::CritRate => BuffStatKind::CritRate,
            Self::CritDmg => BuffStatKind::CritDmg,
            Self::ArtsIntensity => BuffStatKind::ArtsIntensity,
            Self::AllAttrPct => BuffStatKind::AllAttrPct,
            Self::ConductOmni => BuffStatKind::ConductOmni,
            Self::CrushScale => BuffStatKind::CrushScale,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum BuffConsumeOn {
    #[default]
    Never,
    NextComboHit,
    NextCrush,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum BuffStackMode {
    #[default]
    OwnerRefresh,
    OwnerStack {
        max_stacks: u8,
    },
    SharedAura,
    SharedStack {
        max_stacks: u8,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AttachmentConsumeOn {
    PhysAnomaly,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TargetAttachment {
    pub key: &'static str,
    pub visual_tag: &'static str,
    pub owner_slot: u8,
    pub consume_on: AttachmentConsumeOn,
    pub linked_buff_key: Option<&'static str>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ActiveFieldInstance {
    pub owner_slot: u8,
    pub key: &'static str,
    pub visual_tag: &'static str,
    pub consume_on_plunge: bool,
    pub opened_combat_ms: u64,
    pub expires_combat_ms: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StatusEffectKind {
    Shelter,
    Weaken,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StanceCondition {
    WisdGteWill,
    WillGtWisd,
}

impl StanceCondition {
    #[inline]
    pub const fn matches(self, wisd: i32, will: i32) -> bool {
        match self {
            Self::WisdGteWill => wisd >= will,
            Self::WillGtWisd => will > wisd,
        }
    }

    #[inline]
    pub const fn probe_wisd_will(self) -> (i32, i32) {
        match self {
            Self::WisdGteWill => (1000, 0),
            Self::WillGtWisd => (0, 1000),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct StanceSpec {
    pub id: StanceId,
    pub badge: RoleBadgeKey,
    pub condition: StanceCondition,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct KitBuildProfile {
    pub support_scaling_attrs: &'static [AttrKey],
    pub can_flex_to_core: bool,
    pub slot0_combo_cd_reduce_ms: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DefaultRoleClass {
    PrimaryCore,
    SubCore,
    PureSupport,
}

#[derive(Clone, Copy, Debug)]
pub struct AuraSourceView<'a> {
    pub catalog_op: &'a CatalogOperator,
    pub elite: u8,
    pub potential: u8,
}

#[derive(Clone, Copy, Debug)]
pub struct TeamPanelAura {
    pub professions_mask: u16,
    pub ult_charge_eff_add: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct SelfPanelView<'a> {
    pub catalog_op: &'a CatalogOperator,
    pub elite: u8,
    pub potential: u8,
    pub wisd_val: i32,
    pub will_val: i32,
}

#[derive(Clone, Debug, Default)]
pub struct PanelAccum {
    pub permanent_atk_pct: f64,
    pub broken_dmg_bonus: f64,
    pub crit_rate: f64,
    pub arts_intensity: f64,
}

#[derive(Clone, Copy)]
pub struct CompileView {
    pub op: &'static CatalogOperator,
    pub elite: u8,
    pub potential: u8,
    pub skill_levels: [u8; 4],
    pub wisd: i32,
    pub will: i32,
}

impl CompileView {
    pub fn bb(&self, key: SkillSlotKey, sub_idx: usize) -> rustc_hash::FxHashMap<String, f64> {
        let lv = match key {
            SkillSlotKey::Attack => self.skill_levels[0],
            SkillSlotKey::Battle => self.skill_levels[1],
            SkillSlotKey::Combo => self.skill_levels[2],
            SkillSlotKey::Ultimate => self.skill_levels[3],
        };
        self.op.skill_bb(key, sub_idx, lv, self.potential)
    }

    pub fn standard_attack_chain(&self, elem: Elem) -> AttackChainSpec {
        let (atk_m, atk_p, atk_atb, segs, _, _) =
            self.op.standard_attack_compile(self.skill_levels[0]);
        standard_attack_chain(self.op.weapon_type, segs, atk_m, atk_p, atk_atb, elem)
    }

    pub fn talent_val(&self, group_idx: usize, key: &str, default: f64) -> f64 {
        self.op
            .talent_bb(group_idx, self.elite)
            .and_then(|t| t.get(key))
            .copied()
            .unwrap_or(default)
    }

    pub fn combo_base_cd_ms(&self) -> u64 {
        let base = self.op.skill_cd(SkillSlotKey::Combo, self.skill_levels[2]);
        let mut delta = 0.0;
        for p in &self.op.potentials {
            if p.level <= self.potential
                && let Some(d) = p.combo_cd_delta
            {
                delta += d;
            }
        }
        ((base + delta).max(1.5) * 1000.0).round() as u64
    }

    pub fn ult_cd_ms(&self) -> u64 {
        let base = self.op.skills.ultimate.cd.max(5.0);
        (base * 1000.0).round() as u64
    }
}

#[derive(Clone, Copy, Debug)]
pub struct StartView {
    pub hot_start: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct TeamStaticView {
    pub slot0_elem: Elem,
}

#[derive(Clone, Copy, Debug)]
pub struct AttackStageSpec {
    pub duration_combat_ms: u32,
    pub hit_offset_combat_ms: u32,
    pub elem: Elem,
    pub mult: f64,
    pub poise: f64,
    pub sp_gain_milli: i64,
    pub is_final_strike: bool,
    pub extra_dmg_bonus: f64,
    pub hit_segments: u8,
}

#[derive(Clone, Copy, Debug)]
pub struct AttackChainSpec {
    pub stages: [AttackStageSpec; 6],
    pub stage_count: u8,
    pub is_enhanced_form: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct ComboPromptSummary {
    pub remain_combat_ms: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoveBlock {
    InsufficientSp {
        required_milli: i64,
    },
    InsufficientEnergy {
        required_milli: i64,
        deficit_milli: i64,
    },
    SkillCooldown {
        skill: SkillSlotKey,
        remain_combat_ms: u64,
    },
    StanceSwitchCooldown {
        remain_combat_ms: u64,
    },
    MissingComboPrompt {
        unlock_by_final_strikes: u8,
        trigger: ComboTriggerKind,
    },
    NeedsFinalStrikes {
        remaining: u8,
        skill: SkillSlotKey,
    },
    NeedsTargetState {
        state: TargetStateReq,
        min_stacks: Option<u8>,
    },
    NeedsField {
        key: &'static str,
    },
    NeedsDamagePool,
    AlreadyInStance {
        key: &'static str,
    },
    NeedsPriorState {
        key: &'static str,
    },
    DummyUnsupportedTrigger {
        trigger: DummyTriggerKind,
    },
    ActorBusy {
        remain_combat_ms: u64,
    },
    RequiresOnFieldController,
}

impl MoveBlock {
    #[inline]
    pub const fn is_prerequisite(self) -> bool {
        matches!(self, Self::NeedsDamagePool | Self::NeedsPriorState { .. })
    }

    pub fn to_reason(self) -> MoveBlockReason {
        match self {
            Self::InsufficientSp { required_milli } => MoveBlockReason::InsufficientSp {
                required: (required_milli as f64) / 1000.0,
            },
            Self::InsufficientEnergy {
                required_milli,
                deficit_milli,
            } => MoveBlockReason::InsufficientEnergy {
                required: (required_milli as f64) / 1000.0,
                deficit: ((deficit_milli as f64 / 1000.0 * 10.0).ceil() / 10.0).max(0.1),
            },
            Self::SkillCooldown {
                skill,
                remain_combat_ms,
            } => MoveBlockReason::SkillOnCooldown {
                skill,
                remain_ms: remain_combat_ms.min(u32::MAX as u64) as u32,
            },
            Self::StanceSwitchCooldown { remain_combat_ms } => {
                MoveBlockReason::StanceSwitchCooldown {
                    remain_ms: remain_combat_ms.min(u32::MAX as u64) as u32,
                }
            }
            Self::MissingComboPrompt { trigger, .. } => {
                MoveBlockReason::MissingComboPrompt { trigger }
            }
            Self::NeedsFinalStrikes { remaining, skill } => {
                MoveBlockReason::NeedsFinalStrikes { remaining, skill }
            }
            Self::NeedsTargetState { state, min_stacks } => {
                MoveBlockReason::NeedsTargetState { state, min_stacks }
            }
            Self::NeedsField { key } => MoveBlockReason::NeedsField {
                key: key.to_string(),
            },
            Self::NeedsDamagePool => MoveBlockReason::NeedsDamagePool,
            Self::AlreadyInStance { key } => MoveBlockReason::AlreadyInStance {
                key: key.to_string(),
            },
            Self::NeedsPriorState { key } => MoveBlockReason::NeedsPriorState {
                key: key.to_string(),
            },
            Self::DummyUnsupportedTrigger { trigger } => {
                MoveBlockReason::DummyUnsupportedTrigger { trigger }
            }
            Self::ActorBusy { remain_combat_ms } => MoveBlockReason::ActorBusy {
                remain_ms: remain_combat_ms.min(u32::MAX as u64) as u32,
            },
            Self::RequiresOnFieldController => MoveBlockReason::RequiresOnFieldController,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct TargetAuraView {
    pub inflict_elem: Option<Elem>,
    pub inflict_stacks: u8,
    pub burning: bool,
    pub corrupt: bool,
}

#[derive(Clone, Copy)]
pub struct WorldView<'a> {
    pub my_slot: u8,
    pub controller_slot: u8,
    pub slot0_elem: Elem,
    pub combat_ms: u64,
    pub sp_milli: i64,
    pub my_energy_milli: i64,
    pub my_ult_cost_milli: i64,
    pub my_combo_cd_remain_ms: u64,
    pub my_ult_cd_remain_ms: u64,
    pub my_actor_busy_remain_ms: u64,
    pub runtime_wisd: i32,
    pub runtime_will: i32,
    pub runtime_crit_rate: f64,
    pub runtime_arts_intensity: f64,
    pub target_count: u8,
    pub target_inflict_elem: Option<Elem>,
    pub target_inflict_stacks: u8,
    pub target_last_arts_elem: Option<Elem>,
    pub target_break_stacks: u8,
    pub target_staggered: bool,
    pub target_burning: bool,
    pub target_conduct_level: u8,
    pub target_frozen: bool,
    pub target_corrupt: bool,
    pub secondary_aura: Option<TargetAuraView>,
    pub target_fracture: bool,
    pub target_immobilized: bool,
    pub target_slowed: bool,
    pub target_has_phys_vuln: bool,
    pub target_attachments: &'a [TargetAttachment],
    pub active_fields: &'a [ActiveFieldInstance],
    pub target_has_damage_pool_owned_by_me: bool,
    pub target_damage_pool_remain_ms: u64,
    pub active_combo_prompt: Option<ComboPromptSummary>,
}

impl<'a> WorldView<'a> {
    #[inline]
    pub const fn is_controlled(&self) -> bool {
        self.my_slot == self.controller_slot
    }

    #[inline]
    pub const fn extra_target_count(&self) -> u8 {
        self.target_count.saturating_sub(1)
    }

    /// Total arts infliction stacks matching `elem` across primary and secondary targets.
    #[inline]
    pub const fn total_inflict_stacks_matching(&self, elem: Elem) -> u8 {
        let primary = match self.target_inflict_elem {
            Some(e) if e as u8 == elem as u8 => self.target_inflict_stacks,
            _ => 0,
        };
        let secondary_per = match self.secondary_aura {
            Some(sec) => match sec.inflict_elem {
                Some(e) if e as u8 == elem as u8 => sec.inflict_stacks,
                _ => 0,
            },
            None => 0,
        };
        primary.saturating_add(secondary_per.saturating_mul(self.extra_target_count()))
    }

    /// Number of targets currently afflicted with Burning or Corrupt (`0..=target_count`).
    #[inline]
    pub const fn burning_or_corrupt_target_count(&self) -> u8 {
        let primary: u8 = if self.target_burning || self.target_corrupt {
            1
        } else {
            0
        };
        let secondary = match self.secondary_aura {
            Some(sec) if sec.burning || sec.corrupt => self.extra_target_count(),
            _ => 0,
        };
        primary.saturating_add(secondary)
    }

    #[inline]
    pub fn has_target_attachment(&self, key: &str) -> bool {
        self.target_attachments.iter().any(|a| a.key == key)
    }

    #[inline]
    pub fn has_field(&self, key: &str) -> bool {
        self.active_fields
            .iter()
            .any(|f| f.key == key && f.expires_combat_ms > self.combat_ms)
    }

    #[inline]
    pub const fn ult_block(&self) -> Option<MoveBlock> {
        if self.my_ult_cd_remain_ms > 0 {
            Some(MoveBlock::SkillCooldown {
                skill: SkillSlotKey::Ultimate,
                remain_combat_ms: self.my_ult_cd_remain_ms,
            })
        } else if self.my_energy_milli < self.my_ult_cost_milli {
            Some(MoveBlock::InsufficientEnergy {
                required_milli: self.my_ult_cost_milli,
                deficit_milli: self.my_ult_cost_milli - self.my_energy_milli,
            })
        } else {
            None
        }
    }

    #[inline]
    pub const fn sp_block(&self, cost_milli: i64) -> Option<MoveBlock> {
        if self.sp_milli < cost_milli {
            Some(MoveBlock::InsufficientSp {
                required_milli: cost_milli,
            })
        } else {
            None
        }
    }

    #[inline]
    pub const fn combo_cd_block(&self) -> Option<MoveBlock> {
        if self.my_combo_cd_remain_ms > 0 {
            Some(MoveBlock::SkillCooldown {
                skill: SkillSlotKey::Combo,
                remain_combat_ms: self.my_combo_cd_remain_ms,
            })
        } else {
            None
        }
    }

    #[inline]
    pub const fn combo_prompt_block(
        &self,
        trigger: ComboTriggerKind,
        unlock_by_final_strikes: u8,
    ) -> Option<MoveBlock> {
        if self.my_combo_cd_remain_ms > 0 {
            Some(MoveBlock::SkillCooldown {
                skill: SkillSlotKey::Combo,
                remain_combat_ms: self.my_combo_cd_remain_ms,
            })
        } else if self.active_combo_prompt.is_none() {
            Some(MoveBlock::MissingComboPrompt {
                unlock_by_final_strikes,
                trigger,
            })
        } else {
            None
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum MoveTacticalRole {
    #[default]
    Normal,
    OpeningSetup {
        priority: u8,
        active: bool,
    },
    PlungeEnabler,
}

#[derive(Clone, Copy, Debug)]
pub struct PaletteExtraMove {
    pub action: InstructionActionKind,
    pub form_id: &'static str,
    pub variant_key: &'static str,
    pub cue_hint_key: &'static str,
}
