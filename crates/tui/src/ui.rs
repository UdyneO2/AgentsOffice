//! Gambar antarmuka satu kolom bergaya opencode: transkrip dengan rel kiri,
//! kotak pesan dengan rel kiri, baris status, tombol ketuk, dan panel setelan.

use crate::app::{App, Setup, SetupField};
use crate::approver::{Ask, AskKind};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, Borders, Clear, Paragraph, Wrap};
use ratatui::Frame;

/// Palet opencode: latar hampir hitam, panel, elemen, teks, redup, aksen persik.
const BG: Color = Color::Rgb(10, 10, 10);
const PANEL: Color = Color::Rgb(20, 20, 20);
const ELEMENT: Color = Color::Rgb(30, 30, 30);
const TEXT: Color = Color::Rgb(238, 238, 238);
const MUTED: Color = Color::Rgb(128, 128, 128);
const ACCENT: Color = Color::Rgb(250, 178, 131);
const ERROR: Color = Color::Rgb(224, 108, 117);
const BORDER: Color = Color::Rgb(72, 72, 72);
/// Aksen rubah untuk maskot Sweeper.
const FOX: Color = Color::Rgb(250, 140, 60);
const FOX_ART: [&str; 3] = ["  /\\_/\\  ", " ( o.o ) ", "  > ^ <  "];

/// Tombol di bawah layar: bisa diketuk (mouse/touch Termux) atau diketik.
pub const HINTS: [&str; 5] = ["/model", "/models", "/api", "/help", "AUTO"];
/// Indeks tombol pada panel setelan.
pub const SETUP_SAVE: usize = 4;
pub const SETUP_CANCEL: usize = 5;

pub fn draw(f: &mut Frame, app: &App) {
    let area = f.area();
    if area.width < 40 || area.height < 12 {
        draw_too_small(f, area);
        return;
    }
    if let Some(ask) = &app.ask {
        draw_ask(f, app, ask, area);
        return;
    }
    let chunks = rows(area);
    draw_header(f, app, chunks[0]);
    draw_transcript(f, app, chunks[1]);
    draw_status(f, app, chunks[2]);
    draw_hints(f, area);
    draw_input(f, app, chunks[4]);
    if let Some(setup) = &app.setup {
        draw_setup(f, setup, area);
    }
}

/// Pesan sopan bila terminal di bawah ukuran minimum.
fn draw_too_small(f: &mut Frame, area: Rect) {
    let text = "Terminal terlalu kecil. Minimal 40x12. Perbesar jendela.";
    f.render_widget(
        Paragraph::new(text)
            .style(Style::default().fg(MUTED).bg(BG))
            .alignment(ratatui::layout::Alignment::Center),
        area,
    );
}

/// Tata letak vertikal: header rubah, transkrip, status, tombol ketuk, kotak pesan.
fn rows(area: Rect) -> Vec<Rect> {
    Layout::vertical([
        Constraint::Length(3),
        Constraint::Min(3),
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Length(4),
    ])
    .split(area)
    .to_vec()
}

/// Header ringkas dengan maskot rubah Sweeper.
fn draw_header(f: &mut Frame, app: &App, area: Rect) {
    f.render_widget(
        Block::default().style(Style::default().bg(PANEL)),
        area,
    );
    let cols = Layout::horizontal([Constraint::Length(10), Constraint::Min(1)])
        .split(area);
    for (index, line) in FOX_ART.iter().enumerate() {
        if index as u16 >= cols[0].height {
            break;
        }
        f.render_widget(
            Paragraph::new(*line).style(Style::default().fg(FOX).bg(PANEL)),
            Rect::new(cols[0].x, cols[0].y + index as u16, cols[0].width, 1),
        );
    }
    let model = if app.config.model.trim().is_empty() {
        "(model belum diisi)".to_string()
    } else {
        app.config.model.trim().to_string()
    };
    let lines = vec![
        Line::from(Span::styled(
            "Sweeper",
            Style::default().fg(FOX).add_modifier(Modifier::BOLD),
        )),
        Line::from(Span::styled(
            format!("Mode Code · {}", app.config.root),
            Style::default().fg(MUTED),
        )),
        Line::from(Span::styled(
            format!("{} · {} · {}", app.config.provider.id(), model, app.status),
            Style::default().fg(MUTED),
        )),
    ];
    f.render_widget(
        Paragraph::new(Text::from(lines)).style(Style::default().bg(PANEL)),
        cols[1],
    );
}

