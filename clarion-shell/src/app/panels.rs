// SPDX-License-Identifier: GPL-3.0-or-later
//! Each desktop component has its own placement and surface role.
use super::*;
use crate::preferences::FolderLayout;

pub(crate) struct Placement {
    /// The layer-shell window bounds. A modal popup covers the whole output so
    /// it can catch a click outside the visible popup and dismiss itself.
    pub bounds: Bounds<Pixels>,
    pub anchor: LayerShellAnchor,
    pub margins: LayerShellMargins,
    pub normal: bool,
    /// A pointer triangle on the popup edge that names the owning Dock tile.
    pub arrow: Option<Arrow>,
    /// For a modal popup, the visible popup rectangle inside the fullscreen
    /// window. `None` means the content fills the whole window.
    pub popup: Option<Bounds<Pixels>>,
}

/// The edge of a popup that carries the pointer triangle and its offset from
/// the popup's leading corner along that edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Arrow {
    pub edge: ArrowEdge,
    pub offset: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum ArrowEdge {
    Bottom,
    Left,
    Right,
}

/// Half-width of the pointer triangle and the height it protrudes, shared by
/// the placement and the Dock menu view so the popup fits its own arrow.
pub(crate) const DOCK_ARROW: f32 = 9.;
/// One Dock context-menu button row. `ShellView::dock_menu_row` pins every
/// text row to this height so the popup arithmetic and the painted rows agree.
pub(crate) const DOCK_MENU_ROW: f32 = 27.;
/// Row gap and body padding of the Dock context menu, matching the view.
pub(crate) const DOCK_MENU_GAP: f32 = 4.;
pub(crate) const DOCK_MENU_PAD: f32 = 10.;
/// The menu body's one-point border on each side.
pub(crate) const DOCK_MENU_BORDER: f32 = 2.;
/// A Dock menu never gets narrower than a single compact text menu, even when
/// its applications have no windows.
pub(crate) const DOCK_MENU_WIDTH: f32 = 250.;
/// Preferred window-card width. Clavis uses the same proportion: a 160pt
/// preview with a 16:10 thumbnail plus its padding.
pub(crate) const DOCK_CARD_WIDTH: f32 = 272.;
/// A card's header carries the app icon, title and the minimize/restore/close
/// controls. The thumbnail fills the card below it.
pub(crate) const DOCK_CARD_HEADER: f32 = 28.;
pub(crate) const DOCK_CARD_PAD: f32 = 8.;
pub(crate) const DOCK_CARD_INNER_GAP: f32 = 6.;
pub(crate) const DOCK_CARD_BORDER: f32 = 1.;
pub(crate) const DOCK_CARD_GAP: f32 = 8.;
pub(crate) const DOCK_CARD_ASPECT: f32 = 1.6;
/// The hover preview shows at most eight window cards; a pathological window
/// count must not shrink every card to a sliver. The window switcher remains
/// available for the rest.
pub(crate) const DOCK_MENU_MAX_CARDS: usize = 8;
/// The launcher sheet's painted corner radius. The compositor's frost region
/// must use the same value, or the blur pokes out past the rounded corners as
/// square patches.
pub(crate) const SPOTLIGHT_RADIUS: f32 = 31.;
/// How far the launcher sheet starts below its resting position before the
/// whole card springs up into place. The card and its content move together;
/// the sheet does not scale open and reveal static content through a clip.
pub(crate) const SPOTLIGHT_POP_RISE: f32 = 26.;
/// The control center is laid out from one reference grid that is scaled as a
/// unit, so its circle buttons can shrink without breaking the rule that one
/// capsule spans two circles and their gutter.
pub(crate) const CONTROLS_SCALE: f32 = 0.9;
/// The body padding of the control center sheet. It is slightly tighter than a
/// straight proportional scale, so the rim keeps a slim, modern margin.
pub(crate) const CONTROLS_PADDING: f32 = 14.;
/// The control center's painted corner radius. Its inner cards step down from
/// this value so the nested surfaces read as one family.
pub(crate) const CONTROLS_RADIUS: f32 = 27.;
/// The settings tab above the control center. Both the painted silhouette and
/// the hit target read these, so the two cannot drift apart.
pub(crate) const CONTROLS_SETTINGS_WIDTH: f32 = 96.;
pub(crate) const CONTROLS_SETTINGS_HEIGHT: f32 = 30.;
/// The long settings pill floats fully above the sheet with a seam of air all
/// the way round; it is a separate glass shape, not part of the panel outline.
pub(crate) const CONTROLS_SETTINGS_GAP: f32 = 6.;
/// The launcher sheet's resting size. The width gives the grid six equal
/// slots at the original 128-point tile size; the height carries the extra
/// status bar under the results without shrinking the scrollable body.
pub(crate) const SPOTLIGHT_WIDTH: f32 = 886.;
pub(crate) const SPOTLIGHT_HEIGHT: f32 = 668.;
/// The shared application chooser keeps Spotlight's height but a narrower
/// column, so a plain name list does not float in a wide empty sheet.
pub(crate) const APP_CHOOSER_WIDTH: f32 = 620.;
/// Keep the sheet's proportions when a small output clamps its width.
const SPOTLIGHT_ASPECT: f32 = SPOTLIGHT_HEIGHT / SPOTLIGHT_WIDTH;
/// The notification center is a little wider and taller than the original
/// 368-point column so the enlarged calendar and the floating cards breathe.
/// The visual gap between the Dock tray and the anchored screen edge. The
/// layer surface extends through this gap so its hover region reaches the edge.
pub(crate) const DOCK_EDGE_GAP: f32 = 4.;
pub(crate) const NOTIFICATION_CENTER_WIDTH: f32 = 420.;
pub(crate) const NOTIFICATION_CENTER_HEIGHT_SHARE: f32 = 0.94;
pub(crate) const NOTIFICATION_CENTER_MAX_HEIGHT: f32 = 2000.;
pub(crate) const FOLDER_LIST_WIDTH: f32 = 300.;
/// The grid keeps three columns; wider cells leave room for a two-line name
/// and let a picture fill the cell's width or the height above the name.
pub(crate) const FOLDER_GRID_COLUMNS: usize = 3;
pub(crate) const FOLDER_GRID_CELL_WIDTH: f32 = 116.;
pub(crate) const FOLDER_GRID_CELL_HEIGHT: f32 = 120.;
pub(crate) const FOLDER_GRID_IMAGE_WIDTH: f32 = 108.;
pub(crate) const FOLDER_GRID_IMAGE_HEIGHT: f32 = 82.;
pub(crate) const FOLDER_GRID_GAP: f32 = 12.;
pub(crate) const FOLDER_GRID_WIDTH: f32 = 2. * DOCK_MENU_PAD
    + FOLDER_GRID_COLUMNS as f32 * FOLDER_GRID_CELL_WIDTH
    + (FOLDER_GRID_COLUMNS - 1) as f32 * FOLDER_GRID_GAP;
pub(crate) const FOLDER_MENU_WIDTH: f32 = 240.;
const FOLDER_LIST_ROW: f32 = 34.;
const FOLDER_HEADER: f32 = 34.;
const FOLDER_FOOTER: f32 = 34.;
/// Compact metrics shared with the folder menu view. The menu packs four
/// option groups, their dividers and the actions into one short column.
pub(crate) const FOLDER_MENU_HEADER_ROW: f32 = 27.;
pub(crate) const FOLDER_MENU_LABEL_ROW: f32 = 18.;
pub(crate) const FOLDER_MENU_CHOICE_ROW: f32 = 22.;
pub(crate) const FOLDER_MENU_ACTION_ROW: f32 = 22.;
pub(crate) const FOLDER_MENU_SEPARATOR_ROW: f32 = 1.;
pub(crate) const FOLDER_MENU_INNER_GAP: f32 = 1.;
pub(crate) const FOLDER_MENU_CHOICE_GAP: f32 = 1.;
/// Folder popups never cover more than this share of the output. Their bodies
/// scroll, so clamping only shortens the visible list as entries change.
const FOLDER_POPUP_MAX_SCREEN_SHARE: f32 = 0.8;

/// Height of the compact text menu shared by the Dock's click menu and the
/// launcher's application menu. The hover preview uses the horizontal card
/// layout below unless thumbnails are disabled.
pub(crate) fn dock_menu_text_content_height(state: &ViewState, id: &str) -> f32 {
    let apps = state.dock_apps();
    let app = apps.iter().find(|app| app.id == id);
    // Launch and the Dock row are always there; a catalog row adds the
    // settings action, a running application adds the end-process row, and
    // the click menu lists its recent documents under a section label with a
    // separator before the actions.
    let mut rows = 2.;
    if app.is_some() {
        rows += 1.;
    }
    if app.is_some_and(|app| !app.windows.is_empty()) {
        rows += 1.;
    }
    if let Some(entry) = state.catalog.get(id) {
        rows += entry.actions.len() as f32;
    }
    let separator = if state.dock_recents.is_empty() {
        0.
    } else {
        1.
    };
    if separator > 0. {
        rows += 1. + state.dock_recents.len() as f32;
    }
    2. * DOCK_MENU_PAD + rows * DOCK_MENU_ROW + separator + (rows + separator - 1.) * DOCK_MENU_GAP
}

/// The hover preview's window cards sit in one row, like Clavis' hover preview.
/// The row shrinks its cards instead of scrolling when the output is narrow.
/// The click menu is text-only and sizes from [`dock_menu_text_content_height`].
#[derive(Clone, Copy, Debug)]
pub(crate) struct DockMenuMetrics {
    pub width: f32,
    pub content_height: f32,
    pub card_width: f32,
    pub card_gap: f32,
    pub row_width: f32,
}

/// Fit `count` cards into the menu body's inner width. Gaps shrink before the
/// cards do, so a narrow output never produces a negative card width.
pub(crate) fn dock_card_row(count: usize, inner_width: f32) -> (f32, f32, f32) {
    let available = inner_width.max(0.);
    let gap = if count > 1 {
        DOCK_CARD_GAP.min(available / (count as f32 * 8.))
    } else {
        0.
    };
    let card_width = if count == 0 {
        0.
    } else {
        DOCK_CARD_WIDTH
            .min((available - gap * (count.saturating_sub(1)) as f32) / count as f32)
            .max(0.)
    };
    let width = if count == 0 {
        0.
    } else {
        card_width * count as f32 + gap * (count.saturating_sub(1)) as f32
    };
    (width, card_width, gap)
}

