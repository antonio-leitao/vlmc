use super::SplitPlan;
use crate::math::log_gamma;
use crate::trie::CountTrie;

/// Exact BCT MAP recursion in log space using the Jeffreys (Dirichlet-1/2)
/// integrated likelihood and the tree prior controlled by `beta`.
pub(super) fn select(trie: &CountTrie, beta: f64) -> SplitPlan {
    let node_count = trie.len();
    let mut best = vec![0.0; node_count];
    let mut split = vec![false; node_count];
    let log_beta = beta.ln();
    let log_one_minus_beta = (-beta).ln_1p();

    // Exact score and structure for a wholly unobserved branch. Ordinarily the
    // recommended beta stops immediately, but explicit small beta values may
    // make the prior prefer a larger zero-count subtree.
    let mut zero_best = vec![0.0; trie.max_depth() + 1];
    let mut zero_split = vec![false; trie.max_depth() + 1];
    for depth in (0..trie.max_depth()).rev() {
        let stop_score = log_beta;
        let split_score = log_one_minus_beta + trie.alphabet_size() as f64 * zero_best[depth + 1];
        if split_score > stop_score {
            zero_best[depth] = split_score;
            zero_split[depth] = true;
        } else {
            zero_best[depth] = stop_score;
        }
    }

    for raw_node in (0..node_count).rev() {
        let node = raw_node as u32;
        let depth = trie.depth(node);
        let evidence = log_jeffreys_evidence(trie, node);
        if depth == trie.max_depth() {
            best[raw_node] = evidence;
            continue;
        }

        let stop_score = log_beta + evidence;
        let mut observed_children = 0usize;
        let mut split_score = log_one_minus_beta;
        for (_, child) in trie.children(node) {
            observed_children += 1;
            split_score += best[child as usize];
        }
        split_score += (trie.alphabet_size() - observed_children) as f64 * zero_best[depth + 1];

        if split_score > stop_score {
            best[raw_node] = split_score;
            split[raw_node] = true;
        } else {
            best[raw_node] = stop_score;
        }
    }

    SplitPlan {
        observed: split,
        virtual_by_depth: zero_split,
    }
}

pub(crate) fn log_jeffreys_evidence(trie: &CountTrie, node: u32) -> f64 {
    let alphabet = trie.alphabet_size() as f64;
    let total = trie.count(node) as f64;
    let mut evidence = log_gamma(0.5 * alphabet) - log_gamma(total + 0.5 * alphabet);
    let log_gamma_half = log_gamma(0.5);
    for symbol in 0..trie.alphabet_size() {
        evidence += log_gamma(trie.outcome_count(node, symbol) as f64 + 0.5) - log_gamma_half;
    }
    evidence
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jeffreys_evidence_matches_binary_closed_forms() {
        let mixed = CountTrie::from_rows(&[vec![0, 1]], 2, 0).unwrap();
        assert!((log_jeffreys_evidence(&mixed, 0) - 0.125_f64.ln()).abs() < 1e-12);

        let repeated = CountTrie::from_rows(&[vec![0, 0]], 2, 0).unwrap();
        assert!((log_jeffreys_evidence(&repeated, 0) - 0.375_f64.ln()).abs() < 1e-12);
    }

    #[test]
    fn bct_stops_at_root_for_exact_iid_counts() {
        let rows = crate::test_support::iid_binary_rows(100);
        let trie = CountTrie::from_rows(&rows, 2, 2).unwrap();
        let plan = select(&trie, 0.5);
        assert!(!plan.observed[0]);
    }

    #[test]
    fn bottom_up_bct_finds_dependency_hidden_at_depth_two() {
        let rows = crate::test_support::hidden_order_two_rows(40, 20);
        let trie = CountTrie::from_rows(&rows, 2, 2).unwrap();
        let plan = select(&trie, 0.5);

        assert!(plan.observed[0]);
        assert!(plan.observed[trie.find_context(&[0]).unwrap() as usize]);
        assert!(plan.observed[trie.find_context(&[1]).unwrap() as usize]);
    }

    #[test]
    fn supported_beta_stops_an_unobserved_branch() {
        let trie = CountTrie::from_rows(&[], 2, 2).unwrap();
        let plan = select(&trie, 0.5);
        assert_eq!(plan.virtual_by_depth, vec![false, false, false]);
        assert!(!plan.observed[0]);
    }
}
