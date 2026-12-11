use ratatui::layout::{Alignment, Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Clear, Padding, Paragraph, Wrap};
use ratatui::Frame;
use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

use crate::app::{marquee_text, App, ArgSuggestion, HitAction, LineKind, Mode, ResetStage, SetupField};
use crate::config::ProviderKind;

/// Color palette for a UI theme (selected via /theme, stored in config).
pub struct Theme {
    pub accent: Color,
    pub text: Color,
    pub dim: Color,
    pub user: Color,
    pub error: Color,
}

pub const THEMES: [(&str, Theme); 11] = [
    (
        "midnight",
        Theme {
            accent: Color::Cyan,
            text: Color::White,
            dim: Color::DarkGray,
            user: Color::Magenta,
            error: Color::Red,
        },
    ),
    (
        "dracula",
        Theme {
            accent: Color::Rgb(255, 121, 198),
            text: Color::Rgb(248, 248, 242),
            dim: Color::Rgb(98, 114, 164),
            user: Color::Rgb(139, 233, 253),
            error: Color::Rgb(255, 85, 85),
        },
    ),
    (
        "solar",
        Theme {
            accent: Color::Rgb(42, 161, 152),
            text: Color::Rgb(131, 148, 150),
            dim: Color::Rgb(88, 110, 117),
            user: Color::Rgb(181, 137, 0),
            error: Color::Rgb(220, 50, 47),
        },
    ),
    (
        "amber",
        Theme {
            accent: Color::Rgb(255, 176, 0),
            text: Color::Rgb(255, 220, 150),
            dim: Color::Rgb(140, 110, 60),
            user: Color::Rgb(255, 150, 0),
            error: Color::Rgb(255, 80, 60),
        },
    ),
    (
        "forest",
        Theme {
            accent: Color::Rgb(80, 200, 120),
            text: Color::Rgb(220, 240, 220),
            dim: Color::Rgb(100, 140, 110),
            user: Color::Rgb(140, 220, 180),
            error: Color::Rgb(255, 100, 100),
        },
    ),
    (
        "mono",
        Theme {
            accent: Color::Gray,
            text: Color::White,
            dim: Color::DarkGray,
            user: Color::Gray,
            error: Color::Red,
        },
    ),
    (
        "ocean",
        Theme {
            accent: Color::Rgb(56, 189, 248),
            text: Color::Rgb(224, 242, 254),
            dim: Color::Rgb(100, 130, 160),
            user: Color::Rgb(45, 212, 191),
            error: Color::Rgb(248, 113, 113),
        },
    ),
    (
        "crimson",
        Theme {
            accent: Color::Rgb(244, 63, 94),
            text: Color::Rgb(250, 235, 235),
            dim: Color::Rgb(150, 112, 120),
            user: Color::Rgb(251, 146, 60),
            error: Color::Rgb(239, 68, 68),
        },
    ),
    (
        "violet",
        Theme {
            accent: Color::Rgb(167, 139, 250),
            text: Color::Rgb(237, 233, 254),
            dim: Color::Rgb(139, 133, 170),
            user: Color::Rgb(217, 70, 239),
            error: Color::Rgb(248, 113, 113),
        },
    ),
    (
        "ember",
        Theme {
            accent: Color::Rgb(251, 146, 60),
            text: Color::Rgb(255, 237, 213),
            dim: Color::Rgb(160, 120, 90),
            user: Color::Rgb(250, 204, 21),
            error: Color::Rgb(239, 68, 68),
        },
    ),
    (
        "arctic",
        Theme {
            accent: Color::Rgb(125, 211, 252),
            text: Color::Rgb(240, 249, 255),
            dim: Color::Rgb(125, 150, 170),
            user: Color::Rgb(165, 243, 252),
            error: Color::Rgb(252, 165, 165),
        },
    ),
];

pub fn theme_names() -> &'static [&'static str] {
    &[
        "midnight", "dracula", "solar", "amber", "forest", "mono", "ocean", "crimson",
        "violet", "ember", "arctic",
    ]
}

pub fn theme_for(name: &str) -> &'static Theme {
    match name.trim().to_ascii_lowercase().as_str() {
        "dracula" => &THEMES[1].1,
        "solar" => &THEMES[2].1,
        "amber" => &THEMES[3].1,
        "forest" => &THEMES[4].1,
        "mono" => &THEMES[5].1,
        "ocean" => &THEMES[6].1,
        "crimson" => &THEMES[7].1,
        "violet" => &THEMES[8].1,
        "ember" => &THEMES[9].1,
        "arctic" => &THEMES[10].1,
        _ => &THEMES[5].1,
    }
}

/// Minimalist layout: a one-line header (see render_header), no banner.


pub fn draw(f: &mut Frame, app: &App) {
    app.clear_hits();
    let area = f.area();

    // Tiny terminals: show a hint instead of a broken layout.
    if area.width < 24 || area.height < 8 {
        let msg = Paragraph::new("CatCode CLI - terminal too small (need >= 24x8)")
            .alignment(Alignment::Center)
            .wrap(Wrap { trim: false });
        f.render_widget(msg, area);
        return;
    }

    let header_height = 2u16;
    let tab_height = if app.sessions.len() > 1 { 1 } else { 0 };
    // The mascot watches from his own strip on normal-sized terminals.
    let mascot_height = if area.height >= 18 && !app.focus_mode { 3 } else { 0 };

    let sugg = app.command_suggestions();
    let arg_sugg = app.argument_suggestions();
    let sugg_height = if !sugg.is_empty() {
        sugg.len().min(5) as u16 + 2
    } else if !arg_sugg.is_empty() {
        arg_sugg.len().min(5) as u16 + 2
    } else {
        0
    };

    // Message box grows with wrapped input (1..=3 inner rows + borders).
    let inner_w = area.width.saturating_sub(2).max(1) as usize;
    let input_rows = if app.input.is_empty() {
        1
    } else {
        wrap_text("", Style::new(), &app.input, inner_w, Style::new())
            .len()
            .clamp(1, 3)
    };
    let input_height = input_rows as u16 + 2;

    let rows = Layout::vertical([
        Constraint::Length(header_height),
        Constraint::Length(tab_height),
        Constraint::Length(mascot_height),
        Constraint::Min(2),
        Constraint::Length(sugg_height),
        Constraint::Length(input_height),
        Constraint::Length(1),
    ])
    .split(area);

    render_header(f, rows[0], app);
    if tab_height > 0 {
        render_tabs(f, rows[1], app);
    }
    if mascot_height > 0 {
        render_mascot(f, rows[2], app);
    }
    render_main(f, rows[3], app);
    if sugg_height > 0 {
        if !sugg.is_empty() {
            render_suggestions(f, rows[4], app, &sugg);
        } else {
            render_arg_suggestions(f, rows[4], app, &arg_sugg);
        }
    }
    render_input(f, rows[5], app);
    render_status(f, rows[6], app);

    if app.mode == Mode::Setup {
        render_setup(f, area, app);
    }
    if app.picker.is_some() {
        render_model_picker(f, area, app);
    }
    if app.effort_picker.is_some() {
        render_effort_picker(f, area, app);
    }
    if app.reset.is_some() {
        render_reset_modal(f, area, app);
    }
    if app.settings_open {
        render_settings_modal(f, area, app);
    }
    if app.theme_picker.is_some() {
        render_theme_picker(f, area, app);
    }
    if app.agents_open {
        render_agents_modal(f, area, app);
    }
    if app.skills_open {
        render_skills_modal(f, area, app);
    }
    if app.mcp_open {
        render_mcp_modal(f, area, app);
    }
}

