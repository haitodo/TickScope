use egui::Color32;

/// Broker Brand Identity Colors (RFC §87)
pub const COLOR_OANDA: Color32 = Color32::from_rgb(16, 185, 129); // #10B981 (OANDA)
pub const COLOR_AXIORY: Color32 = Color32::from_rgb(168, 85, 247); // #A855F7 (Axiory)
pub const COLOR_TRADEVIEW: Color32 = Color32::from_rgb(244, 63, 94); // #F43F5E (Tradeview)
pub const COLOR_JFX: Color32 = Color32::from_rgb(245, 158, 11); // #F59E0B (JFX)
pub const COLOR_DUKASCOPY: Color32 = Color32::from_rgb(59, 130, 246); // #3B82F6 (Dukascopy)

// ---------------------------------------------------------------------------
// Chart series and overlay colours.
//
// Kept here (rather than inline at the call sites) so the whole chart palette is
// reviewable in one place. Several entries look similar to `style::WARNING` or
// to each other; they are intentionally distinct values.
// ---------------------------------------------------------------------------

/// Trade overlay colours for the candlestick chart.
pub const TRADE_ENTRY_BUY: Color32 = Color32::from_rgb(0, 220, 240);
pub const TRADE_ENTRY_SELL: Color32 = Color32::from_rgb(255, 110, 160);
pub const TRADE_EXIT_PROFIT: Color32 = Color32::from_rgb(0, 220, 130);
pub const TRADE_EXIT_LOSS: Color32 = Color32::from_rgb(255, 80, 90);
pub const TRADE_LINE_PROFIT: Color32 = Color32::from_rgb(0, 210, 130);
pub const TRADE_LINE_LOSS: Color32 = Color32::from_rgb(240, 70, 90);
pub const TRADE_MARK_BUY: Color32 = Color32::from_rgb(0, 230, 200);
pub const TRADE_MARK_SELL: Color32 = Color32::from_rgb(255, 100, 150);
/// Translucent trade backgrounds. Functions rather than constants because
/// `Color32::from_rgba_unmultiplied` is not a `const fn` in egui 0.29.
#[must_use]
pub fn trade_tooltip_profit_bg() -> Color32 {
    Color32::from_rgba_unmultiplied(0, 110, 60, 240)
}
#[must_use]
pub fn trade_tooltip_loss_bg() -> Color32 {
    Color32::from_rgba_unmultiplied(150, 30, 40, 240)
}
#[must_use]
pub fn trade_pill_profit_bg() -> Color32 {
    Color32::from_rgba_unmultiplied(0, 80, 40, 225)
}
#[must_use]
pub fn trade_pill_loss_bg() -> Color32 {
    Color32::from_rgba_unmultiplied(120, 20, 30, 225)
}

pub struct ChartTheme {
    pub bg_color: Color32,
    pub grid_color: Color32,
    pub candle_up_a: Color32,
    pub candle_down_a: Color32,
    pub candle_up_b: Color32,
    pub candle_down_b: Color32,
    /// Per-broker distinguishing colors for Realtime Quote Path chart (RFC §87: no green=buy/red=sell)
    pub broker_colors: [Color32; 8],
    /// Consensus / Broker Median line color
    pub median_line: Color32,
}

