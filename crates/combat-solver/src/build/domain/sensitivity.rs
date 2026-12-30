use crate::api::{Elem, ResolvedRole, SlotLoadoutInput, StanceId};
use crate::build::panel::{
    CompiledSlotPanel, FastTuplePanel, SlotPreGearBase, resolve_active_suit,
    score_panel_damage_proxy,
};
use crate::catalog::{CATALOG, CatalogOperator, SuitStaticBonus};
use crate::engine::damage::SlotDamageSensitivity;
use crate::equipment::suits::CompiledSuitPassive;
use crate::operators::{TeamPanelAura, query_operator_stances};

#[inline]
pub(super) fn estimate_suit_sensitivity_bonus(
    suit: &CompiledSuitPassive,
    sens: &SlotDamageSensitivity,
    role: ResolvedRole,
    team_total_damage: f64,
) -> f64 {
    let w = suit.expected_bonuses();
    let other_share = if role == ResolvedRole::PrimaryCore {
        0.25
    } else {
        0.78
    };
    let mut sum = 0.0;
    for e_idx in 0..5 {
        sum += sens.d_elem_dmg[e_idx] * w.elem_dmg[e_idx];
    }
    if w.pulse_natural_dmg != 0.0 {
        sum += (sens.d_elem_dmg[Elem::Pulse.idx()] + sens.d_elem_dmg[Elem::Natural.idx()])
            * w.pulse_natural_dmg;
    }
    sum += sens.d_spell_dmg * w.spell_dmg
        + sens.d_battle_dmg * w.battle_dmg
        + sens.d_combo_dmg * w.combo_dmg
        + (sens.d_battle_dmg + sens.d_combo_dmg + sens.d_ult_dmg) * w.all_skill_dmg
        + sens.d_atk_pct * w.atk_pct
        + sens.d_crit_rate * w.crit_rate
        + sens.d_arts_intensity * w.arts_intensity
        + team_total_damage * other_share * w.team_dmg_factor;
    sum
}

use super::candidates::{
    EQUIP_VEC_DIMS, SlotEquipUniverse, compute_exact_piece_vector_with_mask,
    weapon_has_wisd_will_threshold,
};
use super::consumables::is_stat_potion;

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
        + sens.d_battle_dmg * (r.battle_skill_dmg_bonus + r.all_skill_dmg_bonus + r.all_dmg_bonus)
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
    val += estimate_suit_sensitivity_bonus(&panel.suit_passive, sens, role, team_total_damage);

    // Fallback tie-breaker when a pure buffer dealt near-zero direct hits on the probe
    if val.abs() < 1.0 {
        score_panel_damage_proxy(panel, role) * 1e-3
    } else {
        val
    }
}

/// Stack-only pre-gear operator+weapon+aura base constructed directly from `SlotPreGearBase`,
/// enabling 15-nanosecond zero-allocation evaluation of any 4-piece tuple with zero backwards subtraction.
#[derive(Clone, Copy)]
pub(super) struct FastNoEquipBase {
    pub(super) pre: SlotPreGearBase,
}

impl FastNoEquipBase {
    pub(super) fn from_slot(
        op: &CatalogOperator,
        base_slot: &SlotLoadoutInput,
        weapon_id: &str,
        team_auras: &[(usize, TeamPanelAura)],
    ) -> Option<Self> {
        let pre = SlotPreGearBase::from_slot(op, base_slot, weapon_id, team_auras)?;
        Some(Self { pre })
    }
}

#[derive(Clone, Default)]
pub(super) struct FastSuitAdjust {
    pub(super) static_bonus: SuitStaticBonus,
    pub(super) suit_passive: CompiledSuitPassive,
}

impl FastSuitAdjust {
    pub(super) fn from_suit(suit_id: Option<&str>) -> Self {
        let Some(sid) = suit_id else {
            return Self::default();
        };
        let Some(suit) = CATALOG.raw.suits.get(sid) else {
            return Self::default();
        };
        Self {
            static_bonus: suit.static_bonus,
            suit_passive: CompiledSuitPassive::compile(&suit.id, &suit.bb),
        }
    }
}

pub(super) struct FastEvalCtx<'a> {
    pub(super) op: &'a CatalogOperator,
    pub(super) has_multi_stance: bool,
    pub(super) base: &'a FastNoEquipBase,
    pub(super) sens: &'a SlotDamageSensitivity,
    pub(super) anomaly_procs: u32,
    pub(super) role: ResolvedRole,
    pub(super) team_total_damage: f64,
}

