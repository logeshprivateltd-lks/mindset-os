//! Floating Context Menu & Desktop File Operations for MindSet OS
//!
//! Renders right-click context menus for:
//! - Empty Desktop Wallpaper (Refresh, New Folder, New Study Note, Wallpaper, Personalize, Terminal, Display)
//! - File & Folder Items (Open, Rename, Copy Path, Move to Trash / Delete, Properties)
//! - Dock App Icons (Open / New Window, Pin / Unpin, Quit)

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use iced::widget::{button, column, container, mouse_area, row, rule, text, text_input};
use iced::{Alignment, Background, Border, Color, Element, Length, Padding, Point, Shadow, Vector};
use mindset_core::WindowId;

use crate::theme::{
    danger_button, h_space, primary_button, px_space, secondary_button, v_space, ThemePalette,
    TYPE_BODY, TYPE_CAPTION,
};
use crate::Message;

/// A file or folder entry displayed on the desktop canvas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesktopIconEntry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
    pub extension: String,
}

/// Target that triggered the active context menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContextMenuTarget {
    DesktopEmpty,
    FileItem {
        path: PathBuf,
        name: String,
        is_dir: bool,
        from_desktop: bool,
    },
    DockApp {
        window_id: WindowId,
        name: String,
        is_running: bool,
        is_pinned: bool,
    },
}

/// File metadata displayed in the Properties popup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilePropertiesInfo {
    pub name: String,
    pub path: String,
    pub kind: String,
    pub size_label: String,
    pub modified_label: String,
}

/// Ephemeral state for the active floating context menu.
#[derive(Debug, Clone)]
pub struct ContextMenuState {
    pub target: ContextMenuTarget,
    pub position: Point,
    pub inline_rename_target: Option<PathBuf>,
    pub inline_rename_input: String,
    pub inline_new_folder_active: bool,
    pub inline_new_folder_input: String,
    pub properties_info: Option<FilePropertiesInfo>,
}

impl ContextMenuState {
    pub fn new(target: ContextMenuTarget, position: Point) -> Self {
        Self {
            target,
            position,
            inline_rename_target: None,
            inline_rename_input: String::new(),
            inline_new_folder_active: false,
            inline_new_folder_input: String::new(),
            properties_info: None,
        }
    }
}

/// Resolve `~/Desktop` safely, falling back to `~/MindSetDesktop` or temp dir if missing.
pub fn desktop_dir() -> PathBuf {
    if let Some(dir) = dirs::desktop_dir() {
        return dir;
    }
    if let Some(home) = dirs::home_dir() {
        return home.join("Desktop");
    }
    std::env::temp_dir().join("mindset-desktop")
}

/// Scan a directory for visible desktop entries (folders first, alphabetical).
pub fn scan_desktop_icons_in(dir: &Path) -> Vec<DesktopIconEntry> {
    let Ok(read_dir) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut entries = Vec::new();
    for item in read_dir.flatten() {
        let path = item.path();
        let name = item.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        let is_dir = path.is_dir();
        let extension = if is_dir {
            String::new()
        } else {
            path.extension()
                .map(|e| e.to_string_lossy().to_lowercase())
                .unwrap_or_default()
        };
        entries.push(DesktopIconEntry {
            name,
            path,
            is_dir,
            extension,
        });
    }
    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    entries.truncate(18);
    entries
}

/// Scan `~/Desktop` for desktop icons.
pub fn scan_desktop_icons() -> Vec<DesktopIconEntry> {
    let dir = desktop_dir();
    scan_desktop_icons_in(&dir)
}

/// Clamp floating menu coordinates cleanly inside the screen bounds.
pub fn clamp_menu_position(
    pos: Point,
    screen_w: f32,
    screen_h: f32,
    menu_w: f32,
    menu_h: f32,
) -> Point {
    let safe_w = screen_w.max(menu_w + 32.0);
    let safe_h = screen_h.max(menu_h + 72.0);
    let max_x = (safe_w - menu_w - 14.0).max(14.0);
    let max_y = (safe_h - menu_h - 68.0).max(46.0);
    Point::new(pos.x.clamp(14.0, max_x), pos.y.clamp(46.0, max_y))
}