/// The lightning-free cat mascot: always on watch in his own strip.
/// - typing  -> squinting, scanning your text ("reading…")
/// - AI busy -> wide eyes tracking the work ("watching…")
/// - idle    -> calm, blinking every few seconds
/// Centered in his strip and always white, in every theme.
fn render_mascot(f: &mut Frame, area: Rect, app: &App) {
    let theme = theme_for(&app.config.theme);
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0);

    let (eyes, label, eye_style): (&str, &str, Style) = if app.pending || app.btw_pending {
        let frames = ["o.o", "O.O", "o.o", "-.-"];
        (
            frames[((ms / 350) as usize) % frames.len()],
            "watching\u{2026}",
            Style::new().fg(Color::White).bold(),
        )
    } else if !app.input.is_empty() {
        // Scanning left/right across the line being typed.
        let e = if (ms / 500) % 2 == 0 { ">.<" } else { "<.>" };
        (e, "reading\u{2026}", Style::new().fg(Color::White).bold())
    } else if ms % 3200 < 180 {
        ("-.-", "", Style::new().fg(Color::White))
    } else {
        ("o.o", "", Style::new().fg(Color::White))
    };

    let label_span = if label.is_empty() {
        Span::raw("")
    } else {
        Span::styled(format!("  {label}"), Style::new().fg(theme.dim).add_modifier(Modifier::ITALIC))
    };
    // The cat himself is always white, in every theme. Compact glyphs,
    // centered horizontally and shifted one cell right of dead-center.
    let pad = " ".repeat((area.width.saturating_sub(7) / 2 + 1) as usize);
    let lines = vec![
        Line::from(vec![
            Span::raw(pad.clone()),
            Span::styled(" /\\_/\\", Style::new().fg(Color::White)),
        ]),
        Line::from(vec![
            Span::raw(pad.clone()),
            Span::styled("(", Style::new().fg(Color::White)),
            Span::styled(eyes, eye_style),
            Span::styled(")", Style::new().fg(Color::White)),
            label_span,
        ]),
        Line::from(vec![
            Span::raw(pad),
            Span::styled("  > ^ <", Style::new().fg(Color::White)),
        ]),
    ];
    f.render_widget(Paragraph::new(lines), area);
}

fn render_header(f: &mut Frame, area: Rect, app: &App) {
    let theme = theme_for(&app.config.theme);
    // Minimal one-line header + a ─ separator. No provider/key/cwd clutter.
    // The leading glyph is the effort symbol and animates per effort level
    // (low ⬥↔◆ · medium ◆↔◇ · high ◇↔◈ · xhigh/max ◈↔⬥) while thinking
    // or choosing effort.
    let kind = app.config.active_kind();
    let model = app.config.model_for(kind);
    let level = app.config.effort_level();
    let glyph = if app.animating() {
        app.animated_glyph()
    } else {
        App::effort_glyph(level)
    };

    // Right side always carries the effort indicator (glyph + level);
    // thinking/token stats sit to its left when present.
    let effort_txt = format!("{glyph} {level}");
    let right_text = if app.pending {
        format!("thinking \u{b7} {:.1}s \u{b7} {effort_txt}", app.pending_elapsed())
    } else if app.btw_pending {
        format!("btw \u{b7} {:.1}s \u{b7} {effort_txt}", app.btw_elapsed())
    } else {
        match (app.last_tokens, app.last_think_secs) {
            (Some(tok), Some(secs)) => format!("{tok} tok \u{b7} {secs:.1}s \u{b7} {effort_txt}"),
            (Some(tok), None) => format!("{tok} tok \u{b7} {effort_txt}"),
            _ => effort_txt.clone(),
        }
    };
    let right_width = right_text.chars().count() as u16 + 2;

    let mut leftspans = vec![
        Span::styled(format!("{glyph} "), Style::new().fg(theme.accent).bold()),
        Span::styled("CatCode CLI", Style::new().fg(theme.text).bold()),
    ];
    if !model.is_empty() {
        // Slide the model name (marquee) when it doesn't fit next to the
        // brand + right-side stats.
        let brand_w = 2usize + "CatCode CLI".chars().count();
        let budget = (area.width as usize)
            .saturating_sub(brand_w + 5 + right_width as usize + 1);
        let model_disp = if budget == 0 {
            String::new()
        } else {
            marquee_text(&model, budget)
        };
        leftspans.push(Span::styled(
            format!("  \u{b7}  {model_disp}"),
            Style::new().fg(theme.dim),
        ));
    } else if app.mode == Mode::Normal {
        leftspans.push(Span::styled(
            "  \u{b7}  no model",
            Style::new().fg(theme.dim),
        ));
    }
    let left_line = Line::from(leftspans);
    let left_width = left_line.width() as u16;

    if left_width + right_width + 1 <= area.width {
        let cols = Layout::horizontal([Constraint::Min(0), Constraint::Length(right_width)])
            .split(Rect::new(area.x, area.y, area.width, 1));
        f.render_widget(Paragraph::new(left_line), cols[0]);
        f.render_widget(
            Paragraph::new(Span::styled(right_text, Style::new().fg(theme.dim)))
                .alignment(Alignment::Right),
            cols[1],
        );
    } else {
        f.render_widget(Paragraph::new(left_line), Rect::new(area.x, area.y, area.width, 1));
    }

    if area.height >= 2 {
        let sep = "\u{2500}".repeat(area.width as usize);
        f.render_widget(
            Paragraph::new(Span::styled(sep, Style::new().fg(theme.dim))),
            Rect::new(area.x, area.y + 1, area.width, 1),
        );
    }
}


fn render_main(f: &mut Frame, area: Rect, app: &App) {
    let theme = theme_for(&app.config.theme);
    let block = Block::default().padding(Padding::new(2, 2, 1, 0));

    // Block padding is 2 left + 2 right; wrap to what's actually usable so
    // wrapped rows can be counted exactly (no mid-line clipping at the edge).
    let content_width = area.width.saturating_sub(4).max(1) as usize;

    let mut lines: Vec<Line> = if app.lines.is_empty() {
        welcome_lines(theme, content_width)
    } else {
        chat_lines(app, content_width)
    };

    // Visible window: pinned to the bottom normally (scroll_offset == 0);
    // otherwise the window ends `scroll_offset` wrapped lines above the end.
    // Usable rows = height - top padding (1); no border in the minimal layout.
    let usable = area.height.saturating_sub(1) as usize;
    if lines.len() > usable && usable > 0 {
        let total = lines.len();
        let end = if app.scroll_offset == 0 {
            total
        } else {
            total
                .saturating_sub(app.scroll_offset)
                .max(usable.min(total))
        };
        let start = end.saturating_sub(usable);
        lines = lines[start..end].to_vec();
    }

    f.render_widget(
        Paragraph::new(lines)
            .block(block)
            .wrap(Wrap { trim: false }),
        area,
    );
}

fn render_input(f: &mut Frame, area: Rect, app: &App) {
    let theme = theme_for(&app.config.theme);
    app.push_hit(area.x, area.y, area.width, area.height, HitAction::InputBox(area.x + 1, area.y + 1));
    let active = app.mode == Mode::Normal;
    let border_color = if active { theme.accent } else { theme.dim };
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::new().fg(border_color));

    let inner_w = area.width.saturating_sub(2).max(1) as usize;
    let inner_h = area.height.saturating_sub(2).max(1) as usize;

    let mut lines: Vec<Line> = if app.pending {
        vec![Line::from(Span::styled(
            format!("{} thinking\u{2026}", app.animated_glyph()),
            Style::new().fg(theme.dim),
        ))]
    } else if app.input.is_empty() {
        vec![Line::from(vec![
            Span::styled("\u{203a} ", Style::new().fg(theme.user).bold()),
            Span::styled(
                marquee_text(
                    "type a prompt... (Enter sends \u{b7} / for commands)",
                    inner_w.saturating_sub(2).max(1),
                ),
                Style::new().fg(theme.dim),
            ),
        ])]
    } else {
        let wrapped = wrap_text(
            "\u{203a} ",
            Style::new().fg(theme.user).bold(),
            &app.input,
            inner_w,
            Style::new().fg(theme.text),
        );
        let skip = wrapped.len().saturating_sub(inner_h);
        wrapped.into_iter().skip(skip).collect()
    };

    // Visible text cursor at app.cursor (chat mode, no modal open).
    if active
        && !app.pending
        && app.picker.is_none()
        && app.effort_picker.is_none()
        && app.theme_picker.is_none()
        && app.reset.is_none()
        && !app.settings_open
        && !app.agents_open
        && !app.skills_open
        && !app.mcp_open
    {
        let total_chars = app.input.chars().count();
        let cpos = app.cursor.min(total_chars);
        let before: String = app.input.chars().take(cpos).collect();
        let (row_in_all, col_in_line): (usize, usize) = if before.is_empty() {
            (0, 2) // right after the "› " marker
        } else {
            let blines = wrap_text("\u{203a} ", Style::new(), &before, inner_w, Style::new());
            let last_w = blines.last().map(|l| l.width()).unwrap_or(0);
            (blines.len().saturating_sub(1), last_w)
        };
        let total_lines = if app.input.is_empty() {
            1
        } else {
            wrap_text("\u{203a} ", Style::new(), &app.input, inner_w, Style::new()).len()
        };
        let visible_skip = total_lines.saturating_sub(inner_h);
        let row = row_in_all.saturating_sub(visible_skip);
        let max_x = area.x + area.width.saturating_sub(2);
        let cx = (area.x + 1 + col_in_line as u16).min(max_x);
        let cy = (area.y + 1 + row as u16).min(area.y + area.height.saturating_sub(2));
        f.set_cursor_position((cx, cy));
    }

    if lines.is_empty() {
        lines.push(Line::from(""));
    }
    f.render_widget(
        Paragraph::new(lines).block(block).wrap(Wrap { trim: false }),
        area,
    );
}

