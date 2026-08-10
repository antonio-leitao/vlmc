mod bct;
mod bic;
mod peres_shield;

#[cfg(test)]
mod reference_tests;

use crate::config::{FitConfig, SelectionMethod};
use crate::trie::{CountTrie, NodeId};

pub(crate) struct TreeMask {
    pub(crate) active: Vec<bool>,
    pub(crate) terminal: Vec<bool>,
}

pub(super) struct SplitPlan {
    observed: Vec<bool>,
    /// Optimal split decision for an unobserved node at each depth.
    virtual_by_depth: Vec<bool>,
}

pub(crate) fn select(trie: &mut CountTrie, config: &FitConfig) -> Result<TreeMask, String> {
    if config.method == SelectionMethod::PeresShields {
        return Ok(peres_shield::select(trie));
    }

    let plan = match config.method {
        SelectionMethod::Bic => bic::select(trie, config.bic_penalty),
        SelectionMethod::Bct => bct::select(trie, config.beta),
        SelectionMethod::PeresShields => unreachable!(),
    };
    materialize_complete_tree(trie, &plan)
}

pub(crate) fn candidate_depth(config: &FitConfig, sample_size: u64) -> usize {
    match config.method {
        SelectionMethod::PeresShields => {
            peres_shield::extension_depth_limit(sample_size, config.max_depth)
        }
        SelectionMethod::Bct | SelectionMethod::Bic => config.max_depth,
    }
}

fn materialize_complete_tree(trie: &mut CountTrie, plan: &SplitPlan) -> Result<TreeMask, String> {
    let mut active = vec![false; trie.len()];
    let mut terminal = vec![false; trie.len()];
    let mut stack: Vec<NodeId> = vec![0];

    while let Some(node) = stack.pop() {
        if active.len() < trie.len() {
            active.resize(trie.len(), false);
            terminal.resize(trie.len(), false);
        }
        active[node as usize] = true;

        let should_split = plan
            .observed
            .get(node as usize)
            .copied()
            .unwrap_or_else(|| plan.virtual_by_depth[trie.depth(node)]);
        if should_split {
            for symbol in 0..trie.alphabet_size() {
                let child = trie.ensure_child(node, symbol)?;
                if active.len() < trie.len() {
                    active.resize(trie.len(), false);
                    terminal.resize(trie.len(), false);
                }
                stack.push(child);
            }
        } else {
            terminal[node as usize] = true;
        }
    }

    Ok(TreeMask { active, terminal })
}
