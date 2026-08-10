const NONE: u32 = u32::MAX;

pub(crate) type NodeId = u32;

#[derive(Clone, Copy, Debug)]
struct TrieNode {
    count: u64,
    parent: NodeId,
    first_child: u32,
    first_outcome: u32,
    symbol: u32,
    depth: u16,
}

#[derive(Clone, Copy, Debug)]
struct ChildEdge {
    symbol: u32,
    child: NodeId,
    next: u32,
}

#[derive(Clone, Copy, Debug)]
struct OutcomeCount {
    count: u64,
    symbol: u32,
    next: u32,
}

/// Sparse suffix trie containing only histories observed in the common
/// conditional sample. Histories are traversed newest symbol first.
#[derive(Debug)]
pub(crate) struct CountTrie {
    nodes: Vec<TrieNode>,
    children: Vec<ChildEdge>,
    outcomes: Vec<OutcomeCount>,
    alphabet_size: usize,
    max_depth: usize,
    sample_size: u64,
}

impl CountTrie {
    #[cfg(test)]
    pub(crate) fn from_rows(
        rows: &[Vec<usize>],
        alphabet_size: usize,
        max_depth: usize,
    ) -> Result<Self, String> {
        Self::from_rows_with_storage(rows, alphabet_size, max_depth, max_depth)
    }

    pub(crate) fn from_rows_with_storage(
        rows: &[Vec<usize>],
        alphabet_size: usize,
        conditioning_depth: usize,
        storage_depth: usize,
    ) -> Result<Self, String> {
        if storage_depth > conditioning_depth {
            return Err("storage depth cannot exceed conditioning depth".to_owned());
        }
        let mut trie = Self {
            nodes: vec![TrieNode {
                count: 0,
                parent: NONE,
                first_child: NONE,
                first_outcome: NONE,
                symbol: NONE,
                depth: 0,
            }],
            children: Vec::new(),
            outcomes: Vec::new(),
            alphabet_size,
            max_depth: storage_depth,
            sample_size: 0,
        };

        for (row_index, row) in rows.iter().enumerate() {
            for (column_index, &symbol) in row.iter().enumerate() {
                if symbol >= alphabet_size {
                    return Err(format!(
                        "symbol {symbol} at data[{row_index}][{column_index}] is outside 0..{alphabet_size}"
                    ));
                }
            }

            // The first D symbols are a conditioned initial history. This makes
            // every node use exactly the same outcomes and keeps rows independent.
            for outcome_index in conditioning_depth..row.len() {
                let outcome = row[outcome_index] as u32;
                trie.increment_outcome(0, outcome);
                trie.sample_size += 1;

                let mut node = 0;
                for history_index in (outcome_index - storage_depth..outcome_index).rev() {
                    node = trie.get_or_create_child(node, row[history_index] as u32)?;
                    trie.increment_outcome(node, outcome);
                }
            }
        }

        Ok(trie)
    }

    pub(crate) fn alphabet_size(&self) -> usize {
        self.alphabet_size
    }

    pub(crate) fn max_depth(&self) -> usize {
        self.max_depth
    }

    pub(crate) fn sample_size(&self) -> u64 {
        self.sample_size
    }

    pub(crate) fn len(&self) -> usize {
        self.nodes.len()
    }

    pub(crate) fn depth(&self, node: NodeId) -> usize {
        self.nodes[node as usize].depth as usize
    }

    pub(crate) fn parent(&self, node: NodeId) -> Option<NodeId> {
        let parent = self.nodes[node as usize].parent;
        (parent != NONE).then_some(parent)
    }

    pub(crate) fn count(&self, node: NodeId) -> u64 {
        self.nodes[node as usize].count
    }

    pub(crate) fn outcome_count(&self, node: NodeId, symbol: usize) -> u64 {
        let mut edge = self.nodes[node as usize].first_outcome;
        while edge != NONE {
            let count = self.outcomes[edge as usize];
            if count.symbol as usize == symbol {
                return count.count;
            }
            edge = count.next;
        }
        0
    }

    pub(crate) fn dense_counts(&self, node: NodeId) -> Vec<u64> {
        let mut counts = vec![0; self.alphabet_size];
        let mut edge = self.nodes[node as usize].first_outcome;
        while edge != NONE {
            let count = self.outcomes[edge as usize];
            counts[count.symbol as usize] = count.count;
            edge = count.next;
        }
        counts
    }