fn render_status(f: &mut Frame, area: Rect, app: &App) {
    let theme = theme_for(&app.config.theme);
    // Minimal bottom line: animated glyph + state/hint on the left,
    // cumulative token count on the right. No provider/key info.
    let right_text = if !app.pending && app.total_tokens > 0 {
        format!("{} tok total", app.total_tokens)
    } else {
        String::new()
    };
    let right_w = right_text.chars().count() as u16;
    let avail = area
        .width
        .saturating_sub(right_w + if right_w > 0 { 3 } else { 0 })
        .max(1) as usize;

    let gray = Style::new().fg(theme.dim);
    let (glyph, text, style): (&str, String, Style) = if app.pending {
        (
            app.animated_glyph(),
            marquee_text(
                "thinking\u{2026} \u{b7} Esc to cancel",
                avail.saturating_sub(2).max(1),
            ),
            gray,
        )
    } else if app.btw_pending {
        (
            app.animated_glyph(),
            marquee_text(
                "answering btw\u{2026} \u{b7} Esc to cancel",
                avail.saturating_sub(2).max(1),
            ),
            gray,
        )
    } else if app.scroll_offset > 0 {
        (
            "\u{2191}",
            fit_head(
                &format!("{} lines above \u{b7} PgDn to bottom", app.scroll_offset),
                avail.saturating_sub(2).max(1),
            ),
            gray,
        )
    } else if let Some(hint) = app.idle_hint() {
        (
            "\u{25c7}",
            marquee_text(hint, avail.saturating_sub(2).max(1)),
            gray.add_modifier(Modifier::ITALIC),
        )
    } else if app.mode == Mode::Setup {
        let hints = "Tab provider \u{b7} \u{2191}\u{2193} field \u{b7} Enter save \u{b7} Esc skip";
        if hints.chars().count() <= avail {
            ("\u{25c7}", hints.to_string(), gray)
        } else {
            ("\u{25c7}", fit_head(&app.status, avail), gray)
        }
    } else if !app.status.trim().is_empty() {
        let style = if app.status.starts_with("Request failed") {
            Style::new().fg(theme.error)
        } else {
            gray
        };
        (
            "\u{25c7}",
            marquee_text(&app.status, avail.saturating_sub(2).max(1)),
            style,
        )
    } else {
        ("\u{25c7}", String::new(), gray)
    };

    let left = Line::from(vec![
        Span::styled(format!("{glyph} "), Style::new().fg(theme.accent)),
        Span::styled(text, style),
    ]);

    if right_w > 0 && (left.width() as u16) + right_w + 3 <= area.width {
        let cols = Layout::horizontal([Constraint::Min(0), Constraint::Length(right_w)])
            .split(area);
        f.render_widget(Paragraph::new(left), cols[0]);
        f.render_widget(
            Paragraph::new(Span::styled(right_text, Style::new().fg(theme.dim)))
                .alignment(Alignment::Right),
            cols[1],
        );
    } else {
        f.render_widget(Paragraph::new(left), area);
    }
}

/// Provider tabs as a scrolling window around the selected provider
/// (12 providers don't fit on one row; … marks the hidden sides).
fn provider_tab_spans(
    theme: &Theme,
    config: &crate::config::Config,
    selected: ProviderKind,
    budget: usize,
) -> Vec<Span<'static>> {
    let all = config.provider_kinds();
    let sel = all.iter().position(|k| *k == selected).unwrap_or(0);
    let widths: Vec<usize> = all
        .iter()
        .map(|k| k.label(config).chars().count() + 2)
        .collect();
    // Reserve room for "Provider  " prefix and the "…" markers.
    let mut avail = budget.saturating_sub(10).saturating_sub(4);
    if avail < widths[sel] {
        avail = widths[sel];
    }
    let (mut start, mut end, mut used) = (sel, sel + 1, widths[sel]);
    loop {
        let mut grown = false;
        if end < all.len() && used + 2 + widths[end] <= avail {
            used += 2 + widths[end];
            end += 1;
            grown = true;
        }
        if start > 0 && used + 2 + widths[start - 1] <= avail {
            used += 2 + widths[start - 1];
            start -= 1;
            grown = true;
        }
        if !grown {
            break;
        }
    }

    let mut spans = vec![Span::styled("Provider  ", Style::new().fg(theme.dim))];
    if start > 0 {
        spans.push(Span::styled("\u{2026} ", Style::new().fg(theme.dim)));
    }
    for (i, kind) in all.iter().enumerate().take(end).skip(start) {
        let style = if *kind == selected {
            Style::new().fg(Color::Black).bg(theme.accent).add_modifier(Modifier::BOLD)
        } else {
            Style::new().fg(theme.dim)
        };
        spans.push(Span::styled(format!("[{}]", kind.label(config)), style));
        if i + 1 < end {
            spans.push(Span::raw("  "));
        }
    }
    if end < all.len() {
        spans.push(Span::styled(" \u{2026}", Style::new().fg(theme.dim)));
    }
    spans
}

fn render_setup(f: &mut Frame, area: Rect, app: &App) {
    let theme = theme_for(&app.config.theme);
    let width = (((area.width as u32) * 72) / 100) as u16;
    let width = width.clamp(44, 76).min(area.width);
    // 19 inner rows (3 fields + 2-line description/hints) + 2 border rows.
    let height = 21u16.min(area.height);
    let x = area.x + area.width.saturating_sub(width) / 2;
    let y = area.y + area.height.saturating_sub(height) / 2;
    let rect = Rect::new(x, y, width, height);

    // Blank out whatever is behind the modal.
    f.render_widget(Clear, rect);

    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::new().fg(theme.accent))
        .title(Span::styled(
            " API Setup ",
            Style::new().fg(theme.accent).bold(),
        ));
    let inner = block.inner(rect);
    f.render_widget(block, rect);

    let rows = Layout::vertical([
        Constraint::Length(1), // provider tabs
        Constraint::Length(2), // provider description (wrapped)
        Constraint::Length(1), // gap
        Constraint::Length(1), // api key label
        Constraint::Length(3), // api key field
        Constraint::Length(1), // base url label
        Constraint::Length(3), // base url field
        Constraint::Length(1), // model label
        Constraint::Length(3), // model field
        Constraint::Length(1), // error / tip
        Constraint::Min(1),    // keybindings
    ])
    .split(inner);
    let field_inner_w = inner.width.saturating_sub(2).max(1) as usize;

    let setup = &app.setup;

    // Provider tabs (windowed around the selected one).
    let tab_spans = provider_tab_spans(
        theme,
        &app.config,
        setup.provider,
        rows[0].width.saturating_sub(2) as usize,
    );
    f.render_widget(Paragraph::new(Line::from(tab_spans)), rows[0]);
    f.render_widget(
        Paragraph::new(Span::styled(
            setup.provider.description(),
            Style::new().fg(theme.dim),
        ))
        .wrap(Wrap { trim: false }),
        rows[1],
    );

    // API key field.
    let key_active = setup.field == SetupField::Key;
    f.render_widget(field_label(theme, "API key", key_active), rows[3]);
    let key_text = if setup.key_input.is_empty() {
        Line::from(Span::styled(
            "paste or type your API key",
            Style::new().fg(theme.dim),
        ))
    } else {
        Line::from(Span::styled(
            tail_fit(&"\u{2022}".repeat(setup.key_input.chars().count()), field_inner_w),
            Style::new().fg(theme.text),
        ))
    };
    f.render_widget(
        Paragraph::new(key_text).block(
            field_block(theme, key_active).title(Span::styled(
                "key",
                Style::new().fg(if key_active { theme.accent } else { theme.dim }),
            )),
        ),
        rows[4],
    );

    // Base URL field.
    let url_active = setup.field == SetupField::BaseUrl;
    f.render_widget(field_label(theme, "Base URL", url_active), rows[5]);
    let url_text = if setup.base_url_input.is_empty() {
        Line::from(Span::styled(
            "https://... (required for Custom)",
            Style::new().fg(theme.dim),
        ))
    } else {
        Line::from(Span::raw(tail_fit(&setup.base_url_input, field_inner_w)))
    };
    f.render_widget(
        Paragraph::new(url_text).block(
            field_block(theme, url_active).title(Span::styled(
                "url",
                Style::new().fg(if url_active { theme.accent } else { theme.dim }),
            )),
        ),
        rows[6],
    );

    // Model field.
    let model_active = setup.field == SetupField::Model;
    f.render_widget(field_label(theme, "Model", model_active), rows[7]);
    let model_text = if setup.model_input.is_empty() {
        Line::from(Span::styled(
            "model name (required for Custom)",
            Style::new().fg(theme.dim),
        ))
    } else {
        Line::from(Span::raw(tail_fit(&setup.model_input, field_inner_w)))
    };
    f.render_widget(
        Paragraph::new(model_text).block(
            field_block(theme, model_active).title(Span::styled(
                "model",
                Style::new().fg(if model_active { theme.accent } else { theme.dim }),
            )),
        ),
        rows[8],
    );

    // Error line, or a friendly tip when there is no error.
    let (error_text, error_style) = match &setup.error {
        Some(err) => (format!("\u{2717} {err}"), Style::new().fg(theme.error).bold()),
        None => (
            "Tip: keys stored locally (plaintext TOML).".to_string(),
            Style::new().fg(theme.dim),
        ),
    };
    f.render_widget(
        Paragraph::new(Span::styled(error_text, error_style)).wrap(Wrap { trim: false }),
        rows[9],
    );

    // Keybinding hints.
    f.render_widget(
        Paragraph::new(Span::styled(
            "Tab/Shift+Tab: provider \u{b7} \u{2191}\u{2193}: field \u{b7} Enter: save \u{b7} Esc: skip",
            Style::new().fg(theme.dim),
        ))
        .wrap(Wrap { trim: false }),
        rows[10],
    );
}

