use super::controls::{primary_button, Icon};
use super::DashboardApp;
use crate::core::models::UiSnapshot;
use crate::ui::chart::broker_color_for_name;
use crate::ui::dpi::{format_monitor_label, list_monitors};
use crate::ui::settings::{ChartTimeZone, Mt5DisplayMonitor, UiState};
use crate::ui::{fonts, style};
use egui::{vec2, Align, Color32, Frame, Layout, Margin, Rect, RichText, Stroke, Ui};

pub(super) struct Draft {
    state: UiState,
    debug: bool,
    search: String,
}

impl Draft {
    fn apply(self, app: &mut DashboardApp, snapshot: &UiSnapshot) {
        // Reveal new selections first so replacing both members of a pair never trips the minimum.
        for show in [true, false] {
            for broker in &snapshot.broker_overviews {
                let id = broker.broker_id;
                if self.state.is_broker_visible(id) == show && app.is_broker_visible(id) != show {
                    app.set_broker_visible(id, show, &snapshot.broker_overviews);
                }
            }
        }
        app.show_debug_overlay = self.debug;
        app.always_on_top = self.state.always_on_top;
        app.chart_timezone = self.state.chart_timezone;
        app.mt5_auto_launch = self.state.mt5_auto_launch;
        app.mt5_auto_close = self.state.mt5_auto_close;
        app.mt5_minimized = self.state.mt5_minimized;
        app.mt5_non_minimized_broker = self.state.mt5_non_minimized_broker;
        if app.mt5_display_monitor != self.state.mt5_display_monitor {
            app.mt5_display_monitor = self.state.mt5_display_monitor;
            if let Some(id) = app.mt5_non_minimized_broker {
                app.terminal_manager
                    .apply_maximized_monitor_if_running(id, &app.mt5_display_monitor);
            }
        }
        app.save_state();
    }
}