fn draw_transcript(f: &mut Frame, app: &App, area: Rect) {
    if app.messages.is_empty() {
        let mut lines: Vec<Line> = FOX_ART.iter().map(|l| Line::from(Span::styled(*l, Style::default().fg(FOX)))).collect();
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            "Belum ada pesan. Ketik pertanyaan atau /help.",
            Style::default().fg(MUTED),
        )));
        let paragraph = Paragraph::new(Text::from(lines))
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .border_style(Style::default().fg(BORDER))
                    .style(Style::default().bg(BG)),
            )
            .alignment(ratatui::layout::Alignment::Center)
            .style(Style::default().bg(BG).fg(TEXT));
        f.render_widget(paragraph, area);
        return;
    }
    let mut lines: Vec<Line> = vec![];
    for m in &app.messages {
        let (rail, rail_color, text_color, panel_bg) = match m.who {
            "kamu" => ("┃", ACCENT, TEXT, Some(PANEL)),
            "tool" => ("┃", MUTED, MUTED, None),
            _ => {
                if m.text.starts_with("Gagal") {
                    ("  ", ERROR, ERROR, None)
                } else {
                    ("  ", MUTED, TEXT, None)
                }
            }
        };
        if let Some(bg) = panel_bg {
            lines.push(Line::from(Span::styled(
                " ",
                Style::default().bg(bg),
            )));
        }
        let first = true;
        let _ = first;
        for text_line in m.text.lines() {
            let prefix = if m.who != "sweeper" { rail } else { "  " };
            let mut spans = vec![Span::styled(
                format!("{prefix} "),
                Style::default().fg(rail_color),
            )];
            if let Some(bg) = panel_bg {
                spans.push(Span::styled(
                    text_line.to_string(),
                    Style::default().fg(text_color).bg(bg),
                ));
            } else {
                spans.push(Span::styled(
                    text_line.to_string(),
                    Style::default().fg(text_color),
                ));
            }
            lines.push(Line::from(spans));
        }
        lines.push(Line::from(""));
    }
    let title = format!(" Sweeper — Mode Code — {} ", app.config.root);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(BORDER))
        .title(Span::styled(title, Style::default().fg(MUTED)))
        .style(Style::default().bg(BG));
    // Gulir ke bawah aman tanpa overflow.
    let inner_width = area.width.saturating_sub(2).max(1);
    let total_lines = Paragraph::new(Text::from(lines.clone()))
        .block(block.clone())
        .wrap(Wrap { trim: false })
        .line_count(inner_width);
    let scroll_y = if app.scroll == u16::MAX {
        total_lines.saturating_sub(area.height as usize) as u16
    } else {
        app.scroll.min(total_lines.saturating_sub(1) as u16)
    };
    let paragraph = Paragraph::new(Text::from(lines))
        .block(block)
        .wrap(Wrap { trim: false })
        .scroll((scroll_y, 0))
        .style(Style::default().bg(BG).fg(TEXT));
    f.render_widget(paragraph, area);
}

fn draw_status(f: &mut Frame, app: &App, area: Rect) {
    let key = if app.config.api_key().is_empty() {
        "API key kosong"
    } else {
        "API key siap"
    };
    let model = if app.config.model.trim().is_empty() {
        "(model belum diisi)"
    } else {
        app.config.model.trim()
    };
    let agent = if app.agent.name.trim().is_empty() {
        "(agen belum dipilih)"
    } else {
        app.agent.name.trim()
    };
    let text = format!(
        " {}  {}  agen {}  {}  {}",
        app.config.provider.id(),
        model,
        agent,
        key,
        app.status
    );
    f.render_widget(
        Paragraph::new(text).style(Style::default().fg(MUTED).bg(BG)),
        area,
    );
}

