use super::TreeMask;
use crate::trie::{CountTrie, NodeId};

/// The Dalevi-Dubhashi extension of the Peres-Shields maximal-fluctuation
/// estimator to prediction suffix trees.
///
/// A branch is retained when some observed extension `v` has
///
/// max_a |N(va) - N(wa) N(v)/N(w)| >= n^(3/4)
///
/// relative to its suffix `w`. All eligible descendants are inspected, even if
/// an intermediate edge itself has a small fluctuation.
pub(super) fn select(trie: &CountTrie) -> TreeMask {
    let node_count = trie.len();
    let depth_limit = extension_depth_limit(trie.sample_size(), trie.max_depth());
    let threshold = (trie.sample_size() as f64).powf(0.75);
    let mut required_edge = vec![false; node_count];

    // For every eligible extension, walk through all of its suffixes. `branch`
    // is the first child on the path from `suffix` toward `extension`.
    for raw_extension in 1..node_count {
        let extension = raw_extension as NodeId;
        if trie.depth(extension) > depth_limit {
            continue;
        }

        let mut branch = extension;
        let mut suffix = trie.parent(extension);
        while let Some(node) = suffix {
            if fluctuation(trie, extension, node) >= threshold {
                required_edge[branch as usize] = true;
            }
            branch = node;
            suffix = trie.parent(node);
        }
    }

    // The PS prediction suffix tree is allowed to be sparse: an internal node
    // remains a fallback context for branches that were not retained.
    let mut active = vec![false; node_count];
    let mut terminal = vec![false; node_count];
    let mut stack: Vec<NodeId> = vec![0];
    while let Some(node) = stack.pop() {
        active[node as usize] = true;
        let mut retained_children = 0usize;
        for (_, child) in trie.children(node) {
            if required_edge[child as usize] {
                retained_children += 1;
                stack.push(child);
            }
        }
        // A sparse PST node supplies the fallback distribution whenever one or
        // more alphabet branches are absent. A leaf is therefore terminal too.
        terminal[node as usize] = retained_children < trie.alphabet_size();
    }

    TreeMask { active, terminal }
}

pub(crate) fn extension_depth_limit(sample_size: u64, configured_depth: usize) -> usize {
    if sample_size <= 2 {
        return 0;
    }
    let log_log = (sample_size as f64).ln().ln();
    if !log_log.is_finite() || log_log <= 0.0 {
        0
    } else {
        configured_depth.min(log_log.floor() as usize)
    }
}

pub(crate) fn fluctuation(trie: &CountTrie, extension: NodeId, suffix: NodeId) -> f64 {
    let extension_count = trie.count(extension) as f64;
    let suffix_count = trie.count(suffix) as f64;
    if suffix_count == 0.0 {
        return 0.0;
    }

    let mut maximum = 0.0_f64;
    for symbol in 0..trie.alphabet_size() {
        let observed = trie.outcome_count(extension, symbol) as f64;
        let expected = trie.outcome_count(suffix, symbol) as f64 * extension_count / suffix_count;
        maximum = maximum.max((observed - expected).abs());
    }
    maximum
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uses_natural_log_log_as_an_absolute_depth_limit() {
        assert_eq!(extension_depth_limit(100, 10), 1);
        assert_eq!(extension_depth_limit(10_000, 10), 2);
        assert_eq!(extension_depth_limit(10_000, 1), 1);
    }

    #[test]
    fn fluctuation_matches_the_paper_formula() {
        let mut rows = vec![vec![0, 0]; 10];
        rows.extend(vec![vec![1, 1]; 10]);
        let trie = CountTrie::from_rows(&rows, 2, 1).unwrap();
        let extension = trie.find_context(&[0]).unwrap();
        // N(0,0)=10; root predicts 10 * N(0)/N(root)=10*10/20=5.
        assert_eq!(fluctuation(&trie, extension, 0), 5.0);
    }

    #[test]
    fn peres_shields_stops_at_root_for_exact_iid_counts() {
        let rows = crate::test_support::iid_binary_rows(2_000);
        let trie = CountTrie::from_rows(&rows, 2, 2).unwrap();
        let tree = select(&trie);
        assert!(tree.active[0]);
        assert!(tree.terminal[0]);
        assert_eq!(tree.active.iter().filter(|&&value| value).count(), 1);
    }

    #[test]
    fn searches_through_quiet_intermediate_nodes_for_order_two_signal() {
        let rows = crate::test_support::hidden_order_two_rows(100, 200);
        let trie = CountTrie::from_rows(&rows, 2, 2).unwrap();
        let tree = select(&trie);

        assert!(!tree.terminal[0]);
        for context in [vec![0], vec![1]] {
            let node = trie.find_context(&context).unwrap();
            assert!(tree.active[node as usize]);
            assert!(!tree.terminal[node as usize]);
        }
        for context in [vec![0, 0], vec![0, 1], vec![1, 0], vec![1, 1]] {
            let node = trie.find_context(&context).unwrap();
            assert!(tree.active[node as usize]);
            assert!(tree.terminal[node as usize]);
        }
    }
}
