//! Ex 11, *The Meridian Key*, played: its own tests, and random raids,
//! every one of which must end: up the lift with the Key, or captured.

use inkjot::run::test::run_all;

fn draft() -> String {
    let dir = env!("CARGO_MANIFEST_DIR");
    std::fs::read_to_string(format!("{dir}/examples/drafts/ex11-meridian-key.twee")).unwrap()
}

fn errors(src: &str) -> Vec<String> {
    inkjot::check(src)
        .diags
        .into_iter()
        .filter(|d| d.severity == inkjot::Severity::Error)
        .map(|d| format!("{}:{} {}", d.line, d.col, d.msg))
        .collect()
}

#[test]
fn it_checks_clean() {
    assert_eq!(errors(&draft()), Vec::<String>::new());
}

#[test]
fn ex11s_own_tests_pass() {
    let src = draft();
    let ir = inkjot::build(&src).unwrap_or_else(|r| panic!("{:#?}", r.diags));
    for o in run_all(&src, &ir).unwrap() {
        assert!(
            o.passed(),
            "`{}`: {:#?}\n{}",
            o.name,
            o.failures,
            o.transcript.join("\n")
        );
    }
}

use inkjot::run::{Run, Story};
use proptest::prelude::*;
use std::sync::Arc;

/// One random raid, `seed` deciding the dice and `picks` every command.
/// The finale it reached; an error if it is stuck, or still going after
/// `limit` actions.
fn random_raid(seed: u64, picks: &[u16], limit: usize) -> Result<String, String> {
    let src = draft();
    let ir = inkjot::build(&src).map_err(|r| format!("{:?}", r.diags))?;
    let mut run = Run::new(Arc::new(Story::new(&ir)?), seed);
    run.start(None, None)?;
    let mut state = picks.iter().fold(0x9E37_79B9_7F4A_7C15u64, |h, p| {
        (h ^ u64::from(*p)).wrapping_mul(0x1000_0000_01B3)
    }) | 1;
    let mut next = |m: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state % m.max(1) as u64) as usize
    };
    for _ in 0..limit {
        let tags = run.story().passage_tags(run.here()).to_vec();
        if tags.iter().any(|t| t == "finale") {
            return Ok(run.here().to_string());
        }
        let choices = run.choices()?;
        if choices.is_empty() {
            return Err(format!("nothing to do at `{}`", run.here()));
        }
        let (id, _) = &choices[next(choices.len())];
        run.choose(id)?;
    }
    Err(format!(
        "no ending after {limit} actions, at `{}`",
        run.here()
    ))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    /// Whatever the lead commands, every raid ends.
    #[test]
    fn every_raid_ends(seed in 1u64..10_000, picks in prop::collection::vec(any::<u16>(), 50..200)) {
        match random_raid(seed, &picks, 3_000) {
            Ok(end) => prop_assert!(end == "extraction" || end == "captured", "{}", end),
            Err(e) => prop_assert!(false, "{}", e),
        }
    }
}