fn draw_hints(f: &mut Frame, area: Rect) {
    let row = rows(area)[3];
    for (rect, label) in hint_rects(area) {
        let line = Line::from(vec![
            Span::styled("[ ", Style::default().fg(MUTED)),
            Span::styled(label, Style::default().fg(MUTED)),
            Span::styled(" ]", Style::default().fg(MUTED)),
        ]);
        f.render_widget(Paragraph::new(line).style(Style::default().bg(BG)), rect);
    }
    let _ = row;
}

fn draw_input(f: &mut Frame, app: &App, area: Rect) {
    let block = Block::default()
        .borders(Borders::NONE)
        .style(Style::default().bg(ELEMENT));
    f.render_widget(block, area);

    // Area teks masukan: dua baris pertama, gulir agar kursor tetap terlihat.
    let input_height = 2u16.min(area.height);
    let cursor_line = app.input_cursor_line();
    let scroll_y = cursor_line.saturating_sub(input_height as usize - 1) as u16;
    let input_rect = Rect::new(area.x + 2, area.y, area.width.saturating_sub(2), input_height);
    f.render_widget(
        Paragraph::new(app.input.as_str())
            .style(Style::default().fg(TEXT).bg(ELEMENT))
            .scroll((scroll_y, 0)),
        input_rect,
    );
    // Rel kiri aksen.
    let rail = Rect::new(area.x, area.y, 2, input_height);
    f.render_widget(
        Paragraph::new("┃ ".repeat(input_height as usize))
            .style(Style::default().fg(ACCENT).bg(ELEMENT)),
        rail,
    );

    // Baris label agen/model.
    let label_y = area.y + input_height;
    if label_y < area.y + area.height {
        let label_rect = Rect::new(area.x, label_y, area.width, 1);
        let label = format!(
            "  Sweeper · {} {} · Ctrl+J baris baru",
            if app.config.model.trim().is_empty() {
                "(model belum diisi)"
            } else {
                app.config.model.trim()
            },
            app.config.provider.id()
        );
        f.render_widget(
            Paragraph::new(label).style(Style::default().fg(MUTED).bg(ELEMENT)),
            label_rect,
        );
    }

    // Pemisah.
    let sep_y = area.y + input_height + 1;
    if sep_y < area.y + area.height {
        let sep_rect = Rect::new(area.x, sep_y, area.width, 1);
        f.render_widget(
            Paragraph::new("▀".repeat(area.width as usize))
                .style(Style::default().fg(ELEMENT).bg(BG)),
            sep_rect,
        );
    }

    // Kursor.
    if app.setup.is_none() {
        let cursor_col = app.input_cursor_col();
        let visible_line = cursor_line.saturating_sub(scroll_y as usize);
        let x = input_rect.x + (cursor_col as u16).min(input_rect.width.saturating_sub(1));
        let y = area.y + (visible_line as u16).min(input_height.saturating_sub(1));
        f.set_cursor_position((x, y));
    }
}

/// Kotak tombol ketuk berurutan dari kiri.
pub fn hint_rects(area: Rect) -> Vec<(Rect, &'static str)> {
    let row = rows(area)[2];
    let mut x = row.x + 1;
    let mut out = Vec::new();
    for label in HINTS {
        let width = label.chars().count() as u16 + 4;
        if x + width > row.x + row.width {
            break;
        }
        out.push((Rect::new(x, row.y, width, 1), label));
        x += width + 1;
    }
    out
}

/// Tombol yang berada di posisi ketukan, bila ada.
pub fn hint_at(area: Rect, col: u16, row: u16) -> Option<&'static str> {
    hint_rects(area)
        .into_iter()
        .find(|(r, _)| col >= r.x && col < r.x + r.width && row == r.y)
        .map(|(_, label)| label)
}

/// Panel setelan: kotak tengah berisi empat baris isian dan dua tombol.
fn setup_panel(area: Rect) -> Rect {
    let width = area.width.min(64);
    let height = area.height.min(13);
    Rect::new(
        area.x + area.width.saturating_sub(width) / 2,
        area.y + area.height.saturating_sub(height) / 2,
        width,
        height,
    )
}

