use std::io;
use std::process::Command;
use std::time::Duration;

use crossterm::{
    event::{self, Event, KeyCode, KeyEventKind},
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
    ExecutableCommand,
};
use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Style, Stylize},
    text::{Line, Span},
    widgets::{Block, Borders, Gauge, Padding},
    Frame, Terminal,
};
use serde::Deserialize;
use sysinfo::Disks;

// --- Config types ---

#[derive(Deserialize, Default, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Theme {
    #[default]
    Dark,
    Light,
}

struct Palette {
    border: Color,
    text_primary: Color,
    text_secondary: Color,
    gauge_bg: Color,
}

impl Theme {
    fn palette(self) -> Palette {
        match self {
            Theme::Dark => Palette {
                border: Color::LightCyan,
                text_primary: Color::White,
                text_secondary: Color::Gray,
                gauge_bg: Color::DarkGray,
            },
            Theme::Light => Palette {
                border: Color::Blue,
                text_primary: Color::Black,
                text_secondary: Color::Gray,
                gauge_bg: Color::Gray,
            },
        }
    }
}

#[derive(Deserialize)]
struct Config {
    #[serde(default)]
    services: Vec<ServiceConfig>,
    #[serde(default)]
    disks: Vec<DiskConfig>,
    #[serde(default)]
    theme: Theme,
}

#[derive(Deserialize)]
struct ServiceConfig {
    name: String,
    label: Option<String>,
}

#[derive(Deserialize)]
struct DiskConfig {
    mount_point: String,
    label: Option<String>,
}

// --- Data types ---

struct DiskInfo {
    name: String,
    mount_point: String,
    total: u64,
    used: u64,
    fs_type: String,
}

struct ServiceStatus {
    display_name: String,
    active: bool,
}

// --- Config loading ---

fn load_config() -> Option<Config> {
    let path = std::env::args().nth(1).unwrap_or_else(|| "labdash.toml".to_string());
    let contents = std::fs::read_to_string(path).ok()?;
    toml::from_str(&contents).ok()
}

// --- Data gathering ---

fn gather_disks(filter: &[DiskConfig]) -> Vec<DiskInfo> {
    let disks = Disks::new_with_refreshed_list();
    disks
        .iter()
        .filter(|d| d.total_space() > 0)
        .filter_map(|d| {
            let mount = d.mount_point().to_string_lossy().to_string();
            let name = if filter.is_empty() {
                d.name().to_string_lossy().to_string()
            } else {
                let entry = filter.iter().find(|cfg| cfg.mount_point == mount)?;
                entry.label.clone().unwrap_or_else(|| d.name().to_string_lossy().to_string())
            };
            let total = d.total_space();
            let available = d.available_space();
            Some(DiskInfo {
                name,
                mount_point: mount,
                total,
                used: total.saturating_sub(available),
                fs_type: d.file_system().to_string_lossy().to_string(),
            })
        })
        .collect()
}

fn gather_services(config: &Config) -> Vec<ServiceStatus> {
    config
        .services
        .iter()
        .map(|svc| {
            let active = Command::new("systemctl")
                .args(["is-active", "--quiet", &svc.name])
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            ServiceStatus {
                display_name: svc.label.clone().unwrap_or_else(|| svc.name.clone()),
                active,
            }
        })
        .collect()
}

