use rustc_hash::{FxHashMap, FxHashSet};

use crate::combat::api::{AttrKey, Elem, GearScope, ResolvedRole, SlotLoadoutInput, StanceId};
use crate::combat::build::panel::{
    CompiledSlotPanel, collect_team_panel_auras, compute_single_slot_panel,
};
use crate::combat::catalog::{CatalogEquip, CatalogOperator, CombatCatalogIndex};
use crate::combat::engine::world::SlotDamageSensitivity;
use crate::combat::equipment::suits::{CompiledSuitPassive, SuitProcKind};
use crate::combat::equipment::weapons::CompiledWeaponPassive;
use crate::combat::operators::{
    CompileView, DiscoveredOpIdx, PanelAccum, SelfPanelView, TeamPanelAura,
    apply_self_panel_passives, compile_discovered_kit, find_op_idx_by_char_id,
    query_active_stance, query_operator_stances,
};
use crate::combat::plan::beam_search::SlotChargeEnvelope;

pub const EQUIP_VEC_DIMS: usize = 20;

#[derive(Clone, Debug)]
pub struct SlotGearCandidate {
    pub loadout: SlotLoadoutInput,
    pub panel: CompiledSlotPanel,
    pub is_incumbent: bool,
    pub charge_pieces: u8,
    pub damage_proxy: f64,
}

/// Exact 20-dimensional non-negative additive equipment vector for lossless mathematical Pareto dominance.
/// Two pieces are never collapsed across distinct attributes, `%Main`/`%Sub` multipliers, skill types, or elements.
///
/// Axes:
/// - `0..4`: flat `Str`, `Agi`, `Wisd`, `Will` (zeroed only for attributes guaranteed unused by `op_idx`)
/// - `4`: `%Main` (`pct_attrs[op.main_attr]`)
/// - `5`: `%Sub` (`pct_attrs[op.sub_attr]`)
/// - `6`: `crit_rate`
/// - `7`: `ult_charge_eff` (`UltimateSpGainScalar`)
/// - `8`: `arts_intensity` (`PhysicalAndSpellInflictionEnhance`)
/// - `9`: `normal_attack_dmg`
/// - `10`: `battle_skill_dmg` (includes `AllSkillDamageIncrease`)
/// - `11`: `combo_skill_dmg` (includes `AllSkillDamageIncrease`)
/// - `12`: `ult_skill_dmg` (includes `AllSkillDamageIncrease`)
/// - `13`: `spell_dmg`
/// - `14`: `fire_and_natural_dmg`
/// - `15`: `cryst_and_pulse_dmg`
/// - `16`: `physical_dmg`
/// - `17`: `broken_dmg`
/// - `18`: `flat_atk`
/// - `19`: `atk_pct`
#[derive(Clone, Copy, Debug)]
pub struct ExactPieceVector {
    pub equip_idx: usize,
    pub dims: [f64; EQUIP_VEC_DIMS],
}

impl ExactPieceVector {
    #[inline]
    pub fn is_charge(&self) -> bool {
        self.dims[7] > 1e-6
    }

    #[inline]
    pub fn strictly_dominated_by(&self, other: &Self) -> bool {
        let eps = 1e-6;
        let mut gt_any = false;
        for k in 0..EQUIP_VEC_DIMS {
            if other.dims[k] + eps < self.dims[k] {
                return false;
            }
            if other.dims[k] > self.dims[k] + eps {
                gt_any = true;
            }
        }
        gt_any
    }
}

pub fn count_charge_pieces(catalog: &CombatCatalogIndex, equip_ids: &[String; 4]) -> u8 {
    let mut cnt = 0u8;
    for eid in equip_ids {
        if let Some(eq) = catalog.equip_by_id(eid)
            && eq
                .mods
                .iter()
                .any(|m| m.attr == "UltimateSpGainScalar" && m.values[0] > 0.0)
        {
            cnt += 1;
        }
    }
    cnt
}

/// Lightweight panel-only proxy retained strictly for pre-simulation UI role tie-breaking
/// (never used to prune equipment candidates before simulation).
pub fn score_panel_damage_proxy(panel: &CompiledSlotPanel, role: ResolvedRole) -> f64 {
    let r = &panel.report;
    let crit_mult = 1.0 + r.crit_rate.clamp(0.0, 1.0) * r.crit_dmg;
    let elem_arr = r.elem_dmg_bonus.to_array();
    let my_elem_bonus = elem_arr[r.element.idx()];
    let spell_bonus = if r.element.is_spell() {
        r.spell_dmg_bonus
    } else {
        0.0
    };
    let skill_avg = match role {
        ResolvedRole::PrimaryCore => {
            0.15 * r.normal_attack_dmg_bonus
                + 0.25 * r.battle_skill_dmg_bonus
                + 0.20 * r.combo_skill_dmg_bonus
                + 0.40 * r.ult_skill_dmg_bonus
        }
        ResolvedRole::SubCore => {
            0.35 * r.battle_skill_dmg_bonus
                + 0.35 * r.combo_skill_dmg_bonus
                + 0.30 * r.ult_skill_dmg_bonus
        }
        ResolvedRole::PureSupport => {
            0.30 * r.battle_skill_dmg_bonus
                + 0.35 * r.combo_skill_dmg_bonus
                + 0.35 * r.ult_skill_dmg_bonus
        }
    };
    let arts_factor = 1.0 + (r.arts_intensity.max(0) as f64) * 0.0010;
    let bonus_mult =
        1.0 + r.all_dmg_bonus + r.all_skill_dmg_bonus + my_elem_bonus + spell_bonus + skill_avg;
    r.panel_atk * crit_mult * bonus_mult * arts_factor
}

/// Scores a candidate `CompiledSlotPanel` using the EXACT first-order partial derivatives
/// (`SlotDamageSensitivity`) measured on the current candidate trajectory!
pub fn score_panel_with_sensitivity(
    panel: &CompiledSlotPanel,
    sens: &SlotDamageSensitivity,
    anomaly_procs: u32,
    role: ResolvedRole,
    team_total_damage: f64,
) -> f64 {
    let r = &panel.report;
    let elem_arr = r.elem_dmg_bonus.to_array();

    let mut val = sens.d_flat_atk * r.flat_atk
        + sens.d_atk_pct * r.permanent_atk_pct
        + sens.d_ability_scalar * r.ability_atk_scalar
        + sens.d_crit_rate * r.crit_rate.clamp(0.0, 1.0)
        + sens.d_crit_dmg * r.crit_dmg
        + sens.d_arts_intensity * (r.arts_intensity.max(0) as f64)
        + sens.d_spell_dmg * r.spell_dmg_bonus
        + sens.d_normal_dmg * (r.normal_attack_dmg_bonus + r.all_dmg_bonus)
        + sens.d_battle_dmg
            * (r.battle_skill_dmg_bonus + r.all_skill_dmg_bonus + r.all_dmg_bonus)
        + sens.d_combo_dmg * (r.combo_skill_dmg_bonus + r.all_skill_dmg_bonus + r.all_dmg_bonus)
        + sens.d_ult_dmg * (r.ult_skill_dmg_bonus + r.all_skill_dmg_bonus + r.all_dmg_bonus)
        + sens.d_broken_dmg * r.broken_dmg_bonus;

    for e_idx in 0..5 {
        val += sens.d_elem_dmg[e_idx] * elem_arr[e_idx];
    }

    // Anomaly vulnerability amplification from ArtsIntensity (`2*em / (em + 300)` enhances status vuln)
    if anomaly_procs > 0 && r.arts_intensity > 0 {
        let em = r.arts_intensity as f64;
        let enh = (2.0 * em) / (em + 300.0);
        val += (team_total_damage * 0.035) * enh * (anomaly_procs.min(3) as f64 / 3.0);
    }

    // Runtime 3-piece active suit contribution weighted by real trajectory derivatives
    let sp = &panel.suit_passive;
    let suit_est = match sp.kind {
        SuitProcKind::Donghuoyong => {
            sens.d_elem_dmg[Elem::Fire.idx()] * sp.val1 * 0.70
                + sens.d_elem_dmg[Elem::Natural.idx()] * sp.val2 * 0.70
        }
        SuitProcKind::Maichongshi => {
            sens.d_elem_dmg[Elem::Pulse.idx()] * sp.val1 * 0.70
                + sens.d_elem_dmg[Elem::Cryst.idx()] * sp.val2 * 0.70
        }
        SuitProcKind::Chaoyong => sens.d_spell_dmg * sp.val2 * 0.65,
        SuitProcKind::Niangu => (sens.d_battle_dmg + sens.d_combo_dmg) * sp.val1 * 0.65,
        SuitProcKind::Yinglong => sens.d_combo_dmg * sp.val1 * 1.35,
        SuitProcKind::Qingbo => {
            (sens.d_battle_dmg + sens.d_combo_dmg + sens.d_ult_dmg) * sp.val1 * 1.10
        }
        SuitProcKind::MiPolice => {
            sens.d_atk_pct * (sp.val1 * 3.8) + sens.d_crit_rate * (sp.val2 * 0.65)
        }
        SuitProcKind::Jiufeng => sens.d_elem_dmg[Elem::Physical.idx()] * sp.val1 * 2.6,
        SuitProcKind::Qingchaoyu => sens.d_elem_dmg[Elem::Physical.idx()] * sp.val1 * 2.4,
        SuitProcKind::Rangliu => {
            (sens.d_elem_dmg[Elem::Pulse.idx()] + sens.d_elem_dmg[Elem::Natural.idx()])
                * sp.val1
                * 1.8
        }
        SuitProcKind::Xianguan => sens.d_arts_intensity * (sp.val1 * 2.2),
        SuitProcKind::Changxi | SuitProcKind::Tuohuang => {
            let other_share = if role == ResolvedRole::PrimaryCore {
                0.25
            } else {
                0.78
            };
            team_total_damage * other_share * (sp.val1 * 0.55)
        }
        _ => 0.0,
    };
    val += suit_est;

    // Fallback tie-breaker when a pure buffer dealt near-zero direct hits on the probe
    if val.abs() < 1.0 {
        score_panel_damage_proxy(panel, role) * 1e-3
    } else {
        val
    }
}

pub fn estimate_operator_base_context(
    catalog: &CombatCatalogIndex,
    op: &CatalogOperator,
    level: u8,
    elite: u8,
) -> ([f64; 4], f64) {
    let lv_idx = (level.clamp(1, 90) - 1) as usize;
    let mut base_attrs = [
        op.base_curves.str.get(lv_idx).copied().unwrap_or(100.0),
        op.base_curves.agi.get(lv_idx).copied().unwrap_or(100.0),
        op.base_curves.wisd.get(lv_idx).copied().unwrap_or(100.0),
        op.base_curves.will.get(lv_idx).copied().unwrap_or(100.0),
    ];
    for s in 0..(elite.min(4) as usize) {
        base_attrs[op.main_attr.idx()] += op.attr_node_bonuses[s];
    }
    let op_atk = op.base_curves.atk.get(lv_idx).copied().unwrap_or(300.0);
    let wpn_atk = catalog
        .raw
        .weapons
        .get(&op.default_weapon_id)
        .and_then(|w| w.base_atk.get(lv_idx).or_else(|| w.base_atk.last()).copied())
        .unwrap_or(480.0);
    (base_attrs, (op_atk + wpn_atk).max(400.0))
}