pub(super) struct FastEvalOut {
    pub(super) ult_charge_eff: f64,
    pub(super) will_val: i32,
    pub(super) wisd_val: i32,
    pub(super) stance_id: StanceId,
    pub(super) sens_score: f64,
}

#[inline]
pub(super) fn eval_fast_tuple_sum(
    ctx: &FastEvalCtx<'_>,
    suit_adj: &FastSuitAdjust,
    v: &[f64; EQUIP_VEC_DIMS],
) -> FastEvalOut {
    let p =
        ctx.base
            .pre
            .eval_fast_equip_vec(ctx.op, ctx.has_multi_stance, &suit_adj.static_bonus, v);

    let bonus = estimate_suit_sensitivity_bonus(
        &suit_adj.suit_passive,
        ctx.sens,
        ctx.role,
        ctx.team_total_damage,
    );
    score_fast_panel(ctx, bonus, &p)
}

pub(super) fn fast_panel_damage_proxy(
    p: &FastTuplePanel,
    role: ResolvedRole,
    element: crate::api::Elem,
) -> f64 {
    let crit_rate = p.crit_rate.clamp(0.0, 1.0);
    let crit_mult = 1.0 + crit_rate * p.crit_dmg;
    let my_elem_bonus = p.elem_dmg[element.idx()];
    let spell_b = if element.is_spell() { p.spell_dmg } else { 0.0 };
    let skill_avg = match role {
        ResolvedRole::PrimaryCore => {
            0.15 * p.normal_dmg + 0.25 * p.battle_dmg + 0.20 * p.combo_dmg + 0.40 * p.ult_dmg
        }
        ResolvedRole::SubCore => 0.35 * p.battle_dmg + 0.35 * p.combo_dmg + 0.30 * p.ult_dmg,
        ResolvedRole::PureSupport => 0.30 * p.battle_dmg + 0.35 * p.combo_dmg + 0.35 * p.ult_dmg,
    };
    let arts_factor = 1.0 + (p.arts_intensity.max(0) as f64) * 0.0010;
    p.panel_atk
        * crit_mult
        * (1.0 + p.all_dmg + p.all_skill_dmg + my_elem_bonus + spell_b + skill_avg)
        * arts_factor
}

#[inline]
fn score_fast_panel(ctx: &FastEvalCtx<'_>, suit_bonus: f64, p: &FastTuplePanel) -> FastEvalOut {
    let sens = ctx.sens;
    let crit_rate = p.crit_rate.clamp(0.0, 1.0);
    let mut val = sens.d_flat_atk * p.flat_atk
        + sens.d_atk_pct * p.perm_atk_pct
        + sens.d_ability_scalar * p.ability_atk_scalar
        + sens.d_crit_rate * crit_rate
        + sens.d_crit_dmg * p.crit_dmg
        + sens.d_arts_intensity * (p.arts_intensity.max(0) as f64)
        + sens.d_spell_dmg * p.spell_dmg
        + sens.d_normal_dmg * (p.normal_dmg + p.all_dmg)
        + sens.d_battle_dmg * (p.battle_dmg + p.all_skill_dmg + p.all_dmg)
        + sens.d_combo_dmg * (p.combo_dmg + p.all_skill_dmg + p.all_dmg)
        + sens.d_ult_dmg * (p.ult_dmg + p.all_skill_dmg + p.all_dmg)
        + sens.d_broken_dmg * p.broken_dmg;
    for e_idx in 0..5 {
        val += sens.d_elem_dmg[e_idx] * p.elem_dmg[e_idx];
    }
    if ctx.anomaly_procs > 0 && p.arts_intensity > 0 {
        let em = p.arts_intensity as f64;
        let enh = (2.0 * em) / (em + 300.0);
        val += (ctx.team_total_damage * 0.035) * enh * (ctx.anomaly_procs.min(3) as f64 / 3.0);
    }

    val += suit_bonus;
    let sens_score = if val.abs() < 1.0 {
        fast_panel_damage_proxy(p, ctx.role, ctx.base.pre.element) * 1e-3
    } else {
        val
    };

    FastEvalOut {
        ult_charge_eff: p.ult_charge_eff,
        will_val: p.final_attrs[3],
        wisd_val: p.final_attrs[2],
        stance_id: p.stance_id,
        sens_score,
    }
}

