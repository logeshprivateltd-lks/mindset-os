//! Interactive Async Terminal App for MindSet OS
//!
//! Runs shell commands off the UI thread via `tokio::process::Command` and also
//! offers a 1-click button to launch the native Linux terminal emulator.

use std::path::PathBuf;

use iced::widget::{button, column, container, row, scrollable, text, text_input};
use iced::{Alignment, Background, Border, Color, Element, Length};

use crate::theme::{
    glass_card, h_space, modern_text_input, primary_button, secondary_button, ThemePalette,
};
use crate::Message;

#[derive(Debug, Clone)]
pub struct TerminalState {
    pub cwd: PathBuf,
    pub command_input: String,
    pub output_lines: Vec<String>,
    pub is_running: bool,
}

impl Default for TerminalState {
    fn default() -> Self {
        let cwd = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));
        Self {
            cwd,
            command_input: String::new(),
            output_lines: vec![
                "MindSet OS Terminal (Pure Rust Async Shell)".to_string(),
                "Try: uname -a | free -h | ls | pwd | clear".to_string(),
            ],
            is_running: false,
        }
    }
}

pub async fn run_command_async(cwd: PathBuf, cmd: String) -> (PathBuf, Vec<String>) {
    let trimmed = cmd.trim();
    if trimmed.is_empty() {
        return (cwd, Vec::new());
    }

    if let Some(rest) = trimmed.strip_prefix("cd ") {
        let target_raw = rest.trim();
        let next = if target_raw == "~" {
            dirs::home_dir().unwrap_or_else(|| cwd.clone())
        } else {
            let p = PathBuf::from(target_raw);
            if p.is_absolute() {
                p
            } else {
                cwd.join(p)
            }
        };
        if next.is_dir() {
            return (next.clone(), vec![format!("cd -> {}", next.display())]);
        }
        return (cwd, vec![format!("cd: no such directory: {target_raw}")]);
    }

    #[cfg(target_os = "linux")]
    let output = tokio::process::Command::new("sh")
        .args(["-lc", trimmed])
        .current_dir(&cwd)
        .output()
        .await;

    #[cfg(target_os = "windows")]
    let output = tokio::process::Command::new("cmd")
        .args(["/C", trimmed])
        .current_dir(&cwd)
        .output()
        .await;

    match output {
        Ok(out) => {
            let mut lines = Vec::new();
            let stdout = String::from_utf8_lossy(&out.stdout);
            let stderr = String::from_utf8_lossy(&out.stderr);
            for line in stdout.lines() {
                lines.push(line.to_string());
            }
            for line in stderr.lines() {
                lines.push(format!("[err] {line}"));
            }
            if lines.is_empty() {
                lines.push(format!("(exited {})", out.status.code().unwrap_or(0)));
            }
            (cwd, lines)
        }
        Err(e) => (cwd, vec![format!("Failed to execute: {e}")]),
    }
}

pub fn view<'a>(state: &'a TerminalState, palette: ThemePalette) -> Element<'a, Message> {
    let header = row![
        text(format!("⌨️ {}", state.cwd.display()))
            .size(11)
            .color(palette.accent),
        h_space(),
        button(text("Clear").size(11))
            .on_press(Message::TerminalClear)
            .style(secondary_button(palette))
            .padding([4, 10]),
        button(text("Launch Native Terminal").size(11))
            .on_press(Message::TerminalLaunchNative)
            .style(secondary_button(palette))
            .padding([4, 10]),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let mut out_col = column![].spacing(3);
    for line in &state.output_lines {
        out_col = out_col.push(text(line).size(12).color(Color::from_rgb(0.84, 0.92, 0.88)));
    }

    let console_box = container(scrollable(out_col).height(Length::Fill))
        .padding(12)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_t| container::Style {
            background: Some(Background::Color(Color::from_rgb(0.06, 0.07, 0.09))),
            border: Border {
                color: Color::from_rgba(1.0, 1.0, 1.0, 0.14),
                width: 1.0,
                radius: 8.0.into(),
            },
            ..Default::default()
        });

    let prompt_row = row![
        text("$").size(13).color(palette.success),
        text_input(
            "Enter command (uname -a, free -h, ls)...",
            &state.command_input
        )
        .on_input(Message::TerminalInputChanged)
        .on_submit(Message::TerminalSubmit)
        .style(modern_text_input(palette))
        .padding([6, 10])
        .width(Length::Fill),
        button(
            text(if state.is_running {
                "Running..."
            } else {
                "Run"
            })
            .size(11)
            .color(palette.accent_text)
        )
        .on_press(Message::TerminalSubmit)
        .style(primary_button(palette))
        .padding([6, 14]),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    container(
        column![header, console_box, prompt_row]
            .spacing(10)
            .padding(12),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .style(move |_t| glass_card(palette))
    .into()
}