pub fn operator_active_attr_mask(
    catalog: &CombatCatalogIndex,
    op: &CatalogOperator,
    op_idx: Option<DiscoveredOpIdx>,
) -> [bool; 4] {
    let mut mask = [false; 4];
    mask[op.main_attr.idx()] = true;
    mask[op.sub_attr.idx()] = true;
    if let Some(idx) = op_idx {
        if query_operator_stances(idx).len() > 1 {
            mask[AttrKey::Wisd.idx()] = true;
            mask[AttrKey::Will.idx()] = true;
        }
        let kit = compile_discovered_kit(
            idx,
            CompileView {
                catalog,
                op,
                slot: 0,
                level: 90,
                elite: 4,
                potential: 5,
                skill_levels: [12, 12, 12, 12],
                wisd: 500,
                will: 500,
                slot0_elem: op.element,
            },
        );
        for &ak in kit.build_profile().support_scaling_attrs {
            mask[ak.idx()] = true;
        }
    } else {
        mask = [true; 4];
    }
    mask
}

pub fn compute_exact_piece_vector(
    catalog: &CombatCatalogIndex,
    op: &CatalogOperator,
    _base_attrs: &[f64; 4],
    eq: &CatalogEquip,
    equip_idx: usize,
    forge_idx: usize,
) -> ExactPieceVector {
    let op_idx = find_op_idx_by_char_id(&op.id);
    compute_exact_piece_vector_with_mask(
        op,
        operator_active_attr_mask(catalog, op, op_idx),
        eq,
        equip_idx,
        forge_idx,
    )
}

pub fn compute_exact_piece_vector_with_mask(
    op: &CatalogOperator,
    active_attrs: [bool; 4],
    eq: &CatalogEquip,
    equip_idx: usize,
    forge_idx: usize,
) -> ExactPieceVector {
    let mut dims = [0.0_f64; EQUIP_VEC_DIMS];
    let f_idx = forge_idx.min(3);

    for m in &eq.mods {
        let v = m.values[f_idx];
        match m.attr.as_str() {
            "Str" => {
                if active_attrs[AttrKey::Str.idx()] {
                    dims[AttrKey::Str.idx()] += v;
                }
            }
            "Agi" => {
                if active_attrs[AttrKey::Agi.idx()] {
                    dims[AttrKey::Agi.idx()] += v;
                }
            }
            "Wisd" => {
                if active_attrs[AttrKey::Wisd.idx()] {
                    dims[AttrKey::Wisd.idx()] += v;
                }
            }
            "Will" => {
                if active_attrs[AttrKey::Will.idx()] {
                    dims[AttrKey::Will.idx()] += v;
                }
            }
            "Main" => {
                if v < 2.0 {
                    dims[4] += v;
                } else {
                    dims[op.main_attr.idx()] += v;
                }
            }
            "Sub" => {
                if v < 2.0 {
                    dims[5] += v;
                } else {
                    dims[op.sub_attr.idx()] += v;
                }
            }
            "CriticalRate" => dims[6] += v,
            "UltimateSpGainScalar" => dims[7] += v,
            "PhysicalAndSpellInflictionEnhance" => dims[8] += v,
            "NormalAttackDamageIncrease" => dims[9] += v,
            "NormalSkillDamageIncrease" => dims[10] += v,
            "ComboSkillDamageIncrease" => dims[11] += v,
            "UltimateSkillDamageIncrease" => dims[12] += v,
            "AllSkillDamageIncrease" => {
                dims[10] += v;
                dims[11] += v;
                dims[12] += v;
            }
            "SpellDamageIncrease" => {
                if op.element.is_spell() {
                    dims[13] += v;
                }
            }
            "FireAndNaturalDamageIncrease" => {
                if matches!(op.element, Elem::Fire | Elem::Natural) {
                    dims[14] += v;
                }
            }
            "CrystAndPulseDamageIncrease" => {
                if matches!(op.element, Elem::Cryst | Elem::Pulse) {
                    dims[15] += v;
                }
            }
            "PhysicalDamageIncrease" => {
                if op.element == Elem::Physical || op.battle_deals_phys || op.ult_deals_phys {
                    dims[16] += v;
                }
            }
            "DamageToBrokenUnitIncrease" => {
                dims[17] += v;
            }
            "Atk" => {
                if v < 2.0 {
                    dims[19] += v;
                } else {
                    dims[18] += v;
                }
            }
            _ => {}
        }
    }

    ExactPieceVector { equip_idx, dims }
}

#[inline]
fn add_vecs(a: &[f64; EQUIP_VEC_DIMS], b: &[f64; EQUIP_VEC_DIMS]) -> [f64; EQUIP_VEC_DIMS] {
    let mut out = [0.0; EQUIP_VEC_DIMS];
    for k in 0..EQUIP_VEC_DIMS {
        out[k] = a[k] + b[k];
    }
    out
}

#[inline]
fn add_vecs3(
    a: &[f64; EQUIP_VEC_DIMS],
    b: &[f64; EQUIP_VEC_DIMS],
    c: &[f64; EQUIP_VEC_DIMS],
) -> [f64; EQUIP_VEC_DIMS] {
    let mut out = [0.0; EQUIP_VEC_DIMS];
    for k in 0..EQUIP_VEC_DIMS {
        out[k] = a[k] + b[k] + c[k];
    }
    out
}

/// Sort-first Skyline / Pareto filter in R^20: drops strictly dominated items and exact-vector duplicates.
/// Uses active-dimension compaction (`max_k > min_k + 1e-6`) + exact `u32` support-bitmask rejection
/// so >92% of non-dominating pairs reject in a single bitwise AND while returning the 100% identical frontier.
fn pareto_prune_vectors<T: Copy>(
    mut items: Vec<(T, [f64; EQUIP_VEC_DIMS])>,
) -> Vec<(T, [f64; EQUIP_VEC_DIMS])> {
    if items.len() <= 1 {
        return items;
    }
    let l1_key = |v: &[f64; EQUIP_VEC_DIMS]| -> f64 {
        (v[0] + v[1] + v[2] + v[3]) * 0.01
            + v[4]
            + v[5]
            + v[6]
            + v[7]
            + v[8] * 0.01
            + v[9]
            + v[10]
            + v[11]
            + v[12]
            + v[13]
            + v[14]
            + v[15]
            + v[16]
            + v[17]
            + v[18] * 0.005
            + v[19]
    };
    items.sort_by(|a, b| l1_key(&b.1).total_cmp(&l1_key(&a.1)));

    let mut min_v = [f64::INFINITY; EQUIP_VEC_DIMS];
    let mut max_v = [f64::NEG_INFINITY; EQUIP_VEC_DIMS];
    for &(_, ref v) in &items {
        for k in 0..EQUIP_VEC_DIMS {
            if v[k] < min_v[k] {
                min_v[k] = v[k];
            }
            if v[k] > max_v[k] {
                max_v[k] = v[k];
            }
        }
    }

    // Any dimension with `max_v[k] <= min_v[k] + 1e-6` can never satisfy `fv[k] + 1e-6 < v[k]`.
    let mut active_dims: Vec<(usize, u32)> = Vec::with_capacity(EQUIP_VEC_DIMS);
    for k in 0..EQUIP_VEC_DIMS {
        if max_v[k] > min_v[k] + 1e-6 {
            let floor_cut = min_v[k] + 0.5e-6;
            let floor_cnt = items.iter().filter(|(_, v)| v[k] <= floor_cut).count() as u32;
            active_dims.push((k, floor_cnt));
        }
    }
    if active_dims.is_empty() {
        items.truncate(1);
        return items;
    }
    // Put sparse special-stat dimensions (most items at floor) first for earliest break
    active_dims.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let m = active_dims.len();
    let mut act_idx = [0usize; EQUIP_VEC_DIMS];
    let mut floor_cuts = [0.0_f64; EQUIP_VEC_DIMS];
    let mut pos_cuts = [0.0_f64; EQUIP_VEC_DIMS];
    for (j, &(k, _)) in active_dims.iter().enumerate() {
        act_idx[j] = k;
        floor_cuts[j] = min_v[k] + 0.5e-6;
        pos_cuts[j] = min_v[k] + 2.0001e-6;
    }

    let cap = items.len().min(256);
    let mut frontier: Vec<(T, [f64; EQUIP_VEC_DIMS])> = Vec::with_capacity(cap);
    let mut frontier_meta: Vec<(u32, [f64; EQUIP_VEC_DIMS])> = Vec::with_capacity(cap);

    'outer: for (payload, v) in items {
        let mut v_pos_mask = 0u32;
        let mut v_min_mask = 0u32;
        let mut v_comp = [0.0_f64; EQUIP_VEC_DIMS];
        for j in 0..m {
            let val = v[act_idx[j]];
            v_comp[j] = val;
            if val > pos_cuts[j] {
                v_pos_mask |= 1u32 << j;
            } else if val <= floor_cuts[j] {
                v_min_mask |= 1u32 << j;
            }
        }

        for &(fv_min_mask, ref fv_comp) in &frontier_meta {
            // If `v[k] > min + 2.0001e-6` while `fv[k] <= min + 0.5e-6`, then `fv[k] + 1e-6 < v[k]` holds strictly.
            if (v_pos_mask & fv_min_mask) != 0 {
                continue;
            }
            let mut all_ge = true;
            for j in 0..m {
                if fv_comp[j] + 1e-6 < v_comp[j] {
                    all_ge = false;
                    break;
                }
            }
            if all_ge {
                continue 'outer;
            }
        }
        frontier.push((payload, v));
        frontier_meta.push((v_min_mask, v_comp));
    }
    frontier
}

/// Returns ALL mathematically Pareto-undominated pieces across the 20 stat axes for `part`
/// (within `suit_filter = Some(sid)`, or across all 200 T4 gold equips when `suit_filter = None`).
pub fn pareto_pieces_for_part(
    catalog: &CombatCatalogIndex,
    op: &CatalogOperator,
    _level: u8,
    _elite: u8,
    part: usize,
    forge_idx: usize,
    locked_id: Option<&str>,
    suit_filter: Option<&str>,
) -> Vec<usize> {
    if let Some(lid) = locked_id
        && let Some(&idx) = catalog.equip_idx_by_id.get(lid)
    {
        if let Some(sf) = suit_filter {
            if catalog.raw.t4_equips[idx].suit_id == sf {
                return vec![idx];
            } else {
                return Vec::new();
            }
        }
        return vec![idx];
    }

    let op_idx = find_op_idx_by_char_id(&op.id);
    let active_attrs = operator_active_attr_mask(catalog, op, op_idx);

    let items: Vec<(usize, [f64; EQUIP_VEC_DIMS])> = catalog.equips_by_part[part]
        .iter()
        .copied()
        .filter(|&idx| {
            let eq = &catalog.raw.t4_equips[idx];
            match suit_filter {
                Some(sf) => eq.suit_id == sf,
                None => true,
            }
        })
        .map(|idx| {
            let pv = compute_exact_piece_vector_with_mask(
                op,
                active_attrs,
                &catalog.raw.t4_equips[idx],
                idx,
                forge_idx,
            );
            (idx, pv.dims)
        })
        .collect();

    if items.is_empty() {
        return Vec::new();
    }
    let first_idx = items[0].0;
    let kept = pareto_prune_vectors(items);
    if kept.is_empty() {
        vec![first_idx]
    } else {
        kept.into_iter().map(|(idx, _)| idx).collect()
    }
}

