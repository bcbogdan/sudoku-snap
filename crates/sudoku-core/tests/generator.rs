use proptest::{prelude::*, test_runner::RngSeed};
use sudoku_core::{
    board::Board,
    difficulty::{Difficulty, rate},
    generator::generate,
    puzzle::DraftPuzzle,
    solver::solve,
    technique::Technique,
};

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 20,
        rng_seed: RngSeed::Fixed(20261227),
        failure_persistence: None,
        ..ProptestConfig::default()
    })]

    #[test]
    fn every_seed_gives_a_unique_puzzle_of_the_requested_level(
        seed: u64,
        level in proptest::sample::select(Difficulty::ALL.to_vec()),
    ) {
        let puzzle = generate(level, seed).unwrap();
        prop_assert!(puzzle.clues.conflict_free());
        prop_assert!(puzzle.solution.complete());
        let solved = solve(&puzzle.clues).unwrap();
        prop_assert_eq!(solved.count, 1);
        prop_assert_eq!(solved.solution.as_ref(), Some(&puzzle.solution));
        let rating = rate(&puzzle.clues).unwrap();
        prop_assert_eq!(rating.difficulty(), level);
        prop_assert_eq!(&rating.solution, &puzzle.solution);
        prop_assert_eq!(&generate(level, seed).unwrap(), &puzzle);
        prop_assert_ne!(&generate(level, seed ^ 1).unwrap().clues, &puzzle.clues);
        let draft = DraftPuzzle::new("generated".into(), "Generated", puzzle.clues, 0).unwrap();
        prop_assert!(draft.finalize(0).is_ok());
    }
}

/// `tests/generator.test.ts` checks the Wasm build against the same file.
#[test]
fn fixed_seeds_give_the_recorded_puzzles() {
    let fixtures: serde_json::Value =
        serde_json::from_str(include_str!("../../../benchmarks/fixtures/generator.json")).unwrap();
    let fixtures = fixtures.as_array().unwrap();
    assert_eq!(fixtures.len(), Difficulty::ALL.len());
    for (fixture, level) in fixtures.iter().zip(Difficulty::ALL) {
        let seed = fixture["seed"].as_str().unwrap().parse().unwrap();
        assert_eq!(fixture["difficulty"], format!("{level:?}").to_lowercase());
        assert_eq!(
            fixture["clues"],
            generate(level, seed).unwrap().clues.digits()
        );
    }
}

#[test]
fn boards_without_a_logical_solution_have_no_rating() {
    let conflicting = format!("11{}", "0".repeat(79));
    // Has one solution, but is known for resisting every technique here.
    let too_hard =
        "800000000003600000070090200050007000000045700000100030001000068008500010090000400";
    for digits in [&"0".repeat(81), &conflicting, too_hard] {
        assert_eq!(rate(&Board::parse(digits).unwrap()), None);
    }
}

#[test]
fn a_finished_or_nearly_finished_board_is_easy() {
    let solution = generate(Difficulty::Easy, 1).unwrap().solution;
    let rating = rate(&solution).unwrap();
    assert_eq!(rating.hardest, Technique::HiddenSingle);
    assert_eq!(rating.difficulty(), Difficulty::Easy);
}
