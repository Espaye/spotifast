//! The playback queue, as a page or as a side panel.

use std::borrow::Cow;
use std::sync::Arc;

use egui::{Align, Color32, Frame, Layout, Margin, Rect, UiBuilder};

use crate::api::models::PlayableItem;
use crate::app::App;
use crate::i18n::{Locale, gettext};
use crate::model::{
    Action, DragTrack, Loadable, NOW_PLAYING_ROW, PanelTab, QUEUE_TAIL_ROW, QUEUED_ROW,
    QueueRefusal, QueueTab, RowContext, UPCOMING_ROW,
};
use crate::theme::{self, Icon};

use super::widgets::{self, TrackRow};

pub fn page(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    ui.add_space(8.0);
    // The queue refreshes on track changes, additions, and while visible.
    let offer_save = !app.queue_playlist_uris().is_empty();
    ui.horizontal(|ui| {
        theme::text(
            ui,
            gettext(app.locale, "Queue"),
            theme::bold(28.0),
            palette.text,
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if save_button(ui, &palette, offer_save, app.locale) {
                app.actions.push(Action::SaveQueueAsPlaylist);
            }
        });
    });
    ui.add_space(12.0);
    contents(app, ui, false);
}

pub fn side_panel(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    let fit = super::yielding_panel(
        ui,
        "queue-panel",
        super::QUEUE_PANEL_WIDTHS,
        app.settings.queue_width,
        ui.available_width() - super::topbar::least_width(ui.ctx()),
    );
    let panel = egui::Panel::right("queue-panel")
        .resizable(true)
        .default_size(app.settings.queue_width)
        .size_range(fit.range.clone())
        .show_separator_line(false)
        .frame(
            Frame::new()
                .fill(palette.panel)
                .inner_margin(Margin::same(theme::SIDE_PANEL_PADDING)),
        );
    let response = panel.show(ui, |ui| {
        let window_controls = super::window_controls_reservation(
            ui.ctx(),
            app.show_queue_panel || app.show_devices,
            app.show_lyrics_panel && !app.show_devices,
            ui.available_width(),
        );
        ui.add_space(window_controls.queue_top);
        if app.show_devices {
            super::devices::contents(app, ui, None);
            return;
        }
        let tab = app.queue_tab;
        let offer_save = tab == QueueTab::Queue && !app.queue_playlist_uris().is_empty();
        let mut close = false;
        let mut save = false;
        let picked = panel_tabs(ui, &palette, app.locale, tab.into(), |ui| {
            close = theme::icon_button(
                ui,
                Icon::X,
                18.0,
                palette.secondary,
                palette.text,
                &gettext(app.locale, "Close"),
            )
            .clicked();
            save = save_button(ui, &palette, offer_save, app.locale);
        });
        if let Some(tab) = picked {
            app.actions.push(Action::ShowPanelTab(tab));
        }
        if close {
            app.actions.push(Action::ToggleQueuePanel);
        }
        if save {
            app.actions.push(Action::SaveQueueAsPlaylist);
        }
        ui.add_space(8.0);
        // Lazy load recents when tab becomes visible.
        if app.queue_tab == QueueTab::Recents
            && !app.recents.loading
            && !app.recents.complete
            && app.recents.items.is_empty()
            && app.recents.error.is_none()
        {
            app.actions.push(Action::LoadMoreRecents);
        }
        // The scroll bar runs along the window's edge, where it stays clear
        // of the rows and headings.
        let list = widgets::EdgeList::new(ui, theme::SIDE_PANEL_PADDING);
        list.autoscroll(
            ui,
            "queue-panel-scroll",
            egui::ScrollArea::vertical().auto_shrink([false, false]),
            egui::Vec2b::new(false, true),
            |ui| match app.queue_tab {
                QueueTab::Queue => contents(app, ui, true),
                QueueTab::Recents => recents_contents(app, ui),
            },
        );
    });
    let width = response.response.rect.width();
    // Adopt the drawn width only from the person's own drag. The panel
    // also draws clamped copies of widths chosen elsewhere (the
    // fullscreen column shares this setting below the panel minimum),
    // and those must never overwrite the remembered width.
    if (width - app.settings.queue_width).abs() > 1.0 && super::panel_dragged(ui, "queue-panel") {
        app.settings.queue_width = width;
        app.actions.push(Action::SettingsChanged);
    }
}

/// The space between two tabs, and before the first one.
const TAB_GAP: f32 = 4.0;