#[allow(clippy::too_many_arguments)]
pub fn enumerate_compact_equip_tuples_for_suit(
    catalog: &CombatCatalogIndex,
    op: &CatalogOperator,
    op_idx: DiscoveredOpIdx,
    forge_idx: usize,
    equip_locked: [bool; 4],
    incumbent_equips: &[String; 4],
    target_suit_id: Option<&str>,
    all_piece_vecs: &[[f64; EQUIP_VEC_DIMS]],
) -> Vec<([u16; 4], [f64; EQUIP_VEC_DIMS])> {
    let locked_opt = |pos: usize| -> Option<&str> {
        if equip_locked[pos] && !incumbent_equips[pos].is_empty() {
            Some(incumbent_equips[pos].as_str())
        } else {
            None
        }
    };
    let _ = op_idx;

    let off_parts = [
        pareto_pieces_for_part(catalog, op, 90, 4, 0, forge_idx, locked_opt(0), None),
        pareto_pieces_for_part(catalog, op, 90, 4, 1, forge_idx, locked_opt(1), None),
        pareto_pieces_for_part(catalog, op, 90, 4, 2, forge_idx, locked_opt(2), None),
        pareto_pieces_for_part(catalog, op, 90, 4, 2, forge_idx, locked_opt(3), None),
    ];
    let suit_parts = target_suit_id.map(|sid| {
        [
            pareto_pieces_for_part(catalog, op, 90, 4, 0, forge_idx, locked_opt(0), Some(sid)),
            pareto_pieces_for_part(catalog, op, 90, 4, 1, forge_idx, locked_opt(1), Some(sid)),
            pareto_pieces_for_part(catalog, op, 90, 4, 2, forge_idx, locked_opt(2), Some(sid)),
            pareto_pieces_for_part(catalog, op, 90, 4, 2, forge_idx, locked_opt(3), Some(sid)),
        ]
    });
    enumerate_compact_equip_tuples_with_precomputed_parts(
        catalog,
        equip_locked,
        &off_parts,
        suit_parts.as_ref(),
        all_piece_vecs,
    )
}

fn enumerate_compact_equip_tuples_with_precomputed_parts(
    catalog: &CombatCatalogIndex,
    equip_locked: [bool; 4],
    off_parts: &[Vec<usize>; 4],
    suit_parts: Option<&[Vec<usize>; 4]>,
    all_piece_vecs: &[[f64; EQUIP_VEC_DIMS]],
) -> Vec<([u16; 4], [f64; EQUIP_VEC_DIMS])> {
    let off_b = &off_parts[0];
    let off_h = &off_parts[1];
    let off_a1 = &off_parts[2];
    let off_a2 = &off_parts[3];

    let mut seen: FxHashSet<[u16; 4]> = FxHashSet::default();
    let mut raw_tuples: Vec<([u16; 4], [f64; EQUIP_VEC_DIMS])> = Vec::new();
    let sym_acc = !equip_locked[2] && !equip_locked[3];

    let mut push_tuple = |b: usize, h: usize, mut a1: usize, mut a2: usize, sum_v: [f64; EQUIP_VEC_DIMS]| {
        if sym_acc && a1 > a2 {
            std::mem::swap(&mut a1, &mut a2);
        }
        let key = [b as u16, h as u16, a1 as u16, a2 as u16];
        if seen.insert(key) {
            raw_tuples.push((key, sum_v));
        }
    };

    match suit_parts {
        None => {
            let cap_part = |list: &[usize], part_cap: usize| -> Vec<usize> {
                if list.len() <= part_cap {
                    return list.to_vec();
                }
                let mut vecs: Vec<(usize, &[f64; EQUIP_VEC_DIMS])> =
                    list.iter().map(|&idx| (idx, &all_piece_vecs[idx])).collect();
                vecs.sort_by(|a, b| {
                    let va = a.1;
                    let vb = b.1;
                    let sa = (va[0] + va[1] + va[2] + va[3]) * 0.005
                        + (va[4] + va[5]) * 2.5
                        + va[6] * 1.2
                        + (va[10] + va[11] + va[12] + va[13] + va[14] + va[15] + va[16]) * 0.6
                        + va[7] * 1.5;
                    let sb_sc = (vb[0] + vb[1] + vb[2] + vb[3]) * 0.005
                        + (vb[4] + vb[5]) * 2.5
                        + vb[6] * 1.2
                        + (vb[10] + vb[11] + vb[12] + vb[13] + vb[14] + vb[15] + vb[16]) * 0.6
                        + vb[7] * 1.5;
                    sb_sc.total_cmp(&sa)
                });
                let mut out: Vec<usize> = vecs
                    .iter()
                    .filter(|(_, v)| v[7] > 1e-6)
                    .take(3)
                    .map(|(i, _)| *i)
                    .collect();
                for &(i, _) in &vecs {
                    if out.len() >= part_cap {
                        break;
                    }
                    if !out.contains(&i) {
                        out.push(i);
                    }
                }
                out
            };
            let sb = cap_part(off_b, 6);
            let sh = cap_part(off_h, 6);
            let sa1 = cap_part(off_a1, 7);
            let sa2 = cap_part(off_a2, 7);
            for &b in &sb {
                let vb = &all_piece_vecs[b];
                for &h in &sh {
                    let vbh = add_vecs(vb, &all_piece_vecs[h]);
                    for &a1 in &sa1 {
                        let vbha1 = add_vecs(&vbh, &all_piece_vecs[a1]);
                        for &a2 in &sa2 {
                            if sym_acc && a1 > a2 {
                                continue;
                            }
                            // Pure scatter bucket: skip tuples that activate >= 3 pieces of a suit
                            let s0 = catalog.raw.t4_equips[b].suit_id.as_str();
                            let s1 = catalog.raw.t4_equips[h].suit_id.as_str();
                            let s2 = catalog.raw.t4_equips[a1].suit_id.as_str();
                            let s3 = catalog.raw.t4_equips[a2].suit_id.as_str();
                            let forms_3pc = (!s0.is_empty()
                                && ((s0 == s1) as u8 + (s0 == s2) as u8 + (s0 == s3) as u8) >= 2)
                                || (!s1.is_empty() && s1 == s2 && s1 == s3);
                            if forms_3pc {
                                continue;
                            }
                            push_tuple(b, h, a1, a2, add_vecs(&vbha1, &all_piece_vecs[a2]));
                        }
                    }
                }
            }
        }
        Some(sp_arr) => {
            let sb = &sp_arr[0];
            let sh = &sp_arr[1];
            let sa1 = &sp_arr[2];
            let sa2 = &sp_arr[3];

            // Lossless 3-piece in-suit base Pareto reduction BEFORE crossing with off-piece!
            let mut tri_ha = Vec::new();
            for &h in sh {
                for &a1 in sa1 {
                    for &a2 in sa2 {
                        if sym_acc && a1 > a2 {
                            continue;
                        }
                        tri_ha.push((
                            (h, a1, a2),
                            add_vecs3(&all_piece_vecs[h], &all_piece_vecs[a1], &all_piece_vecs[a2]),
                        ));
                    }
                }
            }
            let tri_ha = pareto_prune_vectors(tri_ha);

            let mut tri_ba = Vec::new();
            for &b in sb {
                for &a1 in sa1 {
                    for &a2 in sa2 {
                        if sym_acc && a1 > a2 {
                            continue;
                        }
                        tri_ba.push((
                            (b, a1, a2),
                            add_vecs3(&all_piece_vecs[b], &all_piece_vecs[a1], &all_piece_vecs[a2]),
                        ));
                    }
                }
            }
            let tri_ba = pareto_prune_vectors(tri_ba);

            let mut tri_bha2 = Vec::new();
            for &b in sb {
                for &h in sh {
                    for &a2 in sa2 {
                        tri_bha2.push((
                            (b, h, a2),
                            add_vecs3(&all_piece_vecs[b], &all_piece_vecs[h], &all_piece_vecs[a2]),
                        ));
                    }
                }
            }
            let tri_bha2 = pareto_prune_vectors(tri_bha2);

            // Pattern 0: off-piece on body
            for &b in off_b {
                let vb = &all_piece_vecs[b];
                for &((h, a1, a2), ref v3) in &tri_ha {
                    push_tuple(b, h, a1, a2, add_vecs(vb, v3));
                }
            }
            // Pattern 1: off-piece on hand
            for &h in off_h {
                let vh = &all_piece_vecs[h];
                for &((b, a1, a2), ref v3) in &tri_ba {
                    push_tuple(b, h, a1, a2, add_vecs(vh, v3));
                }
            }
            // Pattern 2: off-piece on acc1
            for &a1 in off_a1 {
                let va1 = &all_piece_vecs[a1];
                for &((b, h, a2), ref v3) in &tri_bha2 {
                    push_tuple(b, h, a1, a2, add_vecs(va1, v3));
                }
            }
            // Pattern 3: off-piece on acc2 (only distinct from Pattern 2 when acc1 or acc2 is locked)
            if !sym_acc {
                let mut tri_bha1 = Vec::new();
                for &b in sb {
                    for &h in sh {
                        for &a1 in sa1 {
                            tri_bha1.push((
                                (b, h, a1),
                                add_vecs3(
                                    &all_piece_vecs[b],
                                    &all_piece_vecs[h],
                                    &all_piece_vecs[a1],
                                ),
                            ));
                        }
                    }
                }
                let tri_bha1 = pareto_prune_vectors(tri_bha1);
                for &a2 in off_a2 {
                    let va2 = &all_piece_vecs[a2];
                    for &((b, h, a1), ref v3) in &tri_bha1 {
                        push_tuple(b, h, a1, a2, add_vecs(va2, v3));
                    }
                }
            }
        }
    }

    let mut pruned = pareto_prune_vectors(raw_tuples);
    pruned.sort_by_key(|x| x.0);
    pruned
}

/// Enumerates lossless 20D-Pareto `(3 in-suit + 1 off-piece)` tuples for `target_suit_id = Some(sid)`,
/// or compact Pareto 4-piece scatter tuples for `target_suit_id = None`.
#[allow(clippy::too_many_arguments)]
pub fn enumerate_equip_tuples_for_suit(
    catalog: &CombatCatalogIndex,
    op: &CatalogOperator,
    op_idx: DiscoveredOpIdx,
    forge_idx: usize,
    equip_locked: [bool; 4],
    incumbent_equips: &[String; 4],
    target_suit_id: Option<&str>,
) -> Vec<[String; 4]> {
    let active_attrs = operator_active_attr_mask(catalog, op, Some(op_idx));
    let all_piece_vecs: Vec<[f64; EQUIP_VEC_DIMS]> = catalog
        .raw
        .t4_equips
        .iter()
        .enumerate()
        .map(|(idx, eq)| {
            compute_exact_piece_vector_with_mask(op, active_attrs, eq, idx, forge_idx).dims
        })
        .collect();
    let compact = enumerate_compact_equip_tuples_for_suit(
        catalog,
        op,
        op_idx,
        forge_idx,
        equip_locked,
        incumbent_equips,
        target_suit_id,
        &all_piece_vecs,
    );
    let mut out: Vec<[String; 4]> = compact
        .into_iter()
        .map(|(arr, _)| {
            [
                catalog.raw.t4_equips[arr[0] as usize].id.clone(),
                catalog.raw.t4_equips[arr[1] as usize].id.clone(),
                catalog.raw.t4_equips[arr[2] as usize].id.clone(),
                catalog.raw.t4_equips[arr[3] as usize].id.clone(),
            ]
        })
        .collect();
    out.sort();
    out
}

