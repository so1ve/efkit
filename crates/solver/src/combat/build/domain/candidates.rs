use rustc_hash::{FxHashMap, FxHashSet};

use crate::combat::api::{AttrKey, Elem, GearScope, ResolvedRole, SlotLoadoutInput, StanceId};
use crate::combat::build::panel::{CompiledSlotPanel, FastTuplePanel, compute_single_slot_panel};
use crate::combat::catalog::{CATALOG, CatalogEquip, CatalogOperator, EquipStatKind};
use crate::combat::equipment::weapons::CompiledWeaponPassive;
use crate::combat::operators::{
    CompileView, DiscoveredOpIdx, TeamPanelAura, compile_discovered_kit, find_op_idx_by_char_id,
    query_operator_stances,
};

use super::sensitivity::{FastNoEquipBase, FastSuitAdjust, fast_panel_damage_proxy};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SlotChargeEnvelope {
    /// Charge efficiency already available with 0 charge pieces on an offensive 3pc set.
    pub free_0chg_eff: f64,
    /// Maximum ult charge efficiency reachable under user locks for this slot.
    pub max_eff: f64,
    /// Maximum ult charge efficiency reachable while preserving a role-appropriate 3-piece set.
    pub max_3pc_eff: f64,
    /// Fractional team DPS opportunity cost per +1.0 (+100%) charge in `[free_0chg_eff, max_3pc_eff]`.
    pub mild_slope: f64,
    /// Fractional team DPS opportunity cost per +1.0 (+100%) charge above `max_3pc_eff`.
    pub steep_slope: f64,
}

impl Default for SlotChargeEnvelope {
    fn default() -> Self {
        Self {
            free_0chg_eff: 1.0,
            max_eff: 2.10,
            max_3pc_eff: 1.35,
            mild_slope: 0.12,
            steep_slope: 0.45,
        }
    }
}

pub const EQUIP_VEC_DIMS: usize = 20;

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
    pub dims: [f64; EQUIP_VEC_DIMS],
}

pub fn count_charge_pieces(equip_ids: &[String; 4]) -> u8 {
    let catalog = &*CATALOG;
    let mut cnt = 0u8;
    for eid in equip_ids {
        if let Some(eq) = catalog.equip_by_id(eid)
            && eq
                .compiled_mods
                .iter()
                .any(|m| m.kind == EquipStatKind::UltChargeEff && m.values[0] > 0.0)
        {
            cnt += 1;
        }
    }
    cnt
}

pub(crate) fn weapon_has_wisd_will_threshold(weapon_id: &str) -> bool {
    CATALOG
        .raw
        .weapons
        .get(weapon_id)
        .and_then(|w| w.skills.last())
        .and_then(|sk| {
            sk.ranks
                .first()
                .map(|r| CompiledWeaponPassive::compile(&sk.id, r))
        })
        .is_some_and(|p| p.has_wisd_will_threshold())
}

