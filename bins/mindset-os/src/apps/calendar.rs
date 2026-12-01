//! Pure-Rust Calendar App for MindSet OS
//!
//! Full monthly grid with Today highlight, Month/Week toggle, and exam/study capsule markers.

use chrono::{Datelike, Local, NaiveDate};
use iced::widget::{button, column, container, row, text};
use iced::{Alignment, Background, Border, Color, Element, Length};

use crate::storage::db::{CapsuleRecord, UserProfile};
use crate::theme::{
    glass_card, glass_elevated, h_space, secondary_button, toggle_button, ThemePalette,
};
use crate::Message;

#[derive(Debug, Clone)]
pub struct CalendarState {
    pub year: i32,
    pub month: u32,
    pub selected_day: u32,
    pub week_view: bool,
}

impl Default for CalendarState {
    fn default() -> Self {
        let today = Local::now().date_naive();
        Self {
            year: today.year(),
            month: today.month(),
            selected_day: today.day(),
            week_view: false,
        }
    }
}

impl CalendarState {
    pub fn prev_month(&mut self) {
        if self.month == 1 {
            self.month = 12;
            self.year -= 1;
        } else {
            self.month -= 1;
        }
        self.selected_day = 1;
    }

    pub fn next_month(&mut self) {
        if self.month == 12 {
            self.month = 1;
            self.year += 1;
        } else {
            self.month += 1;
        }
        self.selected_day = 1;
    }

    pub fn go_today(&mut self) {
        let today = Local::now().date_naive();
        self.year = today.year();
        self.month = today.month();
        self.selected_day = today.day();
    }
}

fn days_in_month(year: i32, month: u32) -> u32 {
    let next = if month == 12 {
        NaiveDate::from_ymd_opt(year + 1, 1, 1)
    } else {
        NaiveDate::from_ymd_opt(year, month + 1, 1)
    };
    next.and_then(|d| d.pred_opt())
        .map(|d| d.day())
        .unwrap_or(30)
}

fn month_name(month: u32) -> &'static str {
    match month {
        1 => "January",
        2 => "February",
        3 => "March",
        4 => "April",
        5 => "May",
        6 => "June",
        7 => "July",
        8 => "August",
        9 => "September",
        10 => "October",
        11 => "November",
        12 => "December",
        _ => "Month",
    }
}

pub fn view<'a>(
    state: &'a CalendarState,
    profile: &'a UserProfile,
    capsules: &'a [CapsuleRecord],
    palette: ThemePalette,
) -> Element<'a, Message> {
    let today = Local::now().date_naive();
    let exam_date = NaiveDate::parse_from_str(&profile.exam_date, "%Y-%m-%d").ok();

    let header = row![
        button(text("◀").size(12))
            .on_press(Message::CalendarPrevMonth)
            .style(secondary_button(palette))
            .padding([5, 10]),
        button(text("Today").size(11))
            .on_press(Message::CalendarGoToday)
            .style(secondary_button(palette))
            .padding([5, 10]),
        button(text("▶").size(12))
            .on_press(Message::CalendarNextMonth)
            .style(secondary_button(palette))
            .padding([5, 10]),
        text(format!("{} {}", month_name(state.month), state.year))
            .size(16)
            .color(palette.text_primary),
        h_space(),
        button(text("Month").size(11))
            .on_press(Message::CalendarSetWeekView(false))
            .style(toggle_button(palette, !state.week_view))
            .padding([5, 10]),
        button(text("Week").size(11))
            .on_press(Message::CalendarSetWeekView(true))
            .style(toggle_button(palette, state.week_view))
            .padding([5, 10]),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let mut weekday_header = row![].spacing(6).width(Length::Fill);
    for wd in ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"] {
        weekday_header = weekday_header.push(
            container(text(wd).size(11).color(palette.text_muted))
                .width(Length::FillPortion(1))
                .align_x(Alignment::Center),
        );
    }

    let first_day = NaiveDate::from_ymd_opt(state.year, state.month, 1).unwrap_or(today);
    let leading_blanks = first_day.weekday().num_days_from_monday() as usize;
    let total_days = days_in_month(state.year, state.month);

    let mut cells: Vec<Option<u32>> = vec![None; leading_blanks];
    for d in 1..=total_days {
        cells.push(Some(d));
    }
    while !cells.len().is_multiple_of(7) {
        cells.push(None);
    }

    let weeks: Vec<&[Option<u32>]> = if state.week_view {
        let idx = cells
            .iter()
            .position(|c| *c == Some(state.selected_day))
            .unwrap_or(0);
        let week_idx = idx / 7;
        vec![&cells[week_idx * 7..(week_idx + 1) * 7]]
    } else {
        cells.chunks(7).collect()
    };

    let mut grid = column![weekday_header].spacing(6).width(Length::Fill);
    for week in weeks {
        let mut row_w = row![].spacing(6).width(Length::Fill);
        for cell in week {
            if let Some(day) = *cell {
                let date = NaiveDate::from_ymd_opt(state.year, state.month, day);
                let is_today = date == Some(today);
                let is_selected = day == state.selected_day;
                let is_exam = date.is_some() && date == exam_date;
                let has_capsules = is_today && !capsules.is_empty();

                let marker = if is_exam {
                    "🎯 Exam"
                } else if has_capsules {
                    "📚 Study"
                } else {
                    ""
                };

                let bg = if is_today {
                    Color {
                        a: 0.25,
                        ..palette.accent
                    }
                } else if is_selected {
                    palette.glass_surface_elevated
                } else {
                    palette.glass_surface
                };

                let day_btn = button(
                    column![
                        text(format!("{day}")).size(13).color(if is_today {
                            palette.accent
                        } else {
                            palette.text_primary
                        }),
                        text(marker).size(9).color(if is_exam {
                            palette.warning
                        } else {
                            palette.success
                        }),
                    ]
                    .spacing(4)
                    .align_x(Alignment::Center)
                    .width(Length::Fill),
                )
                .on_press(Message::CalendarSelectDay(day))
                .padding([10, 4])
                .width(Length::FillPortion(1))
                .style(move |_t, _s| button::Style {
                    background: Some(Background::Color(bg)),
                    border: Border {
                        color: if is_selected {
                            palette.accent
                        } else {
                            palette.glass_border
                        },
                        width: if is_selected { 1.5 } else { 1.0 },
                        radius: 8.0.into(),
                    },
                    text_color: palette.text_primary,
                    ..Default::default()
                });
                row_w = row_w.push(day_btn);
            } else {
                row_w = row_w.push(container(text("")).width(Length::FillPortion(1)));
            }
        }
        grid = grid.push(row_w);
    }

    let selected_info = container(
        row![
            text(format!(
                "Selected: {} {}, {}",
                month_name(state.month),
                state.selected_day,
                state.year
            ))
            .size(12)
            .color(palette.text_primary),
            h_space(),
            text(format!(
                "Target Exam: {} ({} days left)",
                profile.exam_date,
                profile.days_remaining()
            ))
            .size(11)
            .color(palette.accent),
        ]
        .align_y(Alignment::Center),
    )
    .padding([10, 14])
    .width(Length::Fill)
    .style(move |_t| glass_elevated(palette));

    container(column![header, grid, selected_info].spacing(12).padding(16))
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_t| glass_card(palette))
        .into()
}