pub fn render_quick_settings(app: &mut DashboardApp, ctx: &egui::Context, snapshot: &UiSnapshot) {
    if !app.show_quick_settings {
        app.settings_draft = None;
        app.last_monitor_refresh = None;
        return;
    }

    let mut draft = app.settings_draft.take().unwrap_or_else(|| Draft {
        state: app.current_ui_state(),
        debug: app.show_debug_overlay,
        search: String::new(),
    });
    let screen = ctx.content_rect();
    let columns = if app.is_replay { 2 } else { 3 };
    let wide = screen.width() >= (columns as f32 * 318.0 + 60.0);
    let width = (screen.width() - 36.0).min(if wide { columns as f32 * 384.0 } else { 570.0 });
    let scroll_height = (screen.height() - 202.0).max(135.0);
    let mut save = false;
    let mut close =
        !egui::Popup::is_any_open(ctx) && ctx.input(|i| i.key_pressed(egui::Key::Escape));
    let modal = egui::Modal::new(egui::Id::unique(Some("設定")))
        .frame(
            Frame::new()
                .fill(style::SURFACE)
                .corner_radius(12)
                .stroke(Stroke::new(1.0, style::BORDER)),
        )
        .backdrop_color(Color32::from_rgba_unmultiplied(12, 14, 19, 210))
        .show(ctx, |ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing.y = 0.0;
            Frame::new()
                .fill(style::LOW)
                .inner_margin(Margin::symmetric(14, 8))
                .corner_radius(egui::CornerRadius {
                    nw: 12,
                    ne: 12,
                    ..Default::default()
                })
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        glyph(ui, Icon::Tune);
                        ui.label(RichText::new("設定").font(fonts::heading()));
                        if width >= 550.0 {
                            ui.colored_label(style::OUTLINE, "すべての設定を一覧で管理");
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let response = ui.add_sized([28.0, 28.0], egui::Button::new(""));
                            Icon::Close.paint(ui.painter(), response.rect.center(), style::MUTED);
                            close |= response.on_hover_text("閉じる  [Esc]").clicked();
                            let search_width = (ui.available_width() - 40.0).min(208.0);
                            Frame::new()
                                .fill(style::HIGH)
                                .stroke(Stroke::new(1.0, style::BORDER))
                                .corner_radius(8)
                                .inner_margin(Margin::symmetric(8, 4))
                                .show(ui, |ui| {
                                    ui.add(
                                        egui::TextEdit::singleline(&mut draft.search)
                                            .hint_text("設定項目を検索...")
                                            .align(egui::Align2::LEFT_CENTER)
                                            .frame(Frame::NONE)
                                            .desired_width(search_width),
                                    );
                                    glyph(ui, Icon::Search);
                                });
                        });
                    });
                });

            let query = draft.search.trim().to_lowercase();
            let mut matches = 0;
            Frame::new().inner_margin(12).show(ui, |ui| {
                ui.spacing_mut().item_spacing = vec2(10.0, 10.0);
                style::compact_controls(ui, 7.0);
                egui::ScrollArea::vertical()
                    .id_salt("settings_body")
                    .max_height(scroll_height)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        let mut filter = Filter {
                            query: &query,
                            count: &mut matches,
                        };
                        let mut section = |index, ui: &mut Ui| match index {
                            0 => card(ui, Icon::Eye, "画面表示", wide, |ui| {
                                display_settings(app, ui, snapshot, &mut draft, &mut filter)
                            }),
                            1 if !app.is_replay => card(ui, Icon::Hub, "MT5", wide, |ui| {
                                terminal_settings(app, ui, snapshot, &mut draft.state, &mut filter)
                            }),
                            _ => card(ui, Icon::Keyboard, "ショートカット", wide, |ui| {
                                shortcuts(ui, app.trade_store.is_some(), &mut filter)
                            }),
                        };
                        if wide {
                            ui.columns(columns, |cols| {
                                for (index, col) in cols.iter_mut().enumerate() {
                                    section(index, col);
                                }
                            });
                        } else {
                            for index in 0..columns {
                                section(index, ui);
                            }
                        }
                    });
            });
            Frame::new()
                .fill(style::LOW)
                .inner_margin(Margin::symmetric(16, 8))
                .corner_radius(egui::CornerRadius {
                    sw: 12,
                    se: 12,
                    ..Default::default()
                })
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.menu_button(RichText::new("IBM Plex · OFL").small(), |ui| {
                            ui.set_width(440.0);
                            egui::ScrollArea::vertical()
                                .max_height(310.0)
                                .show(ui, |ui| {
                                    ui.add(
                                        egui::Label::new(include_str!(
                                            "../../../assets/fonts/OFL.txt"
                                        ))
                                        .wrap()
                                        .selectable(true),
                                    );
                                });
                        });
                        if !query.is_empty() {
                            ui.colored_label(style::MUTED, format!("{matches} 件が一致"));
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            save = ui
                                .add_sized([94.0, 28.0], primary_button("設定を保存", true))
                                .clicked();
                            close |= ui
                                .add_sized([86.0, 28.0], primary_button("キャンセル", false))
                                .clicked();
                        });
                    });
                });
        });

    if save {
        draft.apply(app, snapshot);
        app.show_quick_settings = false;
    } else if close || modal.should_close() {
        app.show_quick_settings = false;
    } else {
        app.settings_draft = Some(draft);
    }
}

fn glyph(ui: &mut Ui, icon: Icon) {
    let (rect, _) = ui.allocate_exact_size(vec2(16.0, 16.0), egui::Sense::hover());
    icon.paint(ui.painter(), rect.center(), style::MUTED);
}

struct Filter<'a> {
    query: &'a str,
    count: &'a mut usize,
}

impl Filter<'_> {
    fn item(&mut self, ui: &mut Ui, keywords: &str, add: impl FnOnce(&mut Ui)) {
        let hit = self.query.is_empty() || keywords.to_lowercase().contains(self.query);
        if hit {
            *self.count += 1;
        }
        ui.scope(|ui| {
            if !hit {
                ui.multiply_opacity(0.25);
            }
            add(ui);
        });
    }
}