// --- Formatting helpers ---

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
        Color::LightRed
    } else if ratio >= 0.7 {
        Color::LightYellow
    } else {
        Color::LightGreen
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

// --- Drawing ---

fn draw(frame: &mut Frame, disks: &[DiskInfo], services: Option<&[ServiceStatus]>, palette: &Palette) {
    let area = frame.area();

    match services {
        Some(svcs) => {
            let columns = Layout::default()
                .direction(Direction::Horizontal)
                .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
                .split(area);
            draw_disks(frame, columns[0], disks, palette);
            draw_services(frame, columns[1], svcs, palette);
        }
        None => {
            draw_disks(frame, area, disks, palette);
        }
    }
}

fn draw_disks(frame: &mut Frame, area: Rect, disks: &[DiskInfo], palette: &Palette) {
    let outer = Block::default()
        .title(" Disk Usage ")
        .title_bottom(Line::from(" q: quit | r: refresh ").centered())
        .borders(Borders::ALL)
        .border_style(Style::default().fg(palette.border))
        .padding(Padding::new(1, 1, 1, 0));

    let inner_area = outer.inner(area);
    frame.render_widget(outer, area);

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
                Style::default().fg(palette.text_primary).bold(),
            ),
            Span::styled(
                format!("[{}] ", disk.mount_point),
                Style::default().fg(palette.text_secondary),
            ),
            Span::styled(
                format!("({}) ", disk.fs_type),
                Style::default().fg(palette.text_secondary),
            ),
            Span::styled(
                format!(
                    "{} / {} ({}%)",
                    format_bytes(disk.used),
                    format_bytes(disk.total),
                    pct
                ),
                Style::default().fg(palette.text_primary),
            ),
        ]);
        frame.render_widget(label, rows[i * 3]);

        let color = bar_color(ratio);
        let gauge = Gauge::default()
            .gauge_style(Style::default().fg(color).bg(palette.gauge_bg))
            .ratio(ratio_clamped)
            .label(Span::styled(
                format!("{}%", pct),
                Style::default().fg(Color::Black).bold(),
            ));

        frame.render_widget(gauge, pad_horizontal(rows[i * 3 + 1], 1));
    }
}

fn draw_services(frame: &mut Frame, area: Rect, services: &[ServiceStatus], palette: &Palette) {
    let outer = Block::default()
        .title(" Services ")
        .borders(Borders::ALL)
        .border_style(Style::default().fg(palette.border))
        .padding(Padding::new(1, 1, 1, 0));

    let inner_area = outer.inner(area);
    frame.render_widget(outer, area);

    if services.is_empty() {
        frame.render_widget(
            Line::from("No services configured.").centered(),
            inner_area,
        );
        return;
    }

    let constraints: Vec<Constraint> = services
        .iter()
        .map(|_| Constraint::Length(1))
        .chain(std::iter::once(Constraint::Min(0)))
        .collect();

    let rows = Layout::vertical(constraints).split(inner_area);

    for (i, svc) in services.iter().enumerate() {
        let (dot, color) = if svc.active {
            ("●", Color::LightGreen)
        } else {
            ("●", Color::LightRed)
        };

        let line = Line::from(vec![
            Span::styled(format!(" {} ", dot), Style::default().fg(color)),
            Span::styled(
                svc.display_name.clone(),
                Style::default().fg(palette.text_primary),
            ),
        ]);
        frame.render_widget(line, rows[i]);
    }
}

// --- Main ---

fn main() -> io::Result<()> {
    let config = load_config();

    enable_raw_mode()?;
    io::stdout().execute(EnterAlternateScreen)?;

    let mut terminal = Terminal::new(ratatui::backend::CrosstermBackend::new(io::stdout()))?;
    let disk_filter: &[DiskConfig] = config.as_ref().map(|c| c.disks.as_slice()).unwrap_or(&[]);
    let palette = config.as_ref().map(|c| c.theme).unwrap_or_default().palette();
    let mut disks = gather_disks(disk_filter);
    let mut services = config.as_ref().map(|c| gather_services(c));

    loop {
        terminal.draw(|f| draw(f, &disks, services.as_deref(), &palette))?;

        if event::poll(Duration::from_secs(5))? {
            if let Event::Key(key) = event::read()? {
                if key.kind == KeyEventKind::Press {
                    match key.code {
                        KeyCode::Char('q') | KeyCode::Esc => break,
                        KeyCode::Char('r') => {
                            disks = gather_disks(disk_filter);
                            services = config.as_ref().map(|c| gather_services(c));
                        }
                        _ => {}
                    }
                }
            }
        } else {
            disks = gather_disks(disk_filter);
            services = config.as_ref().map(|c| gather_services(c));
        }
    }

    disable_raw_mode()?;
    io::stdout().execute(LeaveAlternateScreen)?;
    Ok(())
}