pub(crate) fn dock_card_height(card_width: f32) -> f32 {
    let thumbnail_width = (card_width - 2. * (DOCK_CARD_PAD + DOCK_CARD_BORDER)).max(0.);
    2. * (DOCK_CARD_PAD + DOCK_CARD_BORDER)
        + DOCK_CARD_HEADER
        + DOCK_CARD_INNER_GAP
        + thumbnail_width / DOCK_CARD_ASPECT
}

/// A window card without its thumbnail: header (icon, title, controls) and
/// the card's padding only.
pub(crate) fn dock_text_card_height() -> f32 {
    2. * (DOCK_CARD_PAD + DOCK_CARD_BORDER) + DOCK_CARD_HEADER
}

/// The horizontal room a Dock menu can use on this edge. A bottom Dock has
/// the whole output; a side Dock leaves the Dock surface and the pointer
/// triangle on the inside edge.
pub(crate) fn dock_menu_available_width(state: &ViewState, w: f32, h: f32) -> f32 {
    let apps = state.dock_apps();
    let metrics = dock_metrics(state, &apps, w, h);
    match state.prefs.dock_position {
        DockPosition::Bottom => (w - 24.).max(120.),
        DockPosition::Left | DockPosition::Right => {
            (w - (metrics.thickness + 18.) - 8. - DOCK_ARROW).max(120.)
        }
    }
}

/// The popup body size for a Dock menu. `available_width` is the output width
/// minus the same 24pt breathing room the previous fixed menu used.
pub(crate) fn dock_menu_metrics(
    state: &ViewState,
    id: &str,
    available_width: f32,
) -> DockMenuMetrics {
    let available = available_width.max(120.);
    let windows = state
        .dock_apps()
        .iter()
        .find(|app| app.id == id)
        .map_or(0, |app| app.windows.len().min(DOCK_MENU_MAX_CARDS));
    let windows = windows as f32;
    if windows == 0. {
        // An empty app keeps the compact two-row fallback so callers that
        // measure a menu before it opens still get a sensible body.
        return DockMenuMetrics {
            width: DOCK_MENU_WIDTH.min(available),
            content_height: 2. * DOCK_MENU_PAD + 2. * DOCK_MENU_ROW + DOCK_MENU_GAP,
            card_width: 0.,
            card_gap: 0.,
            row_width: 0.,
        };
    }
    if !state.prefs.dock_hover_thumbnails {
        // Without thumbnails the compact cards stack vertically. The sheet
        // keeps the click menu's width so the list reads as one column.
        let width = DOCK_MENU_WIDTH.min(available);
        let card_width = (width - 2. * DOCK_MENU_PAD).max(0.);
        let card_gap = DOCK_CARD_GAP;
        let content_height = 2. * DOCK_MENU_PAD
            + windows * dock_text_card_height()
            + (windows - 1.).max(0.) * card_gap;
        return DockMenuMetrics {
            width,
            content_height,
            card_width,
            card_gap,
            row_width: card_width,
        };
    }
    let inner_available = (available - 2. * DOCK_MENU_PAD).max(0.);
    let (row_width, _, _) = dock_card_row(windows as usize, inner_available);
    let width = (row_width + 2. * DOCK_MENU_PAD)
        .max(DOCK_MENU_WIDTH.min(available))
        .min(available);
    let inner = (width - 2. * DOCK_MENU_PAD).max(0.);
    let (row_width, card_width, card_gap) = dock_card_row(windows as usize, inner);
    DockMenuMetrics {
        width,
        content_height: 2. * DOCK_MENU_PAD + dock_card_height(card_width),
        card_width,
        card_gap,
        row_width,
    }
}

/// Dock geometry for the current preferences and output. The overflow tile
/// folds only pinned applications, so running and recent applications keep
/// their own slots in the row.
pub(crate) fn dock_metrics(
    state: &ViewState,
    apps: &[DockApp],
    w: f32,
    h: f32,
) -> crate::dock_motion::DockMetrics {
    let mut metrics = crate::dock_motion::DockMetrics::with_folders(
        apps.len(),
        state.prefs.dock_size as f32,
        state.prefs.magnification_scale as f32,
        state.prefs.magnification && !state.prefs.reduce_motion,
        state.prefs.show_launcher,
        state.dock_folders.len() + usize::from(state.folder_drop_preview),
        state.prefs.dock_position != DockPosition::Bottom,
        w,
        h,
    );
    let (pinned_running, pinned_idle, running, recent) = dock_app_counts(apps);
    metrics.restrict_overflow(pinned_running, pinned_idle, running, recent);
    metrics
}

/// Screen-space center of the Dock slot at `slot` in the resting row. The Dock
/// layer surface is centered across the free axis inside the output's
/// non-exclusive zone, and the launcher owns slot 0, so the slot of a dock
/// application is its index plus the launcher offset. The idle tray is centered
/// inside the surface band reserved for magnification.
///
/// Top-left origin of the Dock layer surface in output coordinates.
///
/// A bottom Dock is anchored to the output's bottom edge with an 8pt margin.
/// A left or right Dock leaves its vertical axis unanchored; layer-shell centers
/// it in the output's non-exclusive zone, which starts below the top bar. Using
/// the full-output centre here would put every popup arrow half a bar too high.
pub(crate) fn dock_surface_origin(
    state: &ViewState,
    metrics: &crate::dock_motion::DockMetrics,
    w: f32,
    h: f32,
) -> (f32, f32) {
    match state.prefs.dock_position {
        DockPosition::Bottom => (
            (w - metrics.surface_width) / 2.,
            h - DOCK_EDGE_GAP - metrics.surface_height,
        ),
        DockPosition::Left | DockPosition::Right => {
            let bar = state.prefs.bar_height as f32;
            let y = bar + (h - bar - metrics.surface_height) / 2.;
            if state.prefs.dock_position == DockPosition::Left {
                (8., y)
            } else {
                (w - 8. - metrics.surface_width, y)
            }
        }
    }
}

/// Returns `(x, y)` in output coordinates.
/// The centre of the Dock's overflow tile, the point the drawer animates out of.
pub(crate) fn overflow_tile_center(state: &ViewState, w: f32, h: f32) -> (f32, f32) {
    let apps = state.dock_apps();
    let metrics = dock_metrics(state, &apps, w, h);
    dock_tile_center(
        state,
        &metrics,
        metrics.visible_apps + usize::from(state.prefs.show_launcher),
        w,
        h,
    )
}

pub(crate) fn dock_tile_center(
    state: &ViewState,
    metrics: &crate::dock_motion::DockMetrics,
    slot: usize,
    w: f32,
    h: f32,
) -> (f32, f32) {
    // Surface-local idle icon center along the main axis. Sample the same
    // separator-aware layout the Dock paints instead of assuming a uniform row.
    let main = metrics
        .samples(None, 0.)
        .get(slot)
        .map(|sample| sample.origin_main + sample.size / 2.)
        .unwrap_or_else(|| {
            metrics.main_padding
                + metrics.end_gap
                + slot as f32 * metrics.item
                + metrics.icon_size / 2.
        });
    let cross = metrics.thickness / 2.;
    let (surface_x, surface_y) = dock_surface_origin(state, metrics, w, h);
    match state.prefs.dock_position {
        DockPosition::Bottom => (surface_x + main, surface_y + metrics.cross_padding + cross),
        DockPosition::Left => (surface_x + cross, surface_y + main),
        DockPosition::Right => (surface_x + metrics.surface_width - cross, surface_y + main),
    }
}

/// The app tile the Dock menu points at, generous enough to include the
/// magnified icon. The hover-open popup keeps itself alive while the pointer
/// is inside this rect, before it ever reaches the popup.
pub(crate) fn dock_tile_rect(
    state: &ViewState,
    id: &str,
    w: f32,
    h: f32,
) -> Option<Bounds<Pixels>> {
    let apps = state.dock_apps();
    let metrics = dock_metrics(state, &apps, w, h);
    let index = dock_display_apps(&apps, &metrics)
        .iter()
        .position(|app| app.id == id)?;
    let (x, y) = dock_tile_center(
        state,
        &metrics,
        index + usize::from(state.prefs.show_launcher),
        w,
        h,
    );
    let radius = metrics.icon_size * 0.9;
    Some(Bounds::new(
        point(px(x - radius), px(y - radius)),
        size(px(radius * 2.), px(radius * 2.)),
    ))
}

fn folder_entry_count(state: &ViewState, root: &std::path::Path) -> usize {
    let path = state
        .folder_navigation
        .as_ref()
        .filter(|navigation| navigation.root == root)
        .map(|navigation| navigation.current.as_path())
        .unwrap_or(root);
    state
        .folder_snapshots
        .get(path)
        .map(|snapshot| snapshot.entries.len())
        .or_else(|| {
            state
                .dock_folders
                .iter()
                .find(|folder| folder.path == root)
                .and_then(|folder| folder.snapshot.as_ref())
                .map(|snapshot| snapshot.entries.len())
        })
        .unwrap_or(0)
}

fn folder_popup_size(
    state: &ViewState,
    root: &std::path::Path,
    layout: FolderLayout,
    w: f32,
    h: f32,
) -> (f32, f32) {
    let count = folder_entry_count(state, root);
    let (width, rows, row_height, row_gap) = match layout {
        FolderLayout::Grid => (
            FOLDER_GRID_WIDTH,
            if count == 0 {
                2
            } else {
                count.div_ceil(FOLDER_GRID_COLUMNS)
            },
            FOLDER_GRID_CELL_HEIGHT,
            FOLDER_GRID_GAP,
        ),
        _ => (
            FOLDER_LIST_WIDTH,
            if count == 0 { 3 } else { count },
            FOLDER_LIST_ROW,
            4.,
        ),
    };
    let width = width.min(w - 24.);
    let content = rows as f32 * row_height + (rows.saturating_sub(1)) as f32 * row_gap;
    let height = 2. * DOCK_MENU_PAD
        + FOLDER_HEADER
        + 8.
        + content
        + 8.
        + FOLDER_FOOTER
        + DOCK_MENU_BORDER
        + DOCK_ARROW;
    let available = (h - (state.prefs.bar_height as f32 + 8.) - 12.).max(100.);
    (
        width,
        height.min(h * FOLDER_POPUP_MAX_SCREEN_SHARE).min(available),
    )
}

