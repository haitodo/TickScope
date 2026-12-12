//! Charts available in the lower pane.

pub mod tick_candle;
pub use tick_candle::*;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum BottomMetric {
    QuotePath,
    // Keep the rest of a saved layout when it refers to a retired indicator.
    #[default]
    #[serde(other)]
    TickCandle,
}

impl BottomMetric {
    pub const ALL: [Self; 2] = [Self::QuotePath, Self::TickCandle];

    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::QuotePath => Self::TickCandle,
            Self::TickCandle => Self::QuotePath,
        }
    }
}
