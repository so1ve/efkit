use std::hash::Hash;

use super::suits::CompiledSuitPassive;
use super::weapons::CompiledWeaponPassive;

#[inline]
pub(super) fn clamp_ms(ms: u64) -> u32 {
    ms.min(u32::MAX as u64) as u32
}

/// Fixed-capacity unweighted stack expiry buffer in `u32` combat milliseconds
/// (lossless up to ~49.7 days of combat; 4 bytes per stack).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FixedStacks<const N: usize> {
    expiries_ms: [u32; N],
}

impl<const N: usize> Default for FixedStacks<N> {
    #[inline]
    fn default() -> Self {
        Self {
            expiries_ms: [0; N],
        }
    }
}

impl<const N: usize> FixedStacks<N> {
    #[inline]
    pub(super) fn count(&self, now_ms: u64) -> u8 {
        let now = clamp_ms(now_ms);
        self.expiries_ms.iter().filter(|&&exp| exp > now).count() as u8
    }

    pub fn latest_expiry(&self) -> u32 {
        self.expiries_ms.iter().copied().max().unwrap_or(0)
    }

    #[inline]
    pub fn dedup_count(&self, now_ms: u64) -> u8 {
        self.count(now_ms)
    }

    pub(super) fn add_stack(&mut self, max_stacks: usize, now_ms: u64, expires_ms: u64) {
        let now = clamp_ms(now_ms);
        let exp = clamp_ms(expires_ms);
        let cap = max_stacks.clamp(1, N);
        let mut active = 0usize;
        for i in 0..N {
            let cur = self.expiries_ms[i];
            if cur > now {
                self.expiries_ms[active] = cur;
                active += 1;
            }
        }
        if active < cap {
            self.expiries_ms[active] = exp;
            active += 1;
        } else {
            self.expiries_ms.copy_within(1..cap, 0);
            self.expiries_ms[cap - 1] = exp;
            active = cap;
        }
        self.expiries_ms[active..N].fill(0);
    }
}

/// Fixed-size 9-bucket batched weighted stack tracker (`Copy`, `Eq`, `Hash`, 64 bytes).
/// Merges same-expiry identical-probability hits into a single bucket (supporting multi-segment
/// hits like 20+ segment Ultimates losslessly) and merges the closest adjacent buckets on
/// overflow instead of truncating unexpired stacks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct WeightedStacks {
    expiries_ms: [u32; 9],
    weights_milli: [u16; 9],
    counts: [u8; 9],
}

impl WeightedStacks {
    fn capped_distribution(&self, now_ms: u64, cap: usize) -> [f64; 6] {
        debug_assert!(cap <= 5);
        let now = clamp_ms(now_ms);
        let mut probs = [0.0_f64; 6];
        probs[0] = 1.0;
        let mut total_trials = 0usize;
        for i in 0..9 {
            let count = usize::from(self.counts[i]);
            if self.expiries_ms[i] <= now || count == 0 {
                continue;
            }
            let p = (f64::from(self.weights_milli[i]) / 1000.0).clamp(0.0, 1.0);
            if p >= 1.0 - 1e-9 {
                let shift = count.min(cap);
                if shift > 0 {
                    let mut top = 0.0;
                    for &v in &probs[cap.saturating_sub(shift)..=cap] {
                        top += v;
                    }
                    for n in (shift..cap).rev() {
                        probs[n] = probs[n - shift];
                    }
                    for v in &mut probs[..shift.min(cap)] {
                        *v = 0.0;
                    }
                    probs[cap] = top;
                }
                total_trials += count;
                if probs[cap] >= 1.0 - 1e-12 {
                    break;
                }
                continue;
            }
            let q = 1.0 - p;
            for _ in 0..count {
                total_trials += 1;
                let upper = total_trials.min(cap);
                if upper == cap {
                    probs[cap] += probs[cap - 1] * p;
                    for n in (1..cap).rev() {
                        probs[n] = probs[n] * q + probs[n - 1] * p;
                    }
                } else {
                    for n in (1..=upper).rev() {
                        probs[n] = probs[n] * q + probs[n - 1] * p;
                    }
                }
                probs[0] *= q;
            }
        }
        probs
    }