/// The tabs of both right panels, in their order.
fn tab_labels(locale: Locale) -> [(PanelTab, Cow<'static, str>); 4] {
    [
        (PanelTab::Lyrics, gettext(locale, "Lyrics")),
        (PanelTab::Info, gettext(locale, "Info")),
        (PanelTab::Queue, gettext(locale, "Queue")),
        (PanelTab::Recents, gettext(locale, "Recent")),
    ]
}

/// The top row of both right panels: the four tabs, with `current` selected,
/// and at the right the `buttons` of the tab on show, added right to left.
/// Tabs that do not fit beside the buttons wrap onto another row. Returns the
/// tab chosen, `current` included: choosing it again asks for it afresh.
pub(super) fn panel_tabs(
    ui: &mut egui::Ui,
    palette: &crate::theme::Palette,
    locale: Locale,
    current: PanelTab,
    buttons: impl FnOnce(&mut egui::Ui),
) -> Option<PanelTab> {
    let height = theme::icon_button_side(ui.ctx(), 18.0);
    let row = Rect::from_min_size(ui.cursor().min, egui::vec2(ui.available_width(), height));
    // The buttons are measured first, so the tabs take what is left.
    let mut end = ui.new_child(
        UiBuilder::new()
            .max_rect(row)
            .layout(Layout::right_to_left(Align::Center)),
    );
    buttons(&mut end);
    let buttons = end.min_rect();
    let mut tabs = ui.new_child(
        UiBuilder::new()
            .max_rect(Rect::from_min_max(
                row.min + egui::vec2(TAB_GAP, 0.0),
                egui::pos2(buttons.left() - TAB_GAP, row.bottom()),
            ))
            .layout(Layout::left_to_right(Align::Center).with_main_wrap(true)),
    );
    tabs.spacing_mut().item_spacing = egui::vec2(TAB_GAP, 6.0);
    tabs.set_row_height(height);
    // A tab chosen by keyboard keeps the focus in the panel it moved to.
    let focus = egui::Id::unique("panel-tab-focus");
    let mut picked = None;
    let labels = tab_labels(locale);
    for (tab, label) in labels {
        let icon = match tab {
            PanelTab::Lyrics => Icon::MicVocal,
            PanelTab::Info => Icon::Music,
            PanelTab::Queue => Icon::ListVideo,
            PanelTab::Recents => Icon::Clock,
        };
        let chip = theme::toggle_icon_button(
            &mut tabs,
            icon,
            17.0,
            if tab == current {
                palette.accent
            } else {
                palette.secondary
            },
            &label,
        );
        if tab == current && tabs.data(|data| data.get_temp::<PanelTab>(focus)) == Some(tab) {
            chip.request_focus();
            tabs.data_mut(|data| data.remove::<PanelTab>(focus));
        }
        if chip.clicked() {
            picked = Some(tab);
            if chip.has_focus() {
                tabs.data_mut(|data| data.insert_temp(focus, tab));
            }
        }
    }
    let used = buttons.union(tabs.min_rect());
    ui.advance_cursor_after_rect(Rect::from_min_max(row.min, used.max));
    picked
}

/// Fullscreen queue column width bounds, shared with the lyrics layout
/// so both agree without duplicating numbers.
pub(crate) const FULLSCREEN_COLUMN_MIN: f32 = 240.0;
pub(crate) const FULLSCREEN_COLUMN_MAX: f32 = 380.0;

/// The column width a drag gesture works from: the drawn width, not the
/// saved one. The saved side-panel width can sit outside this column's
/// range, and starting there would swallow the first movement back
/// inside it.
pub(crate) fn fullscreen_column_drag_width(saved: f32, delta_x: f32) -> f32 {
    let drawn = saved.clamp(FULLSCREEN_COLUMN_MIN, FULLSCREEN_COLUMN_MAX);
    (drawn - delta_x).clamp(FULLSCREEN_COLUMN_MIN, FULLSCREEN_COLUMN_MAX)
}

/// The queue as the right column of lyrics fullscreen: the same rows as
/// the side panel, on a pane of tinted glass over the backdrop instead of
/// the panel's chrome. The caller provides the rect; everything here draws
/// inside it. Its scroll bar shows with the player bar (`controls`), as the
/// words' bar does.
pub fn fullscreen_column(app: &mut App, ui: &mut egui::Ui, controls: f32) {
    // Full screen lyrics are dark in every theme, and so is the queue
    // beside them, whatever the window's own theme. The palette is only the
    // colours views draw with, and the rows read it from `app`, so the
    // column lends them dark ones while it draws and gives the window's
    // back before anything else draws or any action applies.
    let own = app.palette;
    app.palette = over_lyrics(&own);
    column(app, ui, controls);
    app.palette = own;
}

/// The colours of the queue over full screen lyrics: the dark theme's,
/// with see-through surfaces so the backdrop shows through the chips and
/// rows, and the app's own accent, as the words light up in.
fn over_lyrics(own: &theme::Palette) -> theme::Palette {
    theme::Palette {
        surface: Color32::from_white_alpha(18),
        surface_hover: Color32::from_white_alpha(32),
        surface_active: Color32::from_white_alpha(40),
        outline: Color32::from_white_alpha(20),
        accent: own.accent,
        accent_hover: own.accent_hover,
        on_accent: own.on_accent,
        ..theme::Palette::dark()
    }
}

fn column(app: &mut App, ui: &mut egui::Ui, controls: f32) {
    let palette = app.palette;
    let card = ui.max_rect();
    ui.painter()
        .rect_filled(card, 14.0, Color32::from_black_alpha(72));
    ui.painter().rect_stroke(
        card,
        14.0,
        egui::Stroke::new(1.0, Color32::from_white_alpha(16)),
        egui::StrokeKind::Inside,
    );
    // Drag strip on the column's left edge: same persisted width the side
    // panel uses, so both follow each resize. Explicit id, stable across
    // frames for the whole drag gesture.
    let strip = egui::Rect::from_min_size(
        egui::pos2(card.left() - 4.0, card.top()),
        egui::vec2(8.0, card.height()),
    );
    let grip = ui.interact(
        strip,
        egui::Id::unique("queue-column-resize"),
        egui::Sense::drag(),
    );
    if grip.hovered() || grip.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeColumn);
    }
    // The pane's padding, as the side panel's frame margin, so headings
    // never touch its edge. The scroll bar keeps clear of the rounded
    // corners on the right.
    let mut inner = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_max(
        egui::pos2(card.left() + 12.0, card.top() + 12.0),
        egui::pos2(card.right() - 6.0, card.bottom() - 10.0),
    )));
    let ui = &mut inner;
    // The handle stays invisible until hovered, then fades a slim edge in:
    // the theme text color, so it reads white on dark and black on bright.
    let show = ui.ctx().animate_value_with_time(
        egui::Id::unique("queue-column-edge"),
        if grip.hovered() || grip.dragged() {
            1.0
        } else {
            0.0
        },
        0.15,
    );
    if show > 0.0 {
        ui.painter().vline(
            strip.center().x,
            strip.y_range(),
            egui::Stroke::new(1.0, palette.text.linear_multiply(show)),
        );
    }
    if grip.dragged() {
        let width = fullscreen_column_drag_width(app.settings.queue_width, grip.drag_delta().x);
        if (width - app.settings.queue_width).abs() > 0.5 {
            app.settings.queue_width = width;
            app.actions.push(Action::SettingsChanged);
        }
    }
    let tab = app.queue_tab;
    let offer_save = tab == QueueTab::Queue && !app.queue_playlist_uris().is_empty();
    let mut picked = None;
    let mut close = false;
    let mut save = false;
    egui::Sides::new().shrink_left().show(
        ui,
        |ui| {
            ui.add_space(4.0);
            picked = widgets::chips(
                ui,
                &palette,
                &[
                    (QueueTab::Queue, &gettext(app.locale, "Queue")),
                    (QueueTab::Recents, &gettext(app.locale, "Recent")),
                ],
                tab,
            );
        },
        |ui| {
            close = theme::icon_button(
                ui,
                Icon::X,
                18.0,
                palette.secondary,
                palette.text,
                &gettext(app.locale, "Close"),
            )
            .clicked();
            save = save_button(ui, &palette, offer_save, app.locale);
        },
    );
    if let Some(tab) = picked {
        app.actions.push(Action::SetQueueTab(tab));
    }
    if close {
        app.actions.push(Action::ToggleQueuePanel);
    }
    if save {
        app.actions.push(Action::SaveQueueAsPlaylist);
    }
    // Lazy load recents when tab becomes visible.
    if app.queue_tab == QueueTab::Recents
        && !app.recents.loading
        && !app.recents.complete
        && app.recents.items.is_empty()
        && app.recents.error.is_none()
    {
        app.actions.push(Action::LoadMoreRecents);
    }
    let scroll = &mut ui.spacing_mut().scroll;
    // egui shades a scrolled list's edges in the panel's plain colour, a
    // square band over the glass; the rows fade on their own instead.
    scroll.fade.strength = 0.0;
    scroll.dormant_handle_opacity = scroll.active_handle_opacity * controls;
    scroll.active_handle_opacity *= controls;
    scroll.interact_handle_opacity *= controls;
    // The rows fade into the list's edges, a row the edge cuts showing
    // faint, so the list belongs to the pane rather than sitting in a box of
    // its own. At rest its margin keeps the first row whole.
    widgets::fade_list_edges(ui, f32::from(LIST_EDGE), |ui| {
        crate::autoscroll::show(
            ui,
            "queue-fullscreen-scroll",
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                // Keep rows and headings clear of the scroll bar.
                .content_margin(egui::Margin {
                    left: 0,
                    right: 12,
                    top: LIST_EDGE,
                    bottom: LIST_EDGE,
                }),
            egui::Vec2b::new(false, true),
            |ui| match app.queue_tab {
                QueueTab::Queue => contents(app, ui, true),
                QueueTab::Recents => recents_contents(app, ui),
            },
        );
    });
}

