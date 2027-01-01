use divan::{Bencher, black_box};
use endfield_combat_solver as combat;

#[path = "../tests/combat_invariants/archetypes.rs"]
pub mod archetypes;
use archetypes::{ARCHETYPE_IDS, query};

#[global_allocator]
static ALLOC: divan::AllocProfiler = divan::AllocProfiler::system();

fn main() {
    divan::main();
}

#[divan::bench(args = ARCHETYPE_IDS)]
fn solve_archetypes(bencher: Bencher, id: &str) {
    let q = query(id);
    bencher.bench_local(|| {
        let resp = combat::solve_query(black_box(&q));
        assert!(resp.ok, "{id}: {:?}", resp.error);
        resp
    });
}