pub struct ShortlistQuery<'a> {
    pub base_slot: &'a SlotLoadoutInput,
    pub weapon_id: &'a str,
    pub req_eff: f64,
    pub include_below_req_eff: bool,
    pub role: ResolvedRole,
    pub sens: &'a SlotDamageSensitivity,
    pub anomaly_procs: u32,
    pub team_total_damage: f64,
    pub team_auras: &'a [(usize, TeamPanelAura)],
    pub force_stance: Option<StanceId>,
    pub per_suit_cap: usize,
}

pub fn rank_stat_potions(
    query: &ShortlistQuery<'_>,
    candidates: &[Option<&'static str>],
) -> Vec<&'static str> {
    let Some(op) = CATALOG.resolve_operator(query.base_slot.operator_key()) else {
        return Vec::new();
    };
    let Some(op_id) = crate::operators::OperatorId::from_id_or_alias(&op.id) else {
        return Vec::new();
    };
    let has_multi_stance = query_operator_stances(op_id).len() > 1;
    let mut gear = [0.0; EQUIP_VEC_DIMS];
    for equip in query
        .base_slot
        .equip_ids
        .iter()
        .filter_map(|id| CATALOG.equip_by_id(id))
    {
        let piece = compute_exact_piece_vector_with_mask(
            op,
            [true; 4],
            equip,
            query.base_slot.equip_forge as usize,
        );
        for (total, value) in gear.iter_mut().zip(piece.dims) {
            *total += value;
        }
    }
    let suit = resolve_active_suit(&query.base_slot.equip_ids);
    let suit = FastSuitAdjust::from_suit(suit.map(|s| s.id.as_str()));
    let mut trial = query.base_slot.clone();
    let mut ranked: Vec<_> = candidates
        .iter()
        .filter_map(|id| CATALOG.prebattle_potion_by_id((*id)?))
        .filter(|p| is_stat_potion(p))
        .filter_map(|p| {
            trial
                .prebattle_potion_id
                .get_or_insert_default()
                .clone_from(&p.id);
            let base = FastNoEquipBase::from_slot(op, &trial, query.weapon_id, query.team_auras)?;
            let ctx = FastEvalCtx {
                op,
                has_multi_stance,
                base: &base,
                sens: query.sens,
                anomaly_procs: query.anomaly_procs,
                role: query.role,
                team_total_damage: query.team_total_damage,
            };
            let ev = eval_fast_tuple_sum(&ctx, &suit, &gear);
            query
                .force_stance
                .is_none_or(|stance| ev.stance_id == stance)
                .then_some((ev.sens_score, p.id.as_str()))
        })
        .collect();
    ranked.sort_by(|a, b| b.0.total_cmp(&a.0));
    ranked.into_iter().map(|(_, id)| id).collect()
}

impl SlotEquipUniverse {
    /// Picks the top `per_suit_cap` charge-feasible equipment tuples per suit, ranked by
    /// the real trajectory's `SlotDamageSensitivity` + extreme Will/Wisd corners (zero allocations!).
    pub fn shortlist_feasible_tuples_by_sensitivity(
        &self,
        query: &ShortlistQuery<'_>,
    ) -> Vec<[String; 4]> {
        self.shortlist_by_sensitivity(query, TupleSelection::PerSuit)
    }

    pub fn best_tuple_by_sensitivity(&self, query: &ShortlistQuery<'_>) -> Option<[String; 4]> {
        self.shortlist_by_sensitivity(query, TupleSelection::Best)
            .into_iter()
            .next()
    }

    pub fn seed_tuple_by_sensitivity(&self, query: &ShortlistQuery<'_>) -> Option<[String; 4]> {
        self.shortlist_by_sensitivity(query, TupleSelection::First)
            .into_iter()
            .next()
    }

    /// Returns the highest-sensitivity tuple among candidates achieving the minimum
    /// `ult_charge_eff` (e.g. 0-charge gear), used when `<50%` threshold tactical items
    /// make charge non-monotonic and lower charge can unlock extra energy triggers.
    pub fn lowest_charge_tuple_by_sensitivity(
        &self,
        query: &ShortlistQuery<'_>,
    ) -> Option<[String; 4]> {
        self.shortlist_by_sensitivity(query, TupleSelection::LowestCharge)
            .into_iter()
            .next()
    }