fn field_label(theme: &Theme, name: &str, active: bool) -> Paragraph<'static> {
    let (marker, style) = if active {
        (
            format!("\u{25b8} {name}"),
            Style::new().fg(theme.accent).add_modifier(Modifier::BOLD),
        )
    } else {
        (format!("  {name}"), Style::new().fg(theme.dim))
    };
    Paragraph::new(Line::from(Span::styled(marker, style)))
}

fn field_block(theme: &Theme, active: bool) -> Block<'static> {
    let color = if active { theme.accent } else { theme.dim };
    Block::default()
        .borders(Borders::ALL)
        .border_style(Style::new().fg(color))
}

fn welcome_lines(theme: &Theme, width: usize) -> Vec<Line<'static>> {
    wrap_text(
        "",
        Style::new(),
        "\u{25c7}  type a prompt, or / for commands",
        width,
        Style::new().fg(theme.dim).add_modifier(Modifier::ITALIC),
    )
}

fn chat_lines(app: &App, width: usize) -> Vec<Line<'static>> {
    let theme = theme_for(&app.config.theme);
    let mut lines = Vec::new();
    for (i, msg) in app.lines.iter().enumerate() {
        if i > 0 {
            lines.push(Line::from(""));
        }
        let (prefix, label_style, text_style, code_style) = match msg.kind {
            LineKind::User => (
                "\u{203a} ",
                Style::new().fg(theme.text).bold(),
                Style::new().fg(theme.text),
                Style::new().fg(theme.text),
            ),
            LineKind::Assistant => (
                "\u{25c6} ",
                Style::new().fg(theme.accent).bold(),
                Style::new().fg(theme.text),
                Style::new().fg(theme.user),
            ),
            LineKind::Error => (
                "\u{2717} ",
                Style::new().fg(theme.error).bold(),
                Style::new().fg(theme.error),
                Style::new().fg(theme.error),
            ),
            LineKind::Info => (
                "\u{25cf} ",
                Style::new().fg(theme.dim),
                Style::new().fg(theme.dim),
                Style::new().fg(theme.dim),
            ),
            LineKind::Btw => (
                "\u{2194} ",
                Style::new().fg(theme.user).bold(),
                Style::new().fg(theme.text),
                Style::new().fg(theme.user),
            ),
        };
        lines.extend(wrap_message(
            prefix,
            label_style,
            &msg.text,
            width,
            text_style,
            code_style,
        ));
    }
    // Letter-by-letter reveal of the latest reply (full text is already
    // in history; only its appearance is paced).
    if let Some(full) = &app.streaming_text {
        let partial: String = full.chars().take(app.streamed_chars()).collect();
        if !partial.is_empty() {
            if !lines.is_empty() {
                lines.push(Line::from(""));
            }
            lines.extend(wrap_message(
                "\u{25c6} ",
                Style::new().fg(theme.accent).bold(),
                &partial,
                width,
                Style::new().fg(theme.text),
                Style::new().fg(theme.user),
            ));
        }
    }
    lines
}

/// Clean AI output for rendering: strip ANSI escapes and control chars,
/// drop zero-width joiners/variation selectors (they make emoji sequences
/// render as a row of tofu/wide boxes), normalize NBSP, expand tabs.
fn sanitize_chat_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    let mut col = 0usize;
    while let Some(c) = chars.next() {
        match c {
            '\n' => {
                out.push('\n');
                col = 0;
            }
            '\t' => {
                let n = 4 - (col % 4);
                for _ in 0..n {
                    out.push(' ');
                }
                col += n;
            }
            '\r' => {}
            '\u{1b}' => {
                // Swallow the whole escape sequence (CSI … final byte, or one char).
                if chars.peek() == Some(&'[') {
                    chars.next();
                    for nc in chars.by_ref() {
                        if ('\u{40}'..='\u{7e}').contains(&nc) {
                            break;
                        }
                    }
                } else {
                    chars.next();
                }
            }
            '\u{a0}' => {
                out.push(' ');
                col += 1;
            }
            // Zero-width space/joiners, variation selectors, keycap combiner:
            // keeping them breaks terminal cell widths for emoji.
            '\u{200b}' | '\u{200c}' | '\u{200d}' | '\u{fe0e}' | '\u{fe0f}' | '\u{20e3}' => {}
            c if c.is_control() => {}
            c => {
                out.push(c);
                col += UnicodeWidthChar::width(c).unwrap_or(0);
            }
        }
    }
    out
}