/// Create a new folder in `dir`, appending a numeric suffix if the name already exists.
pub fn create_folder_in(dir: &Path, raw_name: &str) -> Result<PathBuf, String> {
    let trimmed = raw_name.trim();
    if trimmed.is_empty() {
        return Err("Folder name cannot be empty".to_string());
    }
    let sanitized: String = trimmed
        .chars()
        .filter(|c| !matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
        .collect();
    let base_name = if sanitized.trim().is_empty() {
        "New Folder".to_string()
    } else {
        sanitized.trim().to_string()
    };

    fs::create_dir_all(dir).map_err(|e| format!("Failed to prepare directory: {e}"))?;

    let mut candidate = dir.join(&base_name);
    let mut idx = 2usize;
    while candidate.exists() {
        candidate = dir.join(format!("{base_name} ({idx})"));
        idx += 1;
    }
    fs::create_dir_all(&candidate).map_err(|e| format!("Failed to create folder: {e}"))?;
    Ok(candidate)
}

/// Create a new `.md` study note inside `dir` with starter Markdown content.
pub fn create_study_note_in(dir: &Path) -> Result<PathBuf, String> {
    fs::create_dir_all(dir).map_err(|e| format!("Failed to prepare directory: {e}"))?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() % 100_000)
        .unwrap_or(1);
    let mut candidate = dir.join(format!("Study Note {stamp}.md"));
    let mut idx = 2usize;
    while candidate.exists() {
        candidate = dir.join(format!("Study Note {stamp}_{idx}.md"));
        idx += 1;
    }
    let starter = "# Study Note\n\n## Key Concepts\n- \n\n## Active Recall Questions\n1. \n";
    fs::write(&candidate, starter).map_err(|e| format!("Failed to write study note: {e}"))?;
    Ok(candidate)
}

/// Rename a file or folder in place.
pub fn rename_entry(path: &Path, new_name: &str) -> Result<PathBuf, String> {
    let trimmed = new_name.trim();
    if trimmed.is_empty() {
        return Err("Name cannot be empty".to_string());
    }
    if trimmed.contains('/') || trimmed.contains('\\') {
        return Err("Name cannot contain path separators".to_string());
    }
    let Some(parent) = path.parent() else {
        return Err("Cannot rename root path".to_string());
    };
    let target = parent.join(trimmed);
    if target == path {
        return Ok(target);
    }
    if target.exists() {
        return Err(format!("'{}' already exists", trimmed));
    }
    fs::rename(path, &target).map_err(|e| format!("Rename failed: {e}"))?;
    Ok(target)
}

/// Move `path` to `~/.local/share/Trash/files` on Linux (or `trash_root` in tests), or delete directly as fallback.
pub fn move_to_trash_or_delete_with_root(
    path: &Path,
    trash_root: Option<&Path>,
) -> Result<String, String> {
    if !path.exists() {
        return Err("Item no longer exists".to_string());
    }
    if let Some(trash_dir) = trash_root {
        if fs::create_dir_all(trash_dir).is_ok() {
            if let Some(file_name) = path.file_name() {
                let mut dest = trash_dir.join(file_name);
                if dest.exists() {
                    let stamp = SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .map(|d| d.as_secs())
                        .unwrap_or(0);
                    dest = trash_dir.join(format!("{}_{}", stamp, file_name.to_string_lossy()));
                }
                if fs::rename(path, &dest).is_ok() {
                    return Ok(format!("Moved '{}' to Trash", file_name.to_string_lossy()));
                }
            }
        }
    }
    if path.is_dir() {
        fs::remove_dir_all(path).map_err(|e| format!("Delete folder failed: {e}"))?;
    } else {
        fs::remove_file(path).map_err(|e| format!("Delete file failed: {e}"))?;
    }
    Ok(format!(
        "Deleted '{}'",
        path.file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| "item".to_string())
    ))
}

