use std::io;
use std::time::Duration;

use crossterm::{
    event::{self, Event, KeyCode, KeyEventKind},
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
    ExecutableCommand,
};
use ratatui::{
    layout::{Constraint, Layout, Rect},
    style::{Color, Style, Stylize},
    text::{Line, Span},
    widgets::{Block, Borders, Gauge, Padding},
    Frame, Terminal,
};
use sysinfo::Disks;

struct DiskInfo {
    name: String,
    mount_point: String,
    total: u64,
    used: u64,
    fs_type: String,
}

fn gather_disks() -> Vec<DiskInfo> {
    let disks = Disks::new_with_refreshed_list();
    disks
        .iter()
        .filter(|d| d.total_space() > 0)
        .map(|d| {
            let total = d.total_space();
            let available = d.available_space();
            DiskInfo {
                name: d.name().to_string_lossy().to_string(),
                mount_point: d.mount_point().to_string_lossy().to_string(),
                total,
                used: total.saturating_sub(available),
                fs_type: d.file_system().to_string_lossy().to_string(),
            }
        })
        .collect()
}

fn format_bytes(bytes: u64) -> String {
    const KIB: u64 = 1024;
    const MIB: u64 = KIB * 1024;
    const GIB: u64 = MIB * 1024;
    const TIB: u64 = GIB * 1024;

    if bytes >= TIB {
        format!("{:.1} TiB", bytes as f64 / TIB as f64)
    } else if bytes >= GIB {
        format!("{:.1} GiB", bytes as f64 / GIB as f64)
    } else if bytes >= MIB {
        format!("{:.1} MiB", bytes as f64 / MIB as f64)
    } else if bytes >= KIB {
        format!("{:.1} KiB", bytes as f64 / KIB as f64)
    } else {
        format!("{} B", bytes)
    }
}

fn bar_color(ratio: f64) -> Color {
    if ratio >= 0.9 {
        Color::Red
    } else if ratio >= 0.7 {
        Color::Yellow
    } else {
        Color::Green
    }
}

fn draw(frame: &mut Frame, disks: &[DiskInfo]) {
    let outer = Block::default()
        .title(" Disk Usage ")
        .title_bottom(Line::from(" q: quit | r: refresh ").centered())
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::Cyan))
        .padding(Padding::new(1, 1, 1, 0));

    let inner_area = outer.inner(frame.area());
    frame.render_widget(outer, frame.area());

    if disks.is_empty() {
        frame.render_widget(
            Line::from("No disks found.").centered(),
            inner_area,
        );
        return;
    }

    let constraints: Vec<Constraint> = disks
        .iter()
        .flat_map(|_| [Constraint::Length(1), Constraint::Length(1), Constraint::Length(1)])
        .chain(std::iter::once(Constraint::Min(0)))
        .collect();

    let rows = Layout::vertical(constraints).split(inner_area);

    for (i, disk) in disks.iter().enumerate() {
        let ratio = if disk.total > 0 {
            disk.used as f64 / disk.total as f64
        } else {
            0.0
        };
        let ratio_clamped = ratio.clamp(0.0, 1.0);
        let pct = (ratio * 100.0) as u8;

        let display_name = if disk.name.is_empty() {
            &disk.mount_point
        } else {
            &disk.name
        };

        let label = Line::from(vec![
            Span::styled(
                format!(" {} ", display_name),
                Style::default().fg(Color::White).bold(),
            ),
            Span::styled(
                format!("[{}] ", disk.mount_point),
                Style::default().fg(Color::DarkGray),
            ),
            Span::styled(
                format!("({}) ", disk.fs_type),
                Style::default().fg(Color::DarkGray),
            ),
            Span::styled(
                format!(
                    "{} / {} ({}%)",
                    format_bytes(disk.used),
                    format_bytes(disk.total),
                    pct
                ),
                Style::default().fg(Color::White),
            ),
        ]);
        frame.render_widget(label, rows[i * 3]);

        let color = bar_color(ratio);
        let gauge = Gauge::default()
            .gauge_style(Style::default().fg(color).bg(Color::DarkGray))
            .ratio(ratio_clamped)
            .label(format!("{}%", pct));

        frame.render_widget(gauge, pad_horizontal(rows[i * 3 + 1], 1));
    }
}

fn pad_horizontal(area: Rect, pad: u16) -> Rect {
    Rect {
        x: area.x + pad,
        y: area.y,
        width: area.width.saturating_sub(pad * 2),
        height: area.height,
    }
}

fn main() -> io::Result<()> {
    enable_raw_mode()?;
    io::stdout().execute(EnterAlternateScreen)?;

    let mut terminal = Terminal::new(ratatui::backend::CrosstermBackend::new(io::stdout()))?;
    let mut disks = gather_disks();

    loop {
        terminal.draw(|f| draw(f, &disks))?;

        if event::poll(Duration::from_secs(5))? {
            if let Event::Key(key) = event::read()? {
                if key.kind == KeyEventKind::Press {
                    match key.code {
                        KeyCode::Char('q') | KeyCode::Esc => break,
                        KeyCode::Char('r') => disks = gather_disks(),
                        _ => {}
                    }
                }
            }
        } else {
            disks = gather_disks();
        }
    }

    disable_raw_mode()?;
    io::stdout().execute(LeaveAlternateScreen)?;
    Ok(())
}