fn folder_menu_window_height() -> f32 {
    let actions = 3.;
    let labels = 4.;
    let choices = 12.;
    let separators = 5.;
    let groups = 4.;
    // Include the filename header, the dividers and every gap between rows, so
    // the popup ends exactly under the last action. Choice rows have their own
    // gap because each group is a separate flex column.
    let blocks = 1. + separators + labels + groups + actions;
    2. * DOCK_MENU_PAD
        + FOLDER_MENU_HEADER_ROW
        + separators * FOLDER_MENU_SEPARATOR_ROW
        + labels * FOLDER_MENU_LABEL_ROW
        + choices * FOLDER_MENU_CHOICE_ROW
        + actions * FOLDER_MENU_ACTION_ROW
        + (blocks - 1.) * FOLDER_MENU_INNER_GAP
        + (choices - groups) * FOLDER_MENU_CHOICE_GAP
        + DOCK_MENU_BORDER
        + DOCK_ARROW
}

pub(crate) fn folder_tile_center(
    state: &ViewState,
    root: &std::path::Path,
    w: f32,
    h: f32,
) -> Option<(f32, f32)> {
    let apps = state.dock_apps();
    let metrics = dock_metrics(state, &apps, w, h);
    let index = state
        .dock_folders
        .iter()
        .position(|folder| folder.path == root)?;
    let slot = usize::from(state.prefs.show_launcher)
        + metrics.visible_apps
        + usize::from(metrics.hidden_apps > 0)
        + index;
    Some(dock_tile_center(state, &metrics, slot, w, h))
}

pub(crate) fn resolved_folder_layout(state: &ViewState, root: &std::path::Path) -> FolderLayout {
    let configured = state
        .dock_folders
        .iter()
        .find(|folder| folder.path == root)
        .map(|folder| folder.layout)
        .unwrap_or(FolderLayout::Auto);
    match configured {
        // Pinned folders open as a grid: a stable four-column body that keeps
        // names readable and grows in rows, and one entrance animation for
        // every folder. The fan stays available as an explicit choice (and so
        // does the list) for users who prefer it.
        FolderLayout::Auto => FolderLayout::Grid,
        layout => layout,
    }
}

fn dock_popup_geometry(
    state: &ViewState,
    metrics: &crate::dock_motion::DockMetrics,
    tile_x: f32,
    tile_y: f32,
    width: f32,
    height: f32,
    w: f32,
    h: f32,
    top: f32,
) -> (f32, f32, f32, f32, Arrow) {
    let edge = metrics.thickness + 18.;
    match state.prefs.dock_position {
        DockPosition::Bottom => {
            let x = (tile_x - width / 2.).clamp(8., (w - width - 8.).max(8.));
            let offset = (tile_x - x).clamp(DOCK_ARROW, (width - DOCK_ARROW).max(DOCK_ARROW));
            (
                width,
                height,
                x,
                h - edge - (height - DOCK_ARROW),
                Arrow {
                    edge: ArrowEdge::Bottom,
                    offset,
                },
            )
        }
        DockPosition::Left | DockPosition::Right => {
            let width = width + DOCK_ARROW;
            let height = height - DOCK_ARROW;
            let y = (tile_y - height / 2.).clamp(top, (h - height - 8.).max(top));
            let offset = (tile_y - y).clamp(DOCK_ARROW, (height - DOCK_ARROW).max(DOCK_ARROW));
            if state.prefs.dock_position == DockPosition::Left {
                (
                    width,
                    height,
                    edge - DOCK_ARROW,
                    y,
                    Arrow {
                        edge: ArrowEdge::Left,
                        offset,
                    },
                )
            } else {
                (
                    width,
                    height,
                    w - edge - width + DOCK_ARROW,
                    y,
                    Arrow {
                        edge: ArrowEdge::Right,
                        offset,
                    },
                )
            }
        }
    }
}

/// A bar popup window covers the whole output so clicks anywhere outside its
/// visible rectangle dismiss the panel; the popup's rect is reported inside.
/// Place an application menu opened from a launcher tile beside that tile.
/// The card drops below the click, flips above it when the bottom edge would
/// clip, and keeps an eight-point inset from the output edges.
fn launcher_menu_anchor(
    anchor: (i32, i32),
    width: f32,
    height: f32,
    w: f32,
    h: f32,
    top: f32,
) -> (f32, f32) {
    const GAP: f32 = 10.;
    let ax = anchor.0 as f32;
    let ay = anchor.1 as f32;
    let x = (ax - 12.).clamp(8., (w - width - 8.).max(8.));
    let below = ay + GAP;
    let y = if below + height <= h - 8. {
        below
    } else {
        (ay - GAP - height).max(top)
    };
    (x, y)
}

/// The card an application menu opened from a launcher tile occupies. The card
/// is its own fullscreen surface over the launcher (so the compositor can frost
/// it against the content underneath), and both launcher presentations cover
/// the whole output, so this rectangle is already in window coordinates.
pub(crate) fn launcher_menu_rect(
    state: &ViewState,
    id: &str,
    anchor: (i32, i32),
    w: f32,
    h: f32,
) -> Bounds<Pixels> {
    let top = state.prefs.bar_height as f32 + 8.;
    let available = (h - top - 16.).max(100.);
    let width = DOCK_MENU_WIDTH.min((w - 24.).max(120.));
    let height = (dock_menu_text_content_height(state, id) + DOCK_MENU_BORDER).min(available);
    let (x, y) = launcher_menu_anchor(anchor, width, height, w, h, top);
    Bounds::new(point(px(x), px(y)), size(px(width), px(height)))
}

fn modal_popup(w: f32, h: f32, x: f32, y: f32, width: f32, height: f32) -> Placement {
    Placement {
        bounds: Bounds::new(point(px(0.), px(0.)), size(px(w), px(h))),
        anchor: LayerShellAnchor::ALL,
        margins: LayerShellMargins::default(),
        normal: false,
        arrow: None,
        popup: Some(Bounds::new(
            point(px(x), px(y)),
            size(px(width), px(height)),
        )),
    }
}

