use crate::api::{AttrKey, Elem, OperatorPanelReport, SlotLoadoutInput};
use crate::catalog::CATALOG;
use crate::compile::CompiledSlotProgram;
use crate::engine::types::{SimMoveList, instruction_id_matches_operator};
use crate::kits::{
    CompiledTacticalItem, OperatorId, build_operator_ir, compile_suit_ir, compile_weapon_ir,
};
use crate::rules::{DefinitionContext, KitIr};

#[derive(Clone, Debug)]
pub struct SlotStaticStats {
    pub immunity: [f64; 2],
    pub damage_taken_pct: [f64; 5],
    pub op_idx: OperatorId,
    pub report: OperatorPanelReport,
    pub raw_attrs: [f64; 4],
    pub pct_attrs: [f64; 4],
    pub stance_attrs: (i32, i32),
    pub arts_intensity_f64: f64,
    pub ult_cost_milli: i64,
    pub tactical_item: Option<CompiledTacticalItem>,
}

impl SlotStaticStats {
    pub fn runtime_attr(&self, key: AttrKey, extra_pct: f64) -> i32 {
        let idx = key.idx();
        (self.raw_attrs[idx] * (1.0 + self.pct_attrs[idx] + extra_pct)).floor() as i32
    }

    pub fn ability_scalar(&self, extra_pct: f64) -> f64 {
        if extra_pct == 0.0 {
            return self.report.ability_atk_scalar;
        }
        let rates = &CATALOG.raw.battle_const;
        f64::from(self.runtime_attr(self.report.main_attr, extra_pct)) * rates.atk_rate_of_main
            + f64::from(self.runtime_attr(self.report.sub_attr, extra_pct)) * rates.atk_rate_of_sub
    }
}

#[derive(Clone)]
pub struct SquadSlotStatic {
    pub slot: u8,
    pub level: u8,
    pub operator_id: &'static str,
    pub excluded_forms: u16,
    pub pinned_combo_rank: Option<u8>,
    pub panel: SlotStaticStats,
    pub program: CompiledSlotProgram,
    pub plunge_mult: f64,
    pub finisher_mult: Option<f64>,
    pub plunge_elem: Elem,
    pub accepts_sp_convert: bool,
}

impl SquadSlotStatic {
    #[inline]
    pub fn slot0_elem(squad: &[Self]) -> Elem {
        squad
            .iter()
            .find(|s| s.slot == 0)
            .map_or(Elem::Physical, |s| s.panel.report.element)
    }

    pub fn filter_forms(&self, moves: &mut SimMoveList) {
        if self.excluded_forms != 0 {
            moves
                .items
                .retain(|mv| self.excluded_forms & mv.form.local_bit() == 0);
        }
    }
}

#[inline]
pub fn find_slot_by_operator_key(squad: &[SquadSlotStatic], key: &str) -> Option<usize> {
    let trimmed = key.trim();
    if trimmed.is_empty() {
        return None;
    }
    squad
        .iter()
        .position(|s| instruction_id_matches_operator(trimmed, s.operator_id))
}

pub fn apply_pinned_combo_priority(squad: &mut [SquadSlotStatic], pinned: Option<&[String]>) {
    for s in squad.iter_mut() {
        s.pinned_combo_rank = None;
    }
    let Some(order) = pinned else {
        return;
    };
    let mut rank = 0u8;
    for key in order {
        if let Some(pos) = find_slot_by_operator_key(squad, key)
            && squad[pos].pinned_combo_rank.is_none()
        {
            squad[pos].pinned_combo_rank = Some(rank);
            rank = rank.saturating_add(1);
        }
    }
}

/// Compiles a single slot's merged operator + weapon + suit `CompiledSlotProgram` from its loadout & panel.
pub fn compile_slot_program(
    input: &SlotLoadoutInput,
    panel: &SlotStaticStats,
) -> Option<CompiledSlotProgram> {
    let catalog = &*CATALOG;
    let cat_op = catalog.resolve_operator(input.operator_key())?;
    let op_ir = build_operator_ir(
        panel.op_idx,
        &DefinitionContext {
            op: cat_op,
            elite: input.elite,
            potential: input.potential.min(5),
            skill_levels: input.skill_levels,
            wisd: panel.stance_attrs.0,
            will: panel.stance_attrs.1,
        },
    );
    let wpn_ir: Option<KitIr> = catalog
        .raw
        .weapons
        .get(&input.weapon_id)
        .map(|wpn| compile_weapon_ir(wpn, &input.weapon_ranks));
    let suit_ir: Option<KitIr> = panel
        .report
        .active_suit_id
        .as_deref()
        .and_then(|sid| catalog.raw.suits.get(sid))
        .map(|suit| compile_suit_ir(&suit.id, &suit.bb));

    let mut kits: Vec<&KitIr> = Vec::with_capacity(3);
    kits.push(&op_ir);
    if let Some(ref w) = wpn_ir {
        kits.push(w);
    }
    if let Some(ref s) = suit_ir {
        kits.push(s);
    }
    Some(
        CompiledSlotProgram::compile(&kits, None, cat_op.main_attr, cat_op.sub_attr)
            .unwrap_or_else(|e| {
                panic!(
                    "IR compile failed for {} (wpn={}, suit={:?}): {:?}",
                    cat_op.id, input.weapon_id, panel.report.active_suit_id, e
                )
            }),
    )
}

pub fn compile_squad_static(
    squad_inputs: &[SlotLoadoutInput],
    panels: &[Option<SlotStaticStats>],
) -> Vec<SquadSlotStatic> {
    let catalog = &*CATALOG;
    let mut out = Vec::with_capacity(4);
    for (idx, (input, opt_panel)) in squad_inputs.iter().zip(panels.iter()).take(4).enumerate() {
        let Some(panel) = opt_panel.as_ref() else {
            continue;
        };
        let Some(cat_op) = catalog.resolve_operator(input.operator_key()) else {
            continue;
        };
        let Some(program) = compile_slot_program(input, panel) else {
            continue;
        };
        let (_, _, _, _, plunge_mult, atk_is_phys) =
            cat_op.standard_attack_compile(input.skill_levels[0]);
        let plunge_elem = if atk_is_phys {
            Elem::Physical
        } else {
            cat_op.element
        };
        let accepts_sp_convert = program.ir.accepts_team_sp_convert;

        out.push(SquadSlotStatic {
            slot: idx as u8,
            level: input.level.clamp(1, 90),
            operator_id: cat_op.id.as_str(),
            excluded_forms: 0,
            pinned_combo_rank: None,
            panel: panel.clone(),
            program,
            plunge_mult,
            finisher_mult: cat_op.finisher_mult(input.skill_levels[0]),
            plunge_elem,
            accepts_sp_convert,
        });
    }
    out
}
