//! Spotifast's look for fastframe-ui's components: fastframe's own look
//! customised to Spotifast's shapes, drawn in Spotifast's palette, and the
//! button styles Spotifast's controls draw with.
//!
//! The palette fills fastframe-ui's colours through the sixteen base
//! names every fastframe palette shares, so a theme file, Omarchy's palette
//! or the album-art tint reach the components the same way they reach
//! Spotifast's own views.

use egui::{Color32, StrokeKind};
use fastframe_ui::{
    BaseColors, ButtonConfiguration, ButtonStyle, Colors, ControlSizes, Elevation, Look, PerSize,
    ShadowColors, ShadowShape, Size, Theme, Tokens,
};

use crate::theme::{Icon, Palette, RADIUS};

/// fastframe-ui's colours from a Spotifast palette.
pub fn colors(palette: &Palette) -> Colors {
    let mut colors = Colors::from_base(
        "Spotifast",
        palette.dark,
        &BaseColors {
            window: palette.window,
            panel: palette.panel,
            surface: palette.surface,
            surface_hover: palette.surface_hover,
            surface_active: palette.surface_active,
            outline: palette.outline,
            text: palette.text,
            secondary: palette.secondary,
            accent: palette.accent,
            accent_hover: palette.accent_hover,
            on_accent: palette.on_accent,
            danger: palette.danger,
            warning: palette.warning,
            popover: palette.overlay,
            // egui::Modal's backdrop, which the dialogs always had.
            scrim: Color32::from_black_alpha(if palette.dark { 150 } else { 80 }),
        },
    );
    colors.shadows = ShadowColors::uniform(palette.shadow, palette.shadow, palette.shadow);
    // The song table sits on the page as the song lists always did: no
    // background, header band or line under the header. Its rows and
    // headings are its style's (`ui::collection::SongTableStyle`).
    colors.table.background = Color32::TRANSPARENT;
    colors.table.head = Color32::TRANSPARENT;
    colors.table.row_border = Color32::TRANSPARENT;
    colors
}

/// The heights Spotifast's controls come in, by fastframe-ui size: the
/// 28-point icon button, the 30-point soft button and 30-point toolbar
/// icons, the 32-point pill, and the player's 38-point controls.
const HEIGHTS: [f32; 4] = [28.0, 30.0, 32.0, 38.0];

/// Spotifast's look: fastframe's, with Spotifast's corners, control
/// heights, menu rows and shadows, in `palette`.
pub fn look(palette: &Palette) -> Look {
    let colors = colors(palette);
    Look::fastframe()
        .named("Spotifast")
        .with_theme(Theme::uniform("Spotifast", colors))
        .with_shape(|shape| {
            // Controls, cards and menus share one corner (theme.rs RADIUS).
            shape.radius = f32::from(RADIUS);
            shape.radius_lg = f32::from(RADIUS);
            let [xsmall, small, medium, large] = HEIGHTS;
            shape.controls = ControlSizes {
                heights: PerSize::new(xsmall, small, medium, large),
                paddings: PerSize::new(8.0, 12.0, 18.0, 20.0),
                text_sizes: PerSize::new(12.0, 13.0, 13.0, 14.0),
                icon_sizes: PerSize::new(16.0, 15.0, 19.0, 26.0),
                gaps: PerSize::new(4.0, 6.0, 6.0, 8.0),
            };
            shape.elevation = Elevation::uniform(
                ShadowShape::down(1, 3),
                ShadowShape::down(6, 20),
                ShadowShape::down(6, 24),
            );
            // Descriptions under a setting's title, at 12.5.
            shape.type_scale.subheadline.size = 12.5;
            let metrics = &mut shape.metrics;
            // Menus: 34-point rows, text 10 in, the icon's 16 and 10 to the
            // label, 4 around the rows.
            metrics.menu.row_height = 34.0;
            metrics.menu.padding = f32::from(crate::theme::MENU_PADDING);
            metrics.menu.inset = 10.0;
            metrics.menu.icon = 16.0;
            metrics.menu.icon_gap = 10.0;
            metrics.menu.separator = 9.0;
            metrics.popover.radius = fastframe_ui::metrics::Corner::Points(f32::from(RADIUS));
            metrics.dialog.radius = fastframe_ui::metrics::Corner::Points(f32::from(RADIUS));
            // Settings rows sit back to back with their text at the top, as
            // Spotifast's did; the space between them is the caller's.
            metrics.settings.row_height = 0.0;
            metrics.settings.row_padding = 0.0;
        })
}

/// Draws fastframe-ui's components in Spotifast's look and `palette`,
/// keeping the egui style [`crate::theme::apply`] builds.
pub fn apply(ctx: &egui::Context, palette: &Palette) {
    fastframe_ui::set_look(ctx, look(palette));
}

/// The size whose height is nearest `edge` points, for a control that
/// used to take its own size.
pub fn size_for(edge: f32) -> Size {
    let index = HEIGHTS
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| (*a - edge).abs().total_cmp(&(*b - edge).abs()))
        .map_or(1, |(index, _)| index);
    [Size::XSmall, Size::Small, Size::Medium, Size::Large][index]
}

/// Use one hover scale for every icon. Toggles keep their state colour.
pub struct IconStyle {
    pub icon: Icon,
    pub size: f32,
    pub color: Color32,
    pub hover: Option<Color32>,
}

impl ButtonStyle for IconStyle {
    fn paint(&self, ui: &egui::Ui, button: &ButtonConfiguration<'_>) {
        let state = button.state;
        let t = crate::motion::hover(ui.ctx(), button.id, state.enabled && state.hovered);
        let tint = if !state.enabled {
            self.color.gamma_multiply(0.5)
        } else {
            let lit = if state.focused { 1.0 } else { t };
            crate::motion::blend(self.color, self.hover.unwrap_or(self.color), lit)
        };
        let size = if state.pressed {
            self.size * 0.94
        } else {
            self.size * (1.0 + 0.1 * t)
        };
        crate::theme::paint_icon(ui, self.icon, button.rect, size, tint);
        focus_ring(ui, button);
    }

    fn fits_icon(&self) -> bool {
        true
    }
}

/// The muted rounded button of row and header actions: a surface fill
/// that lifts on hover, inverted while selected.
pub struct SoftStyle;

impl ButtonStyle for SoftStyle {
    fn paint(&self, ui: &egui::Ui, button: &ButtonConfiguration<'_>) {
        let theme = button.tokens();
        let state = button.state;
        let fill = if state.selected {
            theme.foreground
        } else {
            crate::motion::blend(
                theme.secondary.background,
                theme.secondary.hover,
                crate::motion::hover(ui.ctx(), button.id, state.hovered),
            )
        };
        let text = if state.selected {
            theme.background
        } else {
            theme.foreground
        };
        button.paint_frame(button.rect.height() / 2.0, fill, None);
        button.paint_content(ui, text, false);
        focus_ring(ui, button);
    }

    fn font(
        &self,
        _ctx: &egui::Context,
        _theme: &Tokens,
        _size: Size,
        _tint: Option<fastframe_ui::Tint>,
    ) -> egui::FontId {
        crate::theme::medium(13.0)
    }
}

/// Spotifast's focus ring: the accent, two points out, on any button.
fn focus_ring(ui: &egui::Ui, button: &ButtonConfiguration<'_>) {
    if button.state.focused {
        button.painter().rect_stroke(
            button.rect.expand(2.0),
            4.0,
            ui.visuals().selection.stroke,
            StrokeKind::Outside,
        );
    }
}

/// The styles, shared so a `Button::style` can borrow them for `'static`.
pub static SOFT: SoftStyle = SoftStyle;