fn card(ui: &mut Ui, icon: Icon, title: &str, wide: bool, content: impl FnOnce(&mut Ui)) {
    let inner = ui.available_width() - 26.0;
    Frame::new()
        .fill(style::LOW)
        .corner_radius(8)
        .inner_margin(12)
        .stroke(Stroke::new(1.0, style::DIVIDER))
        .show(ui, |ui| {
            ui.set_width(inner);
            if wide {
                ui.set_min_height(358.0);
            }
            ui.spacing_mut().item_spacing = vec2(7.0, 6.0);
            ui.horizontal(|ui| {
                glyph(ui, icon);
                ui.label(RichText::new(title).font(fonts::heading()));
            });
            ui.separator();
            content(ui);
        });
}

fn check_row(ui: &mut Ui, label: &str, value: &mut bool) -> egui::Response {
    let (rect, mut response) =
        ui.allocate_exact_size(vec2(ui.available_width(), 28.0), egui::Sense::click());
    if response.clicked() {
        *value = !*value;
        response.mark_changed();
    }
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::CheckBox, ui.is_enabled(), *value, label)
    });
    ui.painter().rect_filled(
        rect,
        6.0,
        if response.hovered() {
            style::HIGH
        } else {
            style::SURFACE
        },
    );
    ui.painter().text(
        rect.left_center() + vec2(8.0, 0.0),
        egui::Align2::LEFT_CENTER,
        label,
        fonts::BODY,
        style::TEXT,
    );
    check_mark(ui, rect.right_center() - vec2(16.0, 0.0), *value);
    response
}

fn check_mark(ui: &Ui, center: egui::Pos2, checked: bool) {
    let rect = Rect::from_center_size(center, vec2(14.0, 14.0));
    let color = if checked {
        style::TEXT
    } else {
        style::BACKGROUND
    };
    ui.painter().rect(
        rect,
        3.0,
        color,
        Stroke::new(1.0, style::BORDER),
        egui::StrokeKind::Inside,
    );
    if checked {
        ui.painter().line(
            vec![
                center + vec2(-3.5, 0.0),
                center + vec2(-1.0, 2.5),
                center + vec2(3.5, -2.5),
            ],
            Stroke::new(1.6, style::CANVAS),
        );
    }
}

fn choice<T: PartialEq>(ui: &mut Ui, current: &mut T, value: T, label: impl Into<String>) {
    let label = fonts::button(label, *current == value);
    ui.selectable_value(current, value, label);
}