/// Move `path` to system Trash on Linux or delete cleanly.
pub fn move_to_trash_or_delete(path: &Path) -> Result<String, String> {
    #[cfg(target_os = "linux")]
    let trash_dir = dirs::data_local_dir().map(|d| d.join("Trash").join("files"));
    #[cfg(not(target_os = "linux"))]
    let trash_dir: Option<PathBuf> = None;

    move_to_trash_or_delete_with_root(path, trash_dir.as_deref())
}

/// Compute human-readable file/folder metadata for Properties dialog.
pub fn compute_file_properties(path: &Path) -> FilePropertiesInfo {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| path.display().to_string());
    let is_dir = path.is_dir();
    let kind = if is_dir {
        "Folder".to_string()
    } else {
        let ext = path
            .extension()
            .map(|e| e.to_string_lossy().to_uppercase())
            .unwrap_or_default();
        if ext.is_empty() {
            "File".to_string()
        } else {
            format!("{ext} Document")
        }
    };
    let meta = fs::metadata(path).ok();
    let size_label = if is_dir {
        let count = fs::read_dir(path).map(|rd| rd.count()).unwrap_or(0);
        format!("{count} items")
    } else {
        let bytes = meta.as_ref().map(|m| m.len()).unwrap_or(0);
        if bytes < 1024 {
            format!("{bytes} B")
        } else if bytes < 1024 * 1024 {
            format!("{:.1} KB", bytes as f32 / 1024.0)
        } else {
            format!("{:.2} MB", bytes as f32 / (1024.0 * 1024.0))
        }
    };
    let modified_label = meta
        .and_then(|m| m.modified().ok())
        .map(|t| {
            let secs = t.elapsed().unwrap_or(Duration::from_secs(0)).as_secs();
            if secs < 60 {
                "Just now".to_string()
            } else if secs < 3600 {
                format!("{} min ago", secs / 60)
            } else if secs < 86400 {
                format!("{} hr ago", secs / 3600)
            } else {
                format!("{} days ago", secs / 86400)
            }
        })
        .unwrap_or_else(|| "Unknown".to_string());

    FilePropertiesInfo {
        name,
        path: path.display().to_string(),
        kind,
        size_label,
        modified_label,
    }
}

/// Launch a terminal emulator in `dir` asynchronously without blocking the UI thread.
pub fn spawn_terminal_in_dir(dir: &Path) {
    let target = if dir.is_dir() {
        dir.to_path_buf()
    } else {
        dir.parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(desktop_dir)
    };

    tokio::spawn(async move {
        #[cfg(target_os = "linux")]
        {
            for term in ["x-terminal-emulator", "foot", "alacritty", "kitty", "xterm"] {
                let mut cmd = tokio::process::Command::new(term);
                cmd.current_dir(&target);
                if cmd.spawn().is_ok() {
                    return;
                }
            }
        }
        #[cfg(target_os = "windows")]
        {
            let mut wt = tokio::process::Command::new("wt");
            wt.args(["-d", &target.display().to_string()]);
            if wt.spawn().is_ok() {
                return;
            }
            let _ = tokio::process::Command::new("cmd")
                .args(["/C", "start", "cmd.exe"])
                .current_dir(&target)
                .spawn();
        }
    });
}

fn menu_item_button<'a>(
    label: &'a str,
    msg: Message,
    palette: ThemePalette,
    danger: bool,
) -> Element<'a, Message> {
    let text_color = if danger {
        palette.danger
    } else {
        palette.text_primary
    };
    let hover_bg = if danger {
        Color {
            a: 0.14,
            ..palette.danger
        }
    } else {
        Color {
            a: 0.14,
            ..palette.accent
        }
    };

    button(
        row![text(label).size(TYPE_BODY).color(text_color)]
            .width(Length::Fill)
            .align_y(Alignment::Center),
    )
    .on_press(msg)
    .width(Length::Fill)
    .padding([7, 12])
    .style(move |_theme, status| match status {
        button::Status::Hovered | button::Status::Pressed => button::Style {
            background: Some(Background::Color(hover_bg)),
            text_color,
            border: Border {
                radius: 7.0.into(),
                ..Default::default()
            },
            ..Default::default()
        },
        _ => button::Style {
            background: None,
            text_color,
            border: Border {
                radius: 7.0.into(),
                ..Default::default()
            },
            ..Default::default()
        },
    })
    .into()
}