pub(crate) fn placement(state: &ViewState, panel: &Panel, w: f32, h: f32) -> Placement {
    let bar = state.prefs.bar_height as f32;
    let top = bar + 8.;
    let available = (h - top - 12.).max(100.);
    let mut anchor = LayerShellAnchor::default();
    let mut margins = LayerShellMargins::default();
    let (width, height, x, y) = match panel {
        Panel::Apps => {
            anchor = LayerShellAnchor::ALL;
            (w, h, 0., 0.)
        }
        Panel::Spotlight => {
            // The palette floats over the centre of the output. The window
            // itself covers everything (so a click outside dismisses it) and
            // reports the visible rectangle inside. The sheet is a little
            // shorter than it is wide, like the reference sheet; short outputs
            // clamp the height.
            let width = SPOTLIGHT_WIDTH.min(w - 32.).max(280.);
            let height = (width * SPOTLIGHT_ASPECT).min(h - 48.).max(220.);
            return modal_popup(w, h, (w - width) / 2., (h - height) / 2., width, height);
        }
        Panel::Preferences => {
            let width = 640f32.min(w - 32.).max(280.);
            let height = 520f32.min(h - 48.).max(240.);
            (width, height, (w - width) / 2., (h - height) / 2.)
        }
        Panel::Screenshot => {
            let width = 390f32.min(w - 24.);
            let bottom = if state.prefs.dock_position == DockPosition::Bottom
                && !state.prefs.dock_hidden
                && !state.prefs.dock_auto_hide
            {
                state.prefs.dock_size as f32 + 56.
            } else {
                24.
            };
            anchor.bottom = true;
            margins.bottom = bottom.round() as i32;
            (width, 64., (w - width) / 2., h - bottom - 64.)
        }
        Panel::Dock(id) => {
            let apps = state.dock_apps();
            // Size the popup to its actual content so the last row sits flush
            // with the bottom instead of leaving an empty band or clipping a row.
            let available_width = dock_menu_available_width(state, w, h);
            // A hover preview is the thumbnail row; a click menu is the compact
            // text list of window and Dock actions. Each sizes to its own body.
            let (width, content_height) = if state.dock_hover_popup {
                let metrics = dock_menu_metrics(state, id, available_width);
                (metrics.width, metrics.content_height)
            } else {
                (
                    DOCK_MENU_WIDTH.min(available_width),
                    dock_menu_text_content_height(state, id),
                )
            };
            let height = (content_height + DOCK_MENU_BORDER + DOCK_ARROW).min(available);
            let metrics = dock_metrics(state, &apps, w, h);
            let app_index = dock_display_apps(&apps, &metrics)
                .iter()
                .position(|app| &app.id == id)
                .unwrap_or(0);
            // The tile this menu belongs to, in screen coordinates. The Dock
            // surface is centered across the free axis and the launcher takes
            // slot 0, so the app at `app_index` sits at `app_index + launcher`.
            let (tile_x, tile_y) = dock_tile_center(
                state,
                &metrics,
                app_index + usize::from(state.prefs.show_launcher),
                w,
                h,
            );
            let edge = metrics.thickness + 18.;
            let (width, height, x, y, arrow) = match state.prefs.dock_position {
                DockPosition::Bottom => {
                    // The triangle points down at the tile from the popup bottom.
                    let x = (tile_x - width / 2.).clamp(8., (w - width - 8.).max(8.));
                    let offset =
                        (tile_x - x).clamp(DOCK_ARROW, (width - DOCK_ARROW).max(DOCK_ARROW));
                    (
                        width,
                        height,
                        x,
                        h - edge - (height - DOCK_ARROW),
                        Some(Arrow {
                            edge: ArrowEdge::Bottom,
                            offset,
                        }),
                    )
                }
                DockPosition::Left | DockPosition::Right => {
                    // The triangle points sideways at the tile from the inner
                    // edge, so the width grows and the body keeps the content
                    // height.
                    let width = width + DOCK_ARROW;
                    let height = height - DOCK_ARROW;
                    let y = (tile_y - height / 2.).clamp(top, (h - height - 8.).max(top));
                    let offset =
                        (tile_y - y).clamp(DOCK_ARROW, (height - DOCK_ARROW).max(DOCK_ARROW));
                    let (x, arrow) = if state.prefs.dock_position == DockPosition::Left {
                        (
                            edge - DOCK_ARROW,
                            Some(Arrow {
                                edge: ArrowEdge::Left,
                                offset,
                            }),
                        )
                    } else {
                        (
                            w - edge - width + DOCK_ARROW,
                            Some(Arrow {
                                edge: ArrowEdge::Right,
                                offset,
                            }),
                        )
                    };
                    (width, height, x, y, arrow)
                }
            };
            // The popup is drawn inside a fullscreen modal window so a click
            // anywhere outside it dismisses the menu.
            return Placement {
                bounds: Bounds::new(point(px(0.), px(0.)), size(px(w), px(h))),
                anchor: LayerShellAnchor::ALL,
                margins: LayerShellMargins::default(),
                normal: false,
                arrow,
                popup: Some(Bounds::new(
                    point(px(x), px(y)),
                    size(px(width), px(height)),
                )),
            };
        }
        Panel::DockFolder { root } => {
            let layout = resolved_folder_layout(state, root);
            if layout == FolderLayout::Fan {
                return Placement {
                    bounds: Bounds::new(point(px(0.), px(0.)), size(px(w), px(h))),
                    anchor: LayerShellAnchor::ALL,
                    margins: LayerShellMargins::default(),
                    normal: false,
                    arrow: None,
                    popup: None,
                };
            }
            let apps = state.dock_apps();
            let metrics = dock_metrics(state, &apps, w, h);
            let (width, height) = folder_popup_size(state, root, layout, w, h);
            let (tile_x, tile_y) =
                folder_tile_center(state, root, w, h).unwrap_or((w / 2., h / 2.));
            let (width, height, x, y, arrow) =
                dock_popup_geometry(state, &metrics, tile_x, tile_y, width, height, w, h, top);
            return Placement {
                bounds: Bounds::new(point(px(0.), px(0.)), size(px(w), px(h))),
                anchor: LayerShellAnchor::ALL,
                margins: LayerShellMargins::default(),
                normal: false,
                arrow: Some(arrow),
                popup: Some(Bounds::new(
                    point(px(x), px(y)),
                    size(px(width), px(height)),
                )),
            };
        }
        Panel::DockFolderMenu { path } => {
            let apps = state.dock_apps();
            let metrics = dock_metrics(state, &apps, w, h);
            let (tile_x, tile_y) =
                folder_tile_center(state, path, w, h).unwrap_or((w / 2., h / 2.));
            let menu_height = folder_menu_window_height()
                .min(h * FOLDER_POPUP_MAX_SCREEN_SHARE)
                .min(available);
            let (width, height, x, y, arrow) = dock_popup_geometry(
                state,
                &metrics,
                tile_x,
                tile_y,
                FOLDER_MENU_WIDTH.min(w - 24.),
                menu_height,
                w,
                h,
                top,
            );
            return Placement {
                bounds: Bounds::new(point(px(0.), px(0.)), size(px(w), px(h))),
                anchor: LayerShellAnchor::ALL,
                margins: LayerShellMargins::default(),
                normal: false,
                arrow: Some(arrow),
                popup: Some(Bounds::new(
                    point(px(x), px(y)),
                    size(px(width), px(height)),
                )),
            };
        }
        Panel::DockOverflow { ids, icon_size } => {
            let apps = state.dock_apps();
            let metrics = dock_metrics(state, &apps, w, h);
            // The drawer is a three-column grid that starts at three rows, so the
            // panel only grows when the overflow needs another row. The body adds
            // its own 10pt padding. Size from the fitted icon the Dock is drawing
            // so the tiles line up with the row instead of clipping.
            let (container_w, container_h) =
                crate::view::macos_dock::drawer_size(f32::from(*icon_size), ids.len());
            let width = (container_w + 20.).min(w - 24.);
            let height = (container_h + 20.).min(available);
            // The overflow tile sits right after the last visible application.
            let (tile_x, tile_y) = dock_tile_center(
                state,
                &metrics,
                metrics.visible_apps + usize::from(state.prefs.show_launcher),
                w,
                h,
            );
            let edge = metrics.thickness + 18.;
            let (width, height, x, y, arrow) = match state.prefs.dock_position {
                DockPosition::Bottom => {
                    let height = height + DOCK_ARROW;
                    let x = (tile_x - width / 2.).clamp(8., (w - width - 8.).max(8.));
                    let offset =
                        (tile_x - x).clamp(DOCK_ARROW, (width - DOCK_ARROW).max(DOCK_ARROW));
                    (
                        width,
                        height,
                        x,
                        h - edge - (height - DOCK_ARROW),
                        Some(Arrow {
                            edge: ArrowEdge::Bottom,
                            offset,
                        }),
                    )
                }
                DockPosition::Left | DockPosition::Right => {
                    let width = width + DOCK_ARROW;
                    let y = (tile_y - height / 2.).clamp(top, (h - height - 8.).max(top));
                    let offset =
                        (tile_y - y).clamp(DOCK_ARROW, (height - DOCK_ARROW).max(DOCK_ARROW));
                    let (x, arrow) = if state.prefs.dock_position == DockPosition::Left {
                        (
                            edge - DOCK_ARROW,
                            Some(Arrow {
                                edge: ArrowEdge::Left,
                                offset,
                            }),
                        )
                    } else {
                        (
                            w - edge - width + DOCK_ARROW,
                            Some(Arrow {
                                edge: ArrowEdge::Right,
                                offset,
                            }),
                        )
                    };
                    (width, height, x, y, arrow)
                }
            };
            return Placement {
                bounds: Bounds::new(point(px(0.), px(0.)), size(px(w), px(h))),
                anchor: LayerShellAnchor::ALL,
                margins: LayerShellMargins::default(),
                normal: false,
                arrow,
                popup: Some(Bounds::new(
                    point(px(x), px(y)),
                    size(px(width), px(height)),
                )),
            };
        }
        Panel::Controls => {
            // Every bar popup below the status row is a modal window too: a
            // click anywhere outside the visible rectangle dismisses it, and
            // only the popup itself is frosted. The control center is centred
            // on the button that opened it; the clamp pulls the rectangle
            // back inside the output when the click sits near an edge.
            let ceiling = available.min(h * BAR_POPUP_MAX_HEIGHT_SHARE);
            // 694 is the 646-point sheet, the longer settings tab above it and
            // the liquid gap between them; a short output clamps the sheet.
            let (width, height): (f32, f32) = (
                399f32.min(w - 24.),
                (646. + CONTROLS_SETTINGS_HEIGHT + CONTROLS_SETTINGS_GAP).min(ceiling),
            );
            let x = state.anchored.map_or(w - width - 12., |x| {
                (x - width / 2.).clamp(8., (w - width - 8.).max(8.))
            });
            return modal_popup(w, h, x, top, width, height);
        }
        Panel::Battery => {
            // The battery popup is its own compact modal, dropped from the
            // menu-bar indicator that opened it rather than the control center.
            // Its height is the summary (74) + the profile card (140) + the
            // charge-limit card (86) + two body gaps (10 each) + the body
            // padding and border (26) + two points of rounding slack: the
            // sheet never needs to scroll.
            let ceiling = available.min(h * BAR_POPUP_MAX_HEIGHT_SHARE);
            let (width, height): (f32, f32) = (344f32.min(w - 24.), 336f32.min(ceiling));
            let x = state.anchored.map_or(w - width - 12., |x| {
                (x - width / 2.).clamp(8., (w - width - 8.).max(8.))
            });
            return modal_popup(w, h, x, top, width, height);
        }
        Panel::Recent => {
            let ceiling = available.min(h * BAR_POPUP_MAX_HEIGHT_SHARE);
            let (width, height) = (400f32.min(w - 24.), 600f32.min(ceiling));
            return modal_popup(w, h, w - width - 12., top, width, height);
        }
        Panel::Tray(_) => {
            // The window fits its menu rows exactly (rows, nested children,
            // the gaps between them, the two borders and the body padding),
            // but never grows past a share of the output: a long menu rides
            // the inner scroll instead of the window growing with the screen.
            let ceiling = available.min(h * BAR_POPUP_MAX_HEIGHT_SHARE);
            let height = (tray_menu_height(&state.tray_menu, &state.expanded_menus)
                + TRAY_MENU_PAD)
                .clamp(48., ceiling);
            let width = 260f32.min(w - 24.);
            let x = state.anchored.map_or(w - width - 12., |x| {
                (x - width / 2.).clamp(8., (w - width - 8.).max(8.))
            });
            return modal_popup(w, h, x, top, width, height);
        }
        Panel::System => {
            // The leading mark's menu sits in the corner, left aligned with
            // the bar's own padding instead of centring under the click.
            let ceiling = available.min(h * BAR_POPUP_MAX_HEIGHT_SHARE);
            let height = system_menu_height().min(ceiling);
            let width = 260f32.min(w - 24.);
            return modal_popup(w, h, 8., top, width, height);
        }
        Panel::About => {
            // A tall card like the reference About window, roomy enough for
            // the larger type it shares with the info and app chooser sheets.
            let width = 420f32.min(w - 24.);
            let height = (width * 1.7).min(available);
            return modal_popup(w, h, (w - width) / 2., (h - height) / 2., width, height);
        }
        Panel::OpenWith { .. } => {
            // The shared application chooser uses the launcher sheet's shape:
            // a tall, centred list with the same radius and keyboard model.
            let width = APP_CHOOSER_WIDTH.min(w - 32.).max(280.);
            let height = SPOTLIGHT_HEIGHT.min(h - 48.).max(240.);
            return modal_popup(w, h, (w - width) / 2., (h - height) / 2., width, height);
        }
        Panel::Info { rows, .. } => {
            // A centered info card, sized by its rows and scrollable when a
            // long metadata list would run past the output. The bigger
            // artwork and type need a wider column and a taller body than the
            // old compact card.
            let width = 560f32.min(w - 24.);
            let height = (420. + rows.len() as f32 * 26.).min(available);
            return modal_popup(w, h, (w - width) / 2., (h - height) / 2., width, height);
        }
        Panel::Notifications => {
            // A full-output catcher lets a click anywhere outside the column
            // dismiss the center; only the column itself is visible. This is
            // the cap: the view sizes the column to its cards, so a short list
            // leaves the band below it clickable instead of swallowing it.
            let height = (h * NOTIFICATION_CENTER_HEIGHT_SHARE)
                .min(available)
                .min(NOTIFICATION_CENTER_MAX_HEIGHT);
            return modal_popup(
                w,
                h,
                w - NOTIFICATION_CENTER_WIDTH - 8.,
                top,
                NOTIFICATION_CENTER_WIDTH,
                height,
            );
        }
    };
    Placement {
        bounds: Bounds::new(point(px(x), px(y)), size(px(width), px(height))),
        anchor,
        margins,
        normal: *panel == Panel::Preferences,
        arrow: None,
        popup: None,
    }
}

