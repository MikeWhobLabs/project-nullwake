//! Explicit representation of transcription uncertainty markers.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UncertaintyMarkerKind {
    UncertainGlyph,
    AlternativeReading,
    UncertainWordBoundary,
    HighAsciiOrRareGlyph,
    LigatureOrUncertainCluster,
    InlineEditorialComment,
    DrawingOrPhysicalInterruption,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UncertaintySpan {
    pub kind: UncertaintyMarkerKind,
    pub raw_marker: String,
    pub byte_offset: usize,
}
