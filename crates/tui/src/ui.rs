//! Gambar antarmuka satu kolom: transkrip, baris status, kotak pesan, dan panel
//! konfirmasi penuh untuk perubahan berkas atau perintah shell.

use crate::app::App;
use crate::approver::{Ask, AskKind};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, Borders, Paragraph, Wrap};
use ratatui::Frame;

pub fn draw(f: &mut Frame, app: &App) {
    let area = f.area();
    if let Some(ask) = &app.ask {
        draw_ask(f, app, ask, area);
        return;
    }
    let chunks = Layout::vertical([
        Constraint::Min(3),
        Constraint::Length(1),
        Constraint::Length(3),
    ])
    .split(area);

    draw_transcript(f, app, chunks[0]);
    draw_status(f, app, chunks[1]);
    draw_input(f, app, chunks[2]);
}

fn draw_transcript(f: &mut Frame, app: &App, area: Rect) {
    let mut lines: Vec<Line> = vec![];
    for m in &app.messages {
        let (who_color, text_color) = match m.who {
            "kamu" => (Color::Cyan, Color::White),
            "tool" => (Color::Magenta, Color::DarkGray),
            _ => (Color::Green, Color::Gray),
        };
        lines.push(Line::from(Span::styled(
            m.who,
            Style::default().fg(who_color).add_modifier(Modifier::BOLD),
        )));
        for text_line in m.text.lines() {
            lines.push(Line::from(Span::styled(
                format!("  {text_line}"),
                Style::default().fg(text_color),
            )));
        }
        lines.push(Line::from(""));
    }
    let title = format!(" Sweeper — Mode Code — {} ", app.config.root);
    let paragraph = Paragraph::new(Text::from(lines))
        .block(Block::default().borders(Borders::ALL).title(title))
        .wrap(Wrap { trim: false })
        .scroll((app.scroll, 0));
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
        " {}/{} | agen {} | {} | {} | /help untuk bantuan",
        app.config.provider.id(),
        model,
        agent,
        key,
        app.status
    );
    f.render_widget(
        Paragraph::new(text).style(Style::default().fg(Color::DarkGray)),
        area,
    );
}

fn draw_input(f: &mut Frame, app: &App, area: Rect) {
    let block = Block::default()
        .borders(Borders::ALL)
        .title(" Pesan (Enter kirim, Ctrl+C keluar) ");
    let inner = block.inner(area);
    f.render_widget(block, area);
    f.render_widget(
        Paragraph::new(app.input.as_str()).wrap(Wrap { trim: false }),
        inner,
    );
    let x = inner.x + (app.input.chars().count() as u16).min(inner.width.saturating_sub(1));
    f.set_cursor_position((x, inner.y));
}

/// Panel konfirmasi memenuhi layar supaya isi perintah dan diff terbaca utuh.
fn draw_ask(f: &mut Frame, app: &App, ask: &Ask, area: Rect) {
    let chunks = Layout::vertical([Constraint::Min(3), Constraint::Length(1)]).split(area);
    let mut lines: Vec<Line> = Vec::new();
    match ask.kind {
        AskKind::File => lines.push(Line::from(Span::styled(
            ask.detail.clone(),
            Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::BOLD),
        ))),
        AskKind::Command => {
            lines.push(Line::from(Span::styled(
                "Perintah shell akan dijalankan di root proyek:",
                Style::default().fg(Color::Yellow),
            )));
            lines.push(Line::from(""));
            lines.push(Line::from(Span::styled(
                format!("  $ {}", ask.detail),
                Style::default()
                    .fg(Color::White)
                    .add_modifier(Modifier::BOLD),
            )));
            lines.push(Line::from(""));
        }
    }
    for line in &ask.diff {
        let color = match line.chars().next() {
            Some('-') => Color::Red,
            Some('+') => Color::Green,
            Some('…') => Color::DarkGray,
            _ => Color::Gray,
        };
        lines.push(Line::from(Span::styled(
            line.clone(),
            Style::default().fg(color),
        )));
    }
    if ask.kind == AskKind::File && ask.diff.is_empty() {
        lines.push(Line::from(Span::styled(
            "(tidak ada perubahan teks)",
            Style::default().fg(Color::DarkGray),
        )));
    }
    let paragraph = Paragraph::new(Text::from(lines))
        .block(Block::default().borders(Borders::ALL).title(ask.title()))
        .wrap(Wrap { trim: false })
        .scroll((app.scroll, 0));
    f.render_widget(paragraph, chunks[0]);
    f.render_widget(
        Paragraph::new(" y setujui sekali · a setujui semua sisanya · n tolak · Ctrl+C keluar")
            .style(Style::default().fg(Color::Yellow)),
        chunks[1],
    );
}