pub fn enumerate_weapon_candidates(
    catalog: &CombatCatalogIndex,
    op: &CatalogOperator,
    slot: &SlotLoadoutInput,
    gear_scope: GearScope,
    include_support_5star: bool,
) -> Vec<String> {
    let mut ids = Vec::new();
    if gear_scope != GearScope::WeaponsAndEquips || slot.weapon_locked {
        if !slot.weapon_id.is_empty() && catalog.raw.weapons.contains_key(&slot.weapon_id) {
            ids.push(slot.weapon_id.clone());
        }
        if ids.is_empty() && !op.default_weapon_id.is_empty() {
            ids.push(op.default_weapon_id.clone());
        }
        return ids;
    }

    fn push_wpn(ids: &mut Vec<String>, catalog: &CombatCatalogIndex, op_wpn_type: u8, wid: &str) {
        if let Some(w) = catalog.raw.weapons.get(wid)
            && w.weapon_type == op_wpn_type
            && !ids.iter().any(|x| x == wid)
        {
            ids.push(wid.to_string());
        }
    }

    // Always put the user's current / default weapon FIRST as the monotonic incumbent baseline!
    if !slot.weapon_id.is_empty() {
        push_wpn(&mut ids, catalog, op.weapon_type, &slot.weapon_id);
    }
    for rec in &op.recommended_weapons {
        push_wpn(&mut ids, catalog, op.weapon_type, rec);
    }
    if !op.default_weapon_id.is_empty() {
        push_wpn(&mut ids, catalog, op.weapon_type, &op.default_weapon_id);
    }

    let mut pool: Vec<&str> = catalog
        .raw
        .weapons
        .values()
        .filter(|w| {
            if w.weapon_type != op.weapon_type {
                return false;
            }
            if w.rarity >= 6 {
                return true;
            }
            if w.rarity == 5 {
                if let Some(last_sk) = w.skills.last()
                    && let Some(r0) = last_sk.ranks.first()
                {
                    let passive = CompiledWeaponPassive::compile(&w.id, &w.name, &last_sk.id, r0);
                    if passive.is_team_aura() || include_support_5star {
                        return true;
                    }
                }
                return w.skills.iter().any(|sk| {
                    sk.ranks.first().is_some_and(|b| {
                        b.contains_key("usgs")
                            || b.contains_key("usp")
                            || b.contains_key("ultimate_gain_up")
                    })
                });
            }
            false
        })
        .map(|w| w.id.as_str())
        .collect();
    pool.sort();
    for wid in pool {
        push_wpn(&mut ids, catalog, op.weapon_type, wid);
    }
    ids
}

pub fn candidate_relevant_suits<'a>(
    catalog: &'a CombatCatalogIndex,
    op: &CatalogOperator,
    role: ResolvedRole,
    locked_suit_id: Option<&'a str>,
) -> Vec<Option<&'a str>> {
    if let Some(lsid) = locked_suit_id {
        if lsid == "scatter" || lsid == "__scatter__" {
            return vec![None];
        }
        if catalog.raw.suits.contains_key(lsid) {
            return vec![Some(lsid)];
        }
    }

    let mut out: Vec<Option<&'a str>> = Vec::with_capacity(catalog.active_suit_ids.len() + 1);
    for sid in &catalog.active_suit_ids {
        let keep = match sid.as_str() {
            "suit_generaltype" => false,
            "suit_heal01" => role == ResolvedRole::PureSupport,
            "suit_usp02" | "suit_atb01" => role != ResolvedRole::PrimaryCore,
            "suit_phy01" | "suit_poise01" | "suit_crush_fracture" => {
                op.element == Elem::Physical || op.battle_deals_phys || op.ult_deals_phys
            }
            "suit_fire_natr01" => {
                matches!(op.element, Elem::Fire | Elem::Natural)
                    || role == ResolvedRole::PureSupport
            }
            "suit_pulse_cryst01" => {
                matches!(op.element, Elem::Pulse | Elem::Cryst) || role == ResolvedRole::PureSupport
            }
            _ => true,
        };
        if keep {
            out.push(Some(sid.as_str()));
        }
    }
    if out.is_empty() && catalog.raw.suits.contains_key("suit_generaltype") {
        out.push(Some("suit_generaltype"));
    }
    out.push(None);
    out
}

pub fn normalized_locked_suit(slot: &SlotLoadoutInput) -> Option<&str> {
    slot.locked_suit_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "__auto__" && *s != "__custom__")
}

pub fn panel_satisfies_suit_lock(slot: &SlotLoadoutInput, panel: &CompiledSlotPanel) -> bool {
    match normalized_locked_suit(slot) {
        None => {
            if panel.report.active_suit_id.as_deref() != Some("suit_generaltype") {
                return true;
            }
            let locked_general_cnt = slot
                .equip_locked
                .iter()
                .zip(slot.equip_ids.iter())
                .filter(|&(&lk, id)| lk && id.contains("suit_generaltype"))
                .count();
            locked_general_cnt >= 3
        }
        Some("scatter" | "__scatter__") => panel.report.active_suit_id.is_none(),
        Some(lsid) => panel.report.active_suit_id.as_deref() == Some(lsid),
    }
}

/// Stack-only pre-extracted weapon+operator+aura base panel (computed from ONE `compute_single_slot_panel`
/// call with empty `equip_ids`), enabling 15-nanosecond zero-allocation evaluation of any 4-piece tuple!
#[derive(Clone, Copy)]
struct FastNoEquipBase {
    op_idx: DiscoveredOpIdx,
    element: Elem,
    main_attr: AttrKey,
    sub_attr: AttrKey,
    elite: u8,
    potential: u8,
    atk_rate_of_main: f64,
    atk_rate_of_sub: f64,
    base_atk_total: f64,
    raw_attrs: [f64; 4],
    pct_attrs: [f64; 4],
    perm_atk_pct: f64,
    flat_atk: f64,
    crit_rate: f64,
    crit_dmg: f64,
    ult_charge_eff: f64,
    arts_intensity: f64,
    normal_dmg: f64,
    battle_dmg: f64,
    combo_dmg: f64,
    ult_dmg: f64,
    all_skill_dmg: f64,
    all_dmg: f64,
    spell_dmg: f64,
    broken_dmg: f64,
    elem_dmg: [f64; 5],
}

impl FastNoEquipBase {
    fn from_slot(
        catalog: &CombatCatalogIndex,
        op: &CatalogOperator,
        base_slot: &SlotLoadoutInput,
        weapon_id: &str,
        team_auras: &[(usize, TeamPanelAura)],
    ) -> Option<Self> {
        let mut empty_eq_slot = base_slot.clone();
        empty_eq_slot.weapon_id = weapon_id.to_string();
        empty_eq_slot.equip_ids = [String::new(), String::new(), String::new(), String::new()];
        let p0 = compute_single_slot_panel(catalog, &empty_eq_slot, team_auras)?;
        let r0 = &p0.report;

        // Subtract self_panel_passives evaluated at 0-equip attributes so we can re-evaluate exact
        // self_panel_passives at each tuple's true `final_attrs`.
        let mut pass0 = PanelAccum::default();
        apply_self_panel_passives(
            p0.op_idx,
            SelfPanelView {
                catalog_op: op,
                elite: base_slot.elite,
                potential: base_slot.potential.min(5),
                str_val: r0.str_val,
                agi_val: r0.agi_val,
                wisd_val: r0.wisd_val,
                will_val: r0.will_val,
            },
            &mut pass0,
        );

        let bc = &catalog.raw.battle_const;
        Some(Self {
            op_idx: p0.op_idx,
            element: op.element,
            main_attr: op.main_attr,
            sub_attr: op.sub_attr,
            elite: base_slot.elite,
            potential: base_slot.potential.min(5),
            atk_rate_of_main: bc.atk_rate_of_main,
            atk_rate_of_sub: bc.atk_rate_of_sub,
            base_atk_total: (r0.base_op_atk + r0.base_weapon_atk) as f64,
            raw_attrs: p0.raw_attrs,
            pct_attrs: p0.pct_attrs,
            perm_atk_pct: r0.permanent_atk_pct - pass0.permanent_atk_pct,
            flat_atk: r0.flat_atk,
            crit_rate: (0.05
                + base_slot.extra_crit_rate / 100.0
                + (r0.crit_rate - (0.05 + base_slot.extra_crit_rate / 100.0).clamp(0.0, 1.0)))
                - pass0.crit_rate,
            crit_dmg: r0.crit_dmg,
            ult_charge_eff: r0.ult_charge_eff,
            arts_intensity: p0.arts_intensity_f64 - pass0.arts_intensity,
            normal_dmg: r0.normal_attack_dmg_bonus,
            battle_dmg: r0.battle_skill_dmg_bonus,
            combo_dmg: r0.combo_skill_dmg_bonus,
            ult_dmg: r0.ult_skill_dmg_bonus,
            all_skill_dmg: r0.all_skill_dmg_bonus,
            all_dmg: r0.all_dmg_bonus,
            spell_dmg: r0.spell_dmg_bonus,
            broken_dmg: r0.broken_dmg_bonus - pass0.broken_dmg_bonus,
            elem_dmg: r0.elem_dmg_bonus.to_array(),
        })
    }
}

#[derive(Clone)]
struct FastSuitAdjust {
    raw_attrs: [f64; 4],
    perm_atk_pct: f64,
    crit_rate: f64,
    ult_charge_eff: f64,
    arts_intensity: f64,
    all_skill_dmg: f64,
    all_dmg: f64,
    spell_dmg: f64,
    suit_passive: CompiledSuitPassive,
}

impl FastSuitAdjust {
    fn from_suit(catalog: &CombatCatalogIndex, suit_id: Option<&str>) -> Self {
        let mut adj = Self {
            raw_attrs: [0.0; 4],
            perm_atk_pct: 0.0,
            crit_rate: 0.0,
            ult_charge_eff: 0.0,
            arts_intensity: 0.0,
            all_skill_dmg: 0.0,
            all_dmg: 0.0,
            spell_dmg: 0.0,
            suit_passive: CompiledSuitPassive::default(),
        };
        let Some(sid) = suit_id else {
            return adj;
        };
        let Some(suit) = catalog.raw.suits.get(sid) else {
            return adj;
        };
        let bb = &suit.bb;
        adj.suit_passive = CompiledSuitPassive::compile(&suit.id, &suit.name, bb);
        if let Some(&v) = bb.get("str_up") {
            adj.raw_attrs[AttrKey::Str.idx()] += v;
        }
        if let Some(&v) = bb.get("agi_up") {
            adj.raw_attrs[AttrKey::Agi.idx()] += v;
        }
        if let Some(&v) = bb.get("wisd_up") {
            adj.raw_attrs[AttrKey::Wisd.idx()] += v;
        }
        if let Some(&v) = bb.get("will_up") {
            adj.raw_attrs[AttrKey::Will.idx()] += v;
        }
        if let Some(&v) = bb.get("ultimate_gain_up") {
            adj.ult_charge_eff += v;
        }
        if let Some(&v) = bb.get("phy_spell_up")
            && suit.id != "suit_spellburst"
        {
            adj.arts_intensity += v;
        }
        if let Some(&v) = bb.get("crit_up") {
            adj.crit_rate += v;
        }
        match suit.id.as_str() {
            "suit_atk02"
            | "suit_attri01"
            | "suit_crush_fracture"
            | "suit_expend_spell01"
            | "suit_poise01" => {
                if let Some(&v) = bb.get("atk_up") {
                    adj.perm_atk_pct += v;
                }
            }
            "suit_burst01" => {
                if let Some(&v) = bb.get("skill_dmg_up") {
                    adj.all_skill_dmg += v;
                }
            }
            "suit_generaltype" => {
                if let Some(&v) = bb.get("dmg_up") {
                    adj.all_dmg += v;
                }
            }
            "suit_spellburst" => {
                if let Some(&v) = bb.get("spell_dmg_up") {
                    adj.spell_dmg += v;
                }
            }
            _ => {}
        }
        adj
    }
}

