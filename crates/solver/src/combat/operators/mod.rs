use crate::combat::api::{
    AttrKey, DerivedPolicyMeta, Elem, HudBadgeSpec, InstructionActionKind, StanceId,
};
use crate::combat::catalog::{
    CatalogOperator, CombatCatalogIndex, SkillSlotKey, intern_label, intern_sub_label,
};
use crate::combat::equipment::suits::SuitProcKind;
use crate::combat::equipment::weapons::WeaponProcKind;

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
pub enum BuffKind {
    SelfAtk,
    TeamAtk,
    TeamAtkStack,
    TeamOthersAtk,
    SelfCrit,
    SelfCritDmg,
    SelfDmg,
    SelfBattleDmg,
    SelfNormalAtk,
    SelfAmp,
    TeamDmg,
    TeamOthersDmg,
    TeamOthersDmgStack,
    TeamAmp,
    TeamDmgReduction,
    EnemyVuln,
    EnemyResShred,
    SelfArts,
    SelfAllAttrPct,
    NextComboBonus,
    TargetConductOmni,
    NextCrushScale,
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
#[repr(u8)]
pub enum FieldKind {
    PlungeWaterGraphic = 0,
    ArcaneMatrix = 1,
}

impl FieldKind {
    #[inline]
    pub const fn bit(self) -> u8 {
        1u8 << (self as u8)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum TargetEntityKind {
    OriginiumCrystal = 0,
}

impl TargetEntityKind {
    #[inline]
    pub const fn bit(self) -> u8 {
        1u8 << (self as u8)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StatusEffectKind {
    Shelter,
    Weaken,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StanceCondition {
    Always,
    WisdGteWill,
    WillGtWisd,
}

impl StanceCondition {
    #[inline]
    pub const fn matches(self, wisd: i32, will: i32) -> bool {
        match self {
            Self::Always => true,
            Self::WisdGteWill => wisd >= will,
            Self::WillGtWisd => will > wisd,
        }
    }

    #[inline]
    pub const fn probe_wisd_will(self) -> (i32, i32) {
        match self {
            Self::Always | Self::WisdGteWill => (1000, 0),
            Self::WillGtWisd => (0, 1000),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct StanceSpec {
    pub id: StanceId,
    pub zh_label: &'static str,
    pub condition: StanceCondition,
    pub default_role: DefaultRoleClass,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct KitBuildProfile {
    pub support_scaling_attrs: &'static [AttrKey],
    pub can_flex_to_core: bool,
    pub slot0_combo_cd_reduce_ms: u64,
    pub opens_damage_pool: bool,
    pub opens_plunge_water_field: bool,
    pub opens_persistent_team_stance: bool,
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
    pub str_val: i32,
    pub agi_val: i32,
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

#[derive(Clone, Copy, Debug)]
pub struct CompiledSkillLabels {
    pub attack: &'static str,
    pub battle: &'static str,
    pub combo: &'static str,
    pub ultimate: &'static str,
}

#[derive(Clone, Copy)]
pub struct CompileView<'a> {
    pub catalog: &'a CombatCatalogIndex,
    pub op: &'a CatalogOperator,
    pub slot: u8,
    pub level: u8,
    pub elite: u8,
    pub potential: u8,
    pub skill_levels: [u8; 4],
    pub wisd: i32,
    pub will: i32,
    pub slot0_elem: Elem,
}

impl<'a> CompileView<'a> {
    pub fn skill_labels(&self) -> CompiledSkillLabels {
        CompiledSkillLabels {
            attack: intern_label(&self.op.skills.attack.name),
            battle: intern_label(&self.op.skills.battle.name),
            combo: intern_label(&self.op.skills.combo.name),
            ultimate: intern_label(&self.op.skills.ultimate.name),
        }
    }

    pub fn dual_form_label(&self, key: SkillSlotKey, idx: usize) -> Option<&'static str> {
        self.op
            .skills
            .get(key)
            .dual_forms
            .get(idx)
            .map(|d| intern_label(&d.name))
    }

    pub fn battle_sub(&self, suffix: &str) -> &'static str {
        intern_sub_label(&self.op.skills.battle.name, suffix)
    }

    pub fn combo_sub(&self, suffix: &str) -> &'static str {
        intern_sub_label(&self.op.skills.combo.name, suffix)
    }

    pub fn ult_sub(&self, suffix: &str) -> &'static str {
        intern_sub_label(&self.op.skills.ultimate.name, suffix)
    }

    pub fn bb(&self, key: SkillSlotKey, sub_idx: usize) -> rustc_hash::FxHashMap<String, f64> {
        let lv = match key {
            SkillSlotKey::Attack => self.skill_levels[0],
            SkillSlotKey::Battle => self.skill_levels[1],
            SkillSlotKey::Combo => self.skill_levels[2],
            SkillSlotKey::Ultimate => self.skill_levels[3],
        };
        self.op.skill_bb(key, sub_idx, lv, self.potential)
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
    pub slot: u8,
}

#[derive(Clone, Copy, Debug)]
pub struct TeamStaticView<'a> {
    pub my_slot: u8,
    pub slot_count: u8,
    pub my_elem: Elem,
    pub slot0_elem: Elem,
    pub weapon_kind: WeaponProcKind,
    pub suit_kind: SuitProcKind,
    pub wisd: i32,
    pub will: i32,
    pub potential: u8,
    pub elite: u8,
    pub _marker: std::marker::PhantomData<&'a ()>,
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

pub fn standard_attack_chain(
    weapon_type: u8,
    segments: u8,
    total_mult: f64,
    final_poise: f64,
    final_atb: f64,
    elem: Elem,
) -> AttackChainSpec {
    let n = segments.clamp(3, 5);
    let total_ms: u32 = match weapon_type {
        3 => {
            if n <= 3 {
                2950
            } else if n == 4 {
                if final_poise >= 22.0 { 3450 } else { 3300 }
            } else {
                3150
            }
        }
        5 => {
            if n <= 4 {
                2850
            } else {
                3050
            }
        }
        2 => {
            if n <= 4 {
                2800
            } else {
                3050
            }
        }
        6 => {
            if n <= 4 {
                2600
            } else {
                2900
            }
        }
        _ => {
            if n <= 3 {
                2350
            } else if n == 4 {
                2550
            } else {
                2800
            }
        }
    };
    let dummy = AttackStageSpec {
        duration_combat_ms: 500,
        hit_offset_combat_ms: 300,
        elem,
        mult: 0.0,
        poise: 0.0,
        sp_gain_milli: 0,
        is_final_strike: false,
        extra_dmg_bonus: 0.0,
        hit_segments: 1,
    };
    let mut stages = [dummy; 6];
    // Weight final heavy stage slightly longer and heavier (~38% of chain damage & ~34% of time)
    let light_cnt = (n - 1) as u32;
    let final_dur = (total_ms * 34) / 100;
    let rem_dur = total_ms.saturating_sub(final_dur);
    let per_light_dur = rem_dur / light_cnt.max(1);
    let final_mult = total_mult * 0.38;
    let per_light_mult = (total_mult - final_mult) / (light_cnt.max(1) as f64);

    let mut used_dur = 0u32;
    for i in 0..(n as usize) {
        let is_last = i + 1 == (n as usize);
        let dur = if is_last {
            total_ms.saturating_sub(used_dur)
        } else {
            per_light_dur
        };
        used_dur += dur;
        let hit_off = if is_last {
            ((dur * 62) / 100).max(120)
        } else {
            ((dur * 55) / 100).max(90)
        };
        stages[i] = AttackStageSpec {
            duration_combat_ms: dur,
            hit_offset_combat_ms: hit_off.min(dur.saturating_sub(20)),
            elem,
            mult: if is_last { final_mult } else { per_light_mult },
            poise: if is_last { final_poise } else { 0.0 },
            sp_gain_milli: if is_last {
                (final_atb * 1000.0).round() as i64
            } else {
                0
            },
            is_final_strike: is_last,
            extra_dmg_bonus: 0.0,
            hit_segments: 1,
        };
    }
    AttackChainSpec {
        stages,
        stage_count: n,
        is_enhanced_form: false,
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ComboPromptSummary {
    pub consumed_stacks: u8,
    pub elem: Option<Elem>,
    pub remain_combat_ms: u64,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct AllyWorldSummary {
    pub active: bool,
    pub slot: u8,
    pub elem: Elem,
    pub energy_milli: i64,
    pub ult_cost_milli: i64,
    pub combo_cd_remain_ms: u64,
    pub ult_cd_remain_ms: u64,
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
    Cooldown {
        remain_combat_ms: u64,
        hint: &'static str,
    },
    MissingComboPrompt {
        unlock_by_final_strikes: u8,
        hint: &'static str,
    },
    NeedsFinalStrikes {
        remaining: u8,
        hint: &'static str,
    },
    NeedsTargetState {
        hint: &'static str,
    },
    NeedsField {
        kind: FieldKind,
        hint: &'static str,
    },
    Prerequisite {
        hint: &'static str,
    },
    AlreadyActive {
        hint: &'static str,
    },
    ActorBusy {
        remain_combat_ms: u64,
    },
    RequiresOnFieldController,
}

impl MoveBlock {
    #[inline]
    pub const fn display_reason(&self) -> &'static str {
        match *self {
            Self::InsufficientSp { .. } => "队伍技力不足",
            Self::InsufficientEnergy { .. } => "终结技能量未满",
            Self::Cooldown { hint, .. } => hint,
            Self::MissingComboPrompt { hint, .. } => hint,
            Self::NeedsFinalStrikes { hint, .. } => hint,
            Self::NeedsTargetState { hint } => hint,
            Self::NeedsField { hint, .. } => hint,
            Self::Prerequisite { hint } => hint,
            Self::AlreadyActive { hint } => hint,
            Self::ActorBusy { .. } => "干员动作未结束",
            Self::RequiresOnFieldController => "仅可由当前驻场主控干员施放",
        }
    }
}

#[derive(Clone, Copy)]
pub struct WorldView<'a> {
    pub my_slot: u8,
    pub controller_slot: u8,
    pub slot0_elem: Elem,
    pub elapsed_ms: u64,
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
    pub extra_inflict_elem: Option<Elem>,
    pub extra_inflict_stacks: u8,
    pub extra_burning: bool,
    pub extra_corrupt: bool,
    pub target_fracture: bool,
    pub target_immobilized: bool,
    pub target_slowed: bool,
    pub target_has_phys_vuln: bool,
    pub target_entities_mask: u8,
    pub active_fields_mask: u8,
    pub allies: [AllyWorldSummary; 4],
    pub target_has_damage_pool_owned_by_me: bool,
    pub target_damage_pool_remain_ms: u64,
    pub active_combo_prompt: Option<ComboPromptSummary>,
    pub _marker: std::marker::PhantomData<&'a ()>,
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

    /// Total arts infliction stacks matching `elem` across the primary target and extra targets.
    #[inline]
    pub const fn total_inflict_stacks_matching(&self, elem: Elem) -> u8 {
        let primary = match self.target_inflict_elem {
            Some(e) if e as u8 == elem as u8 => self.target_inflict_stacks,
            _ => 0,
        };
        let extra_per = match self.extra_inflict_elem {
            Some(e) if e as u8 == elem as u8 => self.extra_inflict_stacks,
            _ => 0,
        };
        primary.saturating_add(extra_per.saturating_mul(self.extra_target_count()))
    }

    /// Number of targets currently afflicted with Burning or Corrupt (`0..=target_count`).
    #[inline]
    pub const fn burning_or_corrupt_target_count(&self) -> u8 {
        let primary: u8 = if self.target_burning || self.target_corrupt { 1 } else { 0 };
        let extra = if self.extra_burning || self.extra_corrupt {
            self.extra_target_count()
        } else {
            0
        };
        primary.saturating_add(extra)
    }

    #[inline]
    pub const fn target_is_clean(&self) -> bool {
        self.target_break_stacks == 0 && self.target_inflict_stacks == 0
    }

    #[inline]
    pub const fn has_target_entity(&self, kind: TargetEntityKind) -> bool {
        (self.target_entities_mask & kind.bit()) != 0
    }

    #[inline]
    pub const fn has_field(&self, kind: FieldKind) -> bool {
        (self.active_fields_mask & kind.bit()) != 0
    }

    #[inline]
    pub const fn ult_ready(&self) -> bool {
        self.my_ult_cd_remain_ms == 0 && self.my_energy_milli >= self.my_ult_cost_milli
    }

    #[inline]
    pub const fn ult_block(&self) -> Option<MoveBlock> {
        if self.my_ult_cd_remain_ms > 0 {
            Some(MoveBlock::Cooldown {
                remain_combat_ms: self.my_ult_cd_remain_ms,
                hint: "终结技尚在冷却中",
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
    pub const fn combo_prompt_block(
        &self,
        cd_hint: &'static str,
        prompt_hint: &'static str,
        unlock_by_final_strikes: u8,
    ) -> Option<MoveBlock> {
        if self.my_combo_cd_remain_ms > 0 {
            Some(MoveBlock::Cooldown {
                remain_combat_ms: self.my_combo_cd_remain_ms,
                hint: cd_hint,
            })
        } else if self.active_combo_prompt.is_none() {
            Some(MoveBlock::MissingComboPrompt {
                unlock_by_final_strikes,
                hint: prompt_hint,
            })
        } else {
            None
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct InlineCues<C: Copy> {
    buf: [Option<(u32, C)>; 8],
    len: u8,
}

impl<C: Copy> Default for InlineCues<C> {
    fn default() -> Self {
        Self::empty()
    }
}

impl<C: Copy> InlineCues<C> {
    #[inline]
    pub const fn empty() -> Self {
        Self {
            buf: [None; 8],
            len: 0,
        }
    }

    #[inline]
    pub const fn single(offset_ms: u32, cue: C) -> Self {
        let mut buf = [None; 8];
        buf[0] = Some((offset_ms, cue));
        Self { buf, len: 1 }
    }

    #[inline]
    pub fn clear(&mut self) {
        self.len = 0;
    }

    #[inline]
    pub fn push(&mut self, item: (u32, C)) {
        let idx = self.len as usize;
        if idx < 8 {
            self.buf[idx] = Some(item);
            self.len += 1;
        }
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.len as usize
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    #[inline]
    pub fn iter(&self) -> impl Iterator<Item = (u32, C)> + '_ {
        self.buf[..(self.len as usize)].iter().filter_map(|&x| x)
    }

    #[inline]
    pub fn map_into<U: Copy>(&self, wrap: fn(C) -> U) -> InlineCues<U> {
        let mut out = InlineCues::empty();
        for i in 0..(self.len as usize) {
            if let Some((off, c)) = self.buf[i] {
                out.buf[i] = Some((off, wrap(c)));
            }
        }
        out.len = self.len;
        out
    }
}

impl<C: Copy> From<Vec<(u32, C)>> for InlineCues<C> {
    fn from(v: Vec<(u32, C)>) -> Self {
        let mut out = Self::empty();
        for item in v {
            out.push(item);
        }
        out
    }
}

impl<C: Copy, const N: usize> From<[(u32, C); N]> for InlineCues<C> {
    fn from(arr: [(u32, C); N]) -> Self {
        let mut out = Self::empty();
        for item in arr {
            out.push(item);
        }
        out
    }
}

#[derive(Clone, Copy, Debug)]
pub struct MoveDescriptor {
    pub action: InstructionActionKind,
    pub form_id: &'static str,
    pub label: &'static str,
    pub short_label: &'static str,
    pub icon_kind: &'static str,
    pub cue_hint: &'static str,
    pub sp_cost_milli: i64,
    pub spends_ult_energy: bool,
    pub consumes_combo_prompt: bool,
    pub starts_combo_cd_ms: Option<u64>,
    pub starts_ult_cd_ms: Option<u64>,
    pub can_off_field: bool,
    pub preserves_controller_chain: bool,
    pub cinematic_stop_ms: u32,
    pub actor_occupy_combat_ms: u32,
    pub input_lock_elapsed_ms: u32,
    pub derived_policy_key: Option<&'static str>,
    pub ergonomics_cost: u16,
    pub consumes_team_reaction_for_self: bool,
    pub waits_for_inflight_damage: bool,
    pub block: Option<MoveBlock>,
    pub cues: InlineCues<LocalCueEnum>,
}

#[derive(Default)]
pub struct MoveList {
    pub items: Vec<MoveDescriptor>,
}

pub struct LocalMoveBuilder<'a, C: Copy> {
    out: &'a mut MoveList,
    wrap: fn(C) -> LocalCueEnum,
}

impl<'a, C: Copy> LocalMoveBuilder<'a, C> {
    pub fn new(out: &'a mut MoveList, wrap: fn(C) -> LocalCueEnum) -> Self {
        Self { out, wrap }
    }

    pub fn push(&mut self, desc: LocalMoveSpec<C>) {
        let cues = desc.cues.map_into(self.wrap);
        let short_label = if !desc.short_label.is_empty() {
            desc.short_label
        } else {
            match desc.action {
                InstructionActionKind::Battle => "战技",
                InstructionActionKind::Combo => "连携",
                InstructionActionKind::Ultimate => "终结",
                InstructionActionKind::UltimateP2 => "二段",
                InstructionActionKind::Plunge => "下落",
                InstructionActionKind::Pickup => "拾取",
                InstructionActionKind::Hold => desc.label,
            }
        };
        self.out.items.push(MoveDescriptor {
            action: desc.action,
            form_id: desc.form_id,
            label: desc.label,
            short_label,
            icon_kind: desc.icon_kind,
            cue_hint: desc.cue_hint,
            sp_cost_milli: desc.sp_cost_milli,
            spends_ult_energy: desc.spends_ult_energy,
            consumes_combo_prompt: desc.consumes_combo_prompt,
            starts_combo_cd_ms: desc.starts_combo_cd_ms,
            starts_ult_cd_ms: desc.starts_ult_cd_ms,
            can_off_field: desc.can_off_field,
            preserves_controller_chain: desc.preserves_controller_chain,
            cinematic_stop_ms: desc.cinematic_stop_ms,
            actor_occupy_combat_ms: desc.actor_occupy_combat_ms,
            input_lock_elapsed_ms: desc.input_lock_elapsed_ms,
            derived_policy_key: desc.derived_policy_key,
            ergonomics_cost: desc.ergonomics_cost,
            consumes_team_reaction_for_self: desc.consumes_team_reaction_for_self,
            waits_for_inflight_damage: desc.waits_for_inflight_damage,
            block: desc.block,
            cues,
        });
    }
}

pub struct LocalMoveSpec<C: Copy> {
    pub action: InstructionActionKind,
    pub form_id: &'static str,
    pub label: &'static str,
    pub short_label: &'static str,
    pub icon_kind: &'static str,
    pub cue_hint: &'static str,
    pub sp_cost_milli: i64,
    pub spends_ult_energy: bool,
    pub consumes_combo_prompt: bool,
    pub starts_combo_cd_ms: Option<u64>,
    pub starts_ult_cd_ms: Option<u64>,
    pub can_off_field: bool,
    pub preserves_controller_chain: bool,
    pub cinematic_stop_ms: u32,
    pub actor_occupy_combat_ms: u32,
    pub input_lock_elapsed_ms: u32,
    pub derived_policy_key: Option<&'static str>,
    pub ergonomics_cost: u16,
    pub consumes_team_reaction_for_self: bool,
    pub waits_for_inflight_damage: bool,
    pub block: Option<MoveBlock>,
    pub cues: InlineCues<C>,
}

impl<C: Copy> LocalMoveSpec<C> {
    pub fn battle(
        form_id: &'static str,
        label: &'static str,
        sp_cost_milli: i64,
        hit_offset_ms: u32,
        occupy_ms: u32,
        cue: C,
        block: Option<MoveBlock>,
    ) -> Self {
        Self {
            action: InstructionActionKind::Battle,
            form_id,
            label,
            short_label: "",
            icon_kind: "battle",
            cue_hint: if sp_cost_milli >= 100_000 {
                "满1格即按"
            } else if sp_cost_milli > 0 {
                "够技力即按"
            } else {
                "派生即按"
            },
            sp_cost_milli,
            spends_ult_energy: false,
            consumes_combo_prompt: false,
            starts_combo_cd_ms: None,
            starts_ult_cd_ms: None,
            can_off_field: true,
            preserves_controller_chain: false,
            cinematic_stop_ms: 0,
            actor_occupy_combat_ms: occupy_ms,
            input_lock_elapsed_ms: 170,
            derived_policy_key: None,
            ergonomics_cost: 0,
            consumes_team_reaction_for_self: false,
            waits_for_inflight_damage: false,
            block,
            cues: InlineCues::single(hit_offset_ms, cue),
        }
    }

    pub fn combo(
        form_id: &'static str,
        label: &'static str,
        base_cd_ms: u64,
        consumes_prompt: bool,
        hit_offset_ms: u32,
        occupy_ms: u32,
        cue: C,
        block: Option<MoveBlock>,
    ) -> Self {
        Self {
            action: InstructionActionKind::Combo,
            form_id,
            label,
            short_label: "",
            icon_kind: "combo",
            cue_hint: "亮起即按",
            sp_cost_milli: 0,
            spends_ult_energy: false,
            consumes_combo_prompt: consumes_prompt,
            starts_combo_cd_ms: Some(base_cd_ms),
            starts_ult_cd_ms: None,
            can_off_field: true,
            preserves_controller_chain: true,
            cinematic_stop_ms: 0,
            actor_occupy_combat_ms: occupy_ms,
            input_lock_elapsed_ms: 150,
            derived_policy_key: None,
            ergonomics_cost: 0,
            consumes_team_reaction_for_self: false,
            waits_for_inflight_damage: false,
            block,
            cues: InlineCues::single(hit_offset_ms, cue),
        }
    }

    pub fn ultimate(
        form_id: &'static str,
        label: &'static str,
        ult_cd_ms: u64,
        cinematic_stop_ms: u32,
        occupy_combat_ms: u32,
        cues: impl Into<InlineCues<C>>,
        block: Option<MoveBlock>,
    ) -> Self {
        Self {
            action: InstructionActionKind::Ultimate,
            form_id,
            label,
            short_label: "",
            icon_kind: "ult",
            cue_hint: "爆发窗口按",
            sp_cost_milli: 0,
            spends_ult_energy: true,
            consumes_combo_prompt: false,
            starts_combo_cd_ms: None,
            starts_ult_cd_ms: Some(ult_cd_ms),
            can_off_field: true,
            preserves_controller_chain: false,
            cinematic_stop_ms,
            actor_occupy_combat_ms: occupy_combat_ms,
            input_lock_elapsed_ms: 180,
            derived_policy_key: None,
            ergonomics_cost: 0,
            consumes_team_reaction_for_self: false,
            waits_for_inflight_damage: false,
            block,
            cues: cues.into(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct HitOrder {
    pub elem: Elem,
    pub mult: f64,
    pub kind: HitSkillKind,
    pub label: &'static str,
    pub poise: f64,
    pub hit_segments: u8,
    pub is_anchor_payoff: bool,
    pub extra_crit_rate: f64,
    pub extra_crit_dmg: f64,
    pub extra_dmg_bonus: f64,
    pub elem_vuln_amp: Option<(Elem, f64)>,
    pub ignore_res: f64,
}

impl HitOrder {
    pub const fn new(
        elem: Elem,
        mult: f64,
        kind: HitSkillKind,
        label: &'static str,
        poise: f64,
    ) -> Self {
        Self {
            elem,
            mult,
            kind,
            label,
            poise,
            hit_segments: 1,
            is_anchor_payoff: false,
            extra_crit_rate: 0.0,
            extra_crit_dmg: 0.0,
            extra_dmg_bonus: 0.0,
            elem_vuln_amp: None,
            ignore_res: 0.0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct BuffRequest {
    pub key: &'static str,
    pub label: &'static str,
    pub kind: BuffKind,
    pub elem_filter: ElemFilter,
    pub value: f64,
    pub dur_combat_ms: u64,
    pub stack_mode: BuffStackMode,
}

impl BuffRequest {
    #[inline]
    pub const fn new(
        key: &'static str,
        label: &'static str,
        kind: BuffKind,
        elem_filter: ElemFilter,
        value: f64,
        dur_combat_ms: u64,
    ) -> Self {
        Self {
            key,
            label,
            kind,
            elem_filter,
            value,
            dur_combat_ms,
            stack_mode: BuffStackMode::OwnerRefresh,
        }
    }

    #[inline]
    pub const fn shared_gear(
        key: &'static str,
        label: &'static str,
        kind: BuffKind,
        elem_filter: ElemFilter,
        value: f64,
        dur_combat_ms: u64,
    ) -> Self {
        Self {
            key,
            label,
            kind,
            elem_filter,
            value,
            dur_combat_ms,
            stack_mode: BuffStackMode::SharedAura,
        }
    }

    #[inline]
    pub const fn with_stack_mode(mut self, stack_mode: BuffStackMode) -> Self {
        self.stack_mode = stack_mode;
        self
    }
}

#[derive(Clone, Debug)]
pub enum WorldEffect {
    DealHit(HitOrder),
    SettleFixedTrueDamage {
        amount: f64,
        poise: f64,
        label: &'static str,
    },
    ApplyArtsInfliction {
        elem: Elem,
        from_battle: bool,
        scope: TargetScope,
    },
    ConsumeArtsInfliction {
        filter: Option<Elem>,
        emit_consume_fact: bool,
        scope: TargetScope,
    },
    ConsumeArtsInflictionStacks {
        filter: Option<Elem>,
        max_stacks: u8,
        emit_consume_fact: bool,
    },
    TriggerForcedArtsAnomaly {
        kind: ArtsAnomalyKind,
        dur_ms: u64,
        enh_rate: f64,
        extra_levels: u8,
        from_battle: bool,
        scope: TargetScope,
    },
    ConsumeArtsAnomalies {
        burning: bool,
        conduct: bool,
        frozen: bool,
        corrupt: bool,
        from_battle: bool,
    },
    ApplyPhysAnomaly {
        kind: PhysAnomalyKind,
        applied_cc: bool,
        from_battle: bool,
        crush_mult_scale: f64,
    },
    AddBreakStacksDirectly {
        count: u8,
    },
    RefundCastSp {
        sp_milli: i64,
    },
    RecoverSkillSp {
        sp_milli: i64,
    },
    GrantSelfEnergy {
        amount_milli: i64,
        flat: bool,
        source: EnergySourceTag,
    },
    GrantSlotEnergy {
        target_slot: u8,
        amount_milli: i64,
        flat: bool,
    },
    ApplyBuff(BuffRequest),
    ApplyStatusEffect {
        kind: StatusEffectKind,
        dur_combat_ms: u64,
    },
    ApplyAllAlliesSelfArts {
        key: &'static str,
        label: &'static str,
        value: f64,
        dur_combat_ms: u64,
    },
    OpenDamageRecordingPool {
        rate: f64,
        dur_combat_ms: u64,
        label: &'static str,
    },
    CloseDamageRecordingPool {
        poise: f64,
        label: &'static str,
    },
    OpenField {
        kind: FieldKind,
        dur_combat_ms: u64,
        label: &'static str,
    },
    CloseField {
        kind: FieldKind,
    },
    SetTargetEntity {
        kind: TargetEntityKind,
        active: bool,
    },
    OpenComboOpportunity {
        reason: &'static str,
        dur_combat_ms: u64,
        consumed_stacks: u8,
        elem: Option<Elem>,
    },
    ReduceSlotComboCd {
        target_slot: u8,
        amount_ms: u64,
    },
    ScaleSelfComboCdRemaining {
        keep_ratio: f64,
    },
    SetSelfComboCdRate {
        rate_x100: u32,
        until_combat_ms: u64,
    },
    SetForcedController {
        until_combat_ms: u64,
    },
    LockSelfEnergyGain {
        until_combat_ms: u64,
    },
    ArmOneShotAllySpRefund {
        elem_mask: u8,
        min_cost_milli: i64,
        refund_milli: i64,
        dur_combat_ms: u64,
    },
    SetTargetControl {
        immobilize_ms: u64,
        slow_ms: u64,
    },
    TriggerHealProc {
        is_combo: bool,
        target_controller_only: bool,
    },
    ScheduleLocalCue {
        delay_combat_ms: u64,
        cue: LocalCueEnum,
        drains_tail: bool,
    },
}

pub struct EffectEmitter<'a> {
    pub out: &'a mut Vec<WorldEffect>,
}

impl<'a> EffectEmitter<'a> {
    pub fn new(out: &'a mut Vec<WorldEffect>) -> Self {
        Self { out }
    }

    pub fn scoped<C: Copy>(&mut self, wrap: fn(C) -> LocalCueEnum) -> ScopedEffectEmitter<'_, C> {
        ScopedEffectEmitter {
            out: self.out,
            wrap,
        }
    }
}

pub struct ScopedEffectEmitter<'a, C: Copy> {
    out: &'a mut Vec<WorldEffect>,
    wrap: fn(C) -> LocalCueEnum,
}

impl<'a, C: Copy> ScopedEffectEmitter<'a, C> {
    #[inline]
    pub fn emit(&mut self, fx: WorldEffect) {
        self.out.push(fx);
    }

    #[inline]
    pub fn schedule_cue(&mut self, delay_combat_ms: u64, cue: C) {
        self.out.push(WorldEffect::ScheduleLocalCue {
            delay_combat_ms,
            cue: (self.wrap)(cue),
            drains_tail: true,
        });
    }

    #[inline]
    pub fn schedule_passive_expiry_cue(&mut self, delay_combat_ms: u64, cue: C) {
        self.out.push(WorldEffect::ScheduleLocalCue {
            delay_combat_ms,
            cue: (self.wrap)(cue),
            drains_tail: false,
        });
    }
}

#[derive(Clone, Debug)]
pub enum CombatFact {
    FinalStrikeImpact {
        controller_slot: u8,
        target_was_clean: bool,
    },
    PlungeImpact {
        controller_slot: u8,
        consumed_water_field: bool,
    },
    FieldExpired {
        owner_slot: u8,
        kind: FieldKind,
    },
    ArtsInflictionApplied {
        source_slot: u8,
        elem: Elem,
        new_stacks: u8,
    },
    SpellBurstTriggered {
        source_slot: u8,
        elem: Elem,
        stacks: u8,
    },
    ArtsInflictionConsumed {
        source_slot: u8,
        elem: Elem,
        consumed_stacks: u8,
    },
    ArtsAnomalyApplied {
        source_slot: u8,
        kind: ArtsAnomalyKind,
        levels: u8,
    },
    ArtsAnomalyConsumed {
        source_slot: u8,
        kind: ArtsAnomalyKind,
        levels: u8,
    },
    PhysAnomalyApplied {
        source_slot: u8,
        kind: PhysAnomalyKind,
        new_break_stacks: u8,
        consumed_break_stacks: u8,
        applied_cc: bool,
    },
    TargetControlApplied {
        source_slot: u8,
    },
    TargetStaggered {
        source_slot: u8,
    },
    OriginiumCrystalShattered {
        breaker_slot: u8,
    },
    AllyComboExecuted {
        source_slot: u8,
    },
}

#[derive(Clone, Copy, Debug)]
pub struct PaletteExtraMove {
    pub action: InstructionActionKind,
    pub form_id: &'static str,
    pub label: &'static str,
}

pub trait OperatorKit: Sized {
    const OP: OperatorId;
    type State: Clone + std::fmt::Debug + PartialEq + Eq + std::hash::Hash;
    type Cue: Copy + Clone + std::fmt::Debug + PartialEq + Eq + std::hash::Hash;

    fn team_panel_aura(_view: AuraSourceView<'_>) -> Option<TeamPanelAura> {
        None
    }

    fn modify_panel(_view: SelfPanelView<'_>, _accum: &mut PanelAccum) {}

    fn stances() -> &'static [StanceSpec] {
        &[]
    }

    fn compile(view: CompileView<'_>) -> Self;

    fn accepts_team_sp_convert(&self) -> bool {
        true
    }

    fn default_role_class(&self, _view: TeamStaticView<'_>) -> DefaultRoleClass {
        DefaultRoleClass::SubCore
    }

    fn build_profile(&self) -> KitBuildProfile {
        KitBuildProfile::default()
    }

    fn attack_chain_spec(&self, _state: &Self::State, _view: WorldView<'_>) -> AttackChainSpec;

    fn initial_state(&self, start: StartView) -> Self::State;

    fn describe_moves(
        &self,
        state: &Self::State,
        view: WorldView<'_>,
        out: &mut LocalMoveBuilder<'_, Self::Cue>,
    );

    fn resolve_cue(
        &self,
        state: &mut Self::State,
        cue: Self::Cue,
        view: WorldView<'_>,
        fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    );

    fn on_fact(
        &self,
        _state: &mut Self::State,
        _fact: &CombatFact,
        _view: WorldView<'_>,
        _fx: &mut ScopedEffectEmitter<'_, Self::Cue>,
    ) {
    }

    fn hud_badges(&self, _state: &Self::State, _view: WorldView<'_>, _out: &mut Vec<HudBadgeSpec>) {
    }

    fn derived_policies(&self, _view: TeamStaticView<'_>, _out: &mut Vec<DerivedPolicyMeta>) {}

    fn extra_palette_moves(&self, _view: TeamStaticView<'_>, _out: &mut Vec<PaletteExtraMove>) {}
}

include!("registry_gen.rs");