/// Render one chat message: the `◆`-style marker appears ONCE (first visual
/// line), continuations align under an indent. Fenced code blocks lose their
/// ``` fences and render indented in `code_style` (opening fence language
/// becomes a dim label); inline `code` spans lose backticks and take
/// `code_style`. Wrapping is by terminal cell width, so wide emoji wrap
/// correctly instead of overflowing.
fn wrap_message(
    prefix: &str,
    prefix_style: Style,
    text: &str,
    width: usize,
    style: Style,
    code_style: Style,
) -> Vec<Line<'static>> {
    let prefix_w = UnicodeWidthStr::width(prefix);
    let indent = " ".repeat(prefix_w);
    let clean = sanitize_chat_text(text);
    let mut out: Vec<Line<'static>> = Vec::new();
    let mut first_line = true;
    let mut in_fence = false;

    // Emit one wrapped chunk of (char, style) cells with the right label.
    fn chunk_line(
        label: String,
        label_style: Style,
        chunk: &[(char, Style)],
    ) -> Line<'static> {
        let mut spans = vec![Span::styled(label, label_style)];
        let mut cur = String::new();
        let mut cur_style: Option<Style> = None;
        for (ch, st) in chunk {
            if cur_style == Some(*st) {
                cur.push(*ch);
            } else {
                if !cur.is_empty() {
                    spans.push(Span::styled(std::mem::take(&mut cur), cur_style.unwrap()));
                }
                cur_style = Some(*st);
                cur.push(*ch);
            }
        }
        if !cur.is_empty() {
            spans.push(Span::styled(cur, cur_style.unwrap()));
        }
        Line::from(spans)
    }

    for para in clean.split('\n') {
        let trimmed = para.trim_start();
        if let Some(rest) = trimmed.strip_prefix("```") {
            if !in_fence {
                in_fence = true;
                let lang = rest.trim();
                if !lang.is_empty() {
                    let label = if first_line { prefix.to_string() } else { indent.clone() };
                    let cells: Vec<(char, Style)> =
                        lang.chars().map(|c| (c, code_style.add_modifier(Modifier::DIM))).collect();
                    out.push(chunk_line(label, prefix_style, &cells));
                    first_line = false;
                }
            } else {
                in_fence = false;
            }
            continue;
        }

        // Build (char, style) cells for this paragraph.
        let mut flat: Vec<(char, Style)> = Vec::new();
        if in_fence {
            flat.extend("  ".chars().map(|c| (c, code_style)));
            flat.extend(para.chars().map(|c| (c, code_style)));
        } else {
            let mut in_code = false;
            for seg in para.split('`') {
                let s = if in_code { code_style } else { style };
                flat.extend(seg.chars().map(|c| (c, s)));
                in_code = !in_code;
            }
        }
        if flat.is_empty() {
            out.push(Line::from(""));
            continue;
        }

        // Width-aware word wrap over the styled cells.
        let avail = width.saturating_sub(prefix_w).max(1);
        let mut rest: &[(char, Style)] = &flat;
        loop {
            let total: usize = rest.iter().map(|(c, _)| UnicodeWidthChar::width(*c).unwrap_or(0)).sum();
            if total <= avail {
                let label = if first_line { prefix.to_string() } else { indent.clone() };
                out.push(chunk_line(label, prefix_style, rest));
                first_line = false;
                break;
            }
            let mut w = 0usize;
            let mut take = 0usize;
            let mut last_space: Option<usize> = None;
            for (i, (ch, _)) in rest.iter().enumerate() {
                let cw = UnicodeWidthChar::width(*ch).unwrap_or(0);
                if w + cw > avail {
                    break;
                }
                w += cw;
                take = i + 1;
                if *ch == ' ' {
                    last_space = Some(i);
                }
            }
            if take == 0 {
                take = 1; // a single glyph wider than the available cells
            }
            let (chunk, next) = match last_space {
                Some(sp) if sp > 0 => (&rest[..sp], &rest[sp + 1..]),
                _ => (&rest[..take], &rest[take..]),
            };
            let label = if first_line { prefix.to_string() } else { indent.clone() };
            out.push(chunk_line(label, prefix_style, chunk));
            first_line = false;
            rest = next;
            if rest.is_empty() {
                break;
            }
        }
    }
    out
}

/// Word-wrap `text` to `width` columns (counted in chars, which matches
/// terminal cells for the Latin/box-drawing text this app renders).
/// `prefix` styles the first row of each paragraph; continuations indent.
fn wrap_text(
    prefix: &str,
    prefix_style: Style,
    text: &str,
    width: usize,
    style: Style,
) -> Vec<Line<'static>> {
    let prefix_w = prefix.chars().count();
    let indent = " ".repeat(prefix_w);
    let mut out = Vec::new();
    for para in text.split('\n') {
        if para.is_empty() {
            out.push(Line::from(""));
            continue;
        }
        let mut rest = para;
        let mut first = true;
        loop {
            let label_w = if first { prefix_w } else { indent.len() };
            let avail = width.saturating_sub(label_w).max(1);
            let chars: Vec<char> = rest.chars().collect();
            let label = if first {
                prefix.to_string()
            } else {
                indent.clone()
            };
            if chars.len() <= avail {
                out.push(Line::from(vec![
                    Span::styled(label, prefix_style),
                    Span::styled(rest.to_string(), style),
                ]));
                break;
            }
            let head: String = chars[..avail].iter().collect();
            let take = match head.rfind(' ') {
                Some(byte_idx) => {
                    let n = head[..byte_idx].chars().count();
                    if n == 0 { avail } else { n }
                }
                None => avail,
            };
            let chunk: String = chars[..take].iter().collect();
            out.push(Line::from(vec![
                Span::styled(label, prefix_style),
                Span::styled(chunk.clone(), style),
            ]));
            rest = rest[chunk.len()..].trim_start_matches(' ');
            if rest.is_empty() {
                break;
            }
            first = false;
        }
    }
    out
}

/// Last `max` chars of `text` (for single-line fields that must show the tail).
fn tail_fit(text: &str, max: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= max {
        return text.to_string();
    }
    chars[chars.len() - max..].iter().collect()
}

fn render_arg_suggestions(f: &mut Frame, area: Rect, app: &App, sugg: &[ArgSuggestion]) {
    let theme = theme_for(&app.config.theme);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::new().fg(theme.dim));
    let inner = block.inner(area);
    f.render_widget(block, area);

    let vis = (inner.height as usize).max(1);
    let hl = app.arg_highlight.min(sugg.len().saturating_sub(1));
    let start = if hl >= vis { hl - vis + 1 } else { 0 };
    let cmd = app
        .input
        .split_whitespace()
        .next()
        .unwrap_or("")
        .trim_start_matches('/');
    let inner_w = inner.width as usize;

    let mut lines = Vec::new();
    for (i, s) in sugg.iter().enumerate().skip(start).take(vis) {
        let selected = i == hl;
        let marker = if selected { "\u{203a} " } else { "  " };
        let desc_part = if s.desc.is_empty() {
            String::new()
        } else {
            format!("  {}", s.desc)
        };
        let label_budget = inner_w
            .saturating_sub(2)
            .saturating_sub(desc_part.chars().count())
            .max(1);
        let label_style = if selected {
            Style::new().fg(Color::Black).bg(theme.accent).add_modifier(Modifier::BOLD)
        } else if cmd == "theme" {
            Style::new().fg(theme_for(&s.label).accent)
        } else {
            Style::new().fg(theme.text)
        };
        let desc_style = if selected {
            label_style
        } else {
            Style::new().fg(theme.dim)
        };
        app.push_hit(
            inner.x,
            inner.y + lines.len() as u16,
            inner.width,
            1,
            HitAction::ArgSuggest(i),
        );
        lines.push(Line::from(vec![
            Span::styled(format!("{marker}{}", fit_head(&s.label, label_budget)), label_style),
            Span::styled(desc_part, desc_style),
        ]));
    }
    f.render_widget(Paragraph::new(lines), inner);
}

fn render_suggestions(f: &mut Frame, area: Rect, app: &App, sugg: &[&'static crate::app::CommandSpec]) {
    let theme = theme_for(&app.config.theme);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::new().fg(theme.dim));
    let inner = block.inner(area);
    f.render_widget(block, area);

    let vis = (inner.height as usize).max(1);
    let hl = app.cmd_highlight.min(sugg.len().saturating_sub(1));
    let start = if hl >= vis { hl - vis + 1 } else { 0 };

    let mut lines = Vec::new();
    for (i, spec) in sugg.iter().enumerate().skip(start).take(vis) {
        let selected = i == hl;
        let text = fit_head(
            &format!("/{:<8} {}", spec.name, spec.desc),
            inner.width as usize,
        );
        let style = if selected {
            Style::new().fg(Color::Black).bg(theme.accent).add_modifier(Modifier::BOLD)
        } else {
            Style::new().fg(theme.text)
        };
        app.push_hit(
            inner.x,
            inner.y + lines.len() as u16,
            inner.width,
            1,
            HitAction::CmdSuggest(i),
        );
        lines.push(Line::from(Span::styled(format!(" {text}"), style)));
    }
    f.render_widget(Paragraph::new(lines), inner);
}