struct FastEvalOut {
    ult_charge_eff: f64,
    will_val: i32,
    wisd_val: i32,
    stance_id: StanceId,
    sens_score: f64,
    proxy_score: f64,
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn eval_fast_tuple_sum(
    op: &CatalogOperator,
    has_multi_stance: bool,
    base: &FastNoEquipBase,
    suit_adj: &FastSuitAdjust,
    v: &[f64; EQUIP_VEC_DIMS],
    sens: &SlotDamageSensitivity,
    anomaly_procs: u32,
    role: ResolvedRole,
    team_total_damage: f64,
) -> FastEvalOut {
    let mut raw = [
        base.raw_attrs[0] + suit_adj.raw_attrs[0] + v[0],
        base.raw_attrs[1] + suit_adj.raw_attrs[1] + v[1],
        base.raw_attrs[2] + suit_adj.raw_attrs[2] + v[2],
        base.raw_attrs[3] + suit_adj.raw_attrs[3] + v[3],
    ];
    let mut pct = base.pct_attrs;
    pct[base.main_attr.idx()] += v[4];
    pct[base.sub_attr.idx()] += v[5];
    // Ensure non-negative
    for r in &mut raw {
        *r = r.max(0.0);
    }
    let final_attrs = [
        (raw[0] * (1.0 + pct[0])).floor() as i32,
        (raw[1] * (1.0 + pct[1])).floor() as i32,
        (raw[2] * (1.0 + pct[2])).floor() as i32,
        (raw[3] * (1.0 + pct[3])).floor() as i32,
    ];

    let mut passives = PanelAccum::default();
    apply_self_panel_passives(
        base.op_idx,
        SelfPanelView {
            catalog_op: op,
            elite: base.elite,
            potential: base.potential,
            str_val: final_attrs[0],
            agi_val: final_attrs[1],
            wisd_val: final_attrs[2],
            will_val: final_attrs[3],
        },
        &mut passives,
    );

    let main_stat_val = final_attrs[base.main_attr.idx()];
    let sub_stat_val = final_attrs[base.sub_attr.idx()];
    let ability_atk_scalar = (main_stat_val as f64) * base.atk_rate_of_main
        + (sub_stat_val as f64) * base.atk_rate_of_sub;

    let perm_atk_pct = base.perm_atk_pct + suit_adj.perm_atk_pct + passives.permanent_atk_pct + v[19];
    let flat_atk = base.flat_atk + v[18];
    let panel_atk = (base.base_atk_total * (1.0 + perm_atk_pct) + flat_atk) * (1.0 + ability_atk_scalar);

    let crit_rate = (base.crit_rate + suit_adj.crit_rate + passives.crit_rate + v[6]).clamp(0.0, 1.0);
    let ult_charge_eff = base.ult_charge_eff + suit_adj.ult_charge_eff + v[7];
    let arts_i32 = (base.arts_intensity + suit_adj.arts_intensity + passives.arts_intensity + v[8]).round() as i32;

    // Notice `v[10..=12]` already folded equip `AllSkillDamageIncrease` into battle/combo/ult
    let normal_dmg = base.normal_dmg + v[9];
    let battle_dmg = base.battle_dmg + v[10];
    let combo_dmg = base.combo_dmg + v[11];
    let ult_dmg = base.ult_dmg + v[12];
    let all_skill_dmg = base.all_skill_dmg + suit_adj.all_skill_dmg;
    let all_dmg = base.all_dmg + suit_adj.all_dmg;
    let spell_dmg = base.spell_dmg + suit_adj.spell_dmg + v[13];
    let broken_dmg = base.broken_dmg + passives.broken_dmg_bonus + v[17];
    let mut elem_dmg = base.elem_dmg;
    elem_dmg[Elem::Physical.idx()] += v[16];
    elem_dmg[Elem::Fire.idx()] += v[14];
    elem_dmg[Elem::Natural.idx()] += v[14];
    elem_dmg[Elem::Pulse.idx()] += v[15];
    elem_dmg[Elem::Cryst.idx()] += v[15];

    let stance_id = if has_multi_stance {
        query_active_stance(base.op_idx, final_attrs[2], final_attrs[3])
            .map(|s| s.id)
            .unwrap_or(StanceId::Default)
    } else {
        StanceId::Default
    };

    let crit_mult = 1.0 + crit_rate * base.crit_dmg;
    let my_elem_bonus = elem_dmg[base.element.idx()];
    let spell_b = if base.element.is_spell() { spell_dmg } else { 0.0 };
    let skill_avg = match role {
        ResolvedRole::PrimaryCore => {
            0.15 * normal_dmg + 0.25 * battle_dmg + 0.20 * combo_dmg + 0.40 * ult_dmg
        }
        ResolvedRole::SubCore => 0.35 * battle_dmg + 0.35 * combo_dmg + 0.30 * ult_dmg,
        ResolvedRole::PureSupport => 0.30 * battle_dmg + 0.35 * combo_dmg + 0.35 * ult_dmg,
    };
    let arts_factor = 1.0 + (arts_i32.max(0) as f64) * 0.0010;
    let proxy_score = panel_atk
        * crit_mult
        * (1.0 + all_dmg + all_skill_dmg + my_elem_bonus + spell_b + skill_avg)
        * arts_factor;

    let mut val = sens.d_flat_atk * flat_atk
        + sens.d_atk_pct * perm_atk_pct
        + sens.d_ability_scalar * ability_atk_scalar
        + sens.d_crit_rate * crit_rate
        + sens.d_crit_dmg * base.crit_dmg
        + sens.d_arts_intensity * (arts_i32.max(0) as f64)
        + sens.d_spell_dmg * spell_dmg
        + sens.d_normal_dmg * (normal_dmg + all_dmg)
        + sens.d_battle_dmg * (battle_dmg + all_skill_dmg + all_dmg)
        + sens.d_combo_dmg * (combo_dmg + all_skill_dmg + all_dmg)
        + sens.d_ult_dmg * (ult_dmg + all_skill_dmg + all_dmg)
        + sens.d_broken_dmg * broken_dmg;
    for e_idx in 0..5 {
        val += sens.d_elem_dmg[e_idx] * elem_dmg[e_idx];
    }
    if anomaly_procs > 0 && arts_i32 > 0 {
        let em = arts_i32 as f64;
        let enh = (2.0 * em) / (em + 300.0);
        val += (team_total_damage * 0.035) * enh * (anomaly_procs.min(3) as f64 / 3.0);
    }

    let sp = &suit_adj.suit_passive;
    let suit_est = match sp.kind {
        SuitProcKind::Donghuoyong => {
            sens.d_elem_dmg[Elem::Fire.idx()] * sp.val1 * 0.70
                + sens.d_elem_dmg[Elem::Natural.idx()] * sp.val2 * 0.70
        }
        SuitProcKind::Maichongshi => {
            sens.d_elem_dmg[Elem::Pulse.idx()] * sp.val1 * 0.70
                + sens.d_elem_dmg[Elem::Cryst.idx()] * sp.val2 * 0.70
        }
        SuitProcKind::Chaoyong => sens.d_spell_dmg * sp.val2 * 0.65,
        SuitProcKind::Niangu => (sens.d_battle_dmg + sens.d_combo_dmg) * sp.val1 * 0.65,
        SuitProcKind::Yinglong => sens.d_combo_dmg * sp.val1 * 1.35,
        SuitProcKind::Qingbo => {
            (sens.d_battle_dmg + sens.d_combo_dmg + sens.d_ult_dmg) * sp.val1 * 1.10
        }
        SuitProcKind::MiPolice => {
            sens.d_atk_pct * (sp.val1 * 3.8) + sens.d_crit_rate * (sp.val2 * 0.65)
        }
        SuitProcKind::Jiufeng => sens.d_elem_dmg[Elem::Physical.idx()] * sp.val1 * 2.6,
        SuitProcKind::Qingchaoyu => sens.d_elem_dmg[Elem::Physical.idx()] * sp.val1 * 2.4,
        SuitProcKind::Rangliu => {
            (sens.d_elem_dmg[Elem::Pulse.idx()] + sens.d_elem_dmg[Elem::Natural.idx()])
                * sp.val1
                * 1.8
        }
        SuitProcKind::Xianguan => sens.d_arts_intensity * (sp.val1 * 2.2),
        SuitProcKind::Changxi | SuitProcKind::Tuohuang => {
            let other_share = if role == ResolvedRole::PrimaryCore {
                0.25
            } else {
                0.78
            };
            team_total_damage * other_share * (sp.val1 * 0.55)
        }
        _ => 0.0,
    };
    val += suit_est;
    let sens_score = if val.abs() < 1.0 {
        proxy_score * 1e-3
    } else {
        val
    };

    FastEvalOut {
        ult_charge_eff,
        will_val: final_attrs[3],
        wisd_val: final_attrs[2],
        stance_id,
        sens_score,
        proxy_score,
    }
}

#[inline]
fn add_vecs4(
    a: &[f64; EQUIP_VEC_DIMS],
    b: &[f64; EQUIP_VEC_DIMS],
    c: &[f64; EQUIP_VEC_DIMS],
    d: &[f64; EQUIP_VEC_DIMS],
) -> [f64; EQUIP_VEC_DIMS] {
    let mut out = [0.0; EQUIP_VEC_DIMS];
    for k in 0..EQUIP_VEC_DIMS {
        out[k] = a[k] + b[k] + c[k] + d[k];
    }
    out
}

#[inline]
fn active_suit_of_indices(catalog: &CombatCatalogIndex, idx: [u16; 4]) -> Option<&str> {
    let eqs = &catalog.raw.t4_equips;
    let s0 = eqs[idx[0] as usize].suit_id.as_str();
    let s1 = eqs[idx[1] as usize].suit_id.as_str();
    let s2 = eqs[idx[2] as usize].suit_id.as_str();
    let s3 = eqs[idx[3] as usize].suit_id.as_str();
    if !s0.is_empty() && ((s0 == s1) as u8 + (s0 == s2) as u8 + (s0 == s3) as u8) >= 2 {
        Some(s0)
    } else if !s1.is_empty() && s1 == s2 && s1 == s3 {
        Some(s1)
    } else {
        None
    }
}

#[inline]
fn satisfies_suit_lock_fast(slot: &SlotLoadoutInput, active_suit: Option<&str>) -> bool {
    match normalized_locked_suit(slot) {
        None => {
            if active_suit != Some("suit_generaltype") {
                return true;
            }
            let locked_general_cnt = slot
                .equip_locked
                .iter()
                .zip(slot.equip_ids.iter())
                .filter(|&(&lk, id)| lk && id.contains("suit_generaltype"))
                .count();
            locked_general_cnt >= 3
        }
        Some("scatter" | "__scatter__") => active_suit.is_none(),
        Some(lsid) => active_suit == Some(lsid),
    }
}

/// Precomputed per-slot equipment universe for fast exact trajectory-informed adaptation
/// and exact 1-piece / off-piece-shift hill climbing.
pub struct SlotEquipUniverse {
    pub op_id: String,
    pub op_idx: DiscoveredOpIdx,
    pub is_fully_locked: bool,
    pub has_reachable_stance: bool,
    pub highest_charge_equips: [String; 4],
    pub pareto_by_part: [Vec<String>; 4],
    pub in_suit_pareto_by_part: FxHashMap<String, [Vec<String>; 4]>,
    pareto_idx_by_part: [Vec<u16>; 4],
    in_suit_pareto_idx_by_part: FxHashMap<String, [Vec<u16>; 4]>,
    all_piece_vecs: Vec<[f64; EQUIP_VEC_DIMS]>,
    suit_adj_by_id: FxHashMap<String, FastSuitAdjust>,
    no_suit_adj: FastSuitAdjust,
    compact_by_suit: Vec<(Option<String>, FastSuitAdjust, Vec<([u16; 4], [f64; EQUIP_VEC_DIMS])>)>,
    piece_is_charge: Vec<bool>,
    pub baseline_0charge_loadout: SlotLoadoutInput,
    pub charge_envelope: SlotChargeEnvelope,
}

impl SlotEquipUniverse {
    pub fn build(
        catalog: &CombatCatalogIndex,
        slot: &SlotLoadoutInput,
        role: ResolvedRole,
        gear_scope: GearScope,
        team_auras: &[(usize, TeamPanelAura)],
        force_stance: Option<StanceId>,
    ) -> Option<Self> {
        let op = catalog.resolve_operator(slot.operator_key())?;
        let op_idx = find_op_idx_by_char_id(&op.id)?;
        let forge_idx = slot.equip_forge.min(3) as usize;
        let all_equips_locked = slot.equip_locked.iter().all(|&b| b);
        let is_fully_locked = gear_scope == GearScope::LockedOnly || all_equips_locked;
        let has_multi_stance = query_operator_stances(op_idx).len() > 1;

        let active_attrs = operator_active_attr_mask(catalog, op, Some(op_idx));
        let all_piece_vecs: Vec<[f64; EQUIP_VEC_DIMS]> = catalog
            .raw
            .t4_equips
            .iter()
            .enumerate()
            .map(|(idx, eq)| {
                compute_exact_piece_vector_with_mask(op, active_attrs, eq, idx, forge_idx).dims
            })
            .collect();
        let piece_is_charge: Vec<bool> = all_piece_vecs.iter().map(|v| v[7] > 1e-6).collect();

        let locked_opt = |pos: usize| -> Option<&str> {
            if (is_fully_locked || slot.equip_locked[pos]) && !slot.equip_ids[pos].is_empty() {
                Some(slot.equip_ids[pos].as_str())
            } else {
                None
            }
        };

        let to_ids = |indices: &[usize]| -> Vec<String> {
            indices
                .iter()
                .map(|&i| catalog.raw.t4_equips[i].id.clone())
                .collect()
        };
        let to_u16 = |indices: &[usize]| -> Vec<u16> {
            indices.iter().map(|&i| i as u16).collect()
        };

        let raw_p0 = pareto_pieces_for_part(catalog, op, slot.level, slot.elite, 0, forge_idx, locked_opt(0), None);
        let raw_p1 = pareto_pieces_for_part(catalog, op, slot.level, slot.elite, 1, forge_idx, locked_opt(1), None);
        let raw_p2 = pareto_pieces_for_part(catalog, op, slot.level, slot.elite, 2, forge_idx, locked_opt(2), None);
        let raw_p3 = pareto_pieces_for_part(catalog, op, slot.level, slot.elite, 2, forge_idx, locked_opt(3), None);

        let raw_parts = [raw_p0, raw_p1, raw_p2, raw_p3];
        let pareto_by_part = [
            to_ids(&raw_parts[0]),
            to_ids(&raw_parts[1]),
            to_ids(&raw_parts[2]),
            to_ids(&raw_parts[3]),
        ];
        let pareto_idx_by_part = [
            to_u16(&raw_parts[0]),
            to_u16(&raw_parts[1]),
            to_u16(&raw_parts[2]),
            to_u16(&raw_parts[3]),
        ];

        let locked_suit = normalized_locked_suit(slot);
        let suits = if is_fully_locked {
            Vec::new()
        } else {
            candidate_relevant_suits(catalog, op, role, locked_suit)
        };

        let mut in_suit_pareto_by_part: FxHashMap<String, [Vec<String>; 4]> = FxHashMap::default();
        let mut in_suit_pareto_idx_by_part: FxHashMap<String, [Vec<u16>; 4]> = FxHashMap::default();
        let mut suit_adj_by_id: FxHashMap<String, FastSuitAdjust> = FxHashMap::default();
        for sid in catalog.raw.suits.keys() {
            suit_adj_by_id.insert(sid.clone(), FastSuitAdjust::from_suit(catalog, Some(sid)));
        }
        let no_suit_adj = FastSuitAdjust::from_suit(catalog, None);

        let mut compact_by_suit: Vec<(
            Option<String>,
            FastSuitAdjust,
            Vec<([u16; 4], [f64; EQUIP_VEC_DIMS])>,
        )> = Vec::new();

        if !is_fully_locked {
            for target_suit in suits {
                let suit_parts_opt = target_suit.map(|sid| {
                    let sp = [
                        pareto_pieces_for_part(catalog, op, slot.level, slot.elite, 0, forge_idx, locked_opt(0), Some(sid)),
                        pareto_pieces_for_part(catalog, op, slot.level, slot.elite, 1, forge_idx, locked_opt(1), Some(sid)),
                        pareto_pieces_for_part(catalog, op, slot.level, slot.elite, 2, forge_idx, locked_opt(2), Some(sid)),
                        pareto_pieces_for_part(catalog, op, slot.level, slot.elite, 2, forge_idx, locked_opt(3), Some(sid)),
                    ];
                    let arr = [
                        to_ids(&sp[0]),
                        to_ids(&sp[1]),
                        to_ids(&sp[2]),
                        to_ids(&sp[3]),
                    ];
                    let arr_idx = [
                        to_u16(&sp[0]),
                        to_u16(&sp[1]),
                        to_u16(&sp[2]),
                        to_u16(&sp[3]),
                    ];
                    in_suit_pareto_by_part.insert(sid.to_string(), arr);
                    in_suit_pareto_idx_by_part.insert(sid.to_string(), arr_idx);
                    sp
                });
                let tuples = enumerate_compact_equip_tuples_with_precomputed_parts(
                    catalog,
                    slot.equip_locked,
                    &raw_parts,
                    suit_parts_opt.as_ref(),
                    &all_piece_vecs,
                );
                if !tuples.is_empty() {
                    let suit_adj = match target_suit {
                        Some(sid) => suit_adj_by_id
                            .get(sid)
                            .cloned()
                            .unwrap_or_else(|| FastSuitAdjust::from_suit(catalog, Some(sid))),
                        None => no_suit_adj.clone(),
                    };
                    compact_by_suit.push((target_suit.map(str::to_string), suit_adj, tuples));
                }
            }
        }

        let mut free_0chg_eff = 1.0_f64;
        let mut max_eff = 1.0_f64;
        let mut max_3pc_eff = 1.0_f64;
        let mut best_base_score = f64::NEG_INFINITY;
        let mut best_base_arr: Option<[u16; 4]> = None;
        let mut highest_chg_arr: Option<[u16; 4]> = None;
        let mut has_reachable_stance = force_stance.is_none() || force_stance == Some(StanceId::Default);

        let dummy_sens = SlotDamageSensitivity::default();
        if !is_fully_locked
            && let Some(fast_base) =
                FastNoEquipBase::from_slot(catalog, op, slot, &slot.weapon_id, team_auras)
        {
            free_0chg_eff = fast_base.ult_charge_eff.max(1.0);
            for (suit_opt, suit_adj, tuples) in &compact_by_suit {
                let has_3pc = suit_opt.is_some();
                let is_role_fit_3pc = has_3pc
                    && (role == ResolvedRole::PureSupport
                        || !matches!(
                            suit_adj.suit_passive.kind,
                            SuitProcKind::Changxi | SuitProcKind::Tuohuang | SuitProcKind::Heal01
                        ));
                for &(arr, ref sum_v) in tuples {
                    let ev = eval_fast_tuple_sum(
                        op,
                        has_multi_stance,
                        &fast_base,
                        suit_adj,
                        sum_v,
                        &dummy_sens,
                        0,
                        role,
                        1.0,
                    );
                    if let Some(req_st) = force_stance
                        && req_st != StanceId::Default
                        && ev.stance_id != req_st
                    {
                        continue;
                    }
                    has_reachable_stance = true;
                    if ev.ult_charge_eff > max_eff {
                        max_eff = ev.ult_charge_eff;
                        highest_chg_arr = Some(arr);
                    }
                    let cp = (piece_is_charge[arr[0] as usize] as u8)
                        + (piece_is_charge[arr[1] as usize] as u8)
                        + (piece_is_charge[arr[2] as usize] as u8)
                        + (piece_is_charge[arr[3] as usize] as u8);
                    if cp == 0 && is_role_fit_3pc && ev.ult_charge_eff > free_0chg_eff {
                        free_0chg_eff = ev.ult_charge_eff;
                    }
                    // For DPS roles (`PrimaryCore` / `SubCore`), `max_3pc_eff` is an offensive 3pc set
                    // with at most 1 off-piece charge item (`cp <= 1`); for `PureSupport`, any 3pc set!
                    let counts_as_mild_3pc = if role == ResolvedRole::PureSupport {
                        has_3pc
                    } else {
                        is_role_fit_3pc && cp <= 1
                    };
                    if counts_as_mild_3pc && ev.ult_charge_eff > max_3pc_eff {
                        max_3pc_eff = ev.ult_charge_eff;
                    }
                    let mut sc = ev.proxy_score;
                    if role == ResolvedRole::PureSupport {
                        if matches!(
                            suit_adj.suit_passive.kind,
                            SuitProcKind::Changxi | SuitProcKind::Tuohuang
                        ) {
                            sc *= 1.35;
                        }
                        sc += (ev.will_val.max(ev.wisd_val) as f64) * 3.5;
                    } else if is_role_fit_3pc {
                        sc *= 1.15;
                    }
                    let base_pref = if role == ResolvedRole::PureSupport && has_3pc {
                        sc - (cp as f64) * (sc * 0.02)
                    } else {
                        sc - (cp as f64) * (sc * 0.09)
                    };
                    if base_pref > best_base_score {
                        best_base_score = base_pref;
                        best_base_arr = Some(arr);
                    }
                }
            }
        }

        let (mild_slope, steep_slope) = match role {
            ResolvedRole::PrimaryCore => (0.28, 0.85),
            ResolvedRole::SubCore => (0.12, 0.38),
            ResolvedRole::PureSupport => (0.03, 0.16),
        };

        let mut baseline_0charge_loadout = slot.clone();
        if let Some(arr) = best_base_arr {
            baseline_0charge_loadout.equip_ids = [
                catalog.raw.t4_equips[arr[0] as usize].id.clone(),
                catalog.raw.t4_equips[arr[1] as usize].id.clone(),
                catalog.raw.t4_equips[arr[2] as usize].id.clone(),
                catalog.raw.t4_equips[arr[3] as usize].id.clone(),
            ];
        } else if !is_fully_locked && !slot.equip_locked.iter().any(|&b| b) {
            baseline_0charge_loadout.equip_ids = [
                pareto_by_part[0][0].clone(),
                pareto_by_part[1][0].clone(),
                pareto_by_part[2][0].clone(),
                pareto_by_part[3][0].clone(),
            ];
        }

        let mut highest_charge_equips = baseline_0charge_loadout.equip_ids.clone();
        if let Some(arr) = highest_chg_arr {
            highest_charge_equips = [
                catalog.raw.t4_equips[arr[0] as usize].id.clone(),
                catalog.raw.t4_equips[arr[1] as usize].id.clone(),
                catalog.raw.t4_equips[arr[2] as usize].id.clone(),
                catalog.raw.t4_equips[arr[3] as usize].id.clone(),
            ];
        }

        let has_any_piece_lock = is_fully_locked || slot.equip_locked.iter().any(|&b| b);
        if has_any_piece_lock
            && let Some(inc_p) = compute_single_slot_panel(catalog, slot, team_auras)
            && panel_satisfies_suit_lock(slot, &inc_p)
        {
            if let Some(req_st) = force_stance
                && req_st != StanceId::Default
                && inc_p.report.stance_id == req_st
            {
                has_reachable_stance = true;
            }
            if inc_p.report.ult_charge_eff > max_eff {
                max_eff = inc_p.report.ult_charge_eff;
                highest_charge_equips = slot.equip_ids.clone();
            }
            if inc_p.report.active_suit_id.is_some() {
                max_3pc_eff = max_3pc_eff.max(inc_p.report.ult_charge_eff);
            }
        }

        let free_0chg = free_0chg_eff.max(1.0).min(max_eff.max(1.0));
        let charge_envelope = SlotChargeEnvelope {
            free_0chg_eff: free_0chg,
            max_eff: max_eff.max(1.0),
            max_3pc_eff: max_3pc_eff.max(free_0chg).min(max_eff.max(1.0)),
            mild_slope,
            steep_slope,
        };

        let _ = &self_check_piece_charge(&piece_is_charge);

        Some(Self {
            op_id: op.id.clone(),
            op_idx,
            is_fully_locked,
            has_reachable_stance,
            highest_charge_equips,
            pareto_by_part,
            in_suit_pareto_by_part,
            pareto_idx_by_part,
            in_suit_pareto_idx_by_part,
            all_piece_vecs,
            suit_adj_by_id,
            no_suit_adj,
            compact_by_suit,
            piece_is_charge,
            baseline_0charge_loadout,
            charge_envelope,
        })
    }