fn operator_active_attr_mask(
    op: &'static CatalogOperator,
    op_idx: Option<DiscoveredOpIdx>,
) -> [bool; 4] {
    let mut mask = [false; 4];
    mask[op.main_attr.idx()] = true;
    mask[op.sub_attr.idx()] = true;
    if CATALOG
        .raw
        .weapons
        .values()
        .any(|w| w.weapon_type == op.weapon_type && weapon_has_wisd_will_threshold(&w.id))
    {
        mask[AttrKey::Wisd.idx()] = true;
        mask[AttrKey::Will.idx()] = true;
    }
    if let Some(idx) = op_idx {
        if query_operator_stances(idx).len() > 1 {
            mask[AttrKey::Wisd.idx()] = true;
            mask[AttrKey::Will.idx()] = true;
        }
        let kit = compile_discovered_kit(
            idx,
            CompileView {
                op,
                elite: 4,
                potential: 5,
                skill_levels: [12, 12, 12, 12],
                wisd: 500,
                will: 500,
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

pub(super) fn compute_exact_piece_vector_with_mask(
    op: &CatalogOperator,
    active_attrs: [bool; 4],
    eq: &CatalogEquip,
    forge_idx: usize,
) -> ExactPieceVector {
    let mut dims = [0.0_f64; EQUIP_VEC_DIMS];
    let f_idx = forge_idx.min(3);

    for m in &eq.compiled_mods {
        let v = m.values[f_idx];
        match m.kind {
            EquipStatKind::Str => {
                if active_attrs[AttrKey::Str.idx()] {
                    dims[AttrKey::Str.idx()] += v;
                }
            }
            EquipStatKind::Agi => {
                if active_attrs[AttrKey::Agi.idx()] {
                    dims[AttrKey::Agi.idx()] += v;
                }
            }
            EquipStatKind::Wisd => {
                if active_attrs[AttrKey::Wisd.idx()] {
                    dims[AttrKey::Wisd.idx()] += v;
                }
            }
            EquipStatKind::Will => {
                if active_attrs[AttrKey::Will.idx()] {
                    dims[AttrKey::Will.idx()] += v;
                }
            }
            EquipStatKind::MainPct => dims[4] += v,
            EquipStatKind::MainFlat => dims[op.main_attr.idx()] += v,
            EquipStatKind::SubPct => dims[5] += v,
            EquipStatKind::SubFlat => dims[op.sub_attr.idx()] += v,
            EquipStatKind::CritRate => dims[6] += v,
            EquipStatKind::UltChargeEff => dims[7] += v,
            EquipStatKind::ArtsIntensity => dims[8] += v,
            EquipStatKind::NormalAtkDmg => dims[9] += v,
            EquipStatKind::BattleSkillDmg => dims[10] += v,
            EquipStatKind::ComboSkillDmg => dims[11] += v,
            EquipStatKind::UltSkillDmg => dims[12] += v,
            EquipStatKind::AllSkillDmg => {
                dims[10] += v;
                dims[11] += v;
                dims[12] += v;
            }
            // The catalog describes the four skills, but not every derived hit.
            // Keep every damage axis until the simulated trajectory supplies its sensitivity.
            EquipStatKind::SpellDmg => dims[13] += v,
            EquipStatKind::FireAndNaturalDmg => dims[14] += v,
            EquipStatKind::CrystAndPulseDmg => dims[15] += v,
            EquipStatKind::PhysicalDmg => dims[16] += v,
            EquipStatKind::BrokenDmg => dims[17] += v,
            EquipStatKind::AtkFlat => dims[18] += v,
            EquipStatKind::AtkPct => dims[19] += v,
            EquipStatKind::MaxHpFlat
            | EquipStatKind::MaxHpPct
            | EquipStatKind::HealOutput
            | EquipStatKind::DmgTakenScalar => {}
        }
    }

    ExactPieceVector { dims }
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

// Stance depends on the final rounded attributes. A partial sum can dominate
// another only if it contributes the same flat and percentage terms to both.
fn stance_terms(v: &[f64; EQUIP_VEC_DIMS]) -> [u64; 4] {
    [
        v[2].to_bits(),
        v[3].to_bits(),
        v[4].to_bits(),
        v[5].to_bits(),
    ]
}

fn pareto_frontier<T: Copy>(
    items: Vec<(T, [f64; EQUIP_VEC_DIMS])>,
    relative_stance: bool,
) -> Vec<(T, [f64; EQUIP_VEC_DIMS])> {
    if !relative_stance {
        return pareto_prune_vectors(items);
    }
    let mut buckets = FxHashMap::default();
    for item in items {
        buckets
            .entry(stance_terms(&item.1))
            .or_insert_with(Vec::new)
            .push(item);
    }
    buckets
        .into_values()
        .flat_map(pareto_prune_vectors)
        .collect()
}

/// Sort-first Skyline / Pareto filter in R^20: drops strictly dominated items and exact-vector duplicates.
/// Group the frontier by minimum-valued dimensions so one mask comparison
/// can rule out a whole group without reading its stat vectors.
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
    for (_, v) in &items {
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
    let mut by_mask = FxHashMap::<u32, Vec<[f64; EQUIP_VEC_DIMS]>>::default();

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

        for (&fv_min_mask, group) in &by_mask {
            // If `v[k] > min + 2.0001e-6` while `fv[k] <= min + 0.5e-6`, then `fv[k] + 1e-6 < v[k]` holds strictly.
            if (v_pos_mask & fv_min_mask) != 0 {
                continue;
            }
            if group
                .iter()
                .any(|fv| (0..m).all(|j| fv[j] + 1e-6 >= v_comp[j]))
            {
                continue 'outer;
            }
        }
        frontier.push((payload, v));
        by_mask.entry(v_min_mask).or_default().push(v_comp);
    }
    frontier
}

/// Returns ALL mathematically Pareto-undominated pieces across the 20 stat axes for `part`
/// (within `suit_filter = Some(sid)`, or across all 200 T4 gold equips when `suit_filter = None`).
fn pareto_pieces_for_part(
    op: &'static CatalogOperator,
    part: usize,
    forge_idx: usize,
    locked_id: Option<&str>,
    suit_filter: Option<&str>,
    has_weapon_stance_threshold: bool,
) -> Vec<usize> {
    let catalog = &*CATALOG;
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
    let active_attrs = operator_active_attr_mask(op, op_idx);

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
                forge_idx,
            );
            (idx, pv.dims)
        })
        .collect();

    let relative_stance = op_idx.is_some_and(|idx| query_operator_stances(idx).len() > 1)
        || has_weapon_stance_threshold;
    pareto_frontier(items, relative_stance)
        .into_iter()
        .map(|(idx, _)| idx)
        .collect()
}

pub struct EquipTupleQuery<'a> {
    pub op: &'static CatalogOperator,
    pub op_idx: DiscoveredOpIdx,
    pub forge_idx: usize,
    pub equip_locked: [bool; 4],
    pub incumbent_equips: &'a [String; 4],
    pub target_suit_id: Option<&'a str>,
    pub has_weapon_stance_threshold: bool,
}

pub fn enumerate_compact_equip_tuples_for_suit(
    query: &EquipTupleQuery<'_>,
    all_piece_vecs: &[[f64; EQUIP_VEC_DIMS]],
) -> Vec<([u16; 4], [f64; EQUIP_VEC_DIMS])> {
    let locked_opt = |pos: usize| -> Option<&str> {
        if query.equip_locked[pos] && !query.incumbent_equips[pos].is_empty() {
            Some(query.incumbent_equips[pos].as_str())
        } else {
            None
        }
    };

    let wpn_thresh = query.has_weapon_stance_threshold;
    let off_parts = [
        pareto_pieces_for_part(
            query.op,
            0,
            query.forge_idx,
            locked_opt(0),
            None,
            wpn_thresh,
        ),
        pareto_pieces_for_part(
            query.op,
            1,
            query.forge_idx,
            locked_opt(1),
            None,
            wpn_thresh,
        ),
        pareto_pieces_for_part(
            query.op,
            2,
            query.forge_idx,
            locked_opt(2),
            None,
            wpn_thresh,
        ),
        pareto_pieces_for_part(
            query.op,
            2,
            query.forge_idx,
            locked_opt(3),
            None,
            wpn_thresh,
        ),
    ];
    let suit_parts = query.target_suit_id.map(|sid| {
        [
            pareto_pieces_for_part(
                query.op,
                0,
                query.forge_idx,
                locked_opt(0),
                Some(sid),
                wpn_thresh,
            ),
            pareto_pieces_for_part(
                query.op,
                1,
                query.forge_idx,
                locked_opt(1),
                Some(sid),
                wpn_thresh,
            ),
            pareto_pieces_for_part(
                query.op,
                2,
                query.forge_idx,
                locked_opt(2),
                Some(sid),
                wpn_thresh,
            ),
            pareto_pieces_for_part(
                query.op,
                2,
                query.forge_idx,
                locked_opt(3),
                Some(sid),
                wpn_thresh,
            ),
        ]
    });
    enumerate_compact_equip_tuples_with_precomputed_parts(
        query.equip_locked,
        query_operator_stances(query.op_idx).len() > 1 || wpn_thresh,
        &off_parts,
        suit_parts.as_ref(),
        all_piece_vecs,
    )
}

