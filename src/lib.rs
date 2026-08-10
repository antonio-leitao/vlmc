mod config;
mod math;
mod selection;
mod trie;

#[cfg(test)]
mod test_support;

use config::FitConfig;
use pyo3::exceptions::{PyKeyError, PyRuntimeError, PyValueError};
use pyo3::prelude::*;
use selection::TreeMask;
use trie::{CountTrie, NodeId};

#[pymodule]
fn vlmc(_py: Python, module: &PyModule) -> PyResult<()> {
    module.add_class::<VLMCObject>()?;
    module.add("__version__", env!("CARGO_PKG_VERSION"))?;
    Ok(())
}

/// Variable-length Markov-chain estimator with interchangeable tree selectors.
#[pyclass(name = "VLMC")]
pub struct VLMCObject {
    config: FitConfig,
    trie: Option<CountTrie>,
    tree: Option<TreeMask>,
}

#[pymethods]
impl VLMCObject {
    /// Create an unfitted estimator.
    ///
    /// `method` is one of `"bct"` (default), `"bic"`, or `"peres_shield"`.
    /// With `boundary="condition"`, every independent row contributes outcomes
    /// only after its first `max_depth` conditioning symbols.
    #[new]
    #[pyo3(signature = (
        alphabet_size,
        max_depth=10,
        method="bct",
        beta=None,
        penalty=None,
        boundary="condition"
    ))]
    fn new(
        alphabet_size: usize,
        max_depth: usize,
        method: &str,
        beta: Option<f64>,
        penalty: Option<f64>,
        boundary: &str,
    ) -> PyResult<Self> {
        let config = FitConfig::new(alphabet_size, max_depth, method, beta, penalty, boundary)
            .map_err(PyValueError::new_err)?;
        Ok(Self {
            config,
            trie: None,
            tree: None,
        })
    }

    /// Fit a fresh model. Rows are independent sequences and are never joined.
    fn fit(&mut self, data: Vec<Vec<usize>>) -> PyResult<()> {
        let sample_size = data.iter().fold(0_u64, |total, row| {
            total.saturating_add(row.len().saturating_sub(self.config.max_depth) as u64)
        });
        let candidate_depth = selection::candidate_depth(&self.config, sample_size);
        let mut trie = CountTrie::from_rows_with_storage(
            &data,
            self.config.alphabet_size,
            self.config.max_depth,
            candidate_depth,
        )
        .map_err(PyValueError::new_err)?;
        let selected = selection::select(&mut trie, &self.config).map_err(PyValueError::new_err)?;
        let (trie, terminal) = trie.compact(&selected.active, &selected.terminal);
        let tree = TreeMask {
            active: vec![true; trie.len()],
            terminal,
        };
        self.trie = Some(trie);
        self.tree = Some(tree);
        Ok(())
    }

    /// Return the selected context suffix, or an aggregate prefix when the
    /// supplied history is shorter than the selected context.
    fn get_suffix(&self, sequence: Vec<usize>) -> PyResult<Vec<usize>> {
        self.validate_symbols(&sequence)?;
        let (trie, tree) = self.fitted()?;
        let node = trie.deepest_selected_suffix(&sequence, &tree.active, &tree.terminal);
        Ok(trie.context(node))
    }

    /// Return the number of usable outcomes observed after an active tree node.
    fn get_counts(&self, sequence: Vec<usize>) -> PyResult<u64> {
        let node = self.resolve_active_context(&sequence)?;
        Ok(self.trie.as_ref().unwrap().count(node))
    }

    /// Return unsmoothed next-symbol counts in alphabet order.
    fn get_transition_counts(&self, sequence: Vec<usize>) -> PyResult<Vec<u64>> {
        let node = self.resolve_active_context(&sequence)?;
        Ok(self.trie.as_ref().unwrap().dense_counts(node))
    }

    /// Return Jeffreys-smoothed transition probabilities for an active node.
    fn get_distribution(&self, sequence: Vec<usize>) -> PyResult<Vec<f64>> {
        let node = self.resolve_active_context(&sequence)?;
        Ok(self.distribution(node))
    }

    /// Select a context from `history` and return its transition probabilities.
    fn predict_proba(&self, history: Vec<usize>) -> PyResult<Vec<f64>> {
        self.validate_symbols(&history)?;
        let (trie, tree) = self.fitted()?;
        let node = trie.deepest_selected_suffix(&history, &tree.active, &tree.terminal);
        Ok(self.distribution(node))
    }

    /// Return terminal contexts only, ordered first by length and then lexically.
    fn get_contexts(&self) -> PyResult<Vec<Vec<usize>>> {
        let (trie, tree) = self.fitted()?;
        let mut contexts: Vec<Vec<usize>> = tree
            .terminal
            .iter()
            .enumerate()
            .filter(|(_, terminal)| **terminal)
            .map(|(node, _)| trie.context(node as NodeId))
            .collect();
        contexts.sort_by(|left, right| left.len().cmp(&right.len()).then_with(|| left.cmp(right)));
        Ok(contexts)
    }

    #[getter]
    fn method(&self) -> &'static str {
        self.config.method.name()
    }

    #[getter]
    fn boundary(&self) -> &'static str {
        self.config.boundary.name()
    }

    #[getter]
    fn sample_size(&self) -> PyResult<u64> {
        Ok(self.fitted()?.0.sample_size())
    }

    #[getter]
    fn alphabet_size(&self) -> usize {
        self.config.alphabet_size
    }

    #[getter]
    fn max_depth(&self) -> usize {
        self.config.max_depth
    }

    #[getter]
    fn effective_max_depth(&self) -> PyResult<usize> {
        Ok(self.fitted()?.0.max_depth())
    }

    #[getter]
    fn node_count(&self) -> PyResult<usize> {
        Ok(self.fitted()?.0.len())
    }

    #[getter]
    fn context_count(&self) -> PyResult<usize> {
        Ok(self
            .fitted()?
            .1
            .terminal
            .iter()
            .filter(|&&terminal| terminal)
            .count())
    }
}