fn display_settings(
    app: &mut DashboardApp,
    ui: &mut Ui,
    snapshot: &UiSnapshot,
    draft: &mut Draft,
    filter: &mut Filter<'_>,
) {
    let state = &mut draft.state;
    let brokers = &snapshot.broker_overviews;
    let names = brokers
        .iter()
        .map(|b| b.name.as_str())
        .collect::<Vec<_>>()
        .join(" ");
    filter.item(
        ui,
        &format!("画面表示 表示するブローカー {names}"),
        |ui| {
            ui.horizontal(|ui| {
                ui.label("表示するブローカー");
                if !state.hidden_brokers.is_empty() && ui.small_button("すべて表示").clicked()
                {
                    state.show_all_brokers();
                }
            });
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            let can_hide = brokers
                .iter()
                .filter(|b| state.is_broker_visible(b.broker_id))
                .count()
                > 2;
            for (row, group) in brokers.chunks(2).enumerate() {
                ui.horizontal(|ui| {
                    let width = (ui.available_width() - 4.0 * (group.len() - 1) as f32)
                        / group.len() as f32;
                    for (index, b) in group.iter().enumerate() {
                        let checked = state.is_broker_visible(b.broker_id);
                        let (rect, response) =
                            ui.allocate_exact_size(vec2(width, 26.0), egui::Sense::click());
                        response.widget_info(|| {
                            egui::WidgetInfo::selected(
                                egui::Role::CheckBox,
                                can_hide || !checked,
                                checked,
                                &b.name,
                            )
                        });
                        if response.clicked() && (can_hide || !checked) {
                            state.set_broker_visible(b.broker_id, !checked);
                        }
                        let fill = if response.hovered() {
                            style::HOVER
                        } else {
                            style::HIGH
                        };
                        ui.painter().rect(
                            rect,
                            6.0,
                            fill,
                            Stroke::new(1.0, style::BORDER),
                            egui::StrokeKind::Inside,
                        );
                        check_mark(ui, rect.left_center() + vec2(15.0, 0.0), checked);
                        let color =
                            broker_color_for_name(&app.theme, Some(&b.name), row * 2 + index);
                        ui.painter().circle_filled(
                            rect.left_center() + vec2(33.0, 0.0),
                            4.0,
                            color,
                        );
                        ui.painter_at(rect.shrink(3.0)).text(
                            rect.left_center() + vec2(44.0, 0.0),
                            egui::Align2::LEFT_CENTER,
                            &b.name,
                            fonts::LEGEND,
                            style::TEXT,
                        );
                        response.on_hover_text(if checked && !can_hide {
                            "最低2社を表示します"
                        } else {
                            &b.name
                        });
                    }
                });
            }
            ui.colored_label(style::OUTLINE, "並び順と強調する業者は一覧で変更できます。");
        },
    );
    if app.is_replay {
        filter.item(ui, "時刻 日本時間 MT5 サーバー時間 JST", |ui| {
            ui.horizontal(|ui| {
                ui.label("時刻");
                choice(
                    ui,
                    &mut state.chart_timezone,
                    ChartTimeZone::Jst,
                    "日本時間",
                );
                choice(
                    ui,
                    &mut state.chart_timezone,
                    ChartTimeZone::Server,
                    "MT5 サーバー時間",
                );
            });
        });
    }
    ui.separator();
    ui.label(RichText::new("ウィンドウ").font(fonts::emphasis()));
    filter.item(ui, "ウィンドウ 常に最前面に表示", |ui| {
        check_row(ui, "常に最前面に表示", &mut state.always_on_top);
    });
    filter.item(ui, "ウィンドウ 診断情報を表示 debug", |ui| {
        check_row(ui, "診断情報を表示", &mut draft.debug);
    });
    let [w, h] = app.window_geometry.inner_size;
    let size = format!("{w:.0} × {h:.0}");
    filter.item(
        ui,
        &format!("ウィンドウ 画面サイズをリセット {size}"),
        |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(size)
                        .font(fonts::LEGEND)
                        .color(style::OUTLINE),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .button("画面サイズをリセット")
                        .on_hover_text("標準サイズ（1100 × 750）にすぐに戻します  [Ctrl + 0]")
                        .clicked()
                    {
                        app.reset_window_size(ui.ctx());
                    }
                });
            });
        },
    );
}

