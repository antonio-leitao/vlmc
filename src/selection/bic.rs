use super::SplitPlan;
use crate::trie::CountTrie;

/// Exact bottom-up maximization of the BIC/MDL context-tree score.
///
/// score(T) = log ML(T) - penalty * |T| * (m-1)/2 * log(n)
///
/// `split[node]` says that the final proper tree expands that node into all
/// alphabet children. Unobserved children are scored as zero-count leaves and
/// are only materialized if the selected tree actually needs them.
pub(super) fn select(trie: &CountTrie, penalty_multiplier: f64) -> SplitPlan {
    let node_count = trie.len();
    let mut best = vec![0.0; node_count];
    let mut split = vec![false; node_count];
    let n = trie.sample_size().max(1) as f64;
    let leaf_penalty =
        penalty_multiplier * 0.5 * (trie.alphabet_size().saturating_sub(1) as f64) * n.ln();

    // Parents are always allocated before children, so reverse arena order is
    // a valid bottom-up traversal without an auxiliary queue.
    for raw_node in (0..node_count).rev() {
        let node = raw_node as u32;
        let stop_score = log_maximum_likelihood(trie, node) - leaf_penalty;
        best[raw_node] = stop_score;

        if trie.depth(node) == trie.max_depth() {
            continue;
        }

        let mut observed_children = 0usize;
        let mut split_score = 0.0;
        for (_, child) in trie.children(node) {
            observed_children += 1;
            split_score += best[child as usize];
        }
        if observed_children == 0 {
            continue;
        }

        // A proper context tree has all m children. Missing children have
        // likelihood one (log likelihood zero) but still count as leaves.
        split_score -= (trie.alphabet_size() - observed_children) as f64 * leaf_penalty;
        if split_score > stop_score {
            best[raw_node] = split_score;
            split[raw_node] = true;
        }
    }

    SplitPlan {
        observed: split,
        // With a positive leaf penalty, splitting a zero-count leaf only
        // multiplies that penalty and can never improve the score.
        virtual_by_depth: vec![false; trie.max_depth() + 1],
    }
}

pub(crate) fn log_maximum_likelihood(trie: &CountTrie, node: u32) -> f64 {
    let total = trie.count(node);
    if total == 0 {
        return 0.0;
    }
    let total = total as f64;
    let mut log_likelihood = 0.0;
    for symbol in 0..trie.alphabet_size() {
        let count = trie.outcome_count(node, symbol);
        if count > 0 {
            let count = count as f64;
            log_likelihood += count * (count / total).ln();
        }
    }
    log_likelihood
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bic_stops_at_root_for_exact_iid_counts() {
        let rows = crate::test_support::iid_binary_rows(100);
        let trie = CountTrie::from_rows(&rows, 2, 2).unwrap();
        let plan = select(&trie, 1.0);
        assert!(!plan.observed[0]);
    }

    #[test]
    fn bottom_up_bic_finds_dependency_hidden_at_depth_two() {
        let rows = crate::test_support::hidden_order_two_rows(40, 20);
        let trie = CountTrie::from_rows(&rows, 2, 2).unwrap();
        let plan = select(&trie, 1.0);

        assert!(plan.observed[0]);
        assert!(plan.observed[trie.find_context(&[0]).unwrap() as usize]);
        assert!(plan.observed[trie.find_context(&[1]).unwrap() as usize]);
        for context in [vec![0, 0], vec![0, 1], vec![1, 0], vec![1, 1]] {
            assert!(!plan.observed[trie.find_context(&context).unwrap() as usize]);
        }
    }

    #[test]
    fn maximum_likelihood_uses_transition_counts() {
        let trie = CountTrie::from_rows(&[vec![0, 0, 0], vec![1, 1, 1]], 2, 2).unwrap();
        assert!((log_maximum_likelihood(&trie, 0) + 2.0 * 2.0_f64.ln()).abs() < 1e-12);
        let deterministic = trie.find_context(&[0, 0]).unwrap();
        assert_eq!(log_maximum_likelihood(&trie, deterministic), 0.0);
    }
}
