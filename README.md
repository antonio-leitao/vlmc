<p align="center">
  <img src="assets/logo.svg" width="200" alt="VLMC logo">
</p>

<h3 align="center">Variable-Length Markov Chains for Python</h3>

`vlmc` estimates context trees for discrete sequences. Its counting and fitted-model
code is written in Rust and exposed through one Python class. Tree selection is
interchangeable:

| Method | Purpose | Main control |
| --- | --- | --- |
| `bct` | Exact Bayesian context-tree MAP estimator; the default | `beta` |
| `bic` | Penalized maximum-likelihood / MDL baseline | `penalty` |
| `peres_shield` | Corrected maximal-fluctuation estimator | sample-size threshold |

All three methods use the same sparse observed suffix trie, counts, fitted-tree
queries, probability estimator, and row-boundary rules. The candidate structure has
at most `1 + n * max_depth` nodes and does not construct the full
`alphabet_size ** max_depth` tree. BCT and BIC select bottom-up over that sparse
structure; unobserved branches are represented implicitly and are materialized only
when an exact selected tree requires them. Candidate-only branches are released after
fitting.

## Installation

Published wheels can be installed with:

```sh
pip install vlmc
```

To build this checkout, install Rust and Maturin, activate a Python environment, and
run:

```sh
pip install maturin
maturin develop --release
```

## Quick start

```python
import vlmc

rows = [
    [0, 1, 0, 1, 0, 1],
    [1, 0, 1, 0, 1, 0],
]

model = vlmc.VLMC(
    alphabet_size=2,
    max_depth=2,
    method="bct",       # default
)
model.fit(rows)

model.get_contexts()                # selected context strings
model.get_suffix([1, 0, 1])         # context used for this history
model.get_counts([0, 1])            # usable observations after that node
model.get_transition_counts([0, 1]) # raw next-symbol counts
model.get_distribution([0, 1])      # Jeffreys-smoothed probabilities
model.predict_proba([1, 0, 1])      # suffix lookup + probabilities
```

Symbols must be integers in `0 <= symbol < alphabet_size`. Invalid symbols raise a
`ValueError` instead of panicking.

## Constructor

```python
vlmc.VLMC(
    alphabet_size,
    max_depth=10,
    method="bct",
    beta=None,
    penalty=None,
    boundary="condition",
)
```

- `alphabet_size` must be at least two.
- `max_depth` is the largest candidate history length.
- `method` is `"bct"`, `"bic"`, or `"peres_shield"`.
- `beta` is BCT-only and must satisfy `0.5 <= beta < 1`, the range in which the
  algorithm identifies the exact MAP tree. When omitted it is
  `1 - 2 ** (-(alphabet_size - 1))`, the value recommended by the BCT paper.
- `penalty` is BIC-only and multiplies the standard BIC penalty. It defaults to 1.
- `boundary="condition"` treats every row as an independent realization. For a
  depth `D`, its first `D` symbols form the conditioned initial history and only
  later symbols are fitted. Rows are never concatenated. A row of length at most
  `D` therefore contributes no fitted outcomes.

The fitted `sample_size` property reports the exact number of outcomes used by every
node comparison. `node_count` and `context_count` report the retained model size.
`effective_max_depth` equals `max_depth` for BCT/BIC and the data-dependent
`ln(ln(sample_size))` cap for Peres–Shields.

## Selection methods

### BCT (default)

BCT uses the exact MAP recursion from the Bayesian Context Trees method. Node
evidence is the Dirichlet-1/2 (Jeffreys) integrated likelihood. Computation is in log
space, including implicit zero-count children, so long sequences do not underflow.

### BIC

BIC maximizes

```text
log maximum likelihood - penalty * leaves * (alphabet_size - 1) / 2 * log(sample_size)
```

with an exact bottom-up dynamic program. Missing children of a selected split still
receive the correct leaf penalty.

### Corrected Peres–Shields

For an extension `v` and suffix `w`, this method uses the paper's raw-count
fluctuation

```text
max_a |N(va) - N(wa) * N(v) / N(w)|
```

and the asymptotic threshold `sample_size ** (3/4)`. Eligible extensions have
absolute depth at most `min(max_depth, floor(ln(ln(sample_size))))`. All eligible
descendants are inspected even when an intermediate node is below threshold, so a
hidden longer dependency is not skipped. The threshold is theoretically consistent
but intentionally conservative at moderate sample sizes; BCT is the practical
default.

## Probability and context semantics

`get_contexts()` returns selected predictive contexts, ordered by length and then
lexically. BCT and BIC return leaves of a proper context tree. Peres–Shields may also
return an internal sparse fallback context together with deeper exceptional contexts,
as allowed by its prediction suffix tree construction.

`get_distribution(context)` always returns probabilities, using Jeffreys smoothing:

```text
P(a | context) = (N(context, a) + 1/2) /
                 (N(context) + alphabet_size / 2)
```

Use `get_transition_counts(context)` when raw next-symbol counts are required.
`get_counts(context)` returns `N(context)`, the number of usable outcomes following
that context.

## References

- Kontoyiannis et al., [Bayesian Context Trees: modelling and exact inference for
  discrete time series](https://doi.org/10.1111/rssb.12511).
- Csiszár and Talata, [Context tree estimation for not necessarily finite memory
  processes, via BIC and MDL](https://doi.org/10.1109/TIT.2005.864431).
- Dalevi and Dubhashi, [The Peres–Shields Order Estimator for Fixed and Variable
  Length Markov Models](https://doi.org/10.1007/11557067_24).