/// How far before its list's top and bottom the full screen column's rows
/// start to fade, and the margin that keeps the first one whole at rest.
const LIST_EDGE: i8 = 12;

/// The height a section heading in the queue fades by near a list's edge.
const HEADING_HEIGHT: f32 = 24.0;

/// Saves the current and upcoming queue as a playlist.
fn save_button(
    ui: &mut egui::Ui,
    palette: &crate::theme::Palette,
    offer: bool,
    locale: Locale,
) -> bool {
    offer
        && theme::icon_button(
            ui,
            Icon::ListPlus,
            18.0,
            palette.secondary,
            palette.text,
            &gettext(locale, "Save as a playlist"),
        )
        .clicked()
}

/// Clears the songs under Next in queue, leaving the context's rows.
fn clear_button(app: &mut App, ui: &mut egui::Ui) {
    if !app.can_clear_queue() {
        return;
    }
    let palette = app.palette;
    let label = gettext(app.locale, "Clear queue");
    if theme::soft_button(ui, &palette, None, &label, false).clicked() {
        app.actions.push(Action::ClearQueue);
    }
}

/// What dropping the song being dragged on the open queue would do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Landing {
    /// The dragged row of Next in queue moves to the slot under the pointer.
    Move,
    /// Songs from elsewhere go in at the slot under the pointer. Only this
    /// computer's player takes an insert at a chosen row.
    Insert,
    /// Songs from elsewhere join the end of Next in queue, as Add to queue
    /// does: a device playing elsewhere takes no insert.
    Append,
    /// A positional edit of the device's upcoming tracks.
    Edit,
    /// Nothing moves, for the reason given.
    Refused(QueueRefusal),
}

