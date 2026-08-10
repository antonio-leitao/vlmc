#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum SelectionMethod {
    Bct,
    Bic,
    PeresShields,
}

impl SelectionMethod {
    pub(crate) fn parse(value: &str) -> Result<Self, String> {
        match value.trim().to_ascii_lowercase().as_str() {
            "bct" => Ok(Self::Bct),
            "bic" => Ok(Self::Bic),
            "peres_shield" | "peres-shield" | "ps" => Ok(Self::PeresShields),
            _ => Err(format!(
                "unknown method {value:?}; expected 'bct', 'bic', or 'peres_shield'"
            )),
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Bct => "bct",
            Self::Bic => "bic",
            Self::PeresShields => "peres_shield",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum BoundaryMode {
    /// Condition on the first `max_depth` symbols of every independent row.
    Condition,
}

impl BoundaryMode {
    pub(crate) fn parse(value: &str) -> Result<Self, String> {
        match value.trim().to_ascii_lowercase().as_str() {
            "condition" => Ok(Self::Condition),
            _ => Err(format!(
                "unknown boundary mode {value:?}; currently only 'condition' is supported"
            )),
        }
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Condition => "condition",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct FitConfig {
    pub(crate) alphabet_size: usize,
    pub(crate) max_depth: usize,
    pub(crate) method: SelectionMethod,
    pub(crate) beta: f64,
    pub(crate) bic_penalty: f64,
    pub(crate) boundary: BoundaryMode,
}

impl FitConfig {
    pub(crate) fn new(
        alphabet_size: usize,
        max_depth: usize,
        method: &str,
        beta: Option<f64>,
        bic_penalty: Option<f64>,
        boundary: &str,
    ) -> Result<Self, String> {
        if alphabet_size < 2 {
            return Err("alphabet_size must be at least 2".to_owned());
        }
        if alphabet_size > u32::MAX as usize {
            return Err("alphabet_size is too large".to_owned());
        }
        if max_depth > u16::MAX as usize {
            return Err(format!("max_depth must be no larger than {}", u16::MAX));
        }

        let method = SelectionMethod::parse(method)?;
        let boundary = BoundaryMode::parse(boundary)?;

        if beta.is_some() && method != SelectionMethod::Bct {
            return Err("beta is only valid when method='bct'".to_owned());
        }
        if bic_penalty.is_some() && method != SelectionMethod::Bic {
            return Err("penalty is only valid when method='bic'".to_owned());
        }

        let beta = match beta {
            Some(value) if (0.5..1.0).contains(&value) && value.is_finite() => value,
            Some(_) => {
                return Err(
                    "beta must be finite, at least 0.5, and strictly below 1 for exact BCT MAP selection"
                        .to_owned(),
                )
            }
            None => {
                // The default recommended in the BCT paper: beta = 1 - 2^(-(m-1)).
                let value = 1.0 - (-(alphabet_size as f64 - 1.0) * std::f64::consts::LN_2).exp();
                if value >= 1.0 {
                    return Err(
                        "the default BCT beta rounds to 1 for this alphabet; supply beta explicitly"
                            .to_owned(),
                    );
                }
                value
            }
        };

        let bic_penalty = match bic_penalty {
            Some(value) if value > 0.0 && value.is_finite() => value,
            Some(_) => return Err("penalty must be finite and strictly positive".to_owned()),
            None => 1.0,
        };

        Ok(Self {
            alphabet_size,
            max_depth,
            method,
            beta,
            bic_penalty,
            boundary,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_public_method_names() {
        assert_eq!(SelectionMethod::parse("bct"), Ok(SelectionMethod::Bct));
        assert_eq!(SelectionMethod::parse("BIC"), Ok(SelectionMethod::Bic));
        assert_eq!(
            SelectionMethod::parse("peres-shield"),
            Ok(SelectionMethod::PeresShields)
        );
    }

    #[test]
    fn rejects_method_specific_options_on_other_methods() {
        assert!(FitConfig::new(2, 3, "bic", Some(0.5), None, "condition").is_err());
        assert!(FitConfig::new(2, 3, "bct", None, Some(2.0), "condition").is_err());
        assert!(FitConfig::new(2, 3, "bct", Some(0.49), None, "condition").is_err());
    }
}
