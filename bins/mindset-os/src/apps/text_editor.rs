//! Real Text Editor / Notes App for MindSet OS
//!
//! Create, edit, and save real `.txt` / `.md` files with live word/character count and `Ctrl+S`.

use std::fs;
use std::path::PathBuf;

use iced::widget::{button, column, container, row, scrollable, text, text_input};
use iced::{Alignment, Element, Length};

use crate::theme::{
    glass_card, glass_elevated, h_space, modern_text_input, primary_button, secondary_button,
    ThemePalette,
};
use crate::Message;

#[derive(Debug, Clone)]
pub struct TextEditorState {
    pub file_path: Option<PathBuf>,
    pub file_name: String,
    pub content: String,
    pub dirty: bool,
    pub status: Option<String>,
}

impl Default for TextEditorState {
    fn default() -> Self {
        Self {
            file_path: None,
            file_name: "Untitled.md".to_string(),
            content: String::new(),
            dirty: false,
            status: None,
        }
    }
}

impl TextEditorState {
    pub fn open_file(&mut self, path: PathBuf) {
        match fs::read_to_string(&path) {
            Ok(text) => {
                self.file_name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().to_string())
                    .unwrap_or_else(|| "Note.md".to_string());
                self.file_path = Some(path);
                self.content = text;
                self.dirty = false;
                self.status = Some("Loaded".to_string());
            }
            Err(e) => {
                self.status = Some(format!("Open failed: {e}"));
            }
        }
    }

    pub fn save_current(&mut self) -> Result<PathBuf, String> {
        let target = if let Some(p) = &self.file_path {
            p.clone()
        } else {
            let dir = crate::shell::context_menu::desktop_dir();
            let _ = fs::create_dir_all(&dir);
            let clean_name = if self.file_name.trim().is_empty() {
                "StudyNote.md".to_string()
            } else {
                self.file_name.trim().to_string()
            };
            let path = dir.join(clean_name);
            self.file_path = Some(path.clone());
            path
        };
        fs::write(&target, &self.content).map_err(|e| format!("Save failed: {e}"))?;
        self.dirty = false;
        self.status = Some(format!("Saved {}", target.display()));
        Ok(target)
    }

    pub fn new_note(&mut self) {
        self.file_path = None;
        self.file_name = "Untitled.md".to_string();
        self.content.clear();
        self.dirty = false;
        self.status = Some("New document".to_string());
    }
}

pub fn view<'a>(state: &'a TextEditorState, palette: ThemePalette) -> Element<'a, Message> {
    let words = state.content.split_whitespace().count();
    let chars = state.content.chars().count();

    let toolbar = container(
        row![
            button(text("📄 New").size(11))
                .on_press(Message::TextEditorNew)
                .style(secondary_button(palette))
                .padding([5, 10]),
            button(text("📂 Open...").size(11))
                .on_press(Message::TextEditorPickOpen)
                .style(secondary_button(palette))
                .padding([5, 10]),
            text_input("Filename (e.g. notes.md)", &state.file_name)
                .on_input(Message::TextEditorNameChanged)
                .style(modern_text_input(palette))
                .padding([5, 10])
                .width(200),
            h_space(),
            text(if state.dirty {
                "● Unsaved"
            } else {
                "✓ Saved"
            })
            .size(11)
            .color(if state.dirty {
                palette.warning
            } else {
                palette.success
            }),
            button(text("💾 Save (Ctrl+S)").size(11).color(palette.accent_text))
                .on_press(Message::TextEditorSave)
                .style(primary_button(palette))
                .padding([5, 12]),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .padding([8, 12])
    .width(Length::Fill)
    .style(move |_t| glass_elevated(palette));

    let editor_box = scrollable(
        text_input(
            "Write study notes, formulas, or Markdown...",
            &state.content,
        )
        .on_input(Message::TextEditorContentChanged)
        .on_submit(Message::TextEditorSave)
        .style(modern_text_input(palette))
        .padding(12)
        .width(Length::Fill),
    )
    .height(Length::Fill);

    let status_bar = row![
        text(
            state
                .file_path
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| "Unsaved buffer (saves to Desktop)".to_string())
        )
        .size(10)
        .color(palette.text_muted),
        h_space(),
        text(format!("{words} words • {chars} chars"))
            .size(10)
            .color(palette.text_secondary),
    ]
    .align_y(Alignment::Center);

    container(
        column![toolbar, editor_box, status_bar]
            .spacing(10)
            .padding(12),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .style(move |_t| glass_card(palette))
    .into()
}