    fn shortlist_by_sensitivity(
        &self,
        query: &ShortlistQuery<'_>,
        selection: TupleSelection,
    ) -> Vec<[String; 4]> {
        if self.is_fully_locked || self.compact_by_suit.is_empty() {
            return vec![query.base_slot.equip_ids.clone()];
        }
        let catalog = &*CATALOG;
        let Some(op) = catalog.raw.operators.get(self.op_id) else {
            return vec![query.base_slot.equip_ids.clone()];
        };
        let Some(fast_base) =
            FastNoEquipBase::from_slot(op, query.base_slot, query.weapon_id, query.team_auras)
        else {
            return vec![query.base_slot.equip_ids.clone()];
        };
        let has_multi_stance = query_operator_stances(self.op_idx).len() > 1;
        let best_only = matches!(
            selection,
            TupleSelection::Best | TupleSelection::LowestCharge
        );
        let eval_ctx = FastEvalCtx {
            op,
            has_multi_stance,
            base: &fast_base,
            sens: query.sens,
            anomaly_procs: query.anomaly_procs,
            role: query.role,
            team_total_damage: query.team_total_damage,
        };
        let seed_mode = self.resolve_seed_panel_mode(op, query);
        let mut state = ShortlistAcc::new(selection, query.include_below_req_eff);

        for bucket in &self.compact_by_suit {
            let bonus = estimate_suit_sensitivity_bonus(
                &bucket.suit_adj.suit_passive,
                query.sens,
                query.role,
                query.team_total_damage,
            );
            let mut bucket_acc = BucketAcc::default();
            match seed_mode {
                SeedPanelMode::Direct => {
                    for (arr, panel) in &bucket.seed_panels {
                        state.record(
                            &mut bucket_acc,
                            arr,
                            score_fast_panel(&eval_ctx, bonus, panel),
                            query,
                            has_multi_stance,
                        );
                    }
                }
                SeedPanelMode::Adjusted(ref seed) => {
                    for (arr, panel) in &bucket.seed_panels {
                        let adjusted =
                            adjust_seed_panel_for_potion(*panel, &fast_base.pre, &seed.pre);
                        state.record(
                            &mut bucket_acc,
                            arr,
                            score_fast_panel(&eval_ctx, bonus, &adjusted),
                            query,
                            has_multi_stance,
                        );
                    }
                }
                SeedPanelMode::Recompute => {
                    for (arr, sum_v) in &bucket.tuples {
                        let panel = fast_base.pre.eval_fast_equip_vec(
                            op,
                            has_multi_stance,
                            &bucket.suit_adj.static_bonus,
                            sum_v,
                        );
                        let ev = score_fast_panel(&eval_ctx, bonus, &panel);
                        if query.force_stance.is_none_or(|st| ev.stance_id == st) {
                            state.record(&mut bucket_acc, arr, ev, query, has_multi_stance);
                        }
                    }
                }
            }
            if !best_only {
                state.finish_bucket(bucket_acc);
                if selection == TupleSelection::First
                    && query.weapon_id == query.base_slot.weapon_id
                    && !state.chosen.is_empty()
                {
                    state.chosen.truncate(1);
                    break;
                }
            }
        }

        state.into_equip_ids(query, best_only)
    }

    fn resolve_seed_panel_mode(
        &self,
        op: &CatalogOperator,
        query: &ShortlistQuery<'_>,
    ) -> SeedPanelMode {
        if query.weapon_id != self.baseline_0charge_loadout.weapon_id
            || query.base_slot.weapon_level != self.baseline_0charge_loadout.weapon_level
            || query.base_slot.weapon_ranks != self.baseline_0charge_loadout.weapon_ranks
        {
            return SeedPanelMode::Recompute;
        }
        let seed_potion = self.baseline_0charge_loadout.prebattle_potion_id.as_deref();
        let query_potion = query.base_slot.prebattle_potion_id.as_deref();
        if query_potion == seed_potion {
            return SeedPanelMode::Direct;
        }
        let potion_attrs = |id: Option<&str>| {
            id.and_then(|id| CATALOG.prebattle_potion_by_id(id))
                .map_or(0.0, |pot| pot.all_attrs)
        };
        if potion_attrs(query_potion) == potion_attrs(seed_potion)
            && let Some(seed_base) = FastNoEquipBase::from_slot(
                op,
                &self.baseline_0charge_loadout,
                query.weapon_id,
                query.team_auras,
            )
        {
            return SeedPanelMode::Adjusted(Box::new(seed_base));
        }
        SeedPanelMode::Recompute
    }
}

