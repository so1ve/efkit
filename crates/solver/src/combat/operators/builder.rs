use crate::combat::api::{Elem, InstructionActionKind};
use crate::combat::catalog::SkillLabel;

use super::LocalCueEnum;
use super::types::{MoveBlock, MoveTacticalRole};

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
    pub fn push(&mut self, item: (u32, C)) {
        let idx = self.len as usize;
        if idx < 8 {
            self.buf[idx] = Some(item);
            self.len += 1;
        }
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
pub struct MoveDescriptor<C: Copy = LocalCueEnum> {
    pub action: InstructionActionKind,
    pub form_id: &'static str,
    pub label: SkillLabel,
    pub short_label: &'static str,
    pub icon_kind: &'static str,
    pub cue_hint: &'static str,
    pub visual_tag: &'static str,
    pub elem_hint: Option<Elem>,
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
    pub tactical_role: MoveTacticalRole,
    pub block: Option<MoveBlock>,
    pub cues: InlineCues<C>,
}

impl<C: Copy> MoveDescriptor<C> {
    pub fn battle(
        form_id: &'static str,
        label: impl Into<SkillLabel>,
        sp_cost_milli: i64,
        hit_offset_ms: u32,
        occupy_ms: u32,
        cue: C,
        block: Option<MoveBlock>,
    ) -> Self {
        Self {
            action: InstructionActionKind::Battle,
            form_id,
            label: label.into(),
            short_label: "",
            icon_kind: "battle",
            cue_hint: if sp_cost_milli >= 100_000 {
                "满1格即按"
            } else if sp_cost_milli > 0 {
                "够技力即按"
            } else {
                "派生即按"
            },
            visual_tag: "",
            elem_hint: None,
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
            tactical_role: MoveTacticalRole::Normal,
            block,
            cues: InlineCues::single(hit_offset_ms, cue),
        }
    }

    pub fn combo(
        form_id: &'static str,
        label: impl Into<SkillLabel>,
        base_cd_ms: u64,
        hit_offset_ms: u32,
        occupy_ms: u32,
        cue: C,
        block: Option<MoveBlock>,
    ) -> Self {
        Self {
            action: InstructionActionKind::Combo,
            form_id,
            label: label.into(),
            short_label: "",
            icon_kind: "combo",
            cue_hint: "亮起即按",
            visual_tag: "",
            elem_hint: None,
            sp_cost_milli: 0,
            spends_ult_energy: false,
            consumes_combo_prompt: true,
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
            tactical_role: MoveTacticalRole::Normal,
            block,
            cues: InlineCues::single(hit_offset_ms, cue),
        }
    }

    pub fn ultimate(
        form_id: &'static str,
        label: impl Into<SkillLabel>,
        ult_cd_ms: u64,
        cinematic_stop_ms: u32,
        occupy_combat_ms: u32,
        cues: impl Into<InlineCues<C>>,
        block: Option<MoveBlock>,
    ) -> Self {
        Self {
            action: InstructionActionKind::Ultimate,
            form_id,
            label: label.into(),
            short_label: "",
            icon_kind: "ult",
            cue_hint: "爆发窗口按",
            visual_tag: "",
            elem_hint: None,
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
            tactical_role: MoveTacticalRole::Normal,
            block,
            cues: cues.into(),
        }
    }

    #[inline]
    pub fn map_cues<U: Copy>(self, wrap: fn(C) -> U) -> MoveDescriptor<U> {
        let short_label = if !self.short_label.is_empty() {
            self.short_label
        } else {
            match self.action {
                InstructionActionKind::Battle => "战技",
                InstructionActionKind::Combo => "连携",
                InstructionActionKind::Ultimate => "终结",
                InstructionActionKind::UltimateP2 => "二段",
                InstructionActionKind::Plunge => "下落",
                InstructionActionKind::Pickup => "拾取",
                InstructionActionKind::Hold => self.label.base,
            }
        };
        MoveDescriptor {
            action: self.action,
            form_id: self.form_id,
            label: self.label,
            short_label,
            icon_kind: self.icon_kind,
            cue_hint: self.cue_hint,
            visual_tag: self.visual_tag,
            elem_hint: self.elem_hint,
            sp_cost_milli: self.sp_cost_milli,
            spends_ult_energy: self.spends_ult_energy,
            consumes_combo_prompt: self.consumes_combo_prompt,
            starts_combo_cd_ms: self.starts_combo_cd_ms,
            starts_ult_cd_ms: self.starts_ult_cd_ms,
            can_off_field: self.can_off_field,
            preserves_controller_chain: self.preserves_controller_chain,
            cinematic_stop_ms: self.cinematic_stop_ms,
            actor_occupy_combat_ms: self.actor_occupy_combat_ms,
            input_lock_elapsed_ms: self.input_lock_elapsed_ms,
            derived_policy_key: self.derived_policy_key,
            ergonomics_cost: self.ergonomics_cost,
            consumes_team_reaction_for_self: self.consumes_team_reaction_for_self,
            waits_for_inflight_damage: self.waits_for_inflight_damage,
            tactical_role: self.tactical_role,
            block: self.block,
            cues: self.cues.map_into(wrap),
        }
    }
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

    #[inline]
    pub fn push(&mut self, desc: MoveDescriptor<C>) {
        self.out.items.push(desc.map_cues(self.wrap));
    }
}