/// Bar popups never take more than this share of the output's height; longer
/// menus ride the inner scroll instead of growing with the screen.
const BAR_POPUP_MAX_HEIGHT_SHARE: f32 = 0.8;

/// One menu row: the 4pt button paddings plus its fixed 18pt text line, as the
/// Dock menu measures its own `button` rows.
const TRAY_MENU_ROW: f32 = 26.;
/// A separator with its `my_2` margins around a 1pt line.
const TRAY_MENU_SEPARATOR: f32 = 17.;
/// Body padding (2 * 12, shared with the control center surface), a 1pt
/// border on both edges and rounding tolerance.
const TRAY_MENU_PAD: f32 = 28.;
const NESTED_GAP: f32 = 3.;
/// A nested child list sits inside its own rounded panel: the 3pt top and
/// bottom paddings plus rounding slack for the stroke.
const NESTED_CONTAINER: f32 = 8.;
/// The 6pt rhythm between the popup's top-level entries.
const TOP_GAP: f32 = 6.;

/// The system menu's fixed content: seven action rows split by two rules.
/// Keep these counts in step with `view::system_menu`'s table; the UI test
/// asserts the painted rows fit the popup.
const SYSTEM_MENU_ACTIONS: f32 = 7.;
const SYSTEM_MENU_SEPARATORS: f32 = 2.;

/// The exact height of the bar mark's menu, using the same row, separator,
/// gap and padding rhythm as the tray menu.
pub(crate) fn system_menu_height() -> f32 {
    (SYSTEM_MENU_ACTIONS * TRAY_MENU_ROW
        + SYSTEM_MENU_SEPARATORS * TRAY_MENU_SEPARATOR
        + (SYSTEM_MENU_ACTIONS + SYSTEM_MENU_SEPARATORS - 1.) * TOP_GAP
        + TRAY_MENU_PAD)
        .max(20.)
}

/// The exact height the view paints for the tray menu rows. Every `visible`
/// entry renders (nested child lists ride their own rounded panels and stay
/// collapsed unless their id is in `expanded`), so the estimate walks the same
/// tree the renderer walks and never leaves a tall empty band below the last
/// row or clips one.
fn tray_menu_height(items: &[services::MenuItem], expanded: &[i32]) -> f32 {
    entry_list_height(items, 0, TOP_GAP, expanded).max(20.)
}

fn entry_list_height(
    items: &[services::MenuItem],
    depth: usize,
    gap: f32,
    expanded: &[i32],
) -> f32 {
    let mut total = 0.;
    for (index, item) in items.iter().filter(|item| item.visible).enumerate() {
        if index > 0 {
            total += gap;
        }
        total += entry_height(item, depth, expanded);
    }
    total
}

fn entry_height(item: &services::MenuItem, depth: usize, expanded: &[i32]) -> f32 {
    if item.separator {
        return TRAY_MENU_SEPARATOR;
    }
    // Submenus sit collapsed behind their chevron row until the user opens
    // them; a collapsed parent paints exactly one row.
    if depth >= 5
        || item.children.iter().filter(|child| child.visible).count() == 0
        || !expanded.contains(&item.id)
    {
        return TRAY_MENU_ROW;
    }
    // The expanded row folds into its own rounded card as the title, so the
    // card's height is the row plus the children plus the card paddings.
    TRAY_MENU_ROW
        + entry_list_height(&item.children, depth + 1, NESTED_GAP, expanded)
        + NESTED_CONTAINER
}