/// How the active player can handle the dragged song.
fn landing_of(app: &App, track: &DragTrack) -> Landing {
    let insert = !matches!(
        track.from.as_ref().map(|(origin, _)| origin.as_str()),
        Some(NOW_PLAYING_ROW | QUEUED_ROW | QUEUE_TAIL_ROW | UPCOMING_ROW)
    );
    match track.from.as_ref().map(|(origin, _)| origin.as_str()) {
        Some(NOW_PLAYING_ROW) => Landing::Refused(QueueRefusal::NowPlaying),
        // The tail is Spotifast's own list, so its order is always ours.
        Some(QUEUE_TAIL_ROW) => Landing::Move,
        Some(QUEUED_ROW | UPCOMING_ROW) if app.can_edit_play_order() => Landing::Edit,
        _ if app.queue_edit_in_flight() && !app.can_insert_in_play_order() => {
            Landing::Refused(QueueRefusal::Locked { insert })
        }
        Some(QUEUED_ROW) if app.can_use_demo_queue_fallback() && app.queue_reorderable() => {
            Landing::Move
        }
        Some(QUEUED_ROW) => Landing::Refused(QueueRefusal::Locked { insert }),
        Some(UPCOMING_ROW) => Landing::Refused(QueueRefusal::Locked { insert }),
        _ if app.can_insert_in_play_order() => Landing::Edit,
        _ if app.can_use_demo_queue_fallback() => Landing::Insert,
        _ if app.can_append_dropped_tracks() => Landing::Append,
        _ => Landing::Refused(QueueRefusal::Locked { insert }),
    }
}

/// Where the dragged row of Next in queue sits now. Playback can advance
/// mid-drag and shift the rows, so the recorded index counts only while it
/// still holds the dragged song; otherwise the song is looked up, and one
/// that left the queue has nothing left to move.
fn dragged_queued_row(app: &App, track: &DragTrack) -> Option<usize> {
    let from = track.from.as_ref()?.1 as usize;
    let uri = track.items.first()?.uri();
    if app.queue_locally_reorderable() {
        if app.manual_queue.get(from).map(String::as_str) == Some(uri) {
            Some(from)
        } else {
            app.manual_queue.iter().position(|queued| queued == uri)
        }
    } else {
        // Elsewhere a move names the shown rows.
        let queue = app.queue.get()?;
        let shown = &queue.queue[..app.queued_rows_len().min(queue.queue.len())];
        if shown.get(from).map(PlayableItem::uri) == Some(uri) {
            Some(from)
        } else {
            shown.iter().position(|item| item.uri() == uri)
        }
    }
}

/// Whether the song being dragged left the queue's tail.
fn from_tail(track: &DragTrack) -> bool {
    track
        .from
        .as_ref()
        .is_some_and(|(origin, _)| origin == QUEUE_TAIL_ROW)
}

/// Where the dragged row of the tail sits now: the tail sends its first
/// songs as the queued ones play, which shifts the rest.
fn dragged_tail_row(app: &App, track: &DragTrack) -> Option<usize> {
    let from = track.from.as_ref()?.1 as usize;
    let uri = track.items.first()?.uri();
    if app.queue_tail.get(from).map(PlayableItem::uri) == Some(uri) {
        Some(from)
    } else {
        app.queue_tail.iter().position(|item| item.uri() == uri)
    }
}

/// Draws the line a dragged song would land on, as the playlist table does.
fn drop_line(ui: &egui::Ui, color: Color32, y: f32) {
    ui.painter().hline(
        ui.max_rect().x_range().shrink(8.0),
        y,
        egui::Stroke::new(2.0, color),
    );
}

#[derive(Clone, Copy)]
struct QueueSlot {
    index: usize,
    manual: bool,
}