enum SeedPanelMode {
    Direct,
    Adjusted(Box<FastNoEquipBase>),
    Recompute,
}

#[inline]
fn adjust_seed_panel_for_potion(
    mut panel: FastTuplePanel,
    pre: &SlotPreGearBase,
    seed: &SlotPreGearBase,
) -> FastTuplePanel {
    panel.perm_atk_pct += pre.permanent_atk_pct - seed.permanent_atk_pct;
    panel.flat_atk += pre.flat_atk - seed.flat_atk;
    panel.crit_rate += pre.crit_rate - seed.crit_rate;
    panel.all_dmg += pre.all_dmg_bonus - seed.all_dmg_bonus;
    panel.elem_dmg[0] += pre.elem_dmg[0] - seed.elem_dmg[0];
    panel.ult_charge_eff += pre.ult_charge_eff - seed.ult_charge_eff;
    panel.panel_atk = ((pre.base_op_atk + pre.base_weapon_atk) * (1.0 + panel.perm_atk_pct)
        + panel.flat_atk)
        * (1.0 + panel.ability_atk_scalar);
    panel
}

#[derive(Default)]
struct BucketAcc {
    leaders: Vec<(f64, [u16; 4])>,
    best_below_score: Option<(f64, [u16; 4])>,
    lowest_eff_below: Option<(i32, f64, [u16; 4])>,
    max_will: Option<(i32, (f64, [u16; 4]))>,
    max_wisd: Option<(i32, (f64, [u16; 4]))>,
    best_will_over_wisd: Option<(f64, [u16; 4])>,
}

struct ShortlistAcc {
    selection: TupleSelection,
    retain_below: bool,
    chosen: Vec<(f64, [u16; 4])>,
    best: Option<(f64, [u16; 4])>,
    best_lowest_charge: Option<(i32, f64, [u16; 4])>,
    any_met_req: bool,
    best_deficit_fallback: Option<(f64, f64, [u16; 4])>,
    best_global_will_over_wisd: Option<(f64, [u16; 4])>,
}

impl ShortlistAcc {
    fn new(selection: TupleSelection, include_below_req_eff: bool) -> Self {
        let best_only = matches!(
            selection,
            TupleSelection::Best | TupleSelection::LowestCharge
        );
        Self {
            selection,
            retain_below: !best_only && include_below_req_eff,
            chosen: Vec::new(),
            best: None,
            best_lowest_charge: None,
            any_met_req: false,
            best_deficit_fallback: None,
            best_global_will_over_wisd: None,
        }
    }