fn setup_inner(area: Rect) -> Rect {
    let panel = setup_panel(area);
    Rect::new(
        panel.x + 1,
        panel.y + 1,
        panel.width.saturating_sub(2),
        panel.height.saturating_sub(2),
    )
}

/// Kotak tiap baris isian (0..4) lalu tombol simpan dan batal.
pub fn setup_field_rects(area: Rect) -> Vec<(Rect, usize)> {
    let inner = setup_inner(area);
    let mut out = Vec::new();
    for (index, _) in SetupField::ALL.iter().enumerate() {
        let y = inner.y + 1 + index as u16;
        if y + 4 < inner.y + inner.height {
            out.push((Rect::new(inner.x, y, inner.width, 1), index));
        }
    }
    let y = inner.y + inner.height.saturating_sub(2);
    let save_width = inner.width.min(20);
    out.push((Rect::new(inner.x, y, save_width, 1), SETUP_SAVE));
    if inner.width > save_width + 2 {
        out.push((
            Rect::new(inner.x + save_width + 2, y, inner.width - save_width - 2, 1),
            SETUP_CANCEL,
        ));
    }
    out
}

/// Baris atau tombol panel setelan yang berada di posisi ketukan.
pub fn setup_field_at(area: Rect, col: u16, row: u16) -> Option<usize> {
    setup_field_rects(area)
        .into_iter()
        .find(|(r, _)| row == r.y && col >= r.x && col < r.x + r.width)
        .map(|(_, index)| index)
}

fn draw_setup(f: &mut Frame, setup: &Setup, area: Rect) {
    let panel = setup_panel(area);
    f.render_widget(Clear, panel);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(BORDER))
        .title(Span::styled(
            " Setelan provider, model, API key ",
            Style::default().fg(ACCENT),
        ))
        .style(Style::default().bg(PANEL));
    let inner = block.inner(panel);
    f.render_widget(block, panel);

    f.render_widget(
        Paragraph::new("Tab/↓ pindah · ←/→ provider · Enter simpan · Esc batal")
            .style(Style::default().fg(MUTED).bg(PANEL)),
        Rect::new(inner.x, inner.y, inner.width, 1),
    );

    for (rect, index) in setup_field_rects(area)
        .into_iter()
        .filter(|(_, index)| *index < SetupField::ALL.len())
    {
        let field = SetupField::ALL[index];
        let value = match field {
            SetupField::Provider => setup.provider.label().to_string(),
            SetupField::Model => {
                if setup.model.trim().is_empty() {
                    "(belum diisi)".to_string()
                } else {
                    setup.model.clone()
                }
            }
            SetupField::BaseUrl => {
                if setup.base_url.trim().is_empty() {
                    format!("(bawaan: {})", setup.provider.default_base())
                } else {
                    setup.base_url.clone()
                }
            }
            SetupField::ApiKey => setup.masked(),
        };
        let selected = setup.field == field;
        let marker = if selected { "▸ " } else { "  " };
        let line = Line::from(vec![
            Span::styled(marker, Style::default().fg(ACCENT)),
            Span::styled(format!("{:<9}: ", field.label()), Style::default().fg(MUTED)),
            Span::styled(
                value,
                Style::default()
                    .fg(if selected { TEXT } else { MUTED })
                    .add_modifier(if selected {
                        Modifier::BOLD
                    } else {
                        Modifier::empty()
                    }),
            ),
        ]);
        let style = if selected {
            Style::default().bg(ELEMENT)
        } else {
            Style::default().bg(PANEL)
        };
        let area = Rect::new(rect.x, rect.y, rect.width, 1);
        f.render_widget(Paragraph::new(line).style(style), area);
    }

    let error_y = inner.y + 5;
    if let Some(error) = &setup.error {
        f.render_widget(
            Paragraph::new(error.as_str()).style(Style::default().fg(ERROR).bg(PANEL)),
            Rect::new(inner.x, error_y, inner.width, 1),
        );
    }

    for (rect, index) in setup_field_rects(area)
        .into_iter()
        .filter(|(_, index)| *index >= SETUP_SAVE)
    {
        let (text, style) = if index == SETUP_SAVE {
            (
                "[ Simpan (Enter) ]",
                Style::default().fg(BG).bg(ACCENT),
            )
        } else {
            (
                "[ Batal (Esc) ]",
                Style::default().fg(TEXT).bg(ELEMENT),
            )
        };
        f.render_widget(Paragraph::new(text).style(style), rect);
    }
}

