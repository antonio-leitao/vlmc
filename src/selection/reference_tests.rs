use super::{bct, bic};
use crate::trie::{CountTrie, NodeId};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct DepthTwoShape {
    root_split: bool,
    child_split: [bool; 2],
}

fn all_binary_depth_two_shapes() -> [DepthTwoShape; 5] {
    [
        DepthTwoShape {
            root_split: false,
            child_split: [false, false],
        },
        DepthTwoShape {
            root_split: true,
            child_split: [false, false],
        },
        DepthTwoShape {
            root_split: true,
            child_split: [true, false],
        },
        DepthTwoShape {
            root_split: true,
            child_split: [false, true],
        },
        DepthTwoShape {
            root_split: true,
            child_split: [true, true],
        },
    ]
}

fn asymmetric_rows(repetitions: usize) -> Vec<Vec<usize>> {
    let mut rows = Vec::new();
    for _ in 0..repetitions {
        // When the most recent symbol is zero, the older symbol determines the
        // outcome. When it is one, the outcome is exactly balanced.
        for older in 0..2 {
            rows.push(vec![older, 0, older]);
            rows.push(vec![older, 0, older]);
            rows.push(vec![older, 1, 0]);
            rows.push(vec![older, 1, 1]);
        }
    }
    rows
}

fn leaves(trie: &CountTrie, shape: DepthTwoShape) -> Vec<NodeId> {
    if !shape.root_split {
        return vec![0];
    }

    let mut leaves = Vec::new();
    for recent in 0..2 {
        if shape.child_split[recent] {
            for older in 0..2 {
                leaves.push(trie.find_context(&[older, recent]).unwrap());
            }
        } else {
            leaves.push(trie.find_context(&[recent]).unwrap());
        }
    }
    leaves
}

fn explicit_bic_score(trie: &CountTrie, shape: DepthTwoShape, multiplier: f64) -> f64 {
    let leaves = leaves(trie, shape);
    let leaf_penalty =
        multiplier * 0.5 * (trie.alphabet_size() - 1) as f64 * (trie.sample_size() as f64).ln();
    leaves
        .iter()
        .map(|&node| bic::log_maximum_likelihood(trie, node))
        .sum::<f64>()
        - leaves.len() as f64 * leaf_penalty
}

fn explicit_bct_score(trie: &CountTrie, shape: DepthTwoShape, beta: f64) -> f64 {
    if !shape.root_split {
        return beta.ln() + bct::log_jeffreys_evidence(trie, 0);
    }

    let mut score = (-beta).ln_1p();
    for recent in 0..2 {
        if shape.child_split[recent] {
            score += (-beta).ln_1p();
            for older in 0..2 {
                let node = trie.find_context(&[older, recent]).unwrap();
                score += bct::log_jeffreys_evidence(trie, node);
            }
        } else {
            let node = trie.find_context(&[recent]).unwrap();
            score += beta.ln() + bct::log_jeffreys_evidence(trie, node);
        }
    }
    score
}

fn shape_from_bic_plan(trie: &CountTrie, multiplier: f64) -> DepthTwoShape {
    let plan = bic::select(trie, multiplier);
    DepthTwoShape {
        root_split: plan.observed[0],
        child_split: [
            plan.observed[trie.find_context(&[0]).unwrap() as usize],
            plan.observed[trie.find_context(&[1]).unwrap() as usize],
        ],
    }
}

fn shape_from_bct_plan(trie: &CountTrie, beta: f64) -> DepthTwoShape {
    let plan = bct::select(trie, beta);
    DepthTwoShape {
        root_split: plan.observed[0],
        child_split: [
            plan.observed[trie.find_context(&[0]).unwrap() as usize],
            plan.observed[trie.find_context(&[1]).unwrap() as usize],
        ],
    }
}

#[test]
fn bic_dynamic_program_matches_explicit_enumeration_of_every_tree() {
    let trie = CountTrie::from_rows(&asymmetric_rows(100), 2, 2).unwrap();
    let expected = all_binary_depth_two_shapes()
        .into_iter()
        .max_by(|left, right| {
            explicit_bic_score(&trie, *left, 1.0).total_cmp(&explicit_bic_score(&trie, *right, 1.0))
        })
        .unwrap();
    assert_eq!(shape_from_bic_plan(&trie, 1.0), expected);
    assert_eq!(expected.child_split, [true, false]);
}

#[test]
fn bct_dynamic_program_matches_explicit_enumeration_of_every_tree() {
    let trie = CountTrie::from_rows(&asymmetric_rows(100), 2, 2).unwrap();
    for beta in [0.5, 0.75, 0.9] {
        let expected = all_binary_depth_two_shapes()
            .into_iter()
            .max_by(|left, right| {
                explicit_bct_score(&trie, *left, beta)
                    .total_cmp(&explicit_bct_score(&trie, *right, beta))
            })
            .unwrap();
        assert_eq!(shape_from_bct_plan(&trie, beta), expected);
    }
}