/// Dispatches only the action advertised at the pointer.
fn drop_on_queue(app: &mut App, ui: &egui::Ui, landing: Landing, slot: Option<QueueSlot>) {
    let context = slot.is_some_and(|slot| !slot.manual);
    let landing = if context && matches!(landing, Landing::Move | Landing::Insert) {
        Landing::Refused(QueueRefusal::Locked {
            insert: matches!(landing, Landing::Insert),
        })
    } else {
        landing
    };
    // An append needs no row, so it also lands while the queue loads or
    // after its read failed.
    if slot.is_none() && !matches!(landing, Landing::Refused(_) | Landing::Append) {
        return;
    }
    let slot = slot.map_or(0, |slot| slot.index);
    let Some(track) = egui::DragAndDrop::take_payload::<DragTrack>(ui.ctx()) else {
        return;
    };
    match landing {
        // The slot counts the queued rows above the tail.
        Landing::Move if from_tail(&track) => {
            let queued_len = app.queued_rows_len().min(app.shown_queue_len());
            if let Some(from) = dragged_tail_row(app, &track) {
                app.actions.push(Action::MoveInQueueTail {
                    from,
                    to: slot.saturating_sub(queued_len),
                });
            }
        }
        Landing::Move => {
            // A row dropped back on its own edges moves nothing.
            if let Some(from) = dragged_queued_row(app, &track)
                && slot != from
                && slot != from + 1
            {
                app.actions.push(Action::MoveInQueue { from, to: slot });
            }
        }
        Landing::Edit => app.actions.push(Action::DropInPlaybackQueue {
            track: Box::new((*track).clone()),
            slot,
            manual: !context,
        }),
        Landing::Insert => app.actions.push(Action::InsertInQueue {
            items: track.items.clone(),
            position: slot,
        }),
        Landing::Append => app.actions.push(Action::QueueMany {
            songs: track
                .items
                .iter()
                .map(|item| (item.uri().to_string(), item.name().to_string()))
                .collect(),
        }),
        Landing::Refused(refusal) => app.actions.push(Action::RefuseQueueDrop(refusal)),
    }
}

/// Space below the now-playing row and below Next in queue, before the next
/// section's heading.
const SECTION_GAP: f32 = 14.0;

fn contents(app: &mut App, ui: &mut egui::Ui, compact: bool) {
    let dragging =
        egui::DragAndDrop::payload::<DragTrack>(ui.ctx()).map(|track| landing_of(app, &track));
    let landing = dragging.filter(|_| ui.rect_contains_pointer(ui.clip_rect()));
    let slot = rows(app, ui, compact, dragging, landing);
    if let Some(landing) = landing
        && ui.input(|input| input.pointer.button_released(egui::PointerButton::Primary))
    {
        drop_on_queue(app, ui, landing, slot);
    }
}

