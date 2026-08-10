#![cfg(test)]

/// Exactly balanced independent binary outcomes for every depth-two history.
pub(crate) fn iid_binary_rows(repetitions: usize) -> Vec<Vec<usize>> {
    let mut rows = Vec::with_capacity(8 * repetitions);
    for _ in 0..repetitions {
        for older in 0..2 {
            for recent in 0..2 {
                for outcome in 0..2 {
                    rows.push(vec![older, recent, outcome]);
                }
            }
        }
    }
    rows
}

/// An order-two process whose one-step marginals are exactly balanced.
/// Each row follows X_t = X_(t-2), and all four initial states occur equally.
pub(crate) fn hidden_order_two_rows(row_len: usize, repetitions: usize) -> Vec<Vec<usize>> {
    assert!(row_len >= 3);
    let mut rows = Vec::with_capacity(4 * repetitions);
    for _ in 0..repetitions {
        for older in 0..2 {
            for recent in 0..2 {
                let mut row = vec![older, recent];
                while row.len() < row_len {
                    let next = row[row.len() - 2];
                    row.push(next);
                }
                rows.push(row);
            }
        }
    }
    rows
}
