mod agents;
mod api;
mod app;
mod config;
mod mcp;
mod ui;

use std::io::{self, Stdout};
use std::time::Duration;

use crossterm::event::{
    self, DisableBracketedPaste, DisableMouseCapture, EnableBracketedPaste, EnableMouseCapture,
    Event, KeyEventKind, MouseButton, MouseEventKind,
};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use ratatui::backend::CrosstermBackend;
use ratatui::Terminal;

use app::App;
use crate::config::Config;

type CatTerminal = Terminal<CrosstermBackend<Stdout>>;

fn main() -> io::Result<()> {
    // Remove the previous binary left behind by a Windows self-update
    // (see api::replace_current_exe). The old process has exited by the
    // time this new one starts, so the .old sibling is safe to delete.
    if let Ok(exe) = std::env::current_exe() {
        let old = exe.with_extension("old");
        if old.exists() {
            let _ = std::fs::remove_file(&old);
        }
    }
    install_panic_hook();

    let (config, load_status) = match Config::load() {
        Ok(Some(config)) => (config, None),
        Ok(None) => (Config::default(), None),
        Err(err) => (Config::default(), Some(format!("Config error: {err}"))),
    };

    let mut terminal = start_terminal()?;
    let outcome = run(&mut terminal, App::new(config, load_status));
    stop_terminal(&mut terminal)?;
    outcome
}

fn run(terminal: &mut CatTerminal, mut app: App) -> io::Result<()> {
    // Mouse capture state actually applied to the terminal (F2 toggles it
    // so the user can select/copy text natively; see App::on_key).
    let mut mouse_applied = true;
    loop {
        app.poll_api();
        terminal.draw(|frame| ui::draw(frame, &app))?;

        if event::poll(Duration::from_millis(100))? {
            match event::read()? {
                Event::Key(key)
                    if matches!(key.kind, KeyEventKind::Press | KeyEventKind::Repeat) =>
                {
                    app.on_key(key);
                }
                Event::Paste(text) => app.on_paste(text),
                Event::Mouse(m) => match m.kind {
                    MouseEventKind::Down(MouseButton::Left) => app.on_mouse_click(m.column, m.row),
                    MouseEventKind::ScrollUp => app.on_mouse_scroll(true),
                    MouseEventKind::ScrollDown => app.on_mouse_scroll(false),
                    _ => {}
                },
                _ => {}
            }
        }

        if app.mouse_capture != mouse_applied {
            mouse_applied = app.mouse_capture;
            if mouse_applied {
                execute!(terminal.backend_mut(), EnableMouseCapture)?;
            } else {
                execute!(terminal.backend_mut(), DisableMouseCapture)?;
            }
        }

        if app.should_quit {
            break;
        }
    }
    Ok(())
}

fn start_terminal() -> io::Result<CatTerminal> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(
        stdout,
        EnterAlternateScreen,
        EnableBracketedPaste,
        EnableMouseCapture
    )?;
    Terminal::new(CrosstermBackend::new(stdout))
}

fn stop_terminal(terminal: &mut CatTerminal) -> io::Result<()> {
    execute!(
        terminal.backend_mut(),
        LeaveAlternateScreen,
        DisableBracketedPaste,
        DisableMouseCapture
    )?;
    disable_raw_mode()?;
    terminal.show_cursor()?;
    Ok(())
}

/// Make sure a panic never leaves the user's terminal in raw/alt-screen mode.
fn install_panic_hook() {
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = execute!(
            io::stdout(),
            LeaveAlternateScreen,
            DisableBracketedPaste,
            DisableMouseCapture
        );
        let _ = disable_raw_mode();
        default_hook(info);
    }));
}