/// Render the floating context menu positioned at the clamped cursor coordinates.
pub fn view<'a>(
    state: &'a ContextMenuState,
    palette: ThemePalette,
    screen_w: f32,
    screen_h: f32,
) -> Element<'a, Message> {
    let (menu_w, est_h) = if state.properties_info.is_some() {
        (330.0, 240.0)
    } else if state.inline_new_folder_active || state.inline_rename_target.is_some() {
        (280.0, 145.0)
    } else {
        match &state.target {
            ContextMenuTarget::DesktopEmpty => (236.0, 290.0),
            ContextMenuTarget::FileItem { .. } => (224.0, 210.0),
            ContextMenuTarget::DockApp { is_running, .. } => {
                (224.0, if *is_running { 145.0 } else { 112.0 })
            }
        }
    };

    let clamped = clamp_menu_position(state.position, screen_w, screen_h, menu_w, est_h);

    let card_content: Element<'a, Message> = if let Some(info) = &state.properties_info {
        column![
            text("Properties").size(15).color(palette.text_primary),
            rule::horizontal(1),
            row![
                text("Name:").size(TYPE_CAPTION).color(palette.text_muted),
                h_space(),
                text(&info.name)
                    .size(TYPE_CAPTION)
                    .color(palette.text_primary),
            ]
            .width(Length::Fill),
            row![
                text("Type:").size(TYPE_CAPTION).color(palette.text_muted),
                h_space(),
                text(&info.kind)
                    .size(TYPE_CAPTION)
                    .color(palette.text_primary),
            ]
            .width(Length::Fill),
            row![
                text("Size:").size(TYPE_CAPTION).color(palette.text_muted),
                h_space(),
                text(&info.size_label)
                    .size(TYPE_CAPTION)
                    .color(palette.text_primary),
            ]
            .width(Length::Fill),
            row![
                text("Modified:")
                    .size(TYPE_CAPTION)
                    .color(palette.text_muted),
                h_space(),
                text(&info.modified_label)
                    .size(TYPE_CAPTION)
                    .color(palette.text_primary),
            ]
            .width(Length::Fill),
            text(&info.path).size(11).color(palette.text_secondary),
            row![
                h_space(),
                button(text("Close").size(TYPE_CAPTION))
                    .on_press(Message::ContextMenuCancel)
                    .style(secondary_button(palette))
                    .padding([6, 12]),
            ]
            .width(Length::Fill),
        ]
        .spacing(8)
        .into()
    } else if state.inline_new_folder_active {
        column![
            text("New Folder").size(14).color(palette.text_primary),
            text_input("Folder name...", &state.inline_new_folder_input)
                .on_input(Message::ContextNewFolderInput)
                .on_submit(Message::ContextNewFolderSubmit)
                .padding([7, 10])
                .width(Length::Fill),
            row![
                h_space(),
                button(text("Cancel").size(TYPE_CAPTION))
                    .on_press(Message::ContextMenuCancel)
                    .style(secondary_button(palette))
                    .padding([6, 10]),
                button(text("Create").size(TYPE_CAPTION))
                    .on_press(Message::ContextNewFolderSubmit)
                    .style(primary_button(palette))
                    .padding([6, 12]),
            ]
            .spacing(8)
            .width(Length::Fill),
        ]
        .spacing(8)
        .into()
    } else if state.inline_rename_target.is_some() {
        column![
            text("Rename Item").size(14).color(palette.text_primary),
            text_input("New name...", &state.inline_rename_input)
                .on_input(Message::ContextFileRenameInput)
                .on_submit(Message::ContextFileRenameSubmit)
                .padding([7, 10])
                .width(Length::Fill),
            row![
                h_space(),
                button(text("Cancel").size(TYPE_CAPTION))
                    .on_press(Message::ContextMenuCancel)
                    .style(secondary_button(palette))
                    .padding([6, 10]),
                button(text("Rename").size(TYPE_CAPTION))
                    .on_press(Message::ContextFileRenameSubmit)
                    .style(primary_button(palette))
                    .padding([6, 12]),
            ]
            .spacing(8)
            .width(Length::Fill),
        ]
        .spacing(8)
        .into()
    } else {
        match &state.target {
            ContextMenuTarget::DesktopEmpty => column![
                menu_item_button("Refresh", Message::ContextRefreshDesktop, palette, false),
                menu_item_button(
                    "New Folder...",
                    Message::ContextNewFolderStart,
                    palette,
                    false
                ),
                menu_item_button(
                    "New Study Note...",
                    Message::ContextNewStudyNote,
                    palette,
                    false
                ),
                rule::horizontal(1),
                menu_item_button(
                    "Change Wallpaper...",
                    Message::ContextOpenWallpaper,
                    palette,
                    false
                ),
                menu_item_button(
                    "Personalize UI...",
                    Message::ContextOpenPersonalize,
                    palette,
                    false
                ),
                menu_item_button(
                    "Open Terminal Here",
                    Message::ContextOpenTerminal,
                    palette,
                    false
                ),
                menu_item_button(
                    "Display & System Settings",
                    Message::ContextOpenDisplaySettings,
                    palette,
                    false
                ),
            ]
            .spacing(3)
            .into(),
            ContextMenuTarget::FileItem { .. } => column![
                menu_item_button("Open", Message::ContextFileOpen, palette, false),
                menu_item_button("Rename", Message::ContextFileRenameStart, palette, false),
                menu_item_button("Copy Path", Message::ContextFileCopyPath, palette, false),
                rule::horizontal(1),
                menu_item_button(
                    "Move to Trash / Delete",
                    Message::ContextFileDelete,
                    palette,
                    true
                ),
                menu_item_button("Properties", Message::ContextFileProperties, palette, false),
            ]
            .spacing(3)
            .into(),
            ContextMenuTarget::DockApp {
                name,
                is_running,
                is_pinned,
                ..
            } => {
                let mut items = column![
                    text(name.as_str()).size(11).color(palette.text_muted),
                    menu_item_button(
                        if *is_running {
                            "Focus / Open Window"
                        } else {
                            "Open"
                        },
                        Message::ContextDockOpen,
                        palette,
                        false
                    ),
                    menu_item_button(
                        if *is_pinned {
                            "Unpin from Dock"
                        } else {
                            "Pin to Dock"
                        },
                        Message::ContextDockTogglePin,
                        palette,
                        false
                    ),
                ]
                .spacing(3);
                if *is_running {
                    items = items.push(rule::horizontal(1)).push(menu_item_button(
                        "Quit App",
                        Message::ContextDockQuit,
                        palette,
                        true,
                    ));
                }
                items.into()
            }
        }
    };

    let vm_safe = crate::is_low_vram_or_vm_mode();
    let bg = if vm_safe {
        Color {
            a: 0.98,
            ..palette.glass_surface_elevated
        }
    } else {
        Color {
            a: 0.95,
            ..palette.glass_surface_elevated
        }
    };

    let menu_card = mouse_area(
        container(card_content)
            .width(Length::Fixed(menu_w))
            .padding(Padding::from([8, 8]))
            .style(move |_theme| container::Style {
                background: Some(Background::Color(bg)),
                border: Border {
                    color: palette.glass_border,
                    width: 1.0,
                    radius: 12.0.into(),
                },
                shadow: Shadow {
                    color: Color {
                        r: 0.0,
                        g: 0.0,
                        b: 0.0,
                        a: if vm_safe { 0.16 } else { 0.28 },
                    },
                    offset: Vector::new(0.0, 8.0),
                    blur_radius: if vm_safe { 6.0 } else { 18.0 },
                },
                ..Default::default()
            }),
    )
    .on_press(Message::NoOp);

    let positioned = container(
        column![
            px_space(0.0, clamped.y),
            row![px_space(clamped.x, 0.0), menu_card, h_space()].align_y(Alignment::Start),
            v_space(),
        ]
        .width(Length::Fill)
        .height(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fill);

    // Keep unused import warning away when danger_button isn't needed directly
    let _ = danger_button;

    mouse_area(positioned)
        .on_press(Message::ContextMenuCancel)
        .on_right_press(Message::ContextMenuCancel)
        .into()
}