impl VLMCObject {
    fn fitted(&self) -> PyResult<(&CountTrie, &TreeMask)> {
        match (&self.trie, &self.tree) {
            (Some(trie), Some(tree)) => Ok((trie, tree)),
            _ => Err(PyRuntimeError::new_err(
                "fit must be called before querying the model",
            )),
        }
    }

    fn validate_symbols(&self, sequence: &[usize]) -> PyResult<()> {
        if let Some((index, symbol)) = sequence
            .iter()
            .enumerate()
            .find(|(_, symbol)| **symbol >= self.config.alphabet_size)
        {
            return Err(PyValueError::new_err(format!(
                "symbol {symbol} at sequence[{index}] is outside 0..{}",
                self.config.alphabet_size
            )));
        }
        Ok(())
    }

    fn resolve_active_context(&self, sequence: &[usize]) -> PyResult<NodeId> {
        self.validate_symbols(sequence)?;
        let (trie, tree) = self.fitted()?;
        let node = trie
            .find_context(sequence)
            .filter(|node| tree.active.get(*node as usize).copied().unwrap_or(false));
        node.ok_or_else(|| {
            PyKeyError::new_err(
                "context is not in the fitted tree; use get_suffix(sequence) for model backoff",
            )
        })
    }

    fn distribution(&self, node: NodeId) -> Vec<f64> {
        let trie = self
            .trie
            .as_ref()
            .expect("distribution requires a fitted model");
        let denominator = trie.count(node) as f64 + 0.5 * trie.alphabet_size() as f64;
        (0..trie.alphabet_size())
            .map(|symbol| (trie.outcome_count(node, symbol) as f64 + 0.5) / denominator)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bic_model_exposes_terminal_contexts_and_probabilities() {
        let rows = test_support::hidden_order_two_rows(40, 20);
        let mut model = VLMCObject::new(2, 2, "bic", None, None, "condition").unwrap();
        model.fit(rows).unwrap();

        assert_eq!(
            model.get_contexts().unwrap(),
            vec![vec![0, 0], vec![0, 1], vec![1, 0], vec![1, 1]]
        );
        assert!(model.get_suffix(vec![9, 0, 1]).is_err());

        let probabilities = model.get_distribution(vec![0, 1]).unwrap();
        assert!(probabilities[0] > 0.99);
        assert!((probabilities.iter().sum::<f64>() - 1.0).abs() < 1e-12);
    }

    #[test]
    fn fit_replaces_instead_of_accumulating_counts() {
        let mut model = VLMCObject::new(2, 0, "bic", None, None, "condition").unwrap();
        model.fit(vec![vec![0, 0, 0]]).unwrap();
        assert_eq!(model.get_counts(vec![]).unwrap(), 3);
        model.fit(vec![vec![1]]).unwrap();
        assert_eq!(model.get_counts(vec![]).unwrap(), 1);
    }

    #[test]
    fn pruned_candidate_nodes_are_not_retained_by_the_model() {
        let mut model = VLMCObject::new(2, 2, "bic", None, None, "condition").unwrap();
        model.fit(test_support::iid_binary_rows(100)).unwrap();
        assert_eq!(model.node_count().unwrap(), 1);
        assert_eq!(model.context_count().unwrap(), 1);
        assert_eq!(model.get_transition_counts(vec![]).unwrap(), vec![400, 400]);
    }

    #[test]
    fn peres_shields_does_not_store_histories_beyond_log_log_n() {
        let mut model = VLMCObject::new(2, 12, "peres_shield", None, None, "condition").unwrap();
        model.fit(vec![vec![0; 10_012]]).unwrap();
        assert_eq!(model.sample_size().unwrap(), 10_000);
        assert_eq!(model.effective_max_depth().unwrap(), 2);
    }
}