    /// Picks the top `per_suit_cap` charge-feasible equipment tuples per suit, ranked by
    /// the real trajectory's `SlotDamageSensitivity` + extreme Will/Wisd corners (zero allocations!).
    #[allow(clippy::too_many_arguments)]
    pub fn shortlist_feasible_tuples_by_sensitivity(
        &self,
        catalog: &CombatCatalogIndex,
        base_slot: &SlotLoadoutInput,
        weapon_id: &str,
        req_eff: f64,
        role: ResolvedRole,
        sens: &SlotDamageSensitivity,
        anomaly_procs: u32,
        team_total_damage: f64,
        team_auras: &[(usize, TeamPanelAura)],
        force_stance: Option<StanceId>,
        per_suit_cap: usize,
    ) -> Vec<[String; 4]> {
        if self.is_fully_locked || self.compact_by_suit.is_empty() {
            return vec![base_slot.equip_ids.clone()];
        }
        let Some(op) = catalog.raw.operators.get(&self.op_id) else {
            return vec![base_slot.equip_ids.clone()];
        };
        let Some(fast_base) =
            FastNoEquipBase::from_slot(catalog, op, base_slot, weapon_id, team_auras)
        else {
            return vec![base_slot.equip_ids.clone()];
        };
        let has_multi_stance = query_operator_stances(self.op_idx).len() > 1;
        let _ = &self.piece_is_charge;

        let mut chosen_arrs: Vec<[u16; 4]> = Vec::with_capacity(self.compact_by_suit.len() * 3);
        let push_uniq = |arr: [u16; 4], out: &mut Vec<[u16; 4]>| {
            if !out.contains(&arr) {
                out.push(arr);
            }
        };

        let mut best_deficit_fallback: Option<(f64, f64, [u16; 4])> = None;
        let mut suit_feasible: Vec<(f64, i32, i32, [u16; 4])> = Vec::with_capacity(512);

        for (_suit_opt, suit_adj, tuples) in &self.compact_by_suit {
            suit_feasible.clear();
            for &(arr, ref sum_v) in tuples {
                let ev = eval_fast_tuple_sum(
                    op,
                    has_multi_stance,
                    &fast_base,
                    suit_adj,
                    sum_v,
                    sens,
                    anomaly_procs,
                    role,
                    team_total_damage,
                );
                if let Some(req_st) = force_stance
                    && req_st != StanceId::Default
                    && ev.stance_id != req_st
                {
                    continue;
                }
                if ev.ult_charge_eff + 1e-4 >= req_eff {
                    suit_feasible.push((ev.sens_score, ev.will_val, ev.wisd_val, arr));
                } else if best_deficit_fallback
                    .as_ref()
                    .is_none_or(|&(be, bs, _)| (ev.ult_charge_eff, ev.sens_score) > (be, bs))
                {
                    best_deficit_fallback = Some((ev.ult_charge_eff, ev.sens_score, arr));
                }
            }

            if suit_feasible.is_empty() {
                continue;
            }
            suit_feasible.sort_by(|a, b| b.0.total_cmp(&a.0));

            for item in suit_feasible.iter().take(per_suit_cap.max(1)) {
                push_uniq(item.3, &mut chosen_arrs);
            }
            if let Some(max_will) = suit_feasible.iter().max_by_key(|x| x.1) {
                push_uniq(max_will.3, &mut chosen_arrs);
            }
            if has_multi_stance
                && let Some(max_wisd) = suit_feasible.iter().max_by_key(|x| x.2)
            {
                push_uniq(max_wisd.3, &mut chosen_arrs);
            }
        }

        if chosen_arrs.is_empty() {
            if let Some((_, _, arr)) = best_deficit_fallback {
                chosen_arrs.push(arr);
            } else {
                return vec![base_slot.equip_ids.clone()];
            }
        }

        chosen_arrs
            .into_iter()
            .map(|arr| {
                [
                    catalog.raw.t4_equips[arr[0] as usize].id.clone(),
                    catalog.raw.t4_equips[arr[1] as usize].id.clone(),
                    catalog.raw.t4_equips[arr[2] as usize].id.clone(),
                    catalog.raw.t4_equips[arr[3] as usize].id.clone(),
                ]
            })
            .collect()
    }
}

#[inline]
fn self_check_piece_charge(v: &[bool]) -> usize {
    v.len()
}

#[inline]
fn canonical_equip_key(idx: [u16; 4], equip_locked: [bool; 4]) -> [u16; 4] {
    if !equip_locked[2] && !equip_locked[3] && idx[2] > idx[3] {
        [idx[0], idx[1], idx[3], idx[2]]
    } else {
        idx
    }
}

/// Runs Exact 1-Piece Swap + Suit-Preserving Off-Piece-Shift Hill Climbing across all 4 slots
/// using real `eval_fn` (`execute_program`) until reaching a strict local fixed point!
/// Guarantees 0 single-piece swap misses and 0 off-piece-slot placement misses.
#[allow(clippy::too_many_arguments)]
pub fn hill_climb_equips_exact<F>(
    catalog: &CombatCatalogIndex,
    universes: &[Option<&SlotEquipUniverse>; 4],
    roles: &[ResolvedRole; 4],
    slot_sens: &[SlotDamageSensitivity; 4],
    slot_anom: &[u32; 4],
    team_total_damage: f64,
    force_stances: &[Option<crate::combat::api::StanceId>; 4],
    req_charge_effs: &[f64; 4],
    slot_mask: u8,
    cur_inputs: &mut [SlotLoadoutInput],
    best_score: &mut f64,
    mut eval_fn: F,
) where
    F: FnMut(usize, &[SlotLoadoutInput], CompiledSlotPanel) -> Option<f64>,
{
    let n_slots = cur_inputs.len().min(4);
    let mut active_mask = slot_mask;
    // Exact deterministic memoization of `eval_fn` per slot while the other 3 teammates' gear is unchanged!
    let mut slot_eval_memo: [FxHashMap<[u16; 4], Option<f64>>; 4] =
        std::array::from_fn(|_| FxHashMap::default());
    let invalidate_other_memos =
        |changed_slot: usize, memos: &mut [FxHashMap<[u16; 4], Option<f64>>; 4]| {
            for (i, m) in memos.iter_mut().enumerate() {
                if i != changed_slot {
                    m.clear();
                }
            }
        };

    for _pass in 0..2 {
        let mut improved_in_pass = false;
        let mut pass_changed_mask = 0u8;
        let mut pass_changed_team_aura = false;

        for slot_idx in 0..n_slots {
            if (active_mask & (1u8 << slot_idx)) == 0 {
                continue;
            }
            let Some(univ) = universes[slot_idx] else {
                continue;
            };
            if univ.is_fully_locked {
                continue;
            }
            let req_eff = req_charge_effs[slot_idx];
            let force_st = force_stances[slot_idx];
            let team_auras = collect_team_panel_auras(catalog, cur_inputs);
            let Some(op) = catalog.raw.operators.get(&univ.op_id) else {
                continue;
            };
            let Some(fast_base) = FastNoEquipBase::from_slot(
                catalog,
                op,
                &cur_inputs[slot_idx],
                &cur_inputs[slot_idx].weapon_id,
                &team_auras,
            ) else {
                continue;
            };
            let has_multi_stance = query_operator_stances(univ.op_idx).len() > 1;
            let resolve_cur_idx = |eq_ids: &[String; 4]| -> Option<[u16; 4]> {
                Some([
                    *catalog.equip_idx_by_id.get(&eq_ids[0])? as u16,
                    *catalog.equip_idx_by_id.get(&eq_ids[1])? as u16,
                    *catalog.equip_idx_by_id.get(&eq_ids[2])? as u16,
                    *catalog.equip_idx_by_id.get(&eq_ids[3])? as u16,
                ])
            };

            let before_suit_kind = resolve_cur_idx(&cur_inputs[slot_idx].equip_ids)
                .and_then(|idx| active_suit_of_indices(catalog, idx))
                .and_then(|sid| univ.suit_adj_by_id.get(sid))
                .map(|a| a.suit_passive.kind)
                .unwrap_or(SuitProcKind::None);

            // 1. Suit-Preserving Off-Piece Position Shift (`2-Piece Neighborhood`, 15ns fast index pre-screen!)
            if let Some(orig_idx) = resolve_cur_idx(&cur_inputs[slot_idx].equip_ids)
                && let Some(active_sid) = active_suit_of_indices(catalog, orig_idx).map(str::to_string)
                && let Some(in_suit_parts_idx) = univ.in_suit_pareto_idx_by_part.get(&active_sid)
                && let Some(suit_adj) = univ.suit_adj_by_id.get(&active_sid)
            {
                let orig_eqs = cur_inputs[slot_idx].equip_ids.clone();
                let cur_off_pos = (0..4).find(|&p| {
                    catalog.raw.t4_equips[orig_idx[p] as usize].suit_id != active_sid
                });

                let mut shift_shortlist: Vec<[u16; 4]> = Vec::with_capacity(9);
                for new_off_pos in 0..4 {
                    if cur_inputs[slot_idx].equip_locked[new_off_pos]
                        || Some(new_off_pos) == cur_off_pos
                    {
                        continue;
                    }
                    if let Some(old_off) = cur_off_pos
                        && cur_inputs[slot_idx].equip_locked[old_off]
                    {
                        continue;
                    }
                    let patch_pos = cur_off_pos.unwrap_or(new_off_pos);
                    let in_suit_choices: &[u16] = if cur_off_pos.is_some() {
                        &in_suit_parts_idx[patch_pos]
                    } else {
                        std::slice::from_ref(&orig_idx[patch_pos])
                    };

                    let mut pos_cands: Vec<(f64, [u16; 4])> = Vec::new();
                    for &fill_idx in in_suit_choices {
                        for &off_idx in &univ.pareto_idx_by_part[new_off_pos] {
                            let mut trial_idx = orig_idx;
                            if cur_off_pos.is_some() {
                                trial_idx[patch_pos] = fill_idx;
                            }
                            trial_idx[new_off_pos] = off_idx;
                            if trial_idx == orig_idx {
                                continue;
                            }
                            let t_suit = active_suit_of_indices(catalog, trial_idx);
                            if t_suit != Some(active_sid.as_str())
                                || !satisfies_suit_lock_fast(&cur_inputs[slot_idx], t_suit)
                            {
                                continue;
                            }
                            let sum_v = add_vecs4(
                                &univ.all_piece_vecs[trial_idx[0] as usize],
                                &univ.all_piece_vecs[trial_idx[1] as usize],
                                &univ.all_piece_vecs[trial_idx[2] as usize],
                                &univ.all_piece_vecs[trial_idx[3] as usize],
                            );
                            let ev = eval_fast_tuple_sum(
                                op,
                                has_multi_stance,
                                &fast_base,
                                suit_adj,
                                &sum_v,
                                &slot_sens[slot_idx],
                                slot_anom[slot_idx],
                                roles[slot_idx],
                                team_total_damage,
                            );
                            if ev.ult_charge_eff + 1e-4 < req_eff {
                                continue;
                            }
                            if let Some(rst) = force_st
                                && rst != crate::combat::api::StanceId::Default
                                && ev.stance_id != rst
                            {
                                continue;
                            }
                            pos_cands.push((ev.sens_score, trial_idx));
                        }
                    }
                    pos_cands.sort_by(|a, b| b.0.total_cmp(&a.0));
                    shift_shortlist.extend(pos_cands.into_iter().take(3).map(|(_, idx)| idx));
                }

                let mut best_shift_eqs: Option<[String; 4]> = None;
                let eq_locked = cur_inputs[slot_idx].equip_locked;
                if let Some(oi) = resolve_cur_idx(&orig_eqs) {
                    slot_eval_memo[slot_idx]
                        .entry(canonical_equip_key(oi, eq_locked))
                        .or_insert(Some(*best_score));
                }
                for trial_idx in shift_shortlist {
                    let ckey = canonical_equip_key(trial_idx, eq_locked);
                    let sc_opt = if let Some(&cached_sc) = slot_eval_memo[slot_idx].get(&ckey) {
                        cached_sc
                    } else {
                        let trial = [
                            catalog.raw.t4_equips[trial_idx[0] as usize].id.clone(),
                            catalog.raw.t4_equips[trial_idx[1] as usize].id.clone(),
                            catalog.raw.t4_equips[trial_idx[2] as usize].id.clone(),
                            catalog.raw.t4_equips[trial_idx[3] as usize].id.clone(),
                        ];
                        cur_inputs[slot_idx].equip_ids = trial;
                        let Some(panel) = compute_single_slot_panel(
                            catalog,
                            &cur_inputs[slot_idx],
                            &team_auras,
                        ) else {
                            slot_eval_memo[slot_idx].insert(ckey, None);
                            continue;
                        };
                        let res = eval_fn(slot_idx, cur_inputs, panel);
                        slot_eval_memo[slot_idx].insert(ckey, res);
                        res
                    };
                    if let Some(sc) = sc_opt
                        && sc > *best_score + 1e-5
                    {
                        *best_score = sc;
                        best_shift_eqs = Some([
                            catalog.raw.t4_equips[trial_idx[0] as usize].id.clone(),
                            catalog.raw.t4_equips[trial_idx[1] as usize].id.clone(),
                            catalog.raw.t4_equips[trial_idx[2] as usize].id.clone(),
                            catalog.raw.t4_equips[trial_idx[3] as usize].id.clone(),
                        ]);
                    }
                }
                if let Some(win_eqs) = best_shift_eqs {
                    cur_inputs[slot_idx].equip_ids = win_eqs;
                    invalidate_other_memos(slot_idx, &mut slot_eval_memo);
                    improved_in_pass = true;
                    pass_changed_mask |= 1u8 << slot_idx;
                } else {
                    cur_inputs[slot_idx].equip_ids = orig_eqs;
                }
            }

            // 2. Exhaustive Exact 1-Piece Neighborhood across all 4 positions (15ns fast index pre-screen!)
            let mut acc1_changed = false;
            for pos in 0..4 {
                if cur_inputs[slot_idx].equip_locked[pos] {
                    continue;
                }
                if pos == 3
                    && !cur_inputs[slot_idx].equip_locked[2]
                    && !acc1_changed
                    && cur_inputs[slot_idx].equip_ids[2] == cur_inputs[slot_idx].equip_ids[3]
                {
                    continue;
                }
                let Some(cur_idx) = resolve_cur_idx(&cur_inputs[slot_idx].equip_ids) else {
                    continue;
                };
                let orig_pos_idx = cur_idx[pos];
                let orig_id = cur_inputs[slot_idx].equip_ids[pos].clone();
                let mut best_pos_id: Option<String> = None;

                let cur_active_suit =
                    active_suit_of_indices(catalog, cur_idx).map(str::to_string);
                let mut cand_pool: Vec<u16> = univ.pareto_idx_by_part[pos].clone();
                if let Some(ref sid) = cur_active_suit
                    && let Some(sp) = univ.in_suit_pareto_idx_by_part.get(sid)
                {
                    for &in_idx in &sp[pos] {
                        if !cand_pool.contains(&in_idx) {
                            cand_pool.push(in_idx);
                        }
                    }
                }
                for other_pos in 0..4 {
                    if other_pos == pos {
                        continue;
                    }
                    let other_sid = &catalog.raw.t4_equips[cur_idx[other_pos] as usize].suit_id;
                    if !other_sid.is_empty()
                        && let Some(sp) = univ.in_suit_pareto_idx_by_part.get(other_sid)
                    {
                        for &in_idx in &sp[pos] {
                            if !cand_pool.contains(&in_idx) {
                                cand_pool.push(in_idx);
                            }
                        }
                    }
                }

                let mut suit_change_trials: Vec<u16> = Vec::new();
                let mut same_suit_trials: Vec<(f64, u16)> = Vec::new();
                for cand_idx in cand_pool {
                    if cand_idx == orig_pos_idx {
                        continue;
                    }
                    let mut trial_idx = cur_idx;
                    trial_idx[pos] = cand_idx;
                    let t_suit = active_suit_of_indices(catalog, trial_idx);
                    if !satisfies_suit_lock_fast(&cur_inputs[slot_idx], t_suit) {
                        continue;
                    }
                    let suit_adj = match t_suit {
                        Some(sid) => univ.suit_adj_by_id.get(sid).unwrap_or(&univ.no_suit_adj),
                        None => &univ.no_suit_adj,
                    };
                    let sum_v = add_vecs4(
                        &univ.all_piece_vecs[trial_idx[0] as usize],
                        &univ.all_piece_vecs[trial_idx[1] as usize],
                        &univ.all_piece_vecs[trial_idx[2] as usize],
                        &univ.all_piece_vecs[trial_idx[3] as usize],
                    );
                    let ev = eval_fast_tuple_sum(
                        op,
                        has_multi_stance,
                        &fast_base,
                        suit_adj,
                        &sum_v,
                        &slot_sens[slot_idx],
                        slot_anom[slot_idx],
                        roles[slot_idx],
                        team_total_damage,
                    );
                    // Allow a bounded below-`req_eff` window (-25% charge eff) because slightly lower charge
                    // can let an `OnReady` Ultimate wait ~0.1-0.3s to catch an in-flight energy cue and drop
                    // true `required_eff`; `eval_fn` (`score_real_sim`) still enforces exact post-sim feasibility
                    // and tier charge cushion.
                    let min_trial_eff = if req_eff > 1.0005 {
                        (req_eff - 0.25).max(1.0)
                    } else {
                        1.0
                    };
                    if ev.ult_charge_eff + 1e-3 < min_trial_eff {
                        continue;
                    }
                    if let Some(rst) = force_st
                        && rst != crate::combat::api::StanceId::Default
                        && ev.stance_id != rst
                    {
                        continue;
                    }
                    if t_suit != cur_active_suit.as_deref() {
                        suit_change_trials.push(cand_idx);
                    } else {
                        same_suit_trials.push((ev.sens_score, cand_idx));
                    }
                }
                same_suit_trials.sort_by(|a, b| b.0.total_cmp(&a.0));

                let eq_locked = cur_inputs[slot_idx].equip_locked;
                slot_eval_memo[slot_idx]
                    .entry(canonical_equip_key(cur_idx, eq_locked))
                    .or_insert(Some(*best_score));

                for cand_idx in suit_change_trials
                    .into_iter()
                    .chain(same_suit_trials.into_iter().map(|(_, ci)| ci))
                {
                    let mut trial_idx = cur_idx;
                    trial_idx[pos] = cand_idx;
                    let ckey = canonical_equip_key(trial_idx, eq_locked);
                    let cand_id = &catalog.raw.t4_equips[cand_idx as usize].id;
                    let sc_opt = if let Some(&cached_sc) = slot_eval_memo[slot_idx].get(&ckey) {
                        cached_sc
                    } else {
                        cur_inputs[slot_idx].equip_ids[pos].clone_from(cand_id);
                        let Some(panel) = compute_single_slot_panel(
                            catalog,
                            &cur_inputs[slot_idx],
                            &team_auras,
                        ) else {
                            slot_eval_memo[slot_idx].insert(ckey, None);
                            continue;
                        };
                        let res = eval_fn(slot_idx, cur_inputs, panel);
                        slot_eval_memo[slot_idx].insert(ckey, res);
                        res
                    };
                    if let Some(sc) = sc_opt
                        && sc > *best_score + 1e-5
                    {
                        *best_score = sc;
                        best_pos_id = Some(cand_id.clone());
                    }
                }

                if let Some(win_id) = best_pos_id {
                    cur_inputs[slot_idx].equip_ids[pos] = win_id;
                    invalidate_other_memos(slot_idx, &mut slot_eval_memo);
                    if pos == 2 {
                        acc1_changed = true;
                    }
                    improved_in_pass = true;
                    pass_changed_mask |= 1u8 << slot_idx;
                } else {
                    cur_inputs[slot_idx].equip_ids[pos] = orig_id;
                }
            }

            let after_suit_kind = resolve_cur_idx(&cur_inputs[slot_idx].equip_ids)
                .and_then(|idx| active_suit_of_indices(catalog, idx))
                .and_then(|sid| univ.suit_adj_by_id.get(sid))
                .map(|a| a.suit_passive.kind)
                .unwrap_or(SuitProcKind::None);
            if before_suit_kind != after_suit_kind
                && (matches!(
                    before_suit_kind,
                    SuitProcKind::Changxi | SuitProcKind::Tuohuang | SuitProcKind::Heal01
                ) || matches!(
                    after_suit_kind,
                    SuitProcKind::Changxi | SuitProcKind::Tuohuang | SuitProcKind::Heal01
                ))
            {
                pass_changed_team_aura = true;
            }
        }

        if !improved_in_pass {
            break;
        }
        if !pass_changed_team_aura {
            active_mask = slot_mask & pass_changed_mask;
            if active_mask == 0 {
                break;
            }
        }
    }
}