/// Panels whose dismissal keeps the surface briefly alive for a closing fade.
/// The fullscreen dashboards never fade; a Dock folder has its own exit
/// choreography when its fan retracts.
pub(crate) fn popup_exit_panel(panel: &Panel) -> bool {
    matches!(
        panel,
        Panel::Tray(_)
            | Panel::DockOverflow { .. }
            | Panel::Controls
            | Panel::Battery
            | Panel::Recent
            | Panel::Spotlight
            | Panel::Apps
            | Panel::Notifications
    )
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;

    use super::*;
    use crate::app::testing;

    #[gpui::test]
    fn the_launcher_palette_is_a_centred_modal_with_a_visible_rectangle(cx: &mut TestAppContext) {
        let host = cx.update(|cx| testing::test_host(cx, AppCatalog::default(), HashMap::new()));
        let state = host.read_with(cx, |host, _| host.snapshot());
        let palette = placement(&state, &Panel::Spotlight, 1440., 900.);
        // The window still covers the output so the backdrop can dismiss it.
        assert_eq!(
            palette.bounds,
            Bounds::new(point(px(0.), px(0.)), size(px(1440.), px(900.)))
        );
        assert!(!palette.normal);
        assert!(palette.arrow.is_none());
        let popup = palette.popup.expect("the palette reports its popup");
        let width = super::SPOTLIGHT_WIDTH;
        let height = super::SPOTLIGHT_HEIGHT;
        assert_eq!(popup.size, size(px(width), px(height)));
        assert_eq!(
            popup.origin,
            point(px((1440. - width) / 2.), px((900. - height) / 2.))
        );
        // Small outputs shrink the palette instead of clipping it.
        let compact = placement(&state, &Panel::Spotlight, 640., 320.);
        let popup = compact.popup.expect("the palette reports its popup");
        assert_eq!(popup.size, size(px(608.), px(272.)));
    }

    #[gpui::test]
    fn the_launcher_palette_grows_to_offset_the_larger_inner_padding(cx: &mut TestAppContext) {
        let host = cx.update(|cx| testing::test_host(cx, AppCatalog::default(), HashMap::new()));
        let state = host.read_with(cx, |host, _| host.snapshot());
        let palette = placement(&state, &Panel::Spotlight, 1440., 900.);
        let popup = palette.popup.expect("the palette reports its popup");
        assert_eq!(popup.size, size(px(886.), px(668.)));
    }

    #[gpui::test]
    fn the_system_menu_drops_under_the_mark_and_about_is_centred(cx: &mut TestAppContext) {
        let host = cx.update(|cx| testing::test_host(cx, AppCatalog::default(), HashMap::new()));
        let state = host.read_with(cx, |host, _| host.snapshot());
        let menu = placement(&state, &Panel::System, 1440., 900.);
        assert_eq!(
            menu.bounds,
            Bounds::new(point(px(0.), px(0.)), size(px(1440.), px(900.)))
        );
        assert!(!menu.normal);
        let popup = menu.popup.expect("the system menu reports its popup");
        assert_eq!(
            popup.origin,
            point(px(8.), px(state.prefs.bar_height as f32 + 8.))
        );
        assert_eq!(popup.size, size(px(260.), px(super::system_menu_height())));
        let about = placement(&state, &Panel::About, 1440., 900.);
        let popup = about.popup.expect("the About card reports its popup");
        assert_eq!(
            popup.origin,
            point(px((1440. - 420.) / 2.), px((900. - 714.) / 2.))
        );
        assert_eq!(popup.size, size(px(420.), px(714.)));
    }

    #[gpui::test]
    fn the_roomier_control_center_and_notification_edge(cx: &mut TestAppContext) {
        let host = cx.update(|cx| testing::test_host(cx, AppCatalog::default(), HashMap::new()));
        let state = host.read_with(cx, |host, _| host.snapshot());
        let controls = placement(&state, &Panel::Controls, 1440., 1600.);
        let popup = controls
            .popup
            .expect("the control center reports its popup");
        assert_eq!(
            popup.size,
            size(
                px(399.),
                px(646. + CONTROLS_SETTINGS_HEIGHT + CONTROLS_SETTINGS_GAP)
            )
        );
        assert_eq!(f32::from(popup.origin.x), 1440. - 399. - 12.);

        let notifications = placement(&state, &Panel::Notifications, 1440., 1600.);
        let popup = notifications.popup.expect("the notification column");
        assert_eq!(
            popup.right(),
            px(1440. - 8.),
            "the notification column sits eight points from the right edge"
        );
    }

    #[gpui::test]
    fn desktop_components_have_distinct_positions_and_roles(cx: &mut TestAppContext) {
        let host = cx.update(|cx| testing::test_host(cx, AppCatalog::default(), HashMap::new()));
        let state = host.read_with(cx, |host, _| host.snapshot());
        let apps = placement(&state, &Panel::Apps, 1440., 900.);
        assert_eq!(
            apps.bounds,
            Bounds::new(point(px(0.), px(0.)), size(px(1440.), px(900.)))
        );
        assert_eq!(apps.anchor, LayerShellAnchor::ALL);
        assert!(!apps.normal);
        let controls = placement(&state, &Panel::Controls, 1440., 900.);
        // The control center became a modal: the window covers the output so a
        // click outside the visible popup can dismiss it.
        assert_eq!(
            controls.bounds,
            Bounds::new(point(px(0.), px(0.)), size(px(1440.), px(900.)))
        );
        let popup = controls
            .popup
            .expect("the control center reports its popup");
        assert_eq!(f32::from(popup.origin.x), 1440. - 399. - 12.);
        assert_eq!(
            f32::from(popup.origin.y),
            state.prefs.bar_height as f32 + 8.
        );
        assert!(controls.anchor.top && controls.anchor.right);
        let capture = placement(&state, &Panel::Screenshot, 1440., 900.);
        assert!(capture.anchor.bottom);
        assert_eq!(capture.bounds.size.height, px(64.));
        let prefs = placement(&state, &Panel::Preferences, 1440., 900.);
        assert!(prefs.normal);
        assert_eq!(prefs.bounds.size, size(px(640.), px(520.)));
        for output_height in [2160., 4320.] {
            let notifications = placement(&state, &Panel::Notifications, 3840., output_height);
            let popup = notifications
                .popup
                .expect("the notification center reports its column");
            assert!(popup.size.height <= px(NOTIFICATION_CENTER_MAX_HEIGHT));
        }
        // The notification column keeps a bottom margin: 94% of the output,
        // clamped to the room below the menu bar.
        let notifications = placement(&state, &Panel::Notifications, 1920., 1080.);
        let popup = notifications.popup.expect("the column rectangle");
        assert_eq!(
            popup.size.height,
            px(1080. * NOTIFICATION_CENTER_HEIGHT_SHARE)
        );
        assert_eq!(popup.size.width, px(NOTIFICATION_CENTER_WIDTH));
        for panel in [
            Panel::Controls,
            Panel::Battery,
            Panel::Notifications,
            Panel::Recent,
            Panel::Screenshot,
            Panel::Preferences,
        ] {
            let geometry = placement(&state, &panel, 800., 600.);
            assert!(geometry.bounds.left() >= px(0.) && geometry.bounds.top() >= px(0.));
            assert!(geometry.bounds.right() <= px(800.) && geometry.bounds.bottom() <= px(600.));
            if let Some(popup) = geometry.popup {
                assert!(popup.left() >= px(0.) && popup.top() >= px(0.));
                assert!(popup.right() <= px(800.) && popup.bottom() <= px(600.));
            }
        }
    }

    fn dock_window(id: u64, app_id: &str) -> clarion_ipc::Window {
        clarion_ipc::Window {
            id,
            title: Some(format!("window {id}")),
            app_id: Some(app_id.into()),
            pid: None,
            gtk_app_menu: None,
            app_menu: None,
            workspace_id: Some(1),
            is_focused: false,
            is_minimized: false,
            is_floating: false,
            is_urgent: false,
            focus_timestamp: None,
            layout: clarion_ipc::WindowLayout {
                pos_in_scrolling_layout: None,
                tile_size: (600., 400.),
                window_size: (600, 400),
                tile_pos_in_workspace_view: None,
                window_offset_in_tile: (0., 0.),
            },
        }
    }

    #[test]
    fn dock_cards_fit_one_row_and_shrink_instead_of_scrolling() {
        let (width, card, gap) = dock_card_row(1, 1000.);
        assert_eq!(card, DOCK_CARD_WIDTH);
        assert_eq!(width, card);
        assert_eq!(gap, 0.);

        let (width, card, gap) = dock_card_row(3, 1000.);
        assert!(width <= 1000.);
        assert!(card <= DOCK_CARD_WIDTH);
        assert!((width - (3. * card + 2. * gap)).abs() < 0.01);

        let (_, tiny, _) = dock_card_row(20, 400.);
        assert!(tiny > 0., "a crowded row still gets usable cards");

        assert_eq!(dock_card_row(0, 1000.), (0., 0., 0.));
    }

    #[gpui::test]
    fn dock_menu_metrics_use_a_horizontal_card_row(cx: &mut TestAppContext) {
        let host = cx.update(|cx| testing::test_host(cx, AppCatalog::default(), HashMap::new()));
        let id = "beta";
        cx.update(|cx| {
            host.update(cx, |host, _| {
                host.prefs.pinned_app_ids = Some(vec![id.into()]);
                host.desktop.windows = (1..=3).map(|n| dock_window(n, id)).collect();
            });
        });
        let state = host.read_with(cx, |host, _| host.snapshot());
        let metrics = dock_menu_metrics(&state, id, 1440. - 24.);
        assert!(metrics.width > 600., "three cards should widen the menu");
        assert!(metrics.width <= 1440. - 24.);
        assert!(
            (metrics.width - (metrics.row_width + 2. * DOCK_MENU_PAD)).abs() < 0.01,
            "the body is the card row plus its padding"
        );
        assert!(metrics.card_width <= DOCK_CARD_WIDTH);
        assert_eq!(metrics.card_width, dock_card_row(3, metrics.row_width).1);
        // The hover preview is the card row alone: the launch and pin rows
        // belong to the click menu.
        assert_eq!(
            metrics.content_height,
            2. * DOCK_MENU_PAD + dock_card_height(metrics.card_width)
        );
    }

    #[gpui::test]
    fn dock_tile_rect_covers_the_tile_the_popup_points_at(cx: &mut TestAppContext) {
        let host = cx.update(|cx| testing::test_host(cx, AppCatalog::default(), HashMap::new()));
        let id = "beta";
        cx.update(|cx| {
            host.update(cx, |host, _| {
                host.prefs.pinned_app_ids = Some(vec![id.into()]);
                host.desktop.windows = vec![dock_window(1, id)];
            });
        });
        let state = host.read_with(cx, |host, _| host.snapshot());
        let apps = state.dock_apps();
        let metrics = dock_metrics(&state, &apps, 1440., 900.);
        let index = dock_display_apps(&apps, &metrics)
            .iter()
            .position(|app| app.id == id)
            .expect("the pinned app is on the Dock");
        let (x, y) = dock_tile_center(
            &state,
            &metrics,
            index + usize::from(state.prefs.show_launcher),
            1440.,
            900.,
        );
        let rect = dock_tile_rect(&state, id, 1440., 900.).expect("tile rect");
        assert!(rect.contains(&point(px(x), px(y))));
        assert!(rect.size.width > px(metrics.icon_size));
    }

    #[gpui::test]
    fn the_dock_menu_is_as_tall_as_its_rows_and_points_at_the_tile(cx: &mut TestAppContext) {
        let host = cx.update(|cx| testing::test_host(cx, AppCatalog::default(), HashMap::new()));
        let id = "beta";
        cx.update(|cx| {
            host.update(cx, |host, _| {
                host.prefs.pinned_app_ids = Some(vec![id.into()]);
                // Three windows: three focus rows, three action rows and a pin row.
                host.desktop.windows = (1..=3).map(|n| dock_window(n, id)).collect();
            });
        });
        let state = host.read_with(cx, |host, _| host.snapshot());
        let mut preview = state.clone();
        preview.dock_hover_popup = true;
        let metrics = dock_menu_metrics(&preview, id, 1440. - 24.);
        let content = metrics.content_height;
        // The hover preview is the card row; the window is the content plus
        // the body's two-point border and the triangle.
        let expected = 2. * DOCK_MENU_PAD + dock_card_height(metrics.card_width);
        assert!((content - expected).abs() < 0.01);
        for position in [
            DockPosition::Bottom,
            DockPosition::Left,
            DockPosition::Right,
        ] {
            let mut state = state.clone();
            state.prefs.dock_position = position;
            state.dock_hover_popup = true;
            let available = dock_menu_available_width(&state, 1440., 900.);
            let metrics = dock_menu_metrics(&state, id, available);
            let content = metrics.content_height;
            let placement = placement(&state, &Panel::Dock(id.into()), 1440., 900.);
            let arrow = placement.arrow.expect("a Dock menu points at its tile");
            // The window is a fullscreen modal so it can catch a click outside
            // the menu; the visible popup is reported separately.
            assert_eq!(
                f32::from(placement.bounds.size.width),
                1440.,
                "the modal window covers the output"
            );
            assert_eq!(f32::from(placement.bounds.size.height), 900.);
            let popup = placement.popup.expect("the visible popup is reported");
            let body = content + DOCK_MENU_BORDER;
            let menu_w = metrics.width;
            assert!(
                f32::from(popup.right()) <= 1440. - 7.5,
                "a side Dock menu must fit the output: {popup:?}"
            );
            // The popup grows by exactly the arrow on the dock-facing edge, so
            // the body fills the rest without an empty band. A horizontal Dock
            // puts the arrow on the bottom edge below the body; a vertical Dock
            // puts the arrow on the inner side beside the body.
            match position {
                DockPosition::Bottom => {
                    assert!((f32::from(popup.size.width) - menu_w).abs() < 0.01);
                    assert!(
                        (f32::from(popup.size.height) - (body + DOCK_ARROW)).abs() < 0.01,
                        "height={}",
                        f32::from(popup.size.height)
                    );
                }
                _ => {
                    assert!(
                        (f32::from(popup.size.width) - (menu_w + DOCK_ARROW)).abs() < 0.01,
                        "width={}",
                        f32::from(popup.size.width)
                    );
                    assert!((f32::from(popup.size.height) - body).abs() < 0.01);
                }
            }
            // The triangle sits on the edge that faces the Dock.
            let want = match position {
                DockPosition::Bottom => ArrowEdge::Bottom,
                DockPosition::Left => ArrowEdge::Left,
                DockPosition::Right => ArrowEdge::Right,
            };
            assert_eq!(arrow.edge, want);
            // The triangle stays within the popup so it is never clipped away.
            let span = match position {
                DockPosition::Bottom => f32::from(popup.size.width),
                _ => f32::from(popup.size.height),
            };
            assert!(arrow.offset >= DOCK_ARROW && arrow.offset <= span - DOCK_ARROW);
        }
        // The click menu is the compact text list: one launch row, two rows per
        // window (title + action pair) and the Dock row, in its own width.
        let body = dock_menu_text_content_height(&state, id) + DOCK_MENU_BORDER;
        let click = placement(&state, &Panel::Dock(id.into()), 1440., 900.);
        let popup = click.popup.expect("the click menu reports its popup");
        assert!((f32::from(popup.size.width) - DOCK_MENU_WIDTH).abs() < 0.01);
        assert!(
            (f32::from(popup.size.height) - (body + DOCK_ARROW)).abs() < 0.01,
            "height={} body={body}",
            f32::from(popup.size.height)
        );
    }

    #[gpui::test]
    fn a_hover_without_thumbnails_uses_compact_window_cards(cx: &mut TestAppContext) {
        let host = cx.update(|cx| testing::test_host(cx, AppCatalog::default(), HashMap::new()));
        let id = "beta";
        cx.update(|cx| {
            host.update(cx, |host, cx| {
                host.prefs.pinned_app_ids = Some(vec![id.into()]);
                host.desktop.windows = vec![dock_window(1, id), dock_window(2, id)];
                host.changed(cx);
            });
        });
        let state = host.read_with(cx, |host, _| host.snapshot());
        let mut hover = state.clone();
        hover.dock_hover_popup = true;
        hover.prefs.dock_hover_thumbnails = false;
        let available = dock_menu_available_width(&hover, 1440., 900.);
        let metrics = dock_menu_metrics(&hover, id, available);
        let expected = 2. * DOCK_MENU_PAD + 2. * dock_text_card_height() + DOCK_CARD_GAP;
        assert!((metrics.content_height - expected).abs() < 0.01);
        assert!((metrics.width - DOCK_MENU_WIDTH).abs() < 0.01);
        assert!((metrics.card_width - (DOCK_MENU_WIDTH - 2. * DOCK_MENU_PAD)).abs() < 0.01);
        let placement = placement(&hover, &Panel::Dock(id.into()), 1440., 900.);
        let popup = placement.popup.expect("the hover menu reports its popup");
        assert!((f32::from(popup.size.width) - metrics.width).abs() < 0.01);
        assert!(
            (f32::from(popup.size.height)
                - (metrics.content_height + DOCK_MENU_BORDER + DOCK_ARROW))
                .abs()
                < 0.01
        );
    }

    #[gpui::test]
    fn the_click_menu_counts_a_row_for_every_recent_document(cx: &mut TestAppContext) {
        let host = cx.update(|cx| testing::test_host(cx, AppCatalog::default(), HashMap::new()));
        let id = "beta";
        cx.update(|cx| {
            host.update(cx, |host, _| {
                host.prefs.pinned_app_ids = Some(vec![id.into()]);
                host.desktop.windows = vec![dock_window(1, id)];
            });
        });
        let state = host.read_with(cx, |host, _| host.snapshot());
        let plain = dock_menu_text_content_height(&state, id);
        let mut state = state;
        state.dock_recents = std::sync::Arc::new(
            (1..=2)
                .map(|n| crate::recent_documents::RecentDocument {
                    path: std::path::PathBuf::from(format!("/tmp/{n}")),
                    name: format!("project {n}"),
                    parent: "~/tmp".into(),
                })
                .collect(),
        );
        let with_recents = dock_menu_text_content_height(&state, id);
        // The section label, two paths and their rule add three rows, the
        // rule's pixel and four more gaps.
        assert!(
            (with_recents - (plain + 3. * DOCK_MENU_ROW + 1. + 4. * DOCK_MENU_GAP)).abs() < 0.01,
            "plain={plain} with recents={with_recents}"
        );
        let placement = placement(&state, &Panel::Dock(id.into()), 1440., 900.);
        let popup = placement.popup.expect("the click menu reports its popup");
        assert!(
            (f32::from(popup.size.height) - (with_recents + DOCK_MENU_BORDER + DOCK_ARROW)).abs()
                < 0.01
        );
    }

    #[gpui::test]
    fn the_folder_menu_never_covers_more_than_most_of_the_screen(cx: &mut TestAppContext) {
        let root = tempfile::tempdir().unwrap();
        let root = root.path().canonicalize().unwrap();
        let host = cx.update(|cx| testing::test_host(cx, AppCatalog::default(), HashMap::new()));
        cx.update(|cx| {
            host.update(cx, |host, cx| {
                host.handle(crate::app::Action::PinFolder(root.clone()), cx)
            });
        });
        cx.run_until_parked();
        let state = host.read_with(cx, |host, _| host.snapshot());
        assert!(state.dock_folders.iter().any(|folder| folder.path == root));
        for height in [600., 720., 900., 1080., 1440.] {
            for position in [
                DockPosition::Bottom,
                DockPosition::Left,
                DockPosition::Right,
            ] {
                let mut state = state.clone();
                state.prefs.dock_position = position;
                let placement = placement(
                    &state,
                    &Panel::DockFolderMenu { path: root.clone() },
                    1440.,
                    height,
                );
                let popup = placement
                    .popup
                    .expect("the folder menu reports its visible rect");
                let popup_height = f32::from(popup.size.height);
                assert!(
                    popup_height <= height * FOLDER_POPUP_MAX_SCREEN_SHARE + 0.01,
                    "{position:?} at {height}: menu height {popup_height} exceeds the screen share"
                );
                assert!(popup_height > 0.);
            }
        }
    }

    #[gpui::test]
    fn the_folder_popup_never_covers_more_than_most_of_the_screen(cx: &mut TestAppContext) {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().canonicalize().unwrap();
        let child = root.join("crowded");
        std::fs::create_dir(&child).unwrap();
        for index in 0..60 {
            std::fs::write(child.join(format!("item-{index}.txt")), b"x").unwrap();
        }
        let host = cx.update(|cx| testing::test_host(cx, AppCatalog::default(), HashMap::new()));
        cx.update(|cx| {
            host.update(cx, |host, cx| {
                host.handle(Action::PinFolder(root.clone()), cx);
                host.handle(Action::OpenFolder(root.clone()), cx);
            });
        });
        cx.run_until_parked();
        cx.update(|cx| {
            host.update(cx, |host, cx| {
                host.handle(Action::NavigateFolder(child.clone()), cx)
            });
        });
        cx.run_until_parked();
        let state = host.read_with(cx, |host, _| host.snapshot());
        assert!(state
            .folder_navigation
            .as_ref()
            .is_some_and(|navigation| navigation.current == child));
        for height in [600., 720., 900., 1080., 1440.] {
            for position in [
                DockPosition::Bottom,
                DockPosition::Left,
                DockPosition::Right,
            ] {
                let mut state = state.clone();
                state.prefs.dock_position = position;
                for layout in [FolderLayout::List, FolderLayout::Grid] {
                    if let Some(folder) = state
                        .dock_folders
                        .iter_mut()
                        .find(|folder| folder.path == root)
                    {
                        folder.layout = layout;
                    }
                    let placement = placement(
                        &state,
                        &Panel::DockFolder { root: root.clone() },
                        1440.,
                        height,
                    );
                    let popup = placement
                        .popup
                        .expect("the folder popup reports its visible rect");
                    let popup_height = f32::from(popup.size.height);
                    assert!(
                        popup_height <= height * FOLDER_POPUP_MAX_SCREEN_SHARE + 0.01,
                        "{position:?} {layout:?} at {height}: popup height {popup_height} exceeds the screen share"
                    );
                }
            }
        }
    }

    #[gpui::test]
    fn a_closed_pinned_app_offers_a_compact_menu(cx: &mut TestAppContext) {
        let host = cx.update(|cx| testing::test_host(cx, AppCatalog::default(), HashMap::new()));
        let id = "beta";
        cx.update(|cx| {
            host.update(cx, |host, _| {
                host.prefs.pinned_app_ids = Some(vec![id.into()]);
                host.desktop.windows = Vec::new();
            });
        });
        let state = host.read_with(cx, |host, _| host.snapshot());
        // A closed pinned app offers launch and unpin, so the compact menu
        // still has two rows and no empty band below them.
        let metrics = dock_menu_metrics(&state, id, 1440. - 24.);
        assert!(
            (metrics.content_height - (2. * DOCK_MENU_PAD + 2. * DOCK_MENU_ROW + DOCK_MENU_GAP))
                .abs()
                < 0.01
        );
        let placement = placement(&state, &Panel::Dock(id.into()), 1440., 900.);
        assert!(placement.arrow.is_some());
    }

    #[gpui::test]
    fn launcher_application_menus_open_beside_the_clicked_tile(cx: &mut TestAppContext) {
        let host = cx.update(|cx| testing::test_host(cx, AppCatalog::default(), HashMap::new()));
        let state = host.read_with(cx, |host, _| host.snapshot());
        let id = "alpha.desktop";
        let width = DOCK_MENU_WIDTH.min(1440. - 24.);
        let height = (dock_menu_text_content_height(&state, id) + DOCK_MENU_BORDER).min(900. - 8.);
        let menu = |anchor| launcher_menu_rect(&state, id, anchor, 1440., 900.);
        let card = menu((420, 260));
        let (x, y) = (f32::from(card.origin.x), f32::from(card.origin.y));
        assert!((f32::from(card.size.width) - width).abs() < 0.01);
        assert!(
            (f32::from(card.size.height) - height).abs() < 0.01,
            "the card is the content plus its border, with no arrow band"
        );
        assert!(
            (y - 270.).abs() < 0.01,
            "the card drops below the click: {y}"
        );
        assert!(
            x <= 420. && x + width > 420.,
            "the click stays over the card: x={x}"
        );
        // Near the bottom edge the card flips above the pointer rather than
        // clipping, and it never climbs into the bar.
        let flipped = menu((420, 860));
        let fy = f32::from(flipped.origin.y);
        let bar = state.prefs.bar_height as f32;
        assert!(
            fy + height <= 860. && fy >= bar,
            "the card flips above the click: y={fy}"
        );
        // The old failure put the menu at the Dock tile on the bottom edge;
        // the anchored card must stay near the row it came from.
        for anchor in [(420, 260), (420, 860)] {
            let y = f32::from(menu(anchor).origin.y);
            assert!(
                (y - anchor.1 as f32).abs() < height + 16.,
                "the menu stays beside the clicked tile"
            );
        }
    }

    #[gpui::test]
    fn folder_tile_centers_follow_the_dock_surface_origin(cx: &mut TestAppContext) {
        let host = cx.update(|cx| testing::test_host(cx, AppCatalog::default(), HashMap::new()));
        let state = host.read_with(cx, |host, _| host.snapshot());
        for position in [
            DockPosition::Bottom,
            DockPosition::Left,
            DockPosition::Right,
        ] {
            let mut state = state.clone();
            state.prefs.dock_position = position;
            let metrics = crate::dock_motion::DockMetrics::with_folders(
                2,
                48.,
                1.45,
                true,
                true,
                2,
                position != DockPosition::Bottom,
                1440.,
                900.,
            );
            for slot in [4, 5] {
                let (x, y) = dock_tile_center(&state, &metrics, slot, 1440., 900.);
                assert!(x.is_finite() && y.is_finite());
                assert!(x > 0. && x < 1440. && y > 0. && y < 900.);
            }
        }
    }

    #[gpui::test]
    fn folder_popups_stay_inside_the_output_and_point_at_the_folder(cx: &mut TestAppContext) {
        let host = cx.update(|cx| testing::test_host(cx, AppCatalog::default(), HashMap::new()));
        let state = host.read_with(cx, |host, _| host.snapshot());
        for position in [
            DockPosition::Bottom,
            DockPosition::Left,
            DockPosition::Right,
        ] {
            let mut state = state.clone();
            state.prefs.dock_position = position;
            for panel in [
                Panel::DockFolder {
                    root: PathBuf::from("/tmp/Projects"),
                },
                Panel::DockFolderMenu {
                    path: PathBuf::from("/tmp/Projects"),
                },
            ] {
                let placement = placement(&state, &panel, 1440., 900.);
                assert_eq!(f32::from(placement.bounds.size.width), 1440.);
                assert_eq!(f32::from(placement.bounds.size.height), 900.);
                let popup = placement.popup.expect("folder popup reports its rect");
                assert!(popup.origin.x >= px(0.) && popup.origin.y >= px(0.));
                assert!(popup.right() <= px(1440.) && popup.bottom() <= px(900.));
                assert!(placement.arrow.is_some());
            }
        }
    }

    #[gpui::test]
    fn a_vertical_dock_popup_points_at_the_icon_below_the_bar(cx: &mut TestAppContext) {
        let host = cx.update(|cx| testing::test_host(cx, AppCatalog::default(), HashMap::new()));
        let id = "beta";
        cx.update(|cx| {
            host.update(cx, |host, _| {
                host.prefs.pinned_app_ids = Some(vec![id.into()]);
                // A taller bar makes the compositor's usable-area offset
                // unmistakable: the Dock surface is centered below the bar.
                host.prefs.bar_height = 32.;
            });
        });
        let state = host.read_with(cx, |host, _| host.snapshot());
        let (w, h) = (1440., 900.);
        let overflow = Panel::DockOverflow {
            ids: vec![id.into()],
            icon_size: 48,
        };
        for position in [DockPosition::Left, DockPosition::Right] {
            let state = {
                let mut state = state.clone();
                state.prefs.dock_position = position;
                state
            };
            let apps = state.dock_apps();
            let metrics = dock_metrics(&state, &apps, w, h);
            let app_index = dock_display_apps(&apps, &metrics)
                .iter()
                .position(|app| app.id == id)
                .unwrap();
            // The layer-shell surface is not centered in the whole output: the
            // non-exclusive zone starts below the top bar, so the surface and
            // its icons sit half a bar lower. This is the geometry the arrow
            // must point at.
            let bar = state.prefs.bar_height as f32;
            let surface_y = bar + (h - bar - metrics.surface_height) / 2.;
            let idle = metrics.samples(None, 0.);
            let icon_y = |slot: usize| {
                surface_y
                    + idle
                        .get(slot)
                        .map(|sample| sample.origin_main + sample.size / 2.)
                        .unwrap_or(metrics.icon_size / 2.)
            };
            let launcher = usize::from(state.prefs.show_launcher);
            for (panel, slot) in [
                (Panel::Dock(id.into()), app_index + launcher),
                (overflow.clone(), metrics.visible_apps + launcher),
            ] {
                let placement = placement(&state, &panel, w, h);
                let popup = placement.popup.expect("the popup reports its visible rect");
                let arrow = placement.arrow.expect("the popup points at its tile");
                let tip_y = f32::from(popup.origin.y) + arrow.offset;
                let expected = icon_y(slot);
                assert!(
                    (tip_y - expected).abs() < 0.01,
                    "{position:?}: the arrow tip {tip_y} points at {expected}",
                );
            }
        }
    }

    #[gpui::test]
    fn the_overflow_drawer_points_at_the_overflow_tile(cx: &mut TestAppContext) {
        let host = cx.update(|cx| testing::test_host(cx, AppCatalog::default(), HashMap::new()));
        cx.update(|cx| {
            host.update(cx, |host, _| {
                host.prefs.pinned_app_ids = Some(vec!["a".into(), "b".into(), "c".into()]);
            });
        });
        let state = host.read_with(cx, |host, _| host.snapshot());
        let ids = vec!["a".into(), "b".into(), "c".into()];
        for position in [
            DockPosition::Bottom,
            DockPosition::Left,
            DockPosition::Right,
        ] {
            let state = {
                let mut state = state.clone();
                state.prefs.dock_position = position;
                state
            };
            let placement = placement(
                &state,
                &Panel::DockOverflow {
                    ids: ids.clone(),
                    icon_size: 48,
                },
                1440.,
                900.,
            );
            let arrow = placement.arrow.expect("the drawer points at its tile");
            assert_eq!(f32::from(placement.bounds.size.width), 1440.);
            assert_eq!(f32::from(placement.bounds.size.height), 900.);
            let popup = placement
                .popup
                .expect("the drawer reports its visible rect");
            let want = match position {
                DockPosition::Bottom => ArrowEdge::Bottom,
                DockPosition::Left => ArrowEdge::Left,
                DockPosition::Right => ArrowEdge::Right,
            };
            assert_eq!(arrow.edge, want);
            let span = match position {
                DockPosition::Bottom => f32::from(popup.size.width),
                _ => f32::from(popup.size.height),
            };
            assert!(arrow.offset >= DOCK_ARROW && arrow.offset <= span - DOCK_ARROW);
        }
    }

    fn menu(label: &str) -> services::MenuItem {
        services::MenuItem {
            id: 1,
            label: label.into(),
            enabled: true,
            visible: true,
            separator: false,
            toggle: None,
            icon_name: None,
            icon_png: None,
            children: vec![],
        }
    }

    fn separator() -> services::MenuItem {
        services::MenuItem {
            separator: true,
            visible: true,
            ..menu("")
        }
    }

    #[gpui::test]
    fn the_tray_popup_drops_from_the_anchor_with_exact_row_heights(cx: &mut TestAppContext) {
        let host = cx.update(|cx| testing::test_host(cx, AppCatalog::default(), HashMap::new()));
        cx.update(|cx| {
            host.update(cx, |host, _| {
                // One visible child on the last row; an invisible one must not
                // widen the gap the estimate walks, or a band is left below.
                let mut parent = menu("父");
                let mut child = menu("子");
                child.visible = false;
                parent.children = vec![menu("显示的子项"), child];
                host.tray_menu = vec![menu("菜单一"), separator(), parent];
                host.anchored = Some(400.);
            });
        });
        let state = host.read_with(cx, |host, _| host.snapshot());
        // Submenus sit collapsed by default: 26pt rows, the 17pt separator and
        // the 6pt gaps between the three top-level entries, plus the pad.
        let rows = 2. * TRAY_MENU_ROW + 2. * TOP_GAP + TRAY_MENU_SEPARATOR;
        assert_eq!(tray_menu_height(&state.tray_menu, &[]), rows);
        let anchored = placement(&state, &Panel::Tray("tray".into()), 1440., 900.);
        let popup = anchored.popup.expect("the tray reports its visible rect");
        assert_eq!(f32::from(popup.size.height), rows + TRAY_MENU_PAD);
        // The popup is centred on the click position; the clamp only pulls it
        // back when the centre would leave the popup clipped by an edge.
        assert_eq!(f32::from(popup.origin.x), 400. - 260. / 2.);
        assert_eq!(f32::from(popup.origin.y), 24. + 8.);

        // Expanding the parent adds its rounded panel to the exact height.
        let opened = {
            let mut state = state.clone();
            state.expanded_menus = vec![1];
            placement(&state, &Panel::Tray("tray".into()), 1440., 900.)
        };
        let opened_popup = opened.popup.expect("visible rect");
        assert_eq!(
            f32::from(opened_popup.size.height),
            rows + TRAY_MENU_ROW + NESTED_CONTAINER + TRAY_MENU_PAD
        );

        // No anchor restores the resting right edge.
        let resting = {
            let mut state = state.clone();
            state.anchored = None;
            placement(&state, &Panel::Tray("tray".into()), 1440., 900.)
        };
        assert_eq!(
            f32::from(resting.popup.expect("visible rect").origin.x),
            1440. - 260. - 12.
        );

        // An anchor that would centre the popup past the right edge is pulled
        // back inside, and an anchor near the left edge pushes the popup to
        // stay on screen.
        for (anchored, want_x) in [(1440., 1440. - 8. - 260.), (2., 8.)] {
            let mut state = state.clone();
            state.anchored = Some(anchored);
            let clamp = placement(&state, &Panel::Tray("tray".into()), 1440., 900.);
            assert_eq!(
                f32::from(clamp.popup.expect("visible rect").origin.x),
                want_x
            );
        }
    }

    #[gpui::test]
    fn a_long_tray_menu_caps_at_the_screen_height_share(cx: &mut TestAppContext) {
        let host = cx.update(|cx| testing::test_host(cx, AppCatalog::default(), HashMap::new()));
        cx.update(|cx| {
            host.update(cx, |host, _| {
                // 40 rows need far more than the cap; the menu must ride the
                // inner scroll instead of growing with the screen.
                host.tray_menu = (0..40).map(|i| menu(&format!("菜单 {i}"))).collect();
                host.anchored = Some(400.);
            });
        });
        let state = host.read_with(cx, |host, _| host.snapshot());
        let popup = placement(&state, &Panel::Tray("tray".into()), 1440., 900.)
            .popup
            .expect("the tray reports its visible rect");
        let ceiling = 900. * BAR_POPUP_MAX_HEIGHT_SHARE;
        assert_eq!(f32::from(popup.size.height), ceiling);
        // A short menu still fits its rows exactly instead of stretching.
        let short = {
            let mut state = state.clone();
            state.tray_menu = vec![menu("菜单一")];
            placement(&state, &Panel::Tray("tray".into()), 1440., 900.)
                .popup
                .expect("visible rect")
        };
        assert_eq!(f32::from(short.size.height), TRAY_MENU_ROW + TRAY_MENU_PAD);
    }
}