/// Draws the queue's sections. `dragging` is what the song being dragged
/// would do on the queue, and `landing` the same while it is over the
/// panel; the answer is the slot in Next in queue the drop line marks.
fn rows(
    app: &mut App,
    ui: &mut egui::Ui,
    compact: bool,
    dragging: Option<Landing>,
    landing: Option<Landing>,
) -> Option<QueueSlot> {
    let palette = app.palette;
    let mut slot = None;
    match &app.queue {
        Loadable::Loaded(_) => {}
        Loadable::Loading | Loadable::NotLoaded => {
            widgets::loading_row(ui, &palette, app.locale);
            return None;
        }
        Loadable::Failed(error) => {
            let error = error.clone();
            widgets::error_row(ui, app, &error, Some(crate::model::Page::Queue));
            return None;
        }
    };
    let now = app.now_playing();
    // Prefer the player's current track because the Web API can lag after a
    // skip.
    let current: Option<PlayableItem> = match &now {
        // While the DJ speaks no song plays: the song it introduces shows
        // once it starts.
        Some(now) if crate::dj::is_dj_line(&now.uri) => None,
        Some(now) => app
            .queue
            .get()
            .and_then(|queue| queue.currently_playing.clone())
            .filter(|item| item.uri() == now.uri)
            .or_else(|| app.now_playing_item()),
        None => app
            .queue
            .get()
            .and_then(|queue| queue.currently_playing.clone()),
    }
    .filter(|item| !crate::dj::is_dj_line(item.uri()));
    let row_height = if compact {
        theme::COMPACT_ROW_HEIGHT
    } else {
        theme::ROW_HEIGHT
    };
    if let Some(current) = current.as_ref() {
        widgets::edge_faded(ui, HEADING_HEIGHT, |ui| {
            theme::text(
                ui,
                gettext(app.locale, "Now playing"),
                theme::semibold(14.0),
                palette.text,
            );
        });
        ui.add_space(4.0);
        let context = RowContext::Uris(Arc::from([current.uri().to_string()]));
        let row = TrackRow {
            index: 0,
            number: Some(1),
            item: current,
            context: &context,
            show_cover: true,
            show_album: !compact,
            added_at: None,
            added_by: None,
            added_by_id: None,
            show_added_by: false,
            show_plays: false,
            show_released: false,
            show_duration: true,
            compact,
            thin: false,
            shift: 0.0,
            picked: false,
            picked_songs: &[],
            picked_positions: &[],
            position: None,
            show_saved_heart: false,
        };
        let dragging = egui::DragAndDrop::has_any_payload(ui.ctx());
        widgets::edge_faded(ui, row_height, |ui| widgets::queue_track_row(ui, app, row));
        // A drag that started on this row names it, so dropping the playing
        // song back on the queue does not queue it again.
        if !dragging && let Some(payload) = egui::DragAndDrop::payload::<DragTrack>(ui.ctx()) {
            let mut payload = (*payload).clone();
            payload.from = Some((NOW_PLAYING_ROW.to_string(), 0));
            egui::DragAndDrop::set_payload(ui.ctx(), payload);
        }
        ui.add_space(SECTION_GAP);
    }
    // Where Next in queue starts while it has no rows: halfway down the gap
    // under Now playing, or at the top without one.
    let start_line = ui.cursor().top()
        - if current.is_some() {
            SECTION_GAP / 2.0
        } else {
            0.0
        };
    if queue_is_empty(app) && dragging.is_none() {
        // The DJ lines up its own songs out of sight: something is
        // queued, so nothing says otherwise. The same holds while the
        // list started after it has no rows yet.
        if !app.hides_dj_rows() {
            widgets::empty_state(
                ui,
                &palette,
                Icon::ListVideo,
                &gettext(app.locale, "Nothing queued"),
                &gettext(app.locale, "Queued songs appear here."),
            );
        }
        return None;
    }
    // While the DJ plays, the rows it lines up stay out of sight.
    let queue_len = app.shown_queue_len();
    // The user's own songs get their own section on top; the playing
    // context's rows follow under the usual heading. One numbering runs
    // through both, because that is the order things play.
    let queued_len = app.queued_rows_len().min(queue_len);
    // Songs Spotifast has still to send to a device elsewhere follow those
    // queued there, in the same section: they play next all the same.
    let tail_len = app.queue_tail.len();
    let section_len = queued_len + tail_len;
    let tail_drag =
        egui::DragAndDrop::payload::<DragTrack>(ui.ctx()).is_some_and(|track| from_tail(&track));
    if dragging.is_some() {
        widgets::scroll_during_drag(ui);
    }
    if section_len > 0 {
        // Clear sits with the songs it removes: only this section is the
        // user's to clear, the context below plays itself.
        widgets::edge_faded(ui, HEADING_HEIGHT, |ui| {
            ui.horizontal(|ui| {
                theme::text(
                    ui,
                    gettext(
                        app.locale,
                        // Translators: Songs added manually, before the current playlist or album continues.
                        "Next in queue",
                    ),
                    theme::semibold(14.0),
                    palette.text,
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    clear_button(app, ui);
                });
            });
        });
        ui.add_space(4.0);
        let gap = ui.spacing().item_spacing.y;
        // Calculate the nearest drop slot from fixed row height because
        // virtualized rows are not all available during drawing.
        let list_top = ui.cursor().top();
        // Include the manual heading and half the gap below the last manual row.
        let section_rect = egui::Rect::from_min_max(
            egui::pos2(ui.clip_rect().left(), start_line),
            egui::pos2(
                ui.clip_rect().right(),
                list_top + section_len as f32 * (row_height + gap) + SECTION_GAP * 0.5,
            ),
        );
        slot = match landing {
            Some(Landing::Move | Landing::Insert | Landing::Edit) => ui
                .ctx()
                .pointer_latest_pos()
                .filter(|pos| ui.rect_contains_pointer(section_rect) && section_rect.contains(*pos))
                .map(|pos| {
                    let row = ((pos.y - list_top) / (row_height + gap)).round() as usize;
                    // A song of the tail moves within the tail. Others land
                    // among the songs the device holds.
                    if tail_drag {
                        row.clamp(queued_len, section_len)
                    } else {
                        row.min(queued_len)
                    }
                }),
            // A receiver with append-only support takes the end of the manual section.
            Some(Landing::Append) => Some(section_len),
            _ => None,
        };
        warm_queue_covers(ui, app, 0, queued_len, row_height + gap, compact);
        widgets::virtual_rows(ui, section_len, row_height + gap, |ui, index| {
            let width = ui.available_width();
            let shift = ui.ctx().animate_value_with_time(
                ui.scope_id().with(("queue-move-shift", index)),
                match slot {
                    Some(slot) if index < slot => -4.0,
                    Some(_) => 4.0,
                    None => 0.0,
                },
                crate::motion::seconds(ui.ctx(), 0.12),
            );
            let row = if index < queued_len {
                QueueRow::Queue(index)
            } else {
                QueueRow::Tail(index - queued_len)
            };
            queue_row(app, ui, row, index + 1, compact, shift);
            ui.allocate_space(egui::vec2(width, gap));
        });
        if let Some(slot) = slot {
            // The line between the parted rows, where the song will land.
            drop_line(
                ui,
                palette.accent,
                list_top + slot as f32 * (row_height + gap),
            );
        }
        ui.add_space(SECTION_GAP);
    }
    // The gap above Next up accepts the first manually queued song.
    if section_len == 0
        && landing.is_some_and(|land| !matches!(land, Landing::Refused(_)))
        && (landing == Some(Landing::Append)
            || queue_len == 0
            || ui
                .ctx()
                .pointer_latest_pos()
                .is_some_and(|pos| pos.y < ui.cursor().top()))
    {
        slot = Some(0);
        drop_line(ui, palette.accent, start_line);
    }
    let mut target = slot.map(|index| QueueSlot {
        index,
        manual: true,
    });
    if queue_len > queued_len || (dragging.is_some() && section_len > 0 && !app.dj_playing()) {
        let heading_top = ui.cursor().top();
        // Named after where its songs come from, which opens on a click. A
        // radio has no page, so its name is plain text.
        let from = app.playing_from();
        widgets::edge_faded(ui, HEADING_HEIGHT, |ui| match from {
            Some(from) => {
                ui.horizontal(|ui| {
                    theme::text(
                        ui,
                        gettext(
                            app.locale,
                            // Translators: Followed by the name of the playlist, album or radio the next songs come from.
                            "Next from:",
                        ),
                        theme::semibold(14.0),
                        palette.text,
                    );
                    let name = from.name;
                    match from.page {
                        Some(page) => {
                            if theme::link(ui, name, theme::semibold(14.0), palette.text).clicked()
                            {
                                app.actions.push(Action::Open(page));
                            }
                        }
                        None => {
                            theme::text(ui, name, theme::semibold(14.0), palette.text);
                        }
                    }
                });
            }
            // Spotify's recommendations follow a finished playlist or album
            // under their own heading, as in Spotify's apps.
            None if app.recommended_next() => {
                theme::text(
                    ui,
                    gettext(
                        app.locale,
                        // Translators: Heading of the upcoming songs when they are Spotify's recommendations after a finished playlist or album, as Spotify's apps show it.
                        "Next up: Recommended tracks",
                    ),
                    theme::semibold(14.0),
                    palette.text,
                );
            }
            None => {
                theme::text(
                    ui,
                    gettext(
                        app.locale,
                        // Translators: Upcoming songs after manually queued songs, when they come from no named playlist or album.
                        "Next up",
                    ),
                    theme::semibold(14.0),
                    palette.text,
                );
            }
        });
        ui.add_space(4.0);
        let unqueued = queue_len - queued_len;
        warm_queue_covers(ui, app, queued_len, unqueued, row_height, compact);
        let top = ui.cursor().top();
        let next_slot = landing
            .and_then(|_| ui.ctx().pointer_latest_pos())
            .filter(|pos| pos.y >= heading_top && target.is_none())
            .map(|pos| (((pos.y - top) / row_height).round() as usize).min(unqueued));
        if let Some(index) = next_slot {
            target = Some(QueueSlot {
                index: queued_len + index,
                manual: false,
            });
        }
        widgets::virtual_rows(ui, queue_len - queued_len, row_height, |ui, index| {
            let row = QueueRow::Queue(queued_len + index);
            queue_row(app, ui, row, section_len + index + 1, compact, 0.0);
        });
        if let Some(index) = next_slot
            && landing == Some(Landing::Edit)
        {
            drop_line(ui, palette.accent, top + index as f32 * row_height);
        }
    }
    target
}