fn render_model_picker(f: &mut Frame, area: Rect, app: &App) {
    let theme = theme_for(&app.config.theme);
    let Some(picker) = &app.picker else { return };
    let visible = app.picker_visible();
    let list_rows = visible.len().clamp(1, 8);
    let width = (((area.width as u32) * 60) / 100) as u16;
    let width = width.clamp(36, 64).min(area.width);
    let height = (list_rows as u16 + 6).min(area.height);
    let x = area.x + area.width.saturating_sub(width) / 2;
    let y = area.y + area.height.saturating_sub(height) / 2;
    let rect = Rect::new(x, y, width, height);

    f.render_widget(Clear, rect);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::new().fg(theme.accent))
        .title(Span::styled(
            " Models ",
            Style::new().fg(theme.accent).bold(),
        ));
    let inner = block.inner(rect);
    f.render_widget(block, rect);

    let rows = Layout::vertical([
        Constraint::Length(1),                 // provider tabs
        Constraint::Length(1),                 // filter
        Constraint::Length(1),                 // gap
        Constraint::Length(list_rows as u16),  // models
        Constraint::Min(1),                    // hints
    ])
    .split(inner);

    // Provider tabs (windowed, Tab/Shift+Tab switches like setup).
    let tab_spans = provider_tab_spans(
        theme,
        &app.config,
        picker.provider,
        rows[0].width.saturating_sub(2) as usize,
    );
    f.render_widget(Paragraph::new(Line::from(tab_spans)), rows[0]);

    // Filter line with a block cursor.
    let filter_line = Line::from(vec![
        Span::styled("Filter: ", Style::new().fg(theme.dim)),
        Span::styled(picker.filter.clone(), Style::new().fg(theme.text)),
        Span::styled("\u{2588}", Style::new().fg(theme.user)),
    ]);
    f.render_widget(Paragraph::new(filter_line), rows[1]);

    // Model list (windowed around the selection).
    let hl = picker.selected.min(visible.len().saturating_sub(1));
    let start = if hl >= list_rows { hl - list_rows + 1 } else { 0 };
    let current = app.config.provider(picker.provider).model.trim().to_string();
    let mut lines: Vec<Line> = Vec::new();
    if visible.is_empty() {
        lines.push(Line::from(Span::styled(
            "  (type a model name in Filter)",
            Style::new().fg(theme.dim),
        )));
    }
    for (i, m) in visible.iter().enumerate().skip(start).take(list_rows) {
        let selected = i == hl;
        let marker = if selected { "\u{203a} " } else { "  " };
        let text = format!("{marker}{m}");
        let mut spans = vec![Span::styled(
            text,
            if selected {
                Style::new().fg(Color::Black).bg(theme.accent).add_modifier(Modifier::BOLD)
            } else {
                Style::new().fg(theme.text)
            },
        )];
        if *m == current && !current.is_empty() {
            spans.push(Span::styled(
                "  \u{25cf}",
                Style::new().fg(if selected { Color::Black } else { theme.accent }),
            ));
        }
        app.push_hit(
            rows[3].x,
            rows[3].y + lines.len() as u16,
            rows[3].width,
            1,
            HitAction::ModelItem(i),
        );
        lines.push(Line::from(spans));
    }
    f.render_widget(Paragraph::new(lines), rows[3]);

    f.render_widget(
        Paragraph::new(Span::styled(
            "\u{2191}\u{2193}: choose \u{b7} Tab: provider \u{b7} Enter: select \u{b7} Esc: close",
            Style::new().fg(theme.dim),
        ))
        .wrap(Wrap { trim: false }),
        rows[4],
    );
}

/// First `max` chars of `text`, ellipsized when truncated.
fn fit_head(text: &str, max: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= max {
        return text.to_string();
    }
    if max <= 1 {
        return "\u{2026}".to_string();
    }
    let head: String = chars[..max - 1].iter().collect();
    format!("{head}\u{2026}")
}

fn render_reset_modal(f: &mut Frame, area: Rect, app: &App) {
    let theme = theme_for(&app.config.theme);
    let Some(state) = &app.reset else { return };
    let width = 48u16.min(area.width);
    let height = match state.stage {
        ResetStage::Entry => 8,
        ResetStage::Confirm => 9,
    }
    .min(area.height);
    let x = area.x + area.width.saturating_sub(width) / 2;
    let y = area.y + area.height.saturating_sub(height) / 2;
    let rect = Rect::new(x, y, width, height);
    let inner_w = rect.width.saturating_sub(2).max(1) as usize;

    f.render_widget(Clear, rect);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::new().fg(theme.accent))
        .title(Span::styled(
            " Factory Reset ",
            Style::new().fg(theme.accent).bold(),
        ));
    let inner = block.inner(rect);
    f.render_widget(block, rect);

    let lines: Vec<Line> = match state.stage {
        ResetStage::Entry => {
            let slots: Vec<&str> = (0..4)
                .map(|i| if i < state.input.len() { "\u{2022}" } else { "\u{25cb}" })
                .collect();
            let mut code_spans = vec![
                Span::styled("  ", Style::new()),
                Span::styled(
                    format!("{} ", slots.join(" ")),
                    Style::new().fg(theme.user).bold(),
                ),
            ];
            if state.input.len() < 4 {
                code_spans.push(Span::styled(
                    "\u{258c}",
                    Style::new().fg(theme.user),
                ));
            }
            let (msg, style) = match &state.error {
                Some(err) => (
                    format!("\u{2717} {err}"),
                    Style::new().fg(theme.error).bold(),
                ),
                None => (
                    "Digits only \u{b7} Esc cancels".to_string(),
                    Style::new().fg(theme.dim),
                ),
            };
            vec![
                Line::from(Span::styled(
                    "Enter the 4-digit reset code to continue.",
                    Style::new().fg(theme.text),
                )),
                Line::from(""),
                Line::from(code_spans),
                Line::from(""),
                Line::from(Span::styled(fit_head(&msg, inner_w), style)),
            ]
        }
        ResetStage::Confirm => {
            let opt = |selected: bool| {
                if selected {
                    Style::new().fg(Color::Black).bg(theme.accent).add_modifier(Modifier::BOLD)
                } else {
                    Style::new().fg(theme.dim)
                }
            };
            vec![
                Line::from(Span::styled(
                    "Erase all settings and API keys?",
                    Style::new().fg(theme.error).bold(),
                )),
                Line::from(Span::styled(
                    "You will return to first-time setup.",
                    Style::new().fg(theme.text),
                )),
                Line::from(""),
                Line::from(vec![
                    Span::styled("[Yes]", opt(state.confirm_yes)),
                    Span::raw("   "),
                    Span::styled("[No]", opt(!state.confirm_yes)),
                ]),
                Line::from(""),
                Line::from(Span::styled(
                    fit_head(
                        "\u{2190}\u{2192} choose \u{b7} Enter confirm \u{b7} Esc cancel",
                        inner_w,
                    ),
                    Style::new().fg(theme.dim),
                )),
            ]
        }
    };
    if state.stage == ResetStage::Confirm {
        // Options line is the 4th rendered line inside the border.
        app.push_hit(inner.x, inner.y + 3, 5, 1, HitAction::ResetYes);
        app.push_hit(inner.x + 8, inner.y + 3, 4, 1, HitAction::ResetNo);
    }
    f.render_widget(
        Paragraph::new(lines).wrap(Wrap { trim: false }),
        inner,
    );
}

fn render_tabs(f: &mut Frame, area: Rect, app: &App) {
    let theme = theme_for(&app.config.theme);
    let mut spans: Vec<Span> = Vec::new();
    let mut used = 0usize;
    let mut x_cursor = area.x;
    for (i, session) in app.sessions.iter().enumerate() {
        let active = i == app.active_tab;
        let glyph = if active { "\u{25c6}" } else { "\u{25c7}" };
        let label = format!(" {glyph} {} ", fit_head(&session.title, 18));
        let w = label.chars().count() + 2; // label + ✕ + trailing space
        if used + w > area.width as usize && i > 0 {
            break;
        }
        let style = if active {
            Style::new().fg(Color::Black).bg(theme.accent).add_modifier(Modifier::BOLD)
        } else {
            Style::new().fg(theme.dim)
        };
        let label_w = label.chars().count() as u16;
        app.push_hit(x_cursor, area.y, label_w, 1, HitAction::ChatTab(i));
        app.push_hit(
            x_cursor + label_w,
            area.y,
            1,
            1,
            HitAction::ChatTabClose(i),
        );
        x_cursor += w as u16;
        spans.push(Span::styled(label, style));
        let close_style = if active {
            Style::new().fg(theme.error).bg(theme.accent).add_modifier(Modifier::BOLD)
        } else {
            Style::new().fg(theme.error)
        };
        spans.push(Span::styled("\u{2715}", close_style));
        spans.push(Span::raw(" "));
        used += w;
    }
    f.render_widget(Paragraph::new(Line::from(spans)), area);
}

