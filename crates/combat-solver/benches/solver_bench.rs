use divan::{Bencher, black_box};
use endfield_combat_solver::{
    self as combat,
    api::{InstructionActionKind, TierKey},
    bench_support::{BenchSquad, BenchStepper},
};

#[path = "../tests/combat_invariants/archetypes.rs"]
pub mod archetypes;
use archetypes::{ARCHETYPE_IDS, request};

#[global_allocator]
static ALLOC: divan::AllocProfiler = divan::AllocProfiler::system();

fn main() {
    divan::main();
}

#[divan::bench(args = ARCHETYPE_IDS)]
fn solve_archetypes(bencher: Bencher, id: &str) {
    let req = request(id);
    bencher.bench_local(|| {
        let resp = combat::solve(black_box(&req));
        assert!(resp.ok, "{id}: {:?}", resp.error);
        resp
    });
}

const CLONE_CASES: [&str; 4] = [
    "si_damage_pool",
    "laevatain_enhanced_basic",
    "mifu_skill_chain",
    "arcane_p2_ult",
];

fn with_stepper(id: &str, bench: impl FnOnce(BenchStepper<'_>)) {
    let req = request(id);
    let resp = combat::solve(&req);
    assert!(resp.ok, "{id}: {:?}", resp.error);
    let tier = resp
        .tiers
        .iter()
        .find(|t| t.tier == TierKey::Standard)
        .unwrap();
    assert!(tier.feasible);
    let squad = BenchSquad::new(&req, tier);
    // Stop during the burst, after the last ultimate spend but before draining events.
    let last_ult = tier
        .program
        .iter()
        .rposition(|i| i.action == InstructionActionKind::Ultimate)
        .unwrap();
    let stepper = squad.stepper_after_steps(&tier.program, last_ult + 1);
    assert!(stepper.combat_ms() > 0 && stepper.total_damage() > 0.0);
    bench(stepper);
}

#[divan::bench(args = CLONE_CASES)]
fn sim_stepper_clone(bencher: Bencher, id: &str) {
    with_stepper(id, |src| {
        // Returning the clone lets Divan drop it after the timed sample.
        bencher.bench_local(|| src.clone());
    });
}

#[divan::bench(args = CLONE_CASES)]
fn sim_stepper_clone_from(bencher: Bencher, id: &str) {
    with_stepper(id, |src| {
        let mut dst = src.clone();
        bencher.bench_local(|| {
            dst.clone_from(&src);
            black_box(&dst);
        });
    });
}