/// Panel konfirmasi memenuhi layar.
fn draw_ask(f: &mut Frame, app: &App, ask: &Ask, area: Rect) {
    let chunks = Layout::vertical([Constraint::Min(3), Constraint::Length(1)]).split(area);
    let mut lines: Vec<Line> = Vec::new();
    match ask.kind {
        AskKind::File => lines.push(Line::from(Span::styled(
            ask.detail.clone(),
            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
        ))),
        AskKind::Command => {
            lines.push(Line::from(Span::styled(
                "Perintah shell akan dijalankan di root proyek:",
                Style::default().fg(MUTED),
            )));
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled(
                format!("  $ {}", ask.detail),
                Style::default().fg(TEXT).add_modifier(Modifier::BOLD),
            )));
            lines.push(Line::from(""));
        }
    }
    for line in &ask.diff {
        let color = match line.chars().next() {
            Some('-') => ERROR,
            Some('+') => Color::Rgb(127, 216, 143),
            Some('…') => MUTED,
            _ => TEXT,
        };
        lines.push(Line::from(Span::styled(
            line.clone(),
            Style::default().fg(color),
        )));
    }
    if ask.kind == AskKind::File && ask.diff.is_empty() {
        lines.push(Line::from(Span::styled(
            "(tidak ada perubahan teks)",
            Style::default().fg(MUTED),
        )));
    }
    let paragraph = Paragraph::new(Text::from(lines))
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(BORDER))
                .title(Span::styled(ask.title(), Style::default().fg(ACCENT)))
                .style(Style::default().bg(BG)),
        )
        .wrap(Wrap { trim: false })
        .scroll((app.scroll, 0));
    f.render_widget(paragraph, chunks[0]);
    f.render_widget(
        Paragraph::new(" y setujui sekali · a setujui semua sisanya · n tolak · Ctrl+C keluar")
            .style(Style::default().fg(MUTED).bg(BG)),
        chunks[1],
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{App, Setup, SetupField};
    use crate::config::Config;
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;
    use sweeper_core::model::Provider;

    fn screen(app: &App) -> String {
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal.draw(|f| draw(f, app)).unwrap();
        let buffer = terminal.backend().buffer();
        let mut out = String::new();
        for (index, cell) in buffer.content.iter().enumerate() {
            out.push_str(cell.symbol());
            if (index + 1) % buffer.area.width as usize == 0 {
                out.push('\n');
            }
        }
        out
    }

    fn app() -> App {
        let config = Config {
            provider: Provider::NineRouter,
            model: "contoh".into(),
            root: ".".into(),
            ..Default::default()
        };
        App::new(config)
    }

    #[test]
    fn draws_hint_buttons() {
        let text = screen(&app());
        assert!(text.contains("[ /model ]"), "{text}");
        assert!(text.contains("[ /models ]"));
        assert!(text.contains("[ /api ]"));
        assert!(text.contains("[ /help ]"));
    }

    #[test]
    fn draws_setup_panel_with_masked_key() {
        let mut a = app();
        a.setup = Some(Setup {
            provider: Provider::OpenRouter,
            model: "m:free".into(),
            base_url: String::new(),
            api_key: "12345678".into(),
            field: SetupField::ApiKey,
            error: Some("contoh galat".into()),
        });
        let text = screen(&a);
        assert!(text.contains("Setelan provider"));
        assert!(text.contains("••••••••"), "key disamarkan: {text}");
        assert!(!text.contains("12345678"));
        assert!(text.contains("contoh galat"));
        assert!(text.contains("Simpan"));
    }
}