fn queue_is_empty(app: &App) -> bool {
    app.shown_queue_len() == 0 && app.queue_tail.is_empty()
}

fn recents_contents(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    // Share the rows to avoid borrow issues while drawing. The rows are both
    // histories as one: what was played here, which Spotify is never told
    // about, and what Spotify knows of every other device.
    let items = Arc::clone(&app.recents_view);
    let loading = app.recents.loading;
    let error = app.recents.error.clone();
    let complete = app.recents.complete;
    let loaded_once = app.recents.loaded_once;

    if items.is_empty() {
        if loading {
            widgets::loading_row(ui, &palette, app.locale);
            return;
        }
        if let Some(err) = error {
            ui.horizontal(|ui| {
                ui.add_space(8.0);
                theme::icon(ui, Icon::CircleAlert, 16.0, palette.danger);
                theme::text(ui, &err, theme::regular(13.0), palette.secondary);
                if theme::soft_button(
                    ui,
                    &palette,
                    Some(Icon::Refresh),
                    &gettext(app.locale, "Retry"),
                    false,
                )
                .clicked()
                {
                    app.actions.push(Action::ReloadRecents);
                }
            });
            return;
        }
        if loaded_once {
            widgets::empty_state(
                ui,
                &palette,
                Icon::Clock,
                &gettext(app.locale, "No recent plays"),
                &gettext(app.locale, "Played songs appear here."),
            );
        } else {
            widgets::loading_row(ui, &palette, app.locale);
        }
        return;
    }

    // Show error inline if we have items but also an error on next page.
    if let Some(err) = error {
        ui.horizontal(|ui| {
            theme::icon(ui, Icon::CircleAlert, 14.0, palette.danger);
            theme::text(ui, &err, theme::regular(12.0), palette.secondary);
            if theme::soft_button(
                ui,
                &palette,
                Some(Icon::Refresh),
                &gettext(app.locale, "Retry"),
                false,
            )
            .clicked()
            {
                app.actions.push(Action::LoadMoreRecents);
            }
        });
        ui.add_space(6.0);
    }

    let row_height = theme::COMPACT_ROW_HEIGHT;
    // Build PlayableItems on the fly; virtual_rows needs stable index.
    widgets::virtual_rows(ui, items.len(), row_height, |ui, index| {
        let entry = &items[index];
        // Need owned PlayableItem for track_row; clone track.
        let item = PlayableItem::Track(entry.track.clone());
        let context = RowContext::Uris(Arc::from([entry.track.uri.clone()]));
        widgets::queue_track_row(
            ui,
            app,
            TrackRow {
                index,
                number: None,
                item: &item,
                context: &context,
                show_cover: true,
                show_album: false,
                added_at: entry.played_at.as_deref(),
                added_by: None,
                added_by_id: None,
                show_added_by: false,
                show_plays: false,
                show_released: false,
                show_duration: true,
                compact: true,
                thin: false,
                shift: 0.0,
                picked: false,
                picked_songs: &[],
                picked_positions: &[],
                position: None,
                show_saved_heart: false,
            },
        );
    });

    // Footer: loading more or load more trigger
    if loading {
        ui.add_space(8.0);
        widgets::loading_row(ui, &palette, app.locale);
    } else if !complete {
        ui.add_space(8.0);
        // Auto-load when near end, plus manual button as fallback.
        let can_load = app.recents.can_load_more();
        // Check if scroll is near end (same heuristic as widgets::load_more_when_near_end)
        let clip = ui.clip_rect();
        let cursor = ui.cursor().top();
        if can_load && cursor - clip.bottom() < 900.0 {
            app.actions.push(Action::LoadMoreRecents);
        }
        if theme::soft_button(
            ui,
            &palette,
            Some(Icon::Refresh),
            &gettext(app.locale, "Load more"),
            false,
        )
        .clicked()
        {
            app.actions.push(Action::LoadMoreRecents);
        }
    }
}