fn enumerate_compact_equip_tuples_with_precomputed_parts(
    equip_locked: [bool; 4],
    relative_stance: bool,
    off_parts: &[Vec<usize>; 4],
    suit_parts: Option<&[Vec<usize>; 4]>,
    all_piece_vecs: &[[f64; EQUIP_VEC_DIMS]],
) -> Vec<([u16; 4], [f64; EQUIP_VEC_DIMS])> {
    let catalog = &*CATALOG;
    let off_b = &off_parts[0];
    let off_h = &off_parts[1];
    let off_a1 = &off_parts[2];
    let off_a2 = &off_parts[3];

    let mut seen: FxHashSet<[u16; 4]> = FxHashSet::default();
    let mut raw_tuples: Vec<([u16; 4], [f64; EQUIP_VEC_DIMS])> = Vec::new();
    let sym_acc = !equip_locked[2] && !equip_locked[3];

    let mut push_tuple =
        |b: usize, h: usize, mut a1: usize, mut a2: usize, sum_v: [f64; EQUIP_VEC_DIMS]| {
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
                let mut vecs: Vec<(usize, &[f64; EQUIP_VEC_DIMS])> = list
                    .iter()
                    .map(|&idx| (idx, &all_piece_vecs[idx]))
                    .collect();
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
                if relative_stance {
                    // Preserve both sides of the threshold in the compact scatter
                    // sample. The full per-part frontiers remain available to swaps.
                    for (high, low) in [(2, 3), (3, 2)] {
                        if let Some(&(idx, _)) = vecs.iter().max_by(|a, b| {
                            (a.1[high] - a.1[low]).total_cmp(&(b.1[high] - b.1[low]))
                        }) && !out.contains(&idx)
                        {
                            out.push(idx);
                        }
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
            let tri_ha = pareto_frontier(tri_ha, relative_stance);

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
            let tri_ba = pareto_frontier(tri_ba, relative_stance);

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
            let tri_bha2 = pareto_frontier(tri_bha2, relative_stance);

            // Pattern 0: off-piece on body
            for &b in off_b {
                let vb = &all_piece_vecs[b];
                for ((h, a1, a2), v3) in &tri_ha {
                    push_tuple(b, *h, *a1, *a2, add_vecs(vb, v3));
                }
            }
            // Pattern 1: off-piece on hand
            for &h in off_h {
                let vh = &all_piece_vecs[h];
                for ((b, a1, a2), v3) in &tri_ba {
                    push_tuple(*b, h, *a1, *a2, add_vecs(vh, v3));
                }
            }
            // Pattern 2: off-piece on acc1
            for &a1 in off_a1 {
                let va1 = &all_piece_vecs[a1];
                for ((b, h, a2), v3) in &tri_bha2 {
                    push_tuple(*b, *h, a1, *a2, add_vecs(va1, v3));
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
                let tri_bha1 = pareto_frontier(tri_bha1, relative_stance);
                for &a2 in off_a2 {
                    let va2 = &all_piece_vecs[a2];
                    for ((b, h, a1), v3) in &tri_bha1 {
                        push_tuple(*b, *h, *a1, a2, add_vecs(va2, v3));
                    }
                }
            }
        }
    }

    let mut pruned = pareto_frontier(raw_tuples, relative_stance);
    pruned.sort_by_key(|x| x.0);
    pruned
}

/// Enumerates lossless 20D-Pareto `(3 in-suit + 1 off-piece)` tuples for `target_suit_id = Some(sid)`,
/// or compact Pareto 4-piece scatter tuples for `target_suit_id = None`.
pub fn enumerate_equip_tuples_for_suit(query: &EquipTupleQuery<'_>) -> Vec<[String; 4]> {
    let catalog = &*CATALOG;
    let active_attrs = operator_active_attr_mask(query.op, Some(query.op_idx));
    let all_piece_vecs: Vec<[f64; EQUIP_VEC_DIMS]> = catalog
        .raw
        .t4_equips
        .iter()
        .map(|eq| {
            compute_exact_piece_vector_with_mask(query.op, active_attrs, eq, query.forge_idx).dims
        })
        .collect();
    let compact = enumerate_compact_equip_tuples_for_suit(query, &all_piece_vecs);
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
    op: &CatalogOperator,
    slot: &SlotLoadoutInput,
    gear_scope: GearScope,
) -> Vec<String> {
    if gear_scope != GearScope::WeaponsAndEquips || slot.weapon_locked {
        return vec![slot.weapon_id.clone()];
    }
    let mut ids: Vec<_> = CATALOG
        .raw
        .weapons
        .values()
        .filter(|w| w.weapon_type == op.weapon_type)
        .map(|w| w.id.clone())
        .collect();
    ids.sort_by(|a, b| (a != &slot.weapon_id, a).cmp(&(b != &slot.weapon_id, b)));
    ids
}

fn deals_physical_damage(op: &CatalogOperator) -> bool {
    op.element == Elem::Physical
        || [
            &op.skills.attack,
            &op.skills.battle,
            &op.skills.combo,
            &op.skills.ultimate,
        ]
        .iter()
        .any(|skill| skill.deals_phys)
}

pub fn candidate_relevant_suits(
    op: &CatalogOperator,
    role: ResolvedRole,
    locked_suit_id: Option<&str>,
) -> Vec<Option<&'static str>> {
    let catalog = &*CATALOG;
    if let Some(lsid) = locked_suit_id {
        if lsid == "scatter" || lsid == "__scatter__" {
            return vec![None];
        }
        if let Some((canonical_sid, _)) = catalog.raw.suits.get_key_value(lsid) {
            return vec![Some(canonical_sid.as_str())];
        }
    }

    let deals_phys = deals_physical_damage(op);
    let mut out: Vec<Option<&'static str>> = Vec::with_capacity(catalog.active_suit_ids.len() + 1);
    for sid in &catalog.active_suit_ids {
        if crate::combat::equipment::suits::suit_id_matches_candidate_profile(
            sid, op.element, deals_phys, role,
        ) {
            out.push(Some(sid.as_str()));
        }
    }
    let starter = crate::combat::equipment::suits::starter_suit_id();
    if out.is_empty() && catalog.raw.suits.contains_key(starter) {
        out.push(Some(starter));
    }
    out.push(None);
    out
}

fn locked_suit(slot: &SlotLoadoutInput) -> Option<&str> {
    if let Some(sid) = slot
        .locked_suit_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "__auto__" && *s != "__custom__")
    {
        return Some(sid);
    }
    let locked: [Option<&str>; 4] = std::array::from_fn(|i| {
        if !slot.equip_locked[i] {
            return None;
        }
        CATALOG
            .equip_by_id(&slot.equip_ids[i])
            .map(|eq| eq.suit_id.as_str())
            .filter(|s| !s.is_empty())
    });
    locked
        .iter()
        .flatten()
        .copied()
        .find(|sid| locked.iter().filter(|s| s.as_ref() == Some(sid)).count() >= 3)
}