fn terminal_settings(
    app: &mut DashboardApp,
    ui: &mut Ui,
    #[cfg_attr(not(windows), allow(unused_variables))] snapshot: &UiSnapshot,
    state: &mut UiState,
    filter: &mut Filter<'_>,
) {
    if app
        .last_monitor_refresh
        .is_none_or(|t| t.elapsed() >= std::time::Duration::from_secs(2))
    {
        app.cached_monitors = list_monitors();
        app.last_monitor_refresh = Some(std::time::Instant::now());
    }
    for (title, value) in [
        (
            "TickScope起動時に選択したMT5を起動",
            &mut state.mt5_auto_launch,
        ),
        (
            "TickScope終了時に起動中のMT5も終了",
            &mut state.mt5_auto_close,
        ),
        ("最小化して起動", &mut state.mt5_minimized),
    ] {
        filter.item(ui, &format!("MT5 {title}"), |ui| {
            check_row(ui, title, value);
        });
    }

    #[cfg(windows)]
    if app
        .broker_configs
        .iter()
        .any(|b| b.name.eq_ignore_ascii_case("OANDA"))
    {
        let login = &mut app.oanda_auto_login;
        let registered = login.as_ref().is_some_and(|l| l.is_registered());
        let status = login.as_ref().map_or("自動ログインは無効です", |l| {
            l.status_text(snapshot)
        });
        ui.separator();
        filter.item(
            ui,
            &format!("OANDA MT5 自動ログイン キーを登録 解除 {status}"),
            |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label("OANDA MT5 自動ログイン");
                    ui.spacing_mut().item_spacing.x = 4.0;
                    if ui
                        .add_enabled(login.is_some(), egui::Button::new("キーを登録…").small())
                        .on_hover_text("Windowsの資格情報に直接登録します")
                        .clicked()
                    {
                        if let Some(login) = login {
                            login.register();
                        }
                    }
                    if ui
                        .add_enabled(registered, egui::Button::new("解除").small())
                        .on_hover_text("登録済みのキーをすぐに削除します")
                        .clicked()
                    {
                        if let Some(login) = login {
                            login.remove();
                        }
                    }
                });
                Frame::new()
                    .fill(style::SURFACE)
                    .corner_radius(6)
                    .inner_margin(Margin::symmetric(8, 4))
                    .show(ui, |ui| {
                        ui.set_min_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.colored_label(
                                if registered {
                                    style::LIVE
                                } else {
                                    style::OUTLINE
                                },
                                "●",
                            );
                            ui.colored_label(style::MUTED, status);
                        });
                    });
            },
        );
    }
    ui.separator();
    // The longer label is seven full-width glyphs. Share its measured
    // width so both selectors align without forcing a second line.
    let label_size = ui
        .painter()
        .layout_no_wrap("最大化する業者".into(), fonts::BODY, style::TEXT)
        .size();
    let broker_text = state.mt5_non_minimized_broker.map_or_else(
        || "指定なし".to_owned(),
        |id| {
            app.broker_configs.iter().find(|b| b.id == id).map_or_else(
                || format!("ID: {id}"),
                |b| format!("{} (ID: {})", b.name, b.id),
            )
        },
    );
    filter.item(
        ui,
        &format!("MT5 最大化する業者 {broker_text}"),
        |ui| {
            ui.horizontal(|ui| {
                ui.add_sized(label_size, egui::Label::new("最大化する業者"));
                egui::ComboBox::from_id_salt("mt5_normal_broker_combo")
                    .width(ui.available_width())
                    .truncate()
                    .selected_text(broker_text)
                    .show_ui(ui, |ui| {
                        choice(ui, &mut state.mt5_non_minimized_broker, None, "指定なし");
                        for b in &app.broker_configs {
                            choice(
                                ui,
                                &mut state.mt5_non_minimized_broker,
                                Some(b.id),
                                format!("{} (ID: {})", b.name, b.id),
                            );
                        }
                    });
            });
        },
    );
    let monitors = &app.cached_monitors;
    let selected_monitor = match &state.mt5_display_monitor {
        Mt5DisplayMonitor::Primary => "メインディスプレイ (固定)".to_string(),
        Mt5DisplayMonitor::Auto => "自動 (MT5の前回位置)".to_string(),
        Mt5DisplayMonitor::Device(dev) => monitors
            .iter()
            .enumerate()
            .find(|(_, m)| m.device_name == *dev)
            .map_or_else(
                || format!("指定モニター ({dev} / 未接続時はメイン)"),
                |(idx, m)| format_monitor_label(idx, m, monitors),
            ),
    };
    filter.item(
        ui,
        &format!("MT5 表示先 モニター {selected_monitor}"),
        |ui| {
            ui.horizontal(|ui| {
                ui.add_sized(label_size, egui::Label::new("表示先"));
                egui::ComboBox::from_id_salt("mt5_display_monitor_combo")
                    .width(ui.available_width())
                    .truncate()
                    .selected_text(&selected_monitor)
                    .show_ui(ui, |ui| {
                        choice(
                            ui,
                            &mut state.mt5_display_monitor,
                            Mt5DisplayMonitor::Primary,
                            "メインディスプレイ (固定)",
                        );
                        for (index, m) in monitors.iter().enumerate() {
                            choice(
                                ui,
                                &mut state.mt5_display_monitor,
                                Mt5DisplayMonitor::Device(m.device_name.clone()),
                                format_monitor_label(index, m, monitors),
                            );
                        }
                        choice(
                            ui,
                            &mut state.mt5_display_monitor,
                            Mt5DisplayMonitor::Auto,
                            "自動 (MT5の前回位置)",
                        );
                    })
                    .response
                    .on_hover_text(selected_monitor);
            });
        },
    );
    ui.separator();
    filter.item(ui, "MT5の実行ファイル パス terminal64.exe", |ui| {
        ui.collapsing("MT5の実行ファイル", |ui| {
            for b in &app.broker_configs {
                let path = app
                    .terminal_manager
                    .get_exe_path(b.id)
                    .map_or_else(|| "未設定".to_string(), |p| p.display().to_string());
                ui.label(RichText::new(&b.name).font(fonts::LEGEND));
                ui.add(
                    egui::Label::new(RichText::new(&path).small().color(style::TEXT_LABEL))
                        .truncate(),
                )
                .on_hover_text(path);
            }
        });
    });
}