impl Default for ChartTheme {
    fn default() -> Self {
        Self {
            bg_color: crate::ui::style::BACKGROUND,
            grid_color: Color32::from_rgba_unmultiplied(175, 195, 220, 24),
            // Neutral broker-identity colors (RFC §87: no green=buy/red=sell semantics)
            candle_up_a: COLOR_JFX,
            candle_down_a: dim_candle_color(COLOR_JFX),
            candle_up_b: COLOR_OANDA,
            candle_down_b: dim_candle_color(COLOR_OANDA),
            // Default broker colors corresponding to default.toml brokers
            // (0: Axiory, 1: JFX, 2: Dukascopy, 3: Tradeview, 4: OANDA)
            broker_colors: [
                COLOR_AXIORY,                     // #A855F7 Axiory
                COLOR_JFX,                        // #F59E0B JFX
                COLOR_DUKASCOPY,                  // #3B82F6 Dukascopy
                COLOR_TRADEVIEW,                  // #F43F5E Tradeview
                COLOR_OANDA,                      // #10B981 OANDA
                Color32::from_rgb(255, 130, 170), // Pink
                Color32::from_rgb(255, 220, 80),  // Gold
                Color32::from_rgb(200, 200, 200), // Silver
            ],
            median_line: Color32::from_rgba_unmultiplied(255, 255, 255, 180),
        }
    }
}

#[must_use]
pub const fn broker_color_for(theme: &ChartTheme, index: usize) -> Color32 {
    theme.broker_colors[index % theme.broker_colors.len()]
}

#[inline]
fn contains_ascii_ignore_case(haystack: &str, needle_ascii: &str) -> bool {
    let h = haystack.as_bytes();
    let n = needle_ascii.as_bytes();
    if n.is_empty() {
        return true;
    }
    h.len() >= n.len() && h.windows(n.len()).any(|w| w.eq_ignore_ascii_case(n))
}

/// Match broker brand identity color based on broker name.
#[must_use]
pub fn broker_color_by_name(name: &str) -> Option<Color32> {
    if contains_ascii_ignore_case(name, "oanda") {
        Some(COLOR_OANDA)
    } else if contains_ascii_ignore_case(name, "axiory") {
        Some(COLOR_AXIORY)
    } else if contains_ascii_ignore_case(name, "tradeview") {
        Some(COLOR_TRADEVIEW)
    } else if contains_ascii_ignore_case(name, "jfx") {
        Some(COLOR_JFX)
    } else if contains_ascii_ignore_case(name, "dukas") {
        Some(COLOR_DUKASCOPY)
    } else {
        None
    }
}

/// Resolve broker color prioritizing broker name match, falling back to theme palette index.
#[must_use]
pub fn broker_color_for_name(theme: &ChartTheme, name: Option<&str>, index: usize) -> Color32 {
    if let Some(n) = name {
        if let Some(c) = broker_color_by_name(n) {
            return c;
        }
    }
    broker_color_for(theme, index)
}

#[must_use]
pub fn dim_color(color: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
}

#[must_use]
pub fn dim_candle_color(color: Color32) -> Color32 {
    Color32::from_rgba_unmultiplied(color.r() / 2, color.g() / 2, color.b() / 2, color.a())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_broker_brand_colors() {
        assert_eq!(broker_color_by_name("OANDA"), Some(COLOR_OANDA));
        assert_eq!(broker_color_by_name("oanda_mt5"), Some(COLOR_OANDA));
        assert_eq!(broker_color_by_name("Axiory"), Some(COLOR_AXIORY));
        assert_eq!(broker_color_by_name("AXIORY Edge"), Some(COLOR_AXIORY));
        assert_eq!(broker_color_by_name("Tradeview"), Some(COLOR_TRADEVIEW));
        assert_eq!(broker_color_by_name("JFX"), Some(COLOR_JFX));
        assert_eq!(broker_color_by_name("Dukascopy"), Some(COLOR_DUKASCOPY));
        assert_eq!(broker_color_by_name("dukas"), Some(COLOR_DUKASCOPY));
        assert_eq!(broker_color_by_name("Unknown"), None);
        assert_eq!(broker_color_by_name(""), None);

        let theme = ChartTheme::default();
        assert_eq!(broker_color_for_name(&theme, Some("OANDA"), 0), COLOR_OANDA);
        assert_eq!(
            broker_color_for_name(&theme, Some("Axiory"), 0),
            COLOR_AXIORY
        );
        assert_eq!(broker_color_for_name(&theme, Some("Unknown"), 1), COLOR_JFX);
    }
}
