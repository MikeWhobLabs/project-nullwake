//! Uncertainty interpretation labels — not distribution parameters.
//!
//! Epistemic: limited knowledge.
//! Aleatory: variability under an explicitly defined model.
//! Mixed: both aspects may be present; does not imply they can be separated
//!         quantitatively without additional assumptions.
//! Unspecified: interpretation not declared.
//!
//! These classifications never supply missing probability parameters.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UncertaintyKind {
    Epistemic,
    Aleatory,
    Mixed,
    Unspecified,
}