fn shortcuts(ui: &mut Ui, trades: bool, filter: &mut Filter<'_>) {
    ui.spacing_mut().item_spacing.y = 4.0;
    let items = [
        ("下段を Quote Path に変更", "1"),
        ("下段を Tick Candle に変更", "2"),
        ("下段のチャートを切り替え", "Q / Tab"),
        ("ブローカー一覧", "B"),
        ("強調する業者のペアを変更", "P / Shift + P"),
        ("設定", "S / ,"),
        ("最前面に固定", "T"),
        ("画面サイズをリセット", "Ctrl + 0"),
        ("設定を閉じる", "Esc"),
    ];
    for (action, keys) in items
        .into_iter()
        .chain(trades.then_some(("取引表示を切り替え", "V / Ctrl + P")))
    {
        filter.item(ui, &format!("ショートカット {action} {keys}"), |ui| {
            Frame::new()
                .fill(style::SURFACE)
                .corner_radius(6)
                .inner_margin(Margin::symmetric(8, 4))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let gap = 4.0;
                        ui.spacing_mut().item_spacing.x = gap;
                        let measure = |s: &str| {
                            ui.painter()
                                .layout_no_wrap(s.to_owned(), fonts::LEGEND, style::TEXT)
                                .size()
                                .x
                        };
                        let keys_width: f32 = keys
                            .split(" / ")
                            .enumerate()
                            .map(|(i, key)| {
                                let separator = if i == 0 {
                                    0.0
                                } else {
                                    measure("/") + 2.0 * gap
                                };
                                // Each keycap has a 7 pt margin and 1 pt stroke on each side.
                                measure(key) + 16.0 + separator
                            })
                            .sum();
                        let action_width = (ui.available_width() - keys_width - gap).max(0.0);
                        ui.allocate_ui(vec2(action_width, style::CONTROL_HEIGHT), |ui| {
                            ui.add(egui::Label::new(action).wrap());
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            for (n, key) in keys.rsplit(" / ").enumerate() {
                                if n > 0 {
                                    ui.label(
                                        RichText::new("/")
                                            .font(fonts::LEGEND)
                                            .color(style::OUTLINE),
                                    );
                                }
                                Frame::new()
                                    .fill(style::HIGH)
                                    .stroke(Stroke::new(1.0, style::BORDER))
                                    .corner_radius(6)
                                    .inner_margin(Margin::symmetric(7, 1))
                                    .show(ui, |ui| {
                                        ui.label(RichText::new(key).font(fonts::LEGEND));
                                    });
                            }
                        });
                    });
                });
        });
    }
}
