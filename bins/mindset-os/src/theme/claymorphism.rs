//! Claymorphic Styling & Gradient Shading for Maindy AI
//!
//! Provides puffy, tactile gradient-shaded containers with 2px specular rim lighting
//! and soft colored drop shadows reserved exclusively for Maindy AI components:
//! - Floating Claymorphic Maindy AI Orb
//! - 28px rounded Claymorphic chat bubbles & headers in Maindy AI Workspace

use iced::widget::container;
use iced::{Background, Border, Color, Element, Shadow, Theme, Vector};

#[derive(Debug, Clone, Copy)]
pub struct ClayPalette {
    pub grad_top: Color,
    pub grad_bottom: Color,
    pub rim_light: Color,
    pub outer_shadow: Color,
    pub text_primary: Color,
    pub text_muted: Color,
}

impl Default for ClayPalette {
    fn default() -> Self {
        Self {
            grad_top: Color::from_rgb(0.561, 0.482, 1.0), // #8F7BFF Soft Lavender
            grad_bottom: Color::from_rgb(0.357, 0.322, 0.941), // #5B52F0 Deep Periwinkle
            rim_light: Color::from_rgba(1.0, 1.0, 1.0, 0.65), // 2px bright inner specular rim
            outer_shadow: Color::from_rgba(0.357, 0.322, 0.941, 0.45), // Soft colored drop shadow
            text_primary: Color::WHITE,
            text_muted: Color::from_rgba(1.0, 1.0, 1.0, 0.85),
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct ClayShellSpec {
    bg: Color,
    border_color: Color,
    border_width: f32,
    radius: f32,
    padding: iced::Padding,
    text_color: Option<Color>,
    inner_highlight_alpha: f32,
    inner_offset: Vector,
    inner_blur: f32,
    outer_shadow_color: Color,
    outer_offset: Vector,
    outer_blur: f32,
    size: Option<f32>,
}

/// Flat VM-safe style using a single `alpha = 0.96` surface fill without blur shadows.
pub fn clay_flat_vm_style(
    bg: Color,
    border_color: Color,
    border_width: f32,
    radius: f32,
    text_color: Option<Color>,
) -> container::Style {
    container::Style {
        text_color,
        background: Some(Background::Color(Color { a: 0.96, ..bg })),
        border: Border {
            color: Color {
                a: border_color.a.min(0.32),
                ..border_color
            },
            width: border_width.min(1.2),
            radius: radius.into(),
        },
        shadow: Shadow::default(),
        ..Default::default()
    }
}

fn clay_shell<'a, M: 'a>(
    content: impl Into<Element<'a, M>>,
    spec: ClayShellSpec,
) -> Element<'a, M> {
    let low_vram = crate::is_low_vram_or_vm_mode();
    let mut inner = container(content).padding(spec.padding);
    if let Some(dim) = spec.size {
        inner = inner
            .width(dim)
            .height(dim)
            .align_x(iced::Alignment::Center)
            .align_y(iced::Alignment::Center);
    }

    if low_vram {
        return inner
            .style(move |_theme: &Theme| {
                clay_flat_vm_style(
                    spec.bg,
                    spec.border_color,
                    spec.border_width,
                    spec.radius,
                    spec.text_color,
                )
            })
            .into();
    }

    let inner_shadow = Shadow {
        color: Color::from_rgba(1.0, 1.0, 1.0, spec.inner_highlight_alpha),
        offset: spec.inner_offset,
        blur_radius: spec.inner_blur,
    };

    container(inner.style(move |_theme: &Theme| container::Style {
        text_color: spec.text_color,
        background: Some(Background::Color(spec.bg)),
        border: Border {
            color: spec.border_color,
            width: spec.border_width,
            radius: spec.radius.into(),
        },
        shadow: inner_shadow,
        ..Default::default()
    }))
    .style(move |_theme: &Theme| container::Style {
        background: None,
        border: Border {
            radius: spec.radius.into(),
            ..Default::default()
        },
        shadow: Shadow {
            color: spec.outer_shadow_color,
            offset: spec.outer_offset,
            blur_radius: spec.outer_blur,
        },
        ..Default::default()
    })
    .into()
}

/// Puffy Claymorphic card container with tactile inner dome + tinted outer drop shadow
pub fn clay_card<'a, M: 'a>(content: impl Into<Element<'a, M>>, radius: f32) -> Element<'a, M> {
    let p = ClayPalette::default();
    clay_shell(
        content,
        ClayShellSpec {
            bg: p.grad_bottom,
            border_color: p.rim_light,
            border_width: 1.5,
            radius,
            padding: iced::Padding::from(14),
            text_color: None,
            inner_highlight_alpha: 0.38,
            inner_offset: Vector::new(-2.5, -2.5),
            inner_blur: 6.0,
            outer_shadow_color: p.outer_shadow,
            outer_offset: Vector::new(2.0, 9.0),
            outer_blur: 22.0,
            size: None,
        },
    )
}

/// Floating Claymorphic circular orb for Maindy AI with physics scale support (1.0 -> 1.08 hover -> 0.92 press)
pub fn clay_orb<'a, M: 'a>(content: impl Into<Element<'a, M>>, size: f32) -> Element<'a, M> {
    let p = ClayPalette::default();
    clay_shell(
        content,
        ClayShellSpec {
            bg: p.grad_bottom,
            border_color: p.rim_light,
            border_width: 2.0,
            radius: 999.0,
            padding: iced::Padding::ZERO,
            text_color: None,
            inner_highlight_alpha: 0.45,
            inner_offset: Vector::new(-3.0, -3.0),
            inner_blur: 7.0,
            outer_shadow_color: p.outer_shadow,
            outer_offset: Vector::new(2.0, 10.0),
            outer_blur: 24.0,
            size: Some(size),
        },
    )
}

/// 28px rounded Claymorphic chat bubble for Maindy AI tutor responses
pub fn clay_bubble<'a, M: 'a>(content: impl Into<Element<'a, M>>, radius: f32) -> Element<'a, M> {
    let p = ClayPalette::default();
    clay_shell(
        content,
        ClayShellSpec {
            bg: p.grad_bottom,
            border_color: p.rim_light,
            border_width: 1.5,
            radius,
            padding: iced::Padding::from(12),
            text_color: None,
            inner_highlight_alpha: 0.35,
            inner_offset: Vector::new(-2.0, -2.0),
            inner_blur: 5.0,
            outer_shadow_color: p.outer_shadow,
            outer_offset: Vector::new(1.5, 6.0),
            outer_blur: 16.0,
            size: None,
        },
    )
}

/// Soft warm-tinted Claymorphic tutor card with crisp dark ink (WCAG AAA >= 12:1).
/// Replaces harsh solid purple bubbles with a tactile alabaster-lavender clay dome,
/// top-left specular inner highlight, and soft ambient drop shadow.
pub fn clay_tutor_card<'a, M: 'a>(
    content: impl Into<Element<'a, M>>,
    radius: f32,
) -> Element<'a, M> {
    let warm_surface = Color::from_rgb(0.976, 0.961, 1.0); // #F9F5FF soft warm lavender-cream
    let rim = Color::from_rgba(0.45, 0.38, 0.92, 0.24);
    let shadow_tint = Color::from_rgba(0.28, 0.22, 0.65, 0.18);
    clay_shell(
        content,
        ClayShellSpec {
            bg: warm_surface,
            border_color: rim,
            border_width: 1.2,
            radius,
            padding: iced::Padding::from([12, 16]),
            text_color: Some(Color::from_rgb(0.09, 0.11, 0.22)),
            inner_highlight_alpha: 0.85,
            inner_offset: Vector::new(-2.0, -2.0),
            inner_blur: 5.0,
            outer_shadow_color: shadow_tint,
            outer_offset: Vector::new(2.0, 6.0),
            outer_blur: 16.0,
            size: None,
        },
    )
}

/// Soft honey-tinted Claymorphic inline card for interactive Study Capsules & confirmations.
pub fn clay_capsule_card<'a, M: 'a>(
    content: impl Into<Element<'a, M>>,
    radius: f32,
) -> Element<'a, M> {
    let warm_cream = Color::from_rgb(1.0, 0.976, 0.941); // #FFF9F0 warm tactile clay
    let rim = Color::from_rgba(0.92, 0.54, 0.12, 0.34);
    let shadow_tint = Color::from_rgba(0.45, 0.24, 0.04, 0.14);
    clay_shell(
        content,
        ClayShellSpec {
            bg: warm_cream,
            border_color: rim,
            border_width: 1.2,
            radius,
            padding: iced::Padding::from(14),
            text_color: Some(Color::from_rgb(0.11, 0.10, 0.14)),
            inner_highlight_alpha: 0.90,
            inner_offset: Vector::new(-2.0, -2.0),
            inner_blur: 5.0,
            outer_shadow_color: shadow_tint,
            outer_offset: Vector::new(2.0, 6.0),
            outer_blur: 14.0,
            size: None,
        },
    )
}

/// Claymorphic top header banner for Maindy AI
pub fn clay_header<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    let p = ClayPalette::default();
    clay_shell(
        content,
        ClayShellSpec {
            bg: p.grad_bottom,
            border_color: p.rim_light,
            border_width: 1.5,
            radius: 28.0,
            padding: iced::Padding::from([8, 14]),
            text_color: None,
            inner_highlight_alpha: 0.35,
            inner_offset: Vector::new(-2.0, -2.0),
            inner_blur: 5.0,
            outer_shadow_color: p.outer_shadow,
            outer_offset: Vector::new(1.5, 6.0),
            outer_blur: 16.0,
            size: None,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_clay_flat_vm_style_uses_096_alpha_and_zero_blur() {
        let p = ClayPalette::default();
        let style = clay_flat_vm_style(p.grad_bottom, p.rim_light, 1.5, 28.0, Some(Color::WHITE));
        assert_eq!(
            style.background,
            Some(Background::Color(Color {
                a: 0.96,
                ..p.grad_bottom
            }))
        );
        assert_eq!(style.shadow.blur_radius, 0.0);
    }
}