/// Fetches the covers of the queue's songs a little past those on screen,
/// for the `count` rows from `first` on that one `virtual_rows` call lays out.
fn warm_queue_covers(
    ui: &egui::Ui,
    app: &App,
    first: usize,
    count: usize,
    row_height: f32,
    compact: bool,
) {
    let songs = app.queue.get().map(|queue| queue.queue.as_slice());
    widgets::warm_row_covers(ui, app, count, row_height, compact, |index| {
        songs?.get(first + index)
    });
}

/// Where a row of the open queue comes from.
#[derive(Clone, Copy)]
pub(super) enum QueueRow {
    /// The row of the device's queue at this index.
    Queue(usize),
    /// The song of the queue's tail at this index.
    Tail(usize),
}

/// One row of the queue, numbered by its place in the whole queue,
/// whichever section it sits in. `shift` parts rows around the slot a
/// dragged row would land in, in the "Next in queue" section only.
pub(super) fn queue_row(
    app: &mut App,
    ui: &mut egui::Ui,
    row: QueueRow,
    number: usize,
    compact: bool,
    shift: f32,
) {
    let (index, item, context) = match row {
        QueueRow::Queue(index) => (
            index,
            app.queue.get().and_then(|queue| queue.queue.get(index)),
            RowContext::Queue,
        ),
        QueueRow::Tail(index) => (index, app.queue_tail.get(index), RowContext::QueueTail),
    };
    let Some(item) = item.cloned() else {
        return;
    };
    widgets::queue_track_row(
        ui,
        app,
        TrackRow {
            index,
            number: Some(number),
            item: &item,
            context: &context,
            show_cover: true,
            show_album: !compact,
            added_at: None,
            added_by: None,
            added_by_id: None,
            show_added_by: false,
            show_plays: false,
            show_released: false,
            show_duration: true,
            compact,
            thin: false,
            shift,
            picked: false,
            picked_songs: &[],
            picked_positions: &[],
            position: None,
            show_saved_heart: false,
        },
    );
}

#[cfg(test)]
mod tests {
    use super::over_lyrics;
    use crate::theme::Palette;

    /// Beside full screen lyrics, which are dark in every theme, the queue
    /// reads light on dark in the light theme too, in the app's accent.
    #[test]
    fn the_queue_over_lyrics_is_dark_in_the_light_theme() {
        let light = Palette::light();
        let over = over_lyrics(&light);
        assert!(over.dark);
        assert_eq!(over.text, Palette::dark().text);
        assert_eq!(over.accent, light.accent);
        assert!(over.surface.a() < 255, "the backdrop shows through");
    }
}