fn render_settings_modal(f: &mut Frame, area: Rect, app: &App) {
    let theme = theme_for(&app.config.theme);
    let width = 48u16.min(area.width);
    let height = 10u16.min(area.height);
    let x = area.x + area.width.saturating_sub(width) / 2;
    let y = area.y + area.height.saturating_sub(height) / 2;
    let rect = Rect::new(x, y, width, height);

    f.render_widget(Clear, rect);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::new().fg(theme.accent))
        .title(Span::styled(
            " Settings ",
            Style::new().fg(theme.accent).bold(),
        ));
    let inner = block.inner(rect);
    f.render_widget(block, rect);

    let kind = app.config.active_kind();
    let model = app.config.model_for(kind);
    let theme_name = if app.config.theme.trim().is_empty() {
        "mono".to_string()
    } else {
        app.config.theme.clone()
    };
    let memory_val = format!(
        "{} ({} facts)",
        if app.config.memory_enabled { "on" } else { "off" },
        app.config.memory.len()
    );
    let rows: [(&str, String); 6] = [
        ("Model", if model.is_empty() { "not set".to_string() } else { model }),
        ("Effort", app.config.effort_level().to_string()),
        ("API keys", kind.label(&app.config)),
        ("Memory", memory_val),
        ("Theme", theme_name),
        ("Factory reset", "erase everything".to_string()),
    ];

    let mut lines: Vec<Line> = Vec::new();
    for (i, (label, value)) in rows.iter().enumerate() {
        let selected = i == app.settings_selected;
        let marker = if selected { "\u{203a} " } else { "  " };
        let line_text = format!("{marker}{label}");
        let style = if selected {
            Style::new().fg(Color::Black).bg(theme.accent).add_modifier(Modifier::BOLD)
        } else {
            Style::new().fg(theme.text)
        };
        let vstyle = if selected { style } else { Style::new().fg(theme.dim) };
        app.push_hit(inner.x, inner.y + i as u16, inner.width, 1, HitAction::SettingsItem(i));
        lines.push(Line::from(vec![
            Span::styled(line_text, style),
            Span::styled(format!("  {value}"), vstyle),
        ]));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "\u{2191}\u{2193} choose \u{b7} Enter open \u{b7} Esc close",
        Style::new().fg(theme.dim),
    )));
    f.render_widget(
        Paragraph::new(lines).wrap(Wrap { trim: false }),
        inner,
    );
}

fn render_theme_picker(f: &mut Frame, area: Rect, app: &App) {
    let theme = theme_for(&app.config.theme);
    let Some(sel) = app.theme_picker else { return };
    let names = theme_names();
    let width = 34u16.min(area.width);
    let height = (names.len() as u16 + 4).min(area.height);
    let x = area.x + area.width.saturating_sub(width) / 2;
    let y = area.y + area.height.saturating_sub(height) / 2;
    let rect = Rect::new(x, y, width, height);

    f.render_widget(Clear, rect);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::new().fg(theme.accent))
        .title(Span::styled(
            " Theme ",
            Style::new().fg(theme.accent).bold(),
        ));
    let inner = block.inner(rect);
    f.render_widget(block, rect);

    let mut lines: Vec<Line> = Vec::new();
    for (i, name) in names.iter().enumerate() {
        let selected = i == sel;
        let marker = if selected { "\u{203a} " } else { "  " };
        let candidate = theme_for(name);
        let style = if selected {
            Style::new().fg(Color::Black).bg(theme.accent).add_modifier(Modifier::BOLD)
        } else {
            Style::new().fg(candidate.accent)
        };
        let mut spans = vec![Span::styled(format!("{marker}{name}"), style)];
        if *name == app.config.theme.trim().to_ascii_lowercase() {
            spans.push(Span::styled(
                "  \u{25cf}",
                Style::new().fg(if selected { Color::Black } else { candidate.accent }),
            ));
        }
        app.push_hit(inner.x, inner.y + i as u16, inner.width, 1, HitAction::ThemeItem(i));
        lines.push(Line::from(spans));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "\u{2191}\u{2193} choose \u{b7} Enter apply \u{b7} Esc close",
        Style::new().fg(theme.dim),
    )));
    f.render_widget(
        Paragraph::new(lines).wrap(Wrap { trim: false }),
        inner,
    );
}

fn render_agents_modal(f: &mut Frame, area: Rect, app: &App) {
    let theme = theme_for(&app.config.theme);
    let creating = app.agent_creating.is_some();
    let list_rows = if creating { 0 } else { app.agents.len().clamp(1, 8) };
    let width = 58u16.min(area.width);
    let height = if creating {
        6u16
    } else {
        list_rows as u16 + 4
    }
    .min(area.height);
    let x = area.x + area.width.saturating_sub(width) / 2;
    let y = area.y + area.height.saturating_sub(height) / 2;
    let rect = Rect::new(x, y, width, height);
    let inner_w = rect.width.saturating_sub(2).max(1) as usize;

    f.render_widget(Clear, rect);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::new().fg(theme.accent))
        .title(Span::styled(
            " Agents ",
            Style::new().fg(theme.accent).bold(),
        ));
    let inner = block.inner(rect);
    f.render_widget(block, rect);

    if let Some(name) = &app.agent_creating {
        let lines = vec![
            Line::from(Span::styled(
                "New agent name (letters, digits, -, _):",
                Style::new().fg(theme.dim),
            )),
            Line::from(vec![
                Span::styled("\u{203a} ", Style::new().fg(theme.user).bold()),
                Span::styled(name.clone(), Style::new().fg(theme.text)),
                Span::styled("\u{258c}", Style::new().fg(theme.user)),
            ]),
            Line::from(""),
            Line::from(Span::styled(
                "Enter create file \u{b7} Esc cancel",
                Style::new().fg(theme.dim),
            )),
        ];
        f.render_widget(Paragraph::new(lines), inner);
        return;
    }

    let hl = app.agents_selected.min(app.agents.len().saturating_sub(1));
    let start = if hl >= list_rows { hl - list_rows + 1 } else { 0 };
    let mut lines: Vec<Line> = Vec::new();
    for (i, agent) in app.agents.iter().enumerate().skip(start).take(list_rows) {
        let selected = i == hl;
        let is_active = if agent.is_main() {
            app.config.active_agent.trim().is_empty()
        } else {
            app.config.active_agent == agent.name
        };
        let glyph = if is_active { "\u{25cf}" } else { "\u{25c7}" };
        let marker = if selected { "\u{203a} " } else { "  " };
        let base_style = if selected {
            Style::new().fg(Color::Black).bg(theme.accent).add_modifier(Modifier::BOLD)
        } else {
            Style::new().fg(theme.text)
        };
        let dim_style = if selected { base_style } else { Style::new().fg(theme.dim) };
        let mut spans = vec![
            Span::styled(format!("{marker}{glyph} "), base_style),
            Span::styled(agent.name.clone(), base_style),
        ];
        if !agent.model.trim().is_empty() {
            spans.push(Span::styled(format!("  model:{}", agent.model), dim_style));
        }
        if !agent.effort.trim().is_empty() {
            spans.push(Span::styled(format!("  effort:{}", agent.effort), dim_style));
        }
        let src = if agent.is_main() { "built-in" } else { "file" };
        spans.push(Span::styled(format!("  {src}"), dim_style));
        app.push_hit(
            inner.x,
            inner.y + lines.len() as u16,
            inner.width,
            1,
            HitAction::AgentItem(i),
        );
        lines.push(Line::from(spans));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        fit_head(
            "Enter activate \u{b7} n new \u{b7} d delete \u{b7} r reload \u{b7} Esc close",
            inner_w,
        ),
        Style::new().fg(theme.dim),
    )));
    f.render_widget(
        Paragraph::new(lines).wrap(Wrap { trim: false }),
        inner,
    );
}

fn render_skills_modal(f: &mut Frame, area: Rect, app: &App) {
    let theme = theme_for(&app.config.theme);
    let list_rows = app.skills.len().clamp(1, 8);
    let width = 58u16.min(area.width);
    let height = (list_rows as u16 + 4).min(area.height);
    let x = area.x + area.width.saturating_sub(width) / 2;
    let y = area.y + area.height.saturating_sub(height) / 2;
    let rect = Rect::new(x, y, width, height);
    let inner_w = rect.width.saturating_sub(2).max(1) as usize;

    f.render_widget(Clear, rect);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::new().fg(theme.accent))
        .title(Span::styled(
            " Skills ",
            Style::new().fg(theme.accent).bold(),
        ));
    let inner = block.inner(rect);
    f.render_widget(block, rect);

    let mut lines: Vec<Line> = Vec::new();
    if app.skills.is_empty() {
        lines.push(Line::from(Span::styled(
            fit_head(
                "No skills found. Put .md files in ./SKILLS or ~/.catcode/skills",
                inner_w,
            ),
            Style::new().fg(theme.dim),
        )));
    }
    let hl = app.skills_selected.min(app.skills.len().saturating_sub(1));
    let start = if hl >= list_rows { hl - list_rows + 1 } else { 0 };
    for (i, skill) in app.skills.iter().enumerate().skip(start).take(list_rows) {
        let selected = i == hl;
        let on = app.config.active_skills.iter().any(|id| *id == skill.id);
        let marker = if selected { "\u{203a} " } else { "  " };
        let check = if on { "[x]" } else { "[ ]" };
        let base_style = if selected {
            Style::new().fg(Color::Black).bg(theme.accent).add_modifier(Modifier::BOLD)
        } else {
            Style::new().fg(theme.text)
        };
        let dim_style = if selected { base_style } else { Style::new().fg(theme.dim) };
        let desc = skill.description();
        let desc = if desc.is_empty() {
            String::new()
        } else {
            format!("  {}", fit_head(&desc, 24))
        };
        app.push_hit(
            inner.x,
            inner.y + lines.len() as u16,
            inner.width,
            1,
            HitAction::SkillItem(i),
        );
        lines.push(Line::from(vec![
            Span::styled(format!("{marker}{check} "), base_style),
            Span::styled(fit_head(&skill.title, 22), base_style),
            Span::styled(desc, dim_style),
        ]));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        fit_head("Space toggle \u{b7} r reload \u{b7} Esc close", inner_w),
        Style::new().fg(theme.dim),
    )));
    f.render_widget(
        Paragraph::new(lines).wrap(Wrap { trim: false }),
        inner,
    );
}