    pub(crate) fn find_child(&self, parent: NodeId, symbol: usize) -> Option<NodeId> {
        let mut edge = self.nodes[parent as usize].first_child;
        while edge != NONE {
            let child = self.children[edge as usize];
            if child.symbol as usize == symbol {
                return Some(child.child);
            }
            edge = child.next;
        }
        None
    }

    pub(crate) fn children(&self, node: NodeId) -> ChildIter<'_> {
        ChildIter {
            trie: self,
            edge: self.nodes[node as usize].first_child,
        }
    }

    pub(crate) fn find_context(&self, context: &[usize]) -> Option<NodeId> {
        if context.len() > self.max_depth {
            return None;
        }
        let mut node = 0;
        for &symbol in context.iter().rev() {
            node = self.find_child(node, symbol)?;
        }
        Some(node)
    }

    pub(crate) fn context(&self, mut node: NodeId) -> Vec<usize> {
        let mut context = Vec::with_capacity(self.depth(node));
        while node != 0 {
            let current = self.nodes[node as usize];
            context.push(current.symbol as usize);
            node = current.parent;
        }
        context
    }

    pub(crate) fn deepest_selected_suffix(
        &self,
        history: &[usize],
        active: &[bool],
        terminal: &[bool],
    ) -> NodeId {
        let mut node = 0;
        let mut deepest_terminal = terminal.first().copied().unwrap_or(false).then_some(0);

        for &symbol in history.iter().rev().take(self.max_depth) {
            let Some(child) = self.find_child(node, symbol) else {
                break;
            };
            if !active.get(child as usize).copied().unwrap_or(false) {
                break;
            }
            node = child;
            if terminal.get(node as usize).copied().unwrap_or(false) {
                deepest_terminal = Some(node);
            }
        }
        deepest_terminal.unwrap_or(node)
    }

    pub(crate) fn ensure_child(&mut self, parent: NodeId, symbol: usize) -> Result<NodeId, String> {
        self.get_or_create_child(parent, symbol as u32)
    }

    /// Drop candidate branches that are not part of the selected model and
    /// remap the arena to dense node identifiers.
    pub(crate) fn compact(self, active: &[bool], terminal: &[bool]) -> (Self, Vec<bool>) {
        let mut remap = vec![NONE; self.nodes.len()];
        let selected_count = active.iter().filter(|&&value| value).count();
        let mut nodes = Vec::with_capacity(selected_count);

        for (old_id, old_node) in self.nodes.iter().copied().enumerate() {
            if !active.get(old_id).copied().unwrap_or(false) {
                continue;
            }
            let new_id = nodes.len() as NodeId;
            remap[old_id] = new_id;
            nodes.push(TrieNode {
                count: old_node.count,
                parent: if old_id == 0 {
                    NONE
                } else {
                    remap[old_node.parent as usize]
                },
                first_child: NONE,
                first_outcome: NONE,
                symbol: old_node.symbol,
                depth: old_node.depth,
            });
        }

        let mut children = Vec::new();
        let mut outcomes = Vec::new();
        let mut compact_terminal = vec![false; nodes.len()];
        for old_id in 0..self.nodes.len() {
            let new_id = remap[old_id];
            if new_id == NONE {
                continue;
            }
            compact_terminal[new_id as usize] = terminal.get(old_id).copied().unwrap_or(false);

            let mut child_edge = self.nodes[old_id].first_child;
            while child_edge != NONE {
                let old_edge = self.children[child_edge as usize];
                let new_child = remap[old_edge.child as usize];
                if new_child != NONE {
                    let new_edge = children.len() as u32;
                    children.push(ChildEdge {
                        symbol: old_edge.symbol,
                        child: new_child,
                        next: nodes[new_id as usize].first_child,
                    });
                    nodes[new_id as usize].first_child = new_edge;
                }
                child_edge = old_edge.next;
            }

            let mut outcome_edge = self.nodes[old_id].first_outcome;
            while outcome_edge != NONE {
                let old_count = self.outcomes[outcome_edge as usize];
                let new_edge = outcomes.len() as u32;
                outcomes.push(OutcomeCount {
                    count: old_count.count,
                    symbol: old_count.symbol,
                    next: nodes[new_id as usize].first_outcome,
                });
                nodes[new_id as usize].first_outcome = new_edge;
                outcome_edge = old_count.next;
            }
        }

        (
            Self {
                nodes,
                children,
                outcomes,
                alphabet_size: self.alphabet_size,
                max_depth: self.max_depth,
                sample_size: self.sample_size,
            },
            compact_terminal,
        )
    }

    fn get_or_create_child(&mut self, parent: NodeId, symbol: u32) -> Result<NodeId, String> {
        if let Some(child) = self.find_child(parent, symbol as usize) {
            return Ok(child);
        }
        if self.nodes.len() >= NONE as usize {
            return Err("count trie exceeded the u32 node limit".to_owned());
        }

        let child = self.nodes.len() as NodeId;
        let depth = self.nodes[parent as usize]
            .depth
            .checked_add(1)
            .ok_or_else(|| "count trie depth overflow".to_owned())?;
        self.nodes.push(TrieNode {
            count: 0,
            parent,
            first_child: NONE,
            first_outcome: NONE,
            symbol,
            depth,
        });

        let next = self.nodes[parent as usize].first_child;
        let edge = self.children.len() as u32;
        self.children.push(ChildEdge {
            symbol,
            child,
            next,
        });
        self.nodes[parent as usize].first_child = edge;
        Ok(child)
    }

    fn increment_outcome(&mut self, node: NodeId, symbol: u32) {
        self.nodes[node as usize].count += 1;
        let mut edge = self.nodes[node as usize].first_outcome;
        while edge != NONE {
            let count = &mut self.outcomes[edge as usize];
            if count.symbol == symbol {
                count.count += 1;
                return;
            }
            edge = count.next;
        }

        let next = self.nodes[node as usize].first_outcome;
        let new_edge = self.outcomes.len() as u32;
        self.outcomes.push(OutcomeCount {
            count: 1,
            symbol,
            next,
        });
        self.nodes[node as usize].first_outcome = new_edge;
    }
}

