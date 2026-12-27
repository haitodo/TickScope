use egui::{Color32, FontFamily, FontId};
use tick_scope::ui::{resolved_font_definitions, setup_fonts};

#[test]
fn test_setup_fonts_and_japanese_shaping() {
    let ctx = egui::Context::default();
    setup_fonts(&ctx);

    let test_strings = [
        "MT5接続待ち: 対象銘柄チャートに共通EA TickCollector を追加してください。既にEAが動作中なら一度外して再追加してください。接続が拒否された場合はMT5のエキスパートログを確認してください。",
        "Broker Overview",
        "CONNECTING · 150 ms",
        "—",
    ];

    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        let ctx = ui.ctx();
        for text in &test_strings {
            let prop_galley = ctx.fonts_mut(|f| {
                f.layout_no_wrap(text.to_string(), FontId::proportional(14.0), Color32::WHITE)
            });
            assert!(
                !prop_galley.rows.is_empty(),
                "Proportional galley should not be empty for text: {text}"
            );
            assert!(
                !prop_galley.rows[0].glyphs.is_empty(),
                "Proportional glyphs should not be empty for text: {text}"
            );

            let mono_galley = ctx.fonts_mut(|f| {
                f.layout_no_wrap(text.to_string(), FontId::monospace(14.0), Color32::WHITE)
            });
            assert!(
                !mono_galley.rows.is_empty(),
                "Monospace galley should not be empty for text: {text}"
            );
            assert!(
                !mono_galley.rows[0].glyphs.is_empty(),
                "Monospace glyphs should not be empty for text: {text}"
            );
        }
    });
    output.textures_delta.clear();
}

#[test]
fn test_ui_icons_have_glyphs() {
    let ctx = egui::Context::default();
    setup_fonts(&ctx);

    let icons = [
        ('📌', "Pin"),
        ('⚙', "Settings"),
        ('▶', "Play/Launch"),
        ('⏹', "Stop"),
        ('●', "Status dot"),
        ('▾', "Dropdown arrow"),
        ('▲', "Expand up"),
        ('▼', "Expand down"),
        ('◀', "Prev"),
        ('⟲', "Reset"),
        ('⚡', "Fast/Flash"),
    ];

    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        let ctx = ui.ctx();
        let font_id = FontId::proportional(14.0);
        for (ch, label) in icons {
            let has = ctx.fonts_mut(|f| f.has_glyph(&font_id, ch));
            assert!(
                has,
                "Missing glyph for {label} icon '{ch}' (U+{:04X})",
                ch as u32
            );
        }
    });
    output.textures_delta.clear();
}

#[test]
fn test_monospace_digits_have_uniform_width() {
    let ctx = egui::Context::default();
    setup_fonts(&ctx);

    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        let ctx = ui.ctx();
        let widths: Vec<f32> = ('0'..='9')
            .map(|d| {
                let sample = d.to_string().repeat(5);
                ctx.fonts_mut(|f| {
                    f.layout_no_wrap(sample, FontId::monospace(12.0), Color32::WHITE)
                        .size()
                        .x
                })
            })
            .collect();

        let first = widths[0];
        assert!(first > 0.0, "digit width should be positive");
        for (digit, width) in ('0'..='9').zip(widths) {
            assert!(
                (width - first).abs() < 0.01,
                "Expected uniform width for numeric digits: '0'={first}, '{digit}'={width}"
            );
        }
    });
    output.textures_delta.clear();
}

#[test]
fn test_mixed_digits_and_kanji_share_exact_baseline() {
    for ppp in [1.0_f32, 1.25, 1.5, 2.0] {
        let ctx = egui::Context::default();
        setup_fonts(&ctx);

        let mut raw = egui::RawInput::default();
        raw.viewports
            .entry(egui::ViewportId::ROOT)
            .or_default()
            .native_pixels_per_point = Some(ppp);

        let mut output = ctx.run_ui(raw, |ui| {
            let ctx = ui.ctx();
            for size in [11.0_f32, 12.0, 13.0, 14.0] {
                for family in [FontFamily::Proportional, FontFamily::Monospace] {
                    let galley = ctx.fonts_mut(|f| {
                        f.layout_no_wrap(
                            "1秒 10分 2社平均 MT5起動(2)".to_owned(),
                            FontId::new(size, family.clone()),
                            Color32::WHITE,
                        )
                    });
                    let glyphs = &galley.rows[0].row.glyphs;
                    let expected_baseline = glyphs[0].pos.y;
                    for glyph in glyphs {
                        if glyph.chr.is_whitespace() {
                            continue;
                        }
                        assert!(
                            (glyph.pos.y - expected_baseline).abs() < 1e-4,
                            "Baseline mismatch at ppp={ppp}, size={size}, family={family:?}: '{}' at {} vs expected {}",
                            glyph.chr,
                            glyph.pos.y,
                            expected_baseline
                        );
                    }
                }
            }
        });
        output.textures_delta.clear();
    }
}

#[test]
fn test_resolved_system_font_families_and_no_embedded_plex() {
    let defs = resolved_font_definitions();

    for key in defs.font_data.keys() {
        assert!(
            !key.contains("IBM Plex"),
            "Embedded IBM Plex font should no longer be registered: {key}"
        );
    }

    let prop = &defs.families[&FontFamily::Proportional];
    let mono = &defs.families[&FontFamily::Monospace];
    assert!(
        !prop.is_empty() && !mono.is_empty(),
        "Proportional and Monospace families must not be empty"
    );

    #[cfg(windows)]
    {
        let first_prop = prop[0].as_str();
        assert!(
            matches!(
                first_prop,
                "Noto Sans JP Regular" | "Yu Gothic UI Regular" | "Ubuntu-Light"
            ),
            "Unexpected primary UI font: {first_prop}"
        );
        if first_prop != "Ubuntu-Light" {
            assert_eq!(
                mono[0].as_str(),
                first_prop,
                "Numeric/Monospace family should share the single system UI font"
            );
        }
    }
}