fn render_mcp_modal(f: &mut Frame, area: Rect, app: &App) {
    let theme = theme_for(&app.config.theme);
    let servers = &app.config.mcp_servers;
    let list_rows = servers.len().clamp(1, 8);
    let width = 58u16.min(area.width);
    let height = (list_rows as u16 + 4).min(area.height);
    let x = area.x + area.width.saturating_sub(width) / 2;
    let y = area.y + area.height.saturating_sub(height) / 2;
    let rect = Rect::new(x, y, width, height);
    let inner_w = rect.width.saturating_sub(2).max(1) as usize;

    f.render_widget(Clear, rect);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::new().fg(theme.accent))
        .title(Span::styled(
            " MCP Servers ",
            Style::new().fg(theme.accent).bold(),
        ));
    let inner = block.inner(rect);
    f.render_widget(block, rect);

    let connected = app.mcp_connected_names();
    let mut lines: Vec<Line> = Vec::new();
    if servers.is_empty() {
        lines.push(Line::from(Span::styled(
            fit_head(
                "No MCP servers yet. Add one: /mcp add <name> <command> [args...]",
                inner_w,
            ),
            Style::new().fg(theme.dim),
        )));
    }
    let hl = app.mcp_selected.min(servers.len().saturating_sub(1));
    let start = if hl >= list_rows { hl - list_rows + 1 } else { 0 };
    for (i, server) in servers.iter().enumerate().skip(start).take(list_rows) {
        let selected = i == hl;
        let is_conn = connected.iter().any(|n| *n == server.name);
        let glyph = if is_conn { "\u{25cf}" } else { "\u{25c7}" };
        let marker = if selected { "\u{203a} " } else { "  " };
        let base_style = if selected {
            Style::new().fg(Color::Black).bg(theme.accent).add_modifier(Modifier::BOLD)
        } else {
            Style::new().fg(theme.text)
        };
        let dim_style = if selected { base_style } else { Style::new().fg(theme.dim) };
        let cmdline = format!("{} {}", server.command, server.args.join(" "));
        app.push_hit(
            inner.x,
            inner.y + lines.len() as u16,
            inner.width,
            1,
            HitAction::McpItem(i),
        );
        lines.push(Line::from(vec![
            Span::styled(format!("{marker}{glyph} "), base_style),
            Span::styled(fit_head(&server.name, 18), base_style),
            Span::styled(format!("  {}", fit_head(&cmdline, 30)), dim_style),
        ]));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        fit_head(
            "Enter connect/disconnect \u{b7} d remove \u{b7} Esc close",
            inner_w,
        ),
        Style::new().fg(theme.dim),
    )));
    f.render_widget(
        Paragraph::new(lines).wrap(Wrap { trim: false }),
        inner,
    );
}

fn render_effort_picker(f: &mut Frame, area: Rect, app: &App) {
    let theme = theme_for(&app.config.theme);
    let Some(sel) = app.effort_picker else { return };
    let width = 36u16.min(area.width);
    let height = 9u16.min(area.height);
    let x = area.x + area.width.saturating_sub(width) / 2;
    let y = area.y + area.height.saturating_sub(height) / 2;
    let rect = Rect::new(x, y, width, height);

    f.render_widget(Clear, rect);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::new().fg(theme.accent));
    let inner = block.inner(rect);
    f.render_widget(block, rect);

    let cur = app.config.effort_level();
    let mut lines: Vec<Line> = Vec::new();
    for (i, level) in crate::app::EFFORT_LEVELS.iter().enumerate() {
        let selected = i == sel;
        // Selected level's glyph animates its own pair while choosing:
        // low ⬥↔◆ · medium ◆↔◇ · high ◇↔◈ · xhigh/max ◈↔⬥.
        let glyph = if selected {
            App::animated_glyph_for(level)
        } else {
            App::effort_glyph(level)
        };
        let marker = if selected { "\u{203a} " } else { "  " };
        let current = *level == cur;
        let text = format!("{marker}{glyph} {level}");
        let style = if selected {
            Style::new().fg(Color::Black).bg(theme.accent).add_modifier(Modifier::BOLD)
        } else {
            Style::new().fg(theme.text)
        };
        let mut spans = vec![Span::styled(text, style)];
        if current {
            spans.push(Span::styled(
                "  \u{25cf}",
                Style::new().fg(if selected { Color::Black } else { theme.accent }),
            ));
        }
        app.push_hit(inner.x, inner.y + i as u16, inner.width, 1, HitAction::EffortItem(i));
        lines.push(Line::from(spans));
    }
    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "\u{2191}\u{2193} choose \u{b7} Enter select \u{b7} Esc close",
        Style::new().fg(theme.dim),
    )));
    f.render_widget(Paragraph::new(lines), inner);
}


#[cfg(test)]
mod tests {
    use super::*;

    fn plain(lines: &[Line]) -> Vec<String> {
        lines
            .iter()
            .map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect::<String>())
            .collect()
    }

    #[test]
    fn marker_appears_once_per_message() {
        let out = wrap_message(
            "\u{25c6} ",
            Style::new(),
            "line one\nline two\nline three is quite a bit longer than the others here",
            30,
            Style::new(),
            Style::new(),
        );
        let text = plain(&out).join("\n");
        assert_eq!(text.matches('\u{25c6}').count(), 1, "got:\n{text}");
        assert!(out[1].spans[0].content.starts_with("  "), "continuation indented: {:?}", out[1].spans[0].content);
    }

    #[test]
    fn fences_are_removed_and_code_indented() {
        let out = wrap_message(
            "\u{25c6} ",
            Style::new(),
            "run:\n```bash\nls -R\ncargo build\n```\ndone `inline` ok",
            40,
            Style::new(),
            Style::new(),
        );
        let text = plain(&out).join("\n");
        assert!(!text.contains("```"), "fences leaked:\n{text}");
        assert!(text.contains("bash"), "lang label kept:\n{text}");
        assert!(text.contains("  ls -R"), "code indented:\n{text}");
        assert!(text.contains("done inline ok"), "inline backticks stripped:\n{text}");
    }

    #[test]
    fn emoji_and_ansi_do_not_break_width() {
        // ZWJ family emoji + variation selector + raw ANSI color codes.
        let dirty = "\u{1b}[31mhello \u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467} world \u{2764}\u{fe0f} this is a long line to wrap around somewhere";
        let out = wrap_message("\u{25c6} ", Style::new(), dirty, 24, Style::new(), Style::new());
        for line in &out {
            let w: usize = line.spans.iter().map(|s| UnicodeWidthStr::width(s.content.as_ref())).sum();
            assert!(w <= 24, "line wider than terminal ({w}): {:?}", line.spans.iter().map(|s| s.content.as_ref()).collect::<Vec<_>>());
        }
        let text = plain(&out).join("\n");
        assert!(!text.contains('\u{1b}'), "ANSI leaked:\n{text}");
        assert_eq!(text.matches('\u{25c6}').count(), 1);
    }

    #[test]
    fn sanitize_strips_ansi_controls_and_zwj_but_keeps_newlines() {
        let s = sanitize_chat_text("a\u{1b}[1mb\tc\u{200d}d\r\ne\u{7}");
        assert_eq!(s, "ab  cd\ne"); // tab at col 2 pads to col 4 (2 spaces)
    }
}