pub(crate) struct ChildIter<'a> {
    trie: &'a CountTrie,
    edge: u32,
}

impl Iterator for ChildIter<'_> {
    type Item = (usize, NodeId);

    fn next(&mut self) -> Option<Self::Item> {
        if self.edge == NONE {
            return None;
        }
        let edge = self.trie.children[self.edge as usize];
        self.edge = edge.next;
        Some((edge.symbol as usize, edge.child))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_only_outcomes_after_each_rows_conditioning_prefix() {
        let trie = CountTrie::from_rows(&[vec![0, 1, 1], vec![1, 0, 0]], 2, 2).unwrap();
        assert_eq!(trie.sample_size(), 2);
        assert_eq!(trie.dense_counts(0), vec![1, 1]);

        let first = trie.find_context(&[0, 1]).unwrap();
        let second = trie.find_context(&[1, 0]).unwrap();
        assert_eq!(trie.dense_counts(first), vec![0, 1]);
        assert_eq!(trie.dense_counts(second), vec![1, 0]);
        assert!(trie.find_context(&[1, 1]).is_none());
    }

    #[test]
    fn stores_at_most_one_path_per_observed_history() {
        let rows = crate::test_support::hidden_order_two_rows(10, 2);
        let trie = CountTrie::from_rows(&rows, 2, 2).unwrap();
        assert_eq!(trie.len(), 7); // root + 2 depth-one + 4 depth-two nodes
        assert_eq!(trie.count(trie.find_context(&[0, 1]).unwrap()), 16);
    }

    #[test]
    fn rejects_symbols_outside_the_declared_alphabet() {
        let error = CountTrie::from_rows(&[vec![0, 2, 1]], 2, 1).unwrap_err();
        assert!(error.contains("data[0][1]"));
    }

    #[test]
    fn can_condition_deeper_than_the_candidate_tree_is_stored() {
        let trie = CountTrie::from_rows_with_storage(&[vec![0, 1, 0, 1]], 2, 3, 1).unwrap();
        assert_eq!(trie.sample_size(), 1);
        assert_eq!(trie.max_depth(), 1);
        assert_eq!(trie.dense_counts(0), vec![0, 1]);
        assert_eq!(
            trie.dense_counts(trie.find_context(&[0]).unwrap()),
            vec![0, 1]
        );
        assert!(trie.find_context(&[1, 0]).is_none());
    }

    #[test]
    fn compaction_keeps_only_selected_nodes_and_preserves_counts() {
        let trie = CountTrie::from_rows(&crate::test_support::iid_binary_rows(10), 2, 2).unwrap();
        let active = vec![true, false, false, false, false, false, false];
        let terminal = vec![true, false, false, false, false, false, false];
        let expected_root_counts = trie.dense_counts(0);
        let (compact, compact_terminal) = trie.compact(&active, &terminal);

        assert_eq!(compact.len(), 1);
        assert_eq!(compact.dense_counts(0), expected_root_counts);
        assert_eq!(compact_terminal, vec![true]);
    }
}