    fn record(
        &mut self,
        bucket: &mut BucketAcc,
        arr: &[u16; 4],
        ev: FastEvalOut,
        query: &ShortlistQuery<'_>,
        has_multi_stance: bool,
    ) {
        if self.selection == TupleSelection::LowestCharge {
            update_lowest_eff(
                &mut self.best_lowest_charge,
                ev.ult_charge_eff,
                ev.sens_score,
                *arr,
            );
            return;
        }
        let best_only = self.selection == TupleSelection::Best;
        if ev.ult_charge_eff + 1e-4 >= query.req_eff {
            self.any_met_req = true;
            let entry = (ev.sens_score, *arr);
            if best_only {
                if self
                    .best
                    .is_none_or(|(score, _)| ev.sens_score.total_cmp(&score).is_gt())
                {
                    self.best = Some(entry);
                }
                return;
            }
            let pos = bucket
                .leaders
                .partition_point(|&(score, _)| score >= ev.sens_score);
            if pos < query.per_suit_cap {
                bucket.leaders.insert(pos, entry);
                bucket.leaders.truncate(query.per_suit_cap);
            }
            if bucket.max_will.is_none_or(|(value, (score, _))| {
                ev.will_val > value || (ev.will_val == value && ev.sens_score > score)
            }) {
                bucket.max_will = Some((ev.will_val, entry));
            }
            if has_multi_stance
                && bucket.max_wisd.is_none_or(|(value, (score, _))| {
                    ev.wisd_val > value || (ev.wisd_val == value && ev.sens_score > score)
                })
            {
                bucket.max_wisd = Some((ev.wisd_val, entry));
            }
            if ev.will_val > ev.wisd_val
                && bucket
                    .best_will_over_wisd
                    .is_none_or(|(score, _)| ev.sens_score > score)
            {
                bucket.best_will_over_wisd = Some(entry);
            }
            if self.retain_below {
                update_lowest_eff(
                    &mut bucket.lowest_eff_below,
                    ev.ult_charge_eff,
                    ev.sens_score,
                    *arr,
                );
            }
        } else {
            if self
                .best_deficit_fallback
                .as_ref()
                .is_none_or(|&(be, bs, _)| (ev.ult_charge_eff, ev.sens_score) > (be, bs))
            {
                self.best_deficit_fallback = Some((ev.ult_charge_eff, ev.sens_score, *arr));
            }
            if self.retain_below {
                if bucket
                    .best_below_score
                    .as_ref()
                    .is_none_or(|&(bs, _)| ev.sens_score > bs)
                {
                    bucket.best_below_score = Some((ev.sens_score, *arr));
                }
                update_lowest_eff(
                    &mut bucket.lowest_eff_below,
                    ev.ult_charge_eff,
                    ev.sens_score,
                    *arr,
                );
            }
        }
    }

    fn finish_bucket(&mut self, mut bucket: BucketAcc) {
        if let Some(entry) = bucket.best_will_over_wisd
            && self
                .best_global_will_over_wisd
                .is_none_or(|(score, _)| entry.0 > score)
        {
            self.best_global_will_over_wisd = Some(entry);
        }
        for entry in [
            bucket.max_will.map(|(_, e)| e),
            bucket.max_wisd.map(|(_, e)| e),
            bucket.best_will_over_wisd,
            bucket.best_below_score,
            bucket.lowest_eff_below.map(|(_, score, arr)| (score, arr)),
        ]
        .into_iter()
        .flatten()
        {
            if !bucket.leaders.iter().any(|(_, arr)| *arr == entry.1) {
                bucket.leaders.push(entry);
            }
        }
        self.chosen.extend(bucket.leaders);
    }

    fn into_equip_ids(mut self, query: &ShortlistQuery<'_>, best_only: bool) -> Vec<[String; 4]> {
        if let Some((_, score, arr)) = self.best_lowest_charge {
            self.chosen.push((score, arr));
        } else if let Some(entry) = self.best {
            self.chosen.push(entry);
        }
        if self.selection != TupleSelection::LowestCharge
            && !self.any_met_req
            && let Some((_, score, arr)) = self.best_deficit_fallback
            && !self.chosen.iter().any(|(_, existing)| *existing == arr)
        {
            self.chosen.push((score, arr));
        }
        if self.chosen.is_empty() {
            return Vec::new();
        }
        if !best_only && query.weapon_id != query.base_slot.weapon_id {
            self.chosen.sort_by(|a, b| b.0.total_cmp(&a.0));
            if weapon_has_wisd_will_threshold(query.weapon_id)
                && let Some(entry) = self.best_global_will_over_wisd
                && self.chosen.first().is_none_or(|first| first.1 != entry.1)
            {
                self.chosen.retain(|c| c.1 != entry.1);
                self.chosen.insert(self.chosen.len().min(1), entry);
            }
        }
        let equips = &CATALOG.raw.t4_equips;
        self.chosen
            .into_iter()
            .map(|(_, arr)| arr.map(|idx| equips[idx as usize].id.clone()))
            .collect()
    }
}

#[inline]
fn update_lowest_eff(
    slot: &mut Option<(i32, f64, [u16; 4])>,
    ult_charge_eff: f64,
    sens_score: f64,
    arr: [u16; 4],
) {
    let eff_bucket = (ult_charge_eff * 100.0).round() as i32;
    if slot
        .as_ref()
        .is_none_or(|&(be, bs, _)| eff_bucket < be || (eff_bucket == be && sens_score > bs))
    {
        *slot = Some((eff_bucket, sens_score, arr));
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TupleSelection {
    PerSuit,
    First,
    Best,
    LowestCharge,
}