    #[inline]
    pub(super) fn expected_and_full(&self, now_ms: u64, max_stacks: u8) -> (f64, f64) {
        let cap = usize::from(max_stacks.min(5));
        if cap == 0 {
            return (0.0, 0.0);
        }
        let probs = self.capped_distribution(now_ms, cap);
        let expected: f64 = (1..=cap).map(|k| (k as f64) * probs[k]).sum();
        (expected, probs[cap])
    }

    #[inline]
    pub(super) fn weighted_stacks(&self, now_ms: u64, max_stacks: u8) -> f64 {
        self.expected_and_full(now_ms, max_stacks).0
    }

    #[inline]
    pub fn dedup_count(&self, now_ms: u64) -> u8 {
        let now = clamp_ms(now_ms);
        let mut live_cnt = 0u8;
        for i in 0..9 {
            if self.expiries_ms[i] > now && self.counts[i] > 0 {
                live_cnt = live_cnt.saturating_add(self.counts[i]);
            }
        }
        live_cnt.min(5)
    }

    // Probability of at least five successes, separate from the expected attack stacks.
    #[inline]
    pub(super) fn full_probability(&self, now_ms: u64) -> f64 {
        self.capped_distribution(now_ms, 5)[5]
    }

    pub(super) fn add_weighted_batch(
        &mut self,
        now_ms: u64,
        expires_ms: u64,
        weight: f64,
        count: u8,
    ) {
        let w_milli = (weight.clamp(0.0, 1.0) * 1000.0).round() as u16;
        if w_milli == 0 || count == 0 {
            return;
        }
        let now = clamp_ms(now_ms);
        let exp = clamp_ms(expires_ms);
        let mut active = 0usize;
        for i in 0..9 {
            let cur = self.expiries_ms[i];
            if cur > now && self.counts[i] > 0 {
                self.expiries_ms[active] = cur;
                self.weights_milli[active] = self.weights_milli[i];
                self.counts[active] = self.counts[i];
                active += 1;
            }
        }
        for i in 0..active {
            if self.expiries_ms[i] == exp && self.weights_milli[i] == w_milli {
                self.counts[i] = self.counts[i].saturating_add(count);
                self.expiries_ms[active..9].fill(0);
                self.weights_milli[active..9].fill(0);
                self.counts[active..9].fill(0);
                return;
            }
        }
        if active == 9 {
            // Merge the two closest-expiry active buckets instead of dropping active stacks.
            let mut best_i = 0usize;
            let mut best_key = (u32::MAX, 2u8);
            for i in 0..8 {
                let gap = self.expiries_ms[i + 1].saturating_sub(self.expiries_ms[i]);
                let diff_w = u8::from(self.weights_milli[i] != self.weights_milli[i + 1]);
                let key = (gap, diff_w);
                if key < best_key {
                    best_key = key;
                    best_i = i;
                }
            }
            let n1 = u32::from(self.counts[best_i]);
            let n2 = u32::from(self.counts[best_i + 1]);
            let n_sum = n1 + n2;
            let merged_exp = ((u64::from(self.expiries_ms[best_i]) * u64::from(n1)
                + u64::from(self.expiries_ms[best_i + 1]) * u64::from(n2))
                / u64::from(n_sum)) as u32;
            let merged_w = ((u32::from(self.weights_milli[best_i]) * n1
                + u32::from(self.weights_milli[best_i + 1]) * n2
                + n_sum / 2)
                / n_sum)
                .min(1000) as u16;
            self.expiries_ms[best_i] = merged_exp;
            self.weights_milli[best_i] = merged_w;
            self.counts[best_i] = n_sum.min(255) as u8;
            self.expiries_ms.copy_within(best_i + 2..9, best_i + 1);
            self.weights_milli.copy_within(best_i + 2..9, best_i + 1);
            self.counts.copy_within(best_i + 2..9, best_i + 1);
            active = 8;
        }
        let pos = self.expiries_ms[..active].partition_point(|&e| e <= exp);
        self.expiries_ms.copy_within(pos..active, pos + 1);
        self.weights_milli.copy_within(pos..active, pos + 1);
        self.counts.copy_within(pos..active, pos + 1);
        self.expiries_ms[pos] = exp;
        self.weights_milli[pos] = w_milli;
        self.counts[pos] = count;
        active += 1;
        self.expiries_ms[active..9].fill(0);
        self.weights_milli[active..9].fill(0);
        self.counts[active..9].fill(0);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum WeaponLocalState {
    #[default]
    None,
    Stacks {
        stacks: FixedStacks<5>,
        ready_ms: u32,
    },
    Wind {
        remaining: u8,
        until_ms: u32,
        stacks: FixedStacks<4>,
        ready_ms: u32,
    },
    Cooldown {
        ready_ms: u32,
    },
    Clannibal {
        ready_ms: [u32; 5],
    },
    LupineScarlet {
        stacks: u8,
        crit_milli: u32,
        fury_until_ms: u32,
    },
    ArtzyTyrannical {
        stacks: WeightedStacks,
        icd_until_ms: u32,
    },
    NightDebut {
        recipients: [FixedStacks<4>; 4],
    },
}

impl WeaponLocalState {
    pub fn for_passive(wp: &CompiledWeaponPassive) -> Self {
        use CompiledWeaponPassive::*;
        match wp {
            FormerFinery { .. } | Thunderberge { .. } | Proselytize { .. } => {
                Self::Cooldown { ready_ms: 0 }
            }
            FrigidEventide { .. } => Self::Wind {
                remaining: 0,
                until_ms: 0,
                stacks: Default::default(),
                ready_ms: 0,
            },
            LupineScarlet { .. } => Self::LupineScarlet {
                stacks: 0,
                crit_milli: 0,
                fury_until_ms: 0,
            },
            Clannibal { .. } => Self::Clannibal { ready_ms: [0; 5] },
            ArtzyTyrannical { .. } => Self::ArtzyTyrannical {
                stacks: Default::default(),
                icd_until_ms: 0,
            },
            NightDebut { .. } => Self::NightDebut {
                recipients: Default::default(),
            },
            Exemplar { .. }
            | Seeker { .. }
            | PhantomPain { .. }
            | JadeVessel { .. }
            | LoneBarge { .. }
            | Flickers { .. }
            | JunctionPoint { .. }
            | SufferingsEnd { .. }
            | CohesiveTraction { .. }
            | SweetDeal { .. }
            | Living { .. }
            | HomeLonging { .. }
            | SunderingSteel { .. }
            | UmbralTorch { .. }
            | ThermiteCutter { .. }
            | Aspirant { .. }
            | NeverRest { .. }
            | GloriousMemory { .. }
            | TwelveQuestions { .. }
            | EdgeOfLightness { .. }
            | GrandVision { .. } => Self::Stacks {
                stacks: Default::default(),
                ready_ms: 0,
            },
            _ => Self::None,
        }
    }

    pub(super) fn add(&mut self, now: u64, cap: usize, duration: u64, cooldown: u64) {
        let Self::Stacks { stacks, ready_ms } = self else {
            unreachable!()
        };
        if clamp_ms(now) >= *ready_ms {
            stacks.add_stack(cap, now, now + duration);
            *ready_ms = clamp_ms(now + cooldown);
        }
    }

    pub(super) fn count(&self, now: u64) -> u8 {
        match self {
            Self::Stacks { stacks, .. } => stacks.count(now),
            Self::Wind { stacks, .. } => stacks.count(now),
            _ => 0,
        }
    }

    pub(super) fn try_support_proc(&mut self, now: u64) -> bool {
        let Self::Cooldown { ready_ms } = self else {
            unreachable!()
        };
        if clamp_ms(now) < *ready_ms {
            return false;
        }
        *ready_ms = clamp_ms(now + 15_000);
        true
    }

    pub fn state_dedup_hash(&self, now_ms: u64, h: &mut rustc_hash::FxHasher) {
        let now = clamp_ms(now_ms);
        match self {
            Self::None => 0u8.hash(h),
            Self::Stacks { stacks, ready_ms } => {
                (1u8, stacks.dedup_count(now_ms), *ready_ms > now).hash(h);
            }
            Self::Wind {
                remaining,
                until_ms,
                stacks,
                ready_ms,
            } => {
                let live_rem = if *until_ms > now { *remaining } else { 0 };
                (2u8, live_rem, stacks.dedup_count(now_ms), *ready_ms > now).hash(h);
            }
            Self::Cooldown { ready_ms } => {
                (3u8, *ready_ms > now).hash(h);
            }
            Self::Clannibal { ready_ms } => {
                let on_cd = ready_ms.map(|ms| ms > now);
                (4u8, on_cd).hash(h);
            }
            Self::LupineScarlet {
                stacks,
                fury_until_ms,
                ..
            } => {
                (5u8, *stacks, *fury_until_ms > now).hash(h);
            }
            Self::ArtzyTyrannical {
                stacks,
                icd_until_ms,
            } => {
                (6u8, stacks.dedup_count(now_ms), *icd_until_ms > now).hash(h);
            }
            Self::NightDebut { recipients } => {
                let counts = recipients.map(|r| r.dedup_count(now_ms));
                (7u8, counts).hash(h);
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub enum SuitLocalState {
    #[default]
    None,
    Swordmancer {
        cd_until_ms: u32,
    },
    Qingbo {
        stacks: FixedStacks<2>,
    },
    DeepRampart {
        stacks: FixedStacks<3>,
        icd_until_ms: u32,
    },
    Xiranflow {
        stacks: FixedStacks<3>,
    },
    Aethertech {
        stacks: FixedStacks<4>,
        extra_until_ms: u32,
    },
    MiSecurity {
        stacks: WeightedStacks,
    },
}

impl SuitLocalState {
    pub fn for_passive(sp: &CompiledSuitPassive) -> Self {
        match *sp {
            CompiledSuitPassive::Swordmancer { .. } => Self::Swordmancer { cd_until_ms: 0 },
            CompiledSuitPassive::Qingbo { .. } => Self::Qingbo {
                stacks: FixedStacks::default(),
            },
            CompiledSuitPassive::DeepRampart { .. } => Self::DeepRampart {
                stacks: FixedStacks::default(),
                icd_until_ms: 0,
            },
            CompiledSuitPassive::Xiranflow { .. } => Self::Xiranflow {
                stacks: FixedStacks::default(),
            },
            CompiledSuitPassive::Aethertech { .. } => Self::Aethertech {
                stacks: FixedStacks::default(),
                extra_until_ms: 0,
            },
            CompiledSuitPassive::MiSecurity { .. } => Self::MiSecurity {
                stacks: WeightedStacks::default(),
            },
            _ => Self::None,
        }
    }

    pub fn state_dedup_hash(&self, now_ms: u64, h: &mut rustc_hash::FxHasher) {
        let now = clamp_ms(now_ms);
        match self {
            Self::None => 0u8.hash(h),
            Self::Swordmancer { cd_until_ms } => {
                (1u8, *cd_until_ms > now).hash(h);
            }
            Self::Qingbo { stacks } => {
                (2u8, stacks.dedup_count(now_ms)).hash(h);
            }
            Self::DeepRampart {
                stacks,
                icd_until_ms,
            } => {
                (3u8, stacks.dedup_count(now_ms), *icd_until_ms > now).hash(h);
            }
            Self::Xiranflow { stacks } => {
                (4u8, stacks.dedup_count(now_ms)).hash(h);
            }
            Self::Aethertech {
                stacks,
                extra_until_ms,
            } => {
                (5u8, stacks.dedup_count(now_ms), *extra_until_ms > now).hash(h);
            }
            Self::MiSecurity { stacks } => {
                (6u8, stacks.dedup_count(now_ms)).hash(h);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gear_local_state_enums_remain_compact() {
        assert!(
            std::mem::size_of::<WeaponLocalState>() <= 72,
            "WeaponLocalState grew to {} bytes",
            std::mem::size_of::<WeaponLocalState>()
        );
        assert!(
            std::mem::size_of::<SuitLocalState>() <= 72,
            "SuitLocalState grew to {} bytes",
            std::mem::size_of::<SuitLocalState>()
        );
    }

    #[test]
    fn weighted_stacks_keeps_all_twenty_same_time_crit_hits_without_truncating() {
        let mut ws = WeightedStacks::default();
        for _ in 0..20 {
            ws.add_weighted_batch(240, 5_240, 0.10, 1);
        }
        let (expected, full_prob) = ws.expected_and_full(240, 5);
        // Binomial(n=20, p=0.10): E[min(S, 5)] = 1.986026..., P(S >= 5) = 0.043174...
        assert!(
            (expected - 1.986_026).abs() < 1e-3,
            "expected ~1.986 capped stacks from 20 hits @ 10% crit, got {expected}"
        );
        assert!(
            (full_prob - 0.043_174).abs() < 1e-4,
            "expected ~4.3174% full-stack prob from 20 hits @ 10% crit, got {full_prob}"
        );
    }
}