pub fn panel_satisfies_suit_lock(slot: &SlotLoadoutInput, panel: &CompiledSlotPanel) -> bool {
    satisfies_suit_lock(slot, panel.report.active_suit_id.as_deref())
}

/// Checks whether `panel` satisfies `slot`'s suit constraints.
/// Starter suits are excluded when generating new equipment tuples, while
/// unchanged existing equips remain legal unless an explicit suit lock forbids them.
pub fn panel_satisfies_suit_constraint(
    slot: &SlotLoadoutInput,
    panel: &CompiledSlotPanel,
    equips_unchanged: bool,
) -> bool {
    if equips_unchanged && locked_suit(slot).is_none() {
        return true;
    }
    panel_satisfies_suit_lock(slot, panel)
}

#[inline]
pub(super) fn add_vecs4(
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
pub(super) fn active_suit_of_indices(idx: [u16; 4]) -> Option<&'static str> {
    let eqs = &CATALOG.raw.t4_equips;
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
pub(super) fn satisfies_suit_lock(slot: &SlotLoadoutInput, active_suit: Option<&str>) -> bool {
    match locked_suit(slot) {
        None => {
            active_suit.is_none_or(|sid| !crate::combat::equipment::suits::is_starter_suit_id(sid))
        }
        Some("scatter" | "__scatter__") => active_suit.is_none(),
        Some(lsid) => active_suit == Some(lsid),
    }
}

pub type CompactEquipTuple = ([u16; 4], [f64; EQUIP_VEC_DIMS]);

pub(super) struct SuitTupleBucket {
    pub(super) suit_id: Option<&'static str>,
    pub(super) suit_adj: FastSuitAdjust,
    pub(super) tuples: Vec<CompactEquipTuple>,
    pub(super) seed_panels: Vec<([u16; 4], FastTuplePanel)>,
}

/// Precomputed per-slot equipment universe for fast exact trajectory-informed adaptation
/// and exact 1-piece / off-piece-shift hill climbing.
pub struct SlotEquipUniverse {
    pub op_id: &'static str,
    pub op_idx: DiscoveredOpIdx,
    pub is_fully_locked: bool,
    pub weapon_ids: Vec<String>,
    pub max_charge_loadout: SlotLoadoutInput,
    pub seed_envelope: SlotChargeEnvelope,
    pub incumbent_envelope: SlotChargeEnvelope,
    pub(super) pareto_idx_by_part: [Vec<u16>; 4],
    pub(super) in_suit_pareto_idx_by_part: FxHashMap<&'static str, [Vec<u16>; 4]>,
    pub(super) all_piece_vecs: Vec<[f64; EQUIP_VEC_DIMS]>,
    pub(super) suit_adj_by_id: FxHashMap<&'static str, FastSuitAdjust>,
    pub(super) no_suit_adj: FastSuitAdjust,
    pub(super) compact_by_suit: Vec<SuitTupleBucket>,
    pub baseline_0charge_loadout: SlotLoadoutInput,
    pub charge_envelope: SlotChargeEnvelope,
}

impl SlotEquipUniverse {
    pub fn build(
        slot: &SlotLoadoutInput,
        role: ResolvedRole,
        gear_scope: GearScope,
        team_auras: &[(usize, TeamPanelAura)],
        stance: StanceId,
        weapon_ids: Vec<String>,
    ) -> Option<Self> {
        let catalog = &*CATALOG;
        let op = catalog.resolve_operator(slot.operator_key())?;
        let op_idx = find_op_idx_by_char_id(&op.id)?;
        let forge_idx = slot.equip_forge.min(3) as usize;
        let all_equips_locked = slot.equip_locked.iter().all(|&b| b);
        let is_fully_locked = gear_scope == GearScope::LockedOnly || all_equips_locked;
        let has_multi_stance = query_operator_stances(op_idx).len() > 1;
        let any_weapon_threshold = weapon_ids
            .iter()
            .any(|wid| weapon_has_wisd_will_threshold(wid));
        let relative_stance = has_multi_stance || any_weapon_threshold;

        let active_attrs = operator_active_attr_mask(op, Some(op_idx));
        let all_piece_vecs: Vec<[f64; EQUIP_VEC_DIMS]> = catalog
            .raw
            .t4_equips
            .iter()
            .map(|eq| compute_exact_piece_vector_with_mask(op, active_attrs, eq, forge_idx).dims)
            .collect();
        let piece_is_charge: Vec<bool> = all_piece_vecs.iter().map(|v| v[7] > 1e-6).collect();

        let locked_opt = |pos: usize| -> Option<&str> {
            if (is_fully_locked || slot.equip_locked[pos]) && !slot.equip_ids[pos].is_empty() {
                Some(slot.equip_ids[pos].as_str())
            } else {
                None
            }
        };

        let to_u16 =
            |indices: &[usize]| -> Vec<u16> { indices.iter().map(|&i| i as u16).collect() };

        let raw_parts = [
            pareto_pieces_for_part(op, 0, forge_idx, locked_opt(0), None, any_weapon_threshold),
            pareto_pieces_for_part(op, 1, forge_idx, locked_opt(1), None, any_weapon_threshold),
            pareto_pieces_for_part(op, 2, forge_idx, locked_opt(2), None, any_weapon_threshold),
            pareto_pieces_for_part(op, 2, forge_idx, locked_opt(3), None, any_weapon_threshold),
        ];
        let pareto_idx_by_part = [
            to_u16(&raw_parts[0]),
            to_u16(&raw_parts[1]),
            to_u16(&raw_parts[2]),
            to_u16(&raw_parts[3]),
        ];

        let locked_suit = locked_suit(slot);
        let suits = if is_fully_locked {
            Vec::new()
        } else {
            candidate_relevant_suits(op, role, locked_suit)
        };

        let mut in_suit_pareto_idx_by_part: FxHashMap<&'static str, [Vec<u16>; 4]> =
            FxHashMap::default();
        let mut suit_adj_by_id: FxHashMap<&'static str, FastSuitAdjust> = FxHashMap::default();
        for sid in catalog.raw.suits.keys() {
            suit_adj_by_id.insert(sid.as_str(), FastSuitAdjust::from_suit(Some(sid)));
        }
        let no_suit_adj = FastSuitAdjust::from_suit(None);

        let mut compact_by_suit: Vec<SuitTupleBucket> = Vec::new();

        if !is_fully_locked {
            for target_suit in suits {
                let suit_parts_opt = target_suit.map(|sid| {
                    let sp = [
                        pareto_pieces_for_part(
                            op,
                            0,
                            forge_idx,
                            locked_opt(0),
                            Some(sid),
                            any_weapon_threshold,
                        ),
                        pareto_pieces_for_part(
                            op,
                            1,
                            forge_idx,
                            locked_opt(1),
                            Some(sid),
                            any_weapon_threshold,
                        ),
                        pareto_pieces_for_part(
                            op,
                            2,
                            forge_idx,
                            locked_opt(2),
                            Some(sid),
                            any_weapon_threshold,
                        ),
                        pareto_pieces_for_part(
                            op,
                            2,
                            forge_idx,
                            locked_opt(3),
                            Some(sid),
                            any_weapon_threshold,
                        ),
                    ];
                    let arr_idx = [
                        to_u16(&sp[0]),
                        to_u16(&sp[1]),
                        to_u16(&sp[2]),
                        to_u16(&sp[3]),
                    ];
                    in_suit_pareto_idx_by_part.insert(sid, arr_idx);
                    sp
                });
                let tuples = enumerate_compact_equip_tuples_with_precomputed_parts(
                    slot.equip_locked,
                    relative_stance,
                    &raw_parts,
                    suit_parts_opt.as_ref(),
                    &all_piece_vecs,
                );
                if !tuples.is_empty() {
                    let suit_adj = match target_suit {
                        Some(sid) => suit_adj_by_id
                            .get(sid)
                            .cloned()
                            .unwrap_or_else(|| FastSuitAdjust::from_suit(Some(sid))),
                        None => no_suit_adj.clone(),
                    };
                    compact_by_suit.push(SuitTupleBucket {
                        suit_id: target_suit,
                        suit_adj,
                        tuples,
                        seed_panels: Vec::new(),
                    });
                }
            }
        }

        let mut free_0chg_eff = 1.0_f64;
        let mut max_eff = 1.0_f64;
        let mut max_3pc_eff = 1.0_f64;
        let mut baseline = None;
        let mut max_charge_loadout = slot.clone();
        let mut trial = slot.clone();
        let mut best_base_eff = f64::NEG_INFINITY;
        // Keep a second charge target for trajectories that can retain
        // stat-efficient gear. Threshold crossings remain in the full search.
        let mut efficient_pieces = FxHashSet::default();
        if has_multi_stance && !is_fully_locked {
            for part in &raw_parts {
                let pieces = part
                    .iter()
                    .map(|&i| (i as u16, all_piece_vecs[i]))
                    .collect();
                efficient_pieces.extend(pareto_prune_vectors(pieces).into_iter().map(|(i, _)| i));
            }
        }
        let mut efficient_max = 1.0_f64;
        let mut seed_maxima = None;
        for wid in &weapon_ids {
            trial.weapon_id.clone_from(wid);
            if is_fully_locked || slot.equip_locked.contains(&true) {
                let panel = compute_single_slot_panel(&trial, team_auras)?;
                if panel.report.stance_id == stance
                    && panel_satisfies_suit_constraint(
                        &trial,
                        &panel,
                        gear_scope == GearScope::LockedOnly,
                    )
                {
                    if panel.report.ult_charge_eff > max_eff {
                        max_eff = panel.report.ult_charge_eff;
                        max_charge_loadout.clone_from(&trial);
                    }
                    if panel.report.active_suit_id.is_some() {
                        max_3pc_eff = max_3pc_eff.max(panel.report.ult_charge_eff);
                    }
                    if baseline.is_none() {
                        baseline = Some(trial.clone());
                    }
                }
                if is_fully_locked {
                    if baseline.is_some() {
                        seed_maxima.get_or_insert((max_eff, max_3pc_eff));
                    }
                    continue;
                }
            }
            let fast_base = FastNoEquipBase::from_slot(op, slot, wid, team_auras)?;
            // Without a stance threshold, weapon charge is an additive offset
            // shared by every tuple. Only scan a new maximum or the first weapon.
            if !has_multi_stance && fast_base.pre.ult_charge_eff <= best_base_eff {
                continue;
            }
            best_base_eff = fast_base.pre.ult_charge_eff;
            let seed_weapon = baseline.as_ref().is_none_or(|b| b.weapon_id == *wid);
            let mut best_base_score = f64::NEG_INFINITY;
            let mut best_base_arr = None;
            let mut max_arr = None;
            if seed_weapon {
                free_0chg_eff = fast_base.pre.ult_charge_eff.max(1.0);
            }
            for bucket in &mut compact_by_suit {
                let suit_opt = &bucket.suit_id;
                let suit_adj = &bucket.suit_adj;
                let tuples = &bucket.tuples;
                let has_3pc = suit_opt.is_some();
                let is_role_fit_3pc = has_3pc
                    && (role == ResolvedRole::PureSupport
                        || !suit_adj.suit_passive.is_team_aura_suit());
                for (arr, sum_v) in tuples {
                    let panel = fast_base.pre.eval_fast_equip_vec(
                        op,
                        has_multi_stance,
                        &suit_adj.static_bonus,
                        sum_v,
                    );
                    if panel.stance_id != stance {
                        continue;
                    }
                    if panel.ult_charge_eff > max_eff {
                        max_eff = panel.ult_charge_eff;
                        max_arr = Some(*arr);
                    }
                    let cp = (piece_is_charge[arr[0] as usize] as u8)
                        + (piece_is_charge[arr[1] as usize] as u8)
                        + (piece_is_charge[arr[2] as usize] as u8)
                        + (piece_is_charge[arr[3] as usize] as u8);
                    if seed_weapon
                        && cp == 0
                        && is_role_fit_3pc
                        && panel.ult_charge_eff > free_0chg_eff
                    {
                        free_0chg_eff = panel.ult_charge_eff;
                    }
                    let counts_as_mild_3pc = if role == ResolvedRole::PureSupport {
                        has_3pc
                    } else {
                        is_role_fit_3pc && cp <= 1
                    };
                    if counts_as_mild_3pc && panel.ult_charge_eff > max_3pc_eff {
                        max_3pc_eff = panel.ult_charge_eff;
                    }
                    if !seed_weapon {
                        continue;
                    }
                    if has_multi_stance
                        && panel.ult_charge_eff > efficient_max
                        && arr.iter().all(|i| efficient_pieces.contains(i))
                    {
                        efficient_max = panel.ult_charge_eff;
                    }
                    // Reuse the seed weapon's panels across trajectories. Other
                    // weapons only contribute to the charge bounds in this pass.
                    bucket.seed_panels.push((*arr, panel));
                    let mut sc = fast_panel_damage_proxy(&panel, role, op.element);
                    if role == ResolvedRole::PureSupport {
                        if suit_adj.suit_passive.is_dmg_support_suit() {
                            sc *= 1.35;
                        }
                        sc += (panel.final_attrs[AttrKey::Will.idx()]
                            .max(panel.final_attrs[AttrKey::Wisd.idx()])
                            as f64)
                            * 3.5;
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
                        best_base_arr = Some(*arr);
                    }
                }
            }
            let with_equips = |arr: [u16; 4]| {
                let mut loadout = trial.clone();
                loadout.equip_ids = arr.map(|idx| catalog.raw.t4_equips[idx as usize].id.clone());
                loadout
            };
            if let Some(arr) = best_base_arr {
                baseline = Some(with_equips(arr));
            }
            if baseline.is_some() {
                seed_maxima.get_or_insert((max_eff, max_3pc_eff));
            }
            if let Some(arr) = max_arr {
                max_charge_loadout = with_equips(arr);
            }
        }
        let baseline_0charge_loadout = baseline?;

        let (mild_slope, steep_slope) = match role {
            ResolvedRole::PrimaryCore => (0.28, 0.85),
            ResolvedRole::SubCore => (0.12, 0.38),
            ResolvedRole::PureSupport => (0.03, 0.16),
        };

        let max_eff_clamped = max_eff.max(1.0);
        let free_0chg = free_0chg_eff.clamp(1.0, max_eff_clamped);
        let charge_envelope = SlotChargeEnvelope {
            free_0chg_eff: free_0chg,
            max_eff: max_eff_clamped,
            max_3pc_eff: max_3pc_eff.clamp(free_0chg, max_eff_clamped),
            mild_slope,
            steep_slope,
        };

        let (seed_max, seed_3pc) = seed_maxima.unwrap_or((max_eff_clamped, max_3pc_eff));
        let incumbent_envelope = SlotChargeEnvelope {
            max_eff: seed_max,
            max_3pc_eff: seed_3pc.clamp(free_0chg, seed_max),
            ..charge_envelope
        };
        let seed_max = if efficient_max > 1.0 {
            efficient_max.max(free_0chg)
        } else {
            seed_max
        };
        let seed_envelope = SlotChargeEnvelope {
            max_eff: seed_max,
            max_3pc_eff: seed_3pc.clamp(free_0chg, seed_max),
            ..charge_envelope
        };
        Some(Self {
            op_id: op.id.as_str(),
            op_idx,
            is_fully_locked,
            weapon_ids,
            max_charge_loadout,
            seed_envelope,
            incumbent_envelope,
            pareto_idx_by_part,
            in_suit_pareto_idx_by_part,
            all_piece_vecs,
            suit_adj_by_id,
            no_suit_adj,
            compact_by_suit,
            baseline_0charge_loadout,
            charge_envelope,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::combat::api::{RoleIntent, SlotLoadoutInput};
    use crate::combat::build::panel::{
        SlotPreGearBase, collect_team_panel_auras, compute_single_slot_panel,
        populate_panel_gear_contributions,
    };
    use crate::combat::catalog::CATALOG;
    use crate::combat::operators::{find_op_idx_by_char_id, query_operator_stances};

    fn pick_suit_loadout(suit_id: Option<&str>) -> [String; 4] {
        let catalog = &*CATALOG;
        let find_part = |part: usize, sid: Option<&str>, skip: Option<&str>| -> String {
            catalog.equips_by_part[part]
                .iter()
                .map(|&idx| &catalog.raw.t4_equips[idx])
                .find(|eq| sid.is_none_or(|s| eq.suit_id == s) && skip.is_none_or(|sk| eq.id != sk))
                .map(|eq| eq.id.clone())
                .unwrap_or_else(|| {
                    catalog.raw.t4_equips[catalog.equips_by_part[part][0]]
                        .id
                        .clone()
                })
        };
        match suit_id {
            Some(sid) => {
                let b = find_part(0, Some(sid), None);
                let h = find_part(1, Some(sid), None);
                let a1 = find_part(2, Some(sid), None);
                // Use a non-suit off-piece in slot 3
                let a2 = catalog.equips_by_part[2]
                    .iter()
                    .map(|&idx| &catalog.raw.t4_equips[idx])
                    .find(|eq| eq.suit_id != sid)
                    .map(|eq| eq.id.clone())
                    .unwrap_or_else(|| a1.clone());
                [b, h, a1, a2]
            }
            None => {
                // 4 distinct suits (no active 3-piece)
                let b = find_part(0, None, None);
                let h = find_part(1, None, None);
                let a1 = find_part(2, None, None);
                let a2 = find_part(2, None, Some(&a1));
                [b, h, a1, a2]
            }
        }
    }

    #[test]
    fn fast_pre_gear_tuple_eval_matches_full_panel_within_1e9() {
        let catalog = &*CATALOG;
        let test_ops = [
            "lifeng",
            "perlica",
            "laevatain",
            "yvonne",
            "arcane",
            "zhuang_fangyi",
            "si",
        ];
        let test_suits: [Option<&str>; 6] = [
            None,
            Some("suit_spellburst"),
            Some("suit_atk02"),
            Some("suit_burst01"),
            Some("suit_criti01"),
            Some("suit_fire_natr01"),
        ];

        // Include Gilberta team aura in the squad
        let gilberta = catalog.resolve_operator("gilberta").unwrap();
        let gilberta_slot = SlotLoadoutInput {
            operator_id: gilberta.id.clone(),
            level: 90,
            elite: 4,
            potential: 5,
            skill_levels: [12, 12, 12, 12],
            weapon_id: gilberta.default_weapon_id.clone(),
            weapon_level: 90,
            weapon_ranks: [9, 9, 9],
            equip_ids: [String::new(), String::new(), String::new(), String::new()],
            equip_forge: 3,
            role_intent: RoleIntent::Auto,
            weapon_locked: false,
            equip_locked: [false; 4],
            locked_suit_id: None,
            tactical_item_id: None,
            tactical_item_locked: false,
            prebattle_potion_id: None,
            prebattle_potion_locked: false,
            extra_atk_pct: 0.0,
            extra_elem_dmg: 0.0,
            extra_crit_rate: 0.0,
            extra_crit_dmg: 0.0,
            extra_ult_charge: 0.0,
            extra_arts_intensity: 0.0,
        };
        let auras = collect_team_panel_auras(&[gilberta_slot]);
        assert!(!auras.is_empty(), "Gilberta team aura should be collected");

        for op_key in test_ops {
            let op = catalog
                .resolve_operator(op_key)
                .unwrap_or_else(|| panic!("missing operator {op_key}"));
            let op_idx = find_op_idx_by_char_id(&op.id).unwrap();
            let active_attrs = operator_active_attr_mask(op, Some(op_idx));
            let has_multi_stance = query_operator_stances(op_idx).len() > 1;

            for potential in [0u8, 5u8] {
                for suit_opt in test_suits {
                    let equip_ids = pick_suit_loadout(suit_opt);
                    let loadout = SlotLoadoutInput {
                        operator_id: op.id.clone(),
                        level: 90,
                        elite: 4,
                        potential,
                        skill_levels: [12, 12, 12, 12],
                        weapon_id: op
                            .recommended_weapons
                            .first()
                            .cloned()
                            .unwrap_or_else(|| op.default_weapon_id.clone()),
                        weapon_level: 90,
                        weapon_ranks: [9, 9, 4],
                        equip_ids: equip_ids.clone(),
                        equip_forge: 3,
                        role_intent: RoleIntent::Auto,
                        weapon_locked: false,
                        equip_locked: [false; 4],
                        locked_suit_id: None,
                        tactical_item_id: None,
                        tactical_item_locked: false,
                        prebattle_potion_id: None,
                        prebattle_potion_locked: false,
                        extra_atk_pct: 12.5,
                        extra_elem_dmg: 8.0,
                        extra_crit_rate: 15.0,
                        extra_crit_dmg: 25.0,
                        extra_ult_charge: 10.0,
                        extra_arts_intensity: 20.0,
                    };

                    let full = compute_single_slot_panel(&loadout, &auras)
                        .expect("compute_single_slot_panel must succeed");
                    let pre = SlotPreGearBase::from_slot(op, &loadout, &loadout.weapon_id, &auras)
                        .expect("SlotPreGearBase::from_slot must succeed");

                    let mut sum_v = [0.0_f64; EQUIP_VEC_DIMS];
                    for eid in &equip_ids {
                        if let Some(&eidx) = catalog.equip_idx_by_id.get(eid) {
                            let eq = &catalog.raw.t4_equips[eidx];
                            let pv = compute_exact_piece_vector_with_mask(
                                op,
                                active_attrs,
                                eq,
                                loadout.equip_forge as usize,
                            );
                            for k in 0..EQUIP_VEC_DIMS {
                                sum_v[k] += pv.dims[k];
                            }
                        }
                    }

                    let active_suit = full
                        .report
                        .active_suit_id
                        .as_deref()
                        .and_then(|sid| catalog.raw.suits.get(sid));
                    let suit_bonus = active_suit.map(|s| s.static_bonus).unwrap_or_default();
                    let fast = pre.eval_fast_equip_vec(op, has_multi_stance, &suit_bonus, &sum_v);
                    let r = &full.report;

                    let eps = 1e-9;
                    let ctx = format!("{op_key} P{potential} suit={suit_opt:?}");
                    assert!(
                        (fast.panel_atk - r.panel_atk).abs() < eps,
                        "{ctx}: panel_atk fast={} full={}",
                        fast.panel_atk,
                        r.panel_atk
                    );
                    assert!(
                        (fast.perm_atk_pct - r.permanent_atk_pct).abs() < eps,
                        "{ctx}: perm_atk_pct fast={} full={}",
                        fast.perm_atk_pct,
                        r.permanent_atk_pct
                    );
                    assert!(
                        (fast.flat_atk - r.flat_atk).abs() < eps,
                        "{ctx}: flat_atk fast={} full={}",
                        fast.flat_atk,
                        r.flat_atk
                    );
                    assert!(
                        (fast.ability_atk_scalar - r.ability_atk_scalar).abs() < eps,
                        "{ctx}: ability_atk_scalar fast={} full={}",
                        fast.ability_atk_scalar,
                        r.ability_atk_scalar
                    );
                    assert!(
                        (fast.crit_rate - r.crit_rate).abs() < eps,
                        "{ctx}: crit_rate fast={} full={}",
                        fast.crit_rate,
                        r.crit_rate
                    );
                    assert!(
                        (fast.ult_charge_eff - r.ult_charge_eff).abs() < eps,
                        "{ctx}: ult_charge_eff fast={} full={}",
                        fast.ult_charge_eff,
                        r.ult_charge_eff
                    );
                    assert_eq!(
                        fast.arts_intensity, r.arts_intensity,
                        "{ctx}: arts_intensity mismatch"
                    );
                    assert!(
                        (fast.broken_dmg - r.broken_dmg_bonus).abs() < eps,
                        "{ctx}: broken_dmg fast={} full={}",
                        fast.broken_dmg,
                        r.broken_dmg_bonus
                    );
                    assert!(
                        (fast.normal_dmg - r.normal_attack_dmg_bonus).abs() < eps,
                        "{ctx}: normal_dmg fast={} full={}",
                        fast.normal_dmg,
                        r.normal_attack_dmg_bonus
                    );
                    assert!(
                        ((fast.battle_dmg + fast.all_skill_dmg)
                            - (r.battle_skill_dmg_bonus + r.all_skill_dmg_bonus))
                            .abs()
                            < eps,
                        "{ctx}: battle+all_skill mismatch"
                    );
                    assert!(
                        ((fast.combo_dmg + fast.all_skill_dmg)
                            - (r.combo_skill_dmg_bonus + r.all_skill_dmg_bonus))
                            .abs()
                            < eps,
                        "{ctx}: combo+all_skill mismatch"
                    );
                    assert!(
                        ((fast.ult_dmg + fast.all_skill_dmg)
                            - (r.ult_skill_dmg_bonus + r.all_skill_dmg_bonus))
                            .abs()
                            < eps,
                        "{ctx}: ult+all_skill mismatch"
                    );
                    let r_elem = r.elem_dmg_bonus.to_array();
                    assert!(
                        (fast.elem_dmg[op.element.idx()] - r_elem[op.element.idx()]).abs() < eps,
                        "{ctx}: primary elem_dmg mismatch"
                    );
                    if op.element.is_spell() {
                        assert!(
                            (fast.spell_dmg - r.spell_dmg_bonus).abs() < eps,
                            "{ctx}: spell_dmg mismatch"
                        );
                    }
                    assert_eq!(fast.stance_id, r.stance_id, "{ctx}: stance_id mismatch");
                    let r_attrs = [r.str_val, r.agi_val, r.wisd_val, r.will_val];
                    for k in 0..4 {
                        if active_attrs[k] {
                            assert_eq!(
                                fast.final_attrs[k], r_attrs[k],
                                "{ctx}: active attr[{k}] mismatch"
                            );
                        }
                    }
                    let mut rep = full.report.clone();
                    populate_panel_gear_contributions(&loadout, op_idx, &mut rep);
                    let contrib_crit: f64 = rep
                        .gear_stat_contributions
                        .iter()
                        .find(|c| c.key == "crit_rate")
                        .map(|c| c.equip_val + c.suit_val + c.weapon_val)
                        .unwrap_or(0.0);
                    let contrib_ult: f64 = rep
                        .gear_stat_contributions
                        .iter()
                        .find(|c| c.key == "ult_charge")
                        .map(|c| c.equip_val + c.suit_val + c.weapon_val)
                        .unwrap_or(0.0);
                    assert!(
                        contrib_crit >= 0.0 && contrib_ult >= 0.0,
                        "{ctx}: gear contributions must be non-negative"
                    );
                }
            }
        }
    }
}
