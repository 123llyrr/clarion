// SPDX-License-Identifier: GPL-3.0-or-later
//! Clarion's single visual system. No legacy themes or alternate launcher.
use crate::{
    app::{Action, DockApp, Host, Panel, SystemAction, ViewState},
    backend, battery,
    input::{BackspaceAtStart, DeleteAtEnd, QueryChanged, TextInput},
    preferences::{
        DockPosition, LauncherLayout, LauncherPresentation, MAX_SURFACE_OPACITY,
        MIN_SURFACE_OPACITY,
    },
    services,
};
use clarion_launcher::catalog::AppCategory;
use clarion_launcher::session::{BackspaceState, Mode, Session};
use gpui::{prelude::*, *};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
};

mod about;
mod app_chooser;
mod dock_folder;
mod macos_controls;
pub(crate) mod macos_dock;
mod macos_launchpad;
mod macos_notifications;
mod macos_preferences;
mod polkit;
mod power;
mod spotlight;
mod system_menu;

/// The red close control shared by the shell's modal cards. It matches the
/// settings app's traffic-light dot instead of the older, smaller 12px mark.
pub(crate) const POPUP_CLOSE_SIZE: f32 = 16.;
pub(crate) use spotlight::SpotlightMenuSnapshot;

actions!(
    shell,
    [
        Dismiss,
        Activate,
        ActivateKeepOpen,
        Previous,
        Next,
        PaletteSearch,
        PaletteApps,
        PaletteCommands,
        PaletteWallpapers,
        PaletteClipboard,
        PaletteFiles,
        PaletteNextMode,
        PalettePreviousMode,
        PaletteReveal,
        PaletteClipboardText,
        PaletteClipboardImage,
        PaletteClipboardFiles,
        PaletteClipboardLayout,
        PaletteFileImage,
        PaletteFileVideo,
        PaletteFileAudio,
        PaletteFileDocument,
        PaletteFileFolder,
        PaletteFileArchive,
        PaletteActions
    ]
);
pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("escape", Dismiss, Some("ClarionPanel")),
        KeyBinding::new("enter", Activate, Some("ClarionPanel")),
        KeyBinding::new("shift-enter", ActivateKeepOpen, Some("ClarionPanel")),
        KeyBinding::new("up", Previous, Some("ClarionPanel")),
        KeyBinding::new("down", Next, Some("ClarionPanel")),
        // Vim and readline walks over the same list.
        KeyBinding::new("ctrl-k", Previous, Some("ClarionPanel")),
        KeyBinding::new("ctrl-p", Previous, Some("ClarionPanel")),
        KeyBinding::new("ctrl-j", Next, Some("ClarionPanel")),
        KeyBinding::new("ctrl-n", Next, Some("ClarionPanel")),
        // Clipboard mode only: the type tags and the layout switch. The
        // handlers ignore them in every other mode. `Alt+I` and `Alt+D` are
        // shared with the file body below.
        KeyBinding::new("alt-t", PaletteClipboardText, Some("ClarionPanel")),
        KeyBinding::new("alt-i", PaletteClipboardImage, Some("ClarionPanel")),
        KeyBinding::new("alt-f", PaletteClipboardFiles, Some("ClarionPanel")),
        KeyBinding::new("alt-d", PaletteClipboardLayout, Some("ClarionPanel")),
        // The mode rail follows the Tab walk: apps, commands, clipboard,
        // files, wallpapers.
        KeyBinding::new("ctrl-0", PaletteSearch, Some("ClarionPanel")),
        KeyBinding::new("ctrl-1", PaletteApps, Some("ClarionPanel")),
        KeyBinding::new("ctrl-2", PaletteCommands, Some("ClarionPanel")),
        KeyBinding::new("ctrl-3", PaletteClipboard, Some("ClarionPanel")),
        KeyBinding::new("ctrl-4", PaletteFiles, Some("ClarionPanel")),
        KeyBinding::new("ctrl-5", PaletteWallpapers, Some("ClarionPanel")),
        // File mode only: the remaining type tags. `Alt+I` and `Alt+D` above
        // also serve the file body; each handler checks its own mode.
        KeyBinding::new("alt-v", PaletteFileVideo, Some("ClarionPanel")),
        KeyBinding::new("alt-m", PaletteFileAudio, Some("ClarionPanel")),
        KeyBinding::new("alt-a", PaletteFileArchive, Some("ClarionPanel")),
        KeyBinding::new("alt-l", PaletteFileFolder, Some("ClarionPanel")),
        KeyBinding::new("tab", PaletteNextMode, Some("ClarionPanel")),
        KeyBinding::new("shift-tab", PalettePreviousMode, Some("ClarionPanel")),
        KeyBinding::new("ctrl-enter", PaletteReveal, Some("ClarionPanel")),
        // The status bar's contextual action card.
        KeyBinding::new("ctrl-b", PaletteActions, Some("ClarionPanel")),
    ]);
}
#[derive(Clone, Debug)]
pub enum Surface {
    Bar,
    Dock,
    Panel,
    /// An application menu opened from a launcher tile. It is its own surface
    /// over the launcher: the compositor can only frost a window against what
    /// lies *behind* it, so a card painted into the launcher's window would
    /// show the tiles underneath without any blur.
    LauncherMenu,
    /// The `Ctrl+B` action card, also on its own surface for the same reason:
    /// inside the sheet it would only tint the rows beneath it.
    SpotlightMenu,
    /// The modal polkit authentication dialog. It is independent of `Panel`
    /// so a pending permission prompt never discards the user's open panel.
    Auth,
    Toast(u32),
    DockEdge,
}
/// The palette header's leading mark and the cross-fade between two of them.
/// The outgoing mark shrinks and fades under the incoming one, so a slash route
/// answers the very first keystroke and a row walk in the `/` list follows the
/// keyboard instead of popping.
struct PaletteGlyph {
    from: PathBuf,
    to: PathBuf,
    progress: crate::dock_motion::Motion,
}
/// How far the tray has unfolded, so the extra icons and the arrow travel
/// together instead of jumping.
struct TrayFold {
    motion: crate::dock_motion::Motion,
    target: f32,
}
/// A notification card being dragged towards dismissal: the pointer origin
/// and the live offset, so the card follows the finger until the release.
struct NotificationDrag {
    id: u32,
    start: Point<Pixels>,
    dx: f32,
    dy: f32,
}
/// The battery popup's switch feedback. The view watches the pending profile
/// across renders: a spinner runs while the worker confirms, then the chosen
/// button gets a short success burst (or a red failure ring).
#[derive(Default)]
struct PowerSwitchAnim {
    seen_pending: Option<crate::power::PowerProfile>,
    spinner_start: Option<std::time::Instant>,
    /// The settled target, when its burst began, and whether it succeeded.
    burst: Option<(crate::power::PowerProfile, std::time::Instant, bool)>,
}
pub struct ShellView {
    pub host: Entity<Host>,
    pub state: Arc<ViewState>,
    kind: Surface,
    dock_motion: macos_dock::DockViewMotion,
    drawer: macos_dock::DockDrawerMotion,
    output: String,
    input: Entity<TextInput>,
    query: String,
    /// The palette's session: mode, tool, layout/order overrides and the
    /// parent stack `Backspace` unwinds. Other panels keep the resting state.
    palette: Session,
    /// The last rejected slash command, shown beneath the palette field.
    palette_error: Option<String>,
    /// The category tag the palette grid is filtered by, or `None` when every
    /// categorized section shows.
    palette_category: Option<AppCategory>,
    /// The clipboard body's content-type tag, or `None` for every entry.
    palette_clipboard_filter: Option<spotlight::ClipboardFilter>,
    /// The file-type tag under the search field, or `None` for every type.
    palette_file_filter: Option<spotlight::FileFilter>,
    /// Set once the keyboard walks the slash completion list, so Enter on a
    /// bare `/` runs the highlighted row instead of explaining the syntax.
    palette_slash_picked: bool,
    /// The status bar's `Ctrl+B` action card is up. The card lives in the
    /// sheet itself, so it can reuse the frosted surface instead of opening a
    /// second window; its rows are derived from the live selection.
    spotlight_menu_open: bool,
    /// The row the action card's keyboard walk points at.
    spotlight_menu_selection: usize,
    filter: u8,
    selection: usize,
    scroll: ScrollHandle,
    /// The clipboard details layout's own list scroll: that list is nested in
    /// a fixed viewport, so it cannot share the sheet's handle.
    clipboard_scroll: ScrollHandle,
    /// The folder grid's own scroll, so only the rows near the viewport are
    /// built and the popup can hold hundreds of pictures without a huge tree.
    folder_scroll: ScrollHandle,
    /// The folder `folder_scroll` belongs to; a new folder starts at the top.
    folder_grid_root: Option<PathBuf>,
    folder_fan_offset: usize,
    folder_fan_root: Option<PathBuf>,
    folder_fan_started: Option<std::time::Instant>,
    /// Set when the fan retracts; `None` while it is open or opening.
    folder_fan_closing: Option<std::time::Instant>,
    /// Keeps the fan collapsed until the window is actually removed.
    folder_fan_closed: bool,
    /// Whether the last `panel()` render used the fan layout.
    folder_fan_active: bool,
    /// The appear/disappear ride for a bar popup: `None` snaps, `Some` tracks
    /// the fade between 0 (closed) and 1 (open) at the shared response. The
    /// fullscreen launcher rides the same motion.
    popup_motion: Option<crate::dock_motion::Motion>,
    /// The launcher page slide in flight: the page that is leaving and the
    /// spring that carries the incoming page past it.
    launchpad_slide: Option<LaunchpadSlide>,
    /// The palette header glyph's cross-fade: the mark on screen, the one it is
    /// trading places with, and the spring between them. A slash route leads
    /// with the command under the keyboard, so either side is an arbitrary
    /// icon rather than one fixed pair.
    palette_glyph: Option<PaletteGlyph>,
    tray_fold: Option<TrayFold>,
    /// The clock `popup_motion` samples against, captured at view creation so
    /// tests can settle the ride by snapping instead of racing real time.
    popup_epoch: std::time::Instant,
    /// When the Dock folder popup started shrinking back into its tile. The
    /// Host keeps the surface alive for the exit ride, so the zoom-out needs
    /// its own clock.
    folder_zoom_out: Option<std::time::Instant>,
    /// Where the popup's closing fade began on `popup_epoch`, and the opacity
    /// it started from. The exit is its own fixed-duration ease-out: the
    /// entrance spring would still hold a few percent of opacity when the
    /// release timer fires, which cut the card off mid-fade.
    popup_exit_at: Option<std::time::Duration>,
    popup_exit_from: f32,
    /// A native (compositor) file drag is in flight from this panel. The
    /// fullscreen popup must stop catching the pointer so the drag can target
    /// the application underneath it.
    native_drag: bool,
    /// Visible footprint of the Dock folder fan, in surface coordinates. A
    /// native drag shrinks the input region to this rect so the fan still
    /// catches a file dropped back onto it, while the rest of the output
    /// targets whatever lies below.
    folder_fan_region: Option<Bounds<Pixels>>,
    /// The popup outline the last panel render actually painted. The frost is
    /// a binary compositor region, so it cannot fade with the content: it has
    /// to follow the animated box and disappear as soon as the popup starts
    /// leaving, or the blurred rectangle sits there alone.
    panel_frost: Option<Bounds<Pixels>>,
    /// The corner radius that goes with `panel_frost`. It follows the painted
    /// card when a panel animates its own outline.
    panel_frost_radius: Option<f32>,
    /// Keeps the folder surface mapped but empty while a file drag is in
    /// flight. The layer still owns the pointer grab, which is what lets the
    /// drag preview follow the cursor across the whole output.
    folder_drag_layer: bool,
    /// Whether this Dock window itself received the current drag events.
    pub(crate) dock_drag_seen: bool,
    /// The notification card currently following the pointer in a dismiss
    /// drag, if any.
    notification_drag: Option<NotificationDrag>,
    /// The instant a hover-opened Dock popup first saw the pointer leave both
    /// its tile and its body. A short grace bridges the gap to the popup.
    dock_hover_leave: Option<std::time::Instant>,
    /// Low-cadence poll for the hover popup. Pointer move/enter events usually
    /// drive the check, but a compositor that drops a leave must not strand
    /// the menu on screen.
    dock_hover_pulse: std::time::Instant,
    /// Per-application expansion progress for folded notification stacks.
    notification_stacks: RefCell<HashMap<String, crate::dock_motion::Elastic>>,
    /// Applications whose stacks the user unfolded in this surface.
    notification_expanded: RefCell<HashSet<String>>,
    /// Measured natural heights of notification cards, keyed by notification
    /// id. Cards size to their content, so the folded stack reads the real
    /// layout height instead of a table of section sizes.
    notification_heights: std::rc::Rc<RefCell<HashMap<u32, f32>>>,
    /// How far each arriving group has grown into the column, keyed by its
    /// newest notification.
    notification_arrivals: std::rc::Rc<RefCell<HashMap<u32, crate::dock_motion::Elastic>>>,
    /// Set when a drag dismissed a card, so the release is not also a click
    /// that toggles its stack.
    notification_drag_dismissed: std::cell::Cell<bool>,
    /// The month the notification calendar displays; `None` follows today.
    calendar_month: std::cell::Cell<Option<(i32, u32)>>,
    /// The day the calendar highlights, or `None` after browsing away.
    calendar_day: std::cell::Cell<Option<chrono::NaiveDate>>,
    /// Bounds of the notification center's independent cards, collected during
    /// prepaint so the final canvas can set one frosted region per card instead
    /// of a background behind the whole column.
    notification_glass:
        std::rc::Rc<std::cell::RefCell<Vec<macos_notifications::NotificationGlass>>>,
    focus: FocusHandle,
    activated: bool,
    /// The compositor backdrop this surface last asked for, so a repaint does
    /// not re-commit the bar's background effect.
    bar_appearance: Option<WindowBackgroundAppearance>,
    image_cache: std::collections::HashMap<String, Arc<Image>>,
    tray_image_hashes: std::collections::HashMap<String, [u8; 32]>,
    /// The open/close fade of one submenu card, keyed by its menu item id.
    /// The card itself renders at the sampled opacity; the host releases the
    /// collapsed id once its fade has run out.
    submenu_motion:
        std::cell::RefCell<HashMap<i32, (std::time::Instant, crate::dock_motion::Elastic)>>,
    /// The painted popup rectangle's height, sprung between the placement
    /// heights the expanding and folding submenus produce.
    popup_height_motion: Option<crate::dock_motion::Elastic>,
    /// The battery popup's power-switch spinner and completion burst.
    power_switch: RefCell<PowerSwitchAnim>,
    /// An application menu opened from a launcher tile. The card is its own
    /// surface over the launcher; the launcher itself stays open underneath.
    launcher_menu: Option<LauncherMenu>,
    cached_snapshot: std::sync::Weak<ViewState>,
    /// Frames painted by this surface. Used by tests that prove unrelated
    /// host updates do not repaint the Dock.
    #[cfg(test)]
    pub(super) render_count: usize,
}
/// A launcher page slide: the page that was on screen, the one replacing it,
/// and the spring between the two. `started` is the clock the spring samples.
struct LaunchpadSlide {
    from: usize,
    to: usize,
    progress: crate::dock_motion::Motion,
    started: std::time::Instant,
}

/// A launcher tile whose context menu is open.
#[derive(Clone, Debug, PartialEq, Eq)]
struct LauncherMenu {
    id: String,
    /// The pointer press, in window coordinates.
    anchor: (i32, i32),
}
#[derive(Clone, Copy)]
struct Palette {
    /// Menus, popups and notification cards share one calm slate surface.
    panel: Hsla,
    /// The Dock tray is a touch deeper so icons stay the brightest element.
    dock: Hsla,
    card: Hsla,
    /// The edge of a nested card. It sits a step above `line` so a group
    /// reads as its own surface against the popup behind it.
    card_line: Hsla,
    /// The visible outer edge of a popup: a 1px rim for small menus and cards,
    /// a step softer than `card_line` but stronger than `line`.
    rim: Hsla,
    fg: Hsla,
    muted: Hsla,
    line: Hsla,
    dock_line: Hsla,
    accent: Hsla,
    /// A barely-there accent wash layered over panel outlines.
    accent_wash: Hsla,
    /// The compositor blur needs a small in-app lift to read as frost rather
    /// than plain transparency, especially over busy wallpaper.
    frost_wash: Hsla,
    scrim: Hsla,
    /// The fullscreen launcher must hide the windows behind it more strongly
    /// than a popup backplate: the compositor masks the blur by this alpha.
    launchpad_scrim: Hsla,
    shadow: Hsla,
    frost: f32,
}
/// The light popup fill reads heavier than the same alpha in dark mode, so the
/// panel keeps a little more wallpaper visible.
const LIGHT_PANEL_ALPHA_SCALE: f32 = 0.82;

impl Palette {
    fn new(host: &ViewState) -> Self {
        let accent: Hsla = rgb(
            u32::from_str_radix(host.prefs.accent.trim_start_matches('#'), 16).unwrap_or(0x0a84ff),
        )
        .into();
        Self::styled(
            host.dark(),
            accent,
            host.prefs.dock_opacity as f32,
            host.prefs.surface_opacity as f32,
            host.prefs.frost_strength as f32,
        )
    }
    /// Build the palette from the resolved appearance values. Only the two
    /// surface colours receive the opacity sliders; foreground colours stay
    /// fully opaque so text never fades with the menu background.
    fn styled(dark: bool, accent: Hsla, dock_alpha: f32, surface_alpha: f32, frost: f32) -> Self {
        let dock_alpha = dock_alpha.clamp(0.3, 1.);
        let surface_alpha = surface_alpha.clamp(0.3, 1.);
        let frost = frost.clamp(0., 1.);
        let tint = |hex: u32, alpha: f32| Hsla::from(rgb(hex)).opacity(alpha);
        if dark {
            // Indigo-leaning neutrals let a coloured wallpaper glow through
            // without turning text grey. The accent wash supplies the only
            // saturated colour, so any chosen accent stays coherent.
            let panel: Hsla = rgb(0x222431).into();
            let dock: Hsla = rgb(0x191b26).into();
            let accent_wash = accent.opacity(0.035 + 0.045 * frost);
            let frost_wash = tint(0xffffff, 0.012 + 0.04 * frost);
            Self {
                panel: panel
                    .opacity(surface_alpha)
                    .blend(accent_wash)
                    .blend(frost_wash),
                dock: dock
                    .opacity(dock_alpha)
                    .blend(accent_wash.opacity(0.6))
                    .blend(frost_wash),
                // A light glass a touch below the row-hover tint: slightly
                // dimmer than hover, without the washed-out white of the
                // earlier overlay.
                card: tint(0xc9d3ee, 0.10 + 0.03 * frost),
                card_line: tint(0xdfe9ff, 0.20 + 0.10 * frost),
                rim: tint(0xe8f0ff, 0.17 + 0.10 * frost),
                fg: rgb(0xf4f5fa).into(),
                muted: rgb(0xb0b4c4).into(),
                line: tint(0xd9e3ff, 0.12 + 0.08 * frost),
                dock_line: tint(0xe7edff, 0.16 + 0.10 * frost),
                accent,
                accent_wash,
                frost_wash,
                scrim: tint(0x10121b, 0.16 + 0.16 * frost),
                launchpad_scrim: tint(0x0d1018, 0.66 + 0.14 * frost),
                shadow: tint(0x000000, 0.18 + 0.14 * frost),
                frost,
            }
        } else {
            let panel: Hsla = rgb(0xf8f8fd).into();
            let dock: Hsla = rgb(0xf3f4fa).into();
            let accent_wash = accent.opacity(0.025 + 0.035 * frost);
            let frost_wash = tint(0xffffff, 0.03 + 0.06 * frost);
            Self {
                panel: panel
                    // The light panel keeps the wallpaper more visible; the
                    // nested cards are the denser layer above it.
                    .opacity(surface_alpha * LIGHT_PANEL_ALPHA_SCALE)
                    .blend(accent_wash)
                    .blend(frost_wash),
                dock: dock
                    .opacity(dock_alpha)
                    .blend(accent_wash.opacity(0.5))
                    .blend(frost_wash),
                // The panel stays the light glass layer; nested cards are a
                // denser overlay so their labels keep contrast over the
                // wallpaper, like the reference control center.
                card: tint(0xffffff, 0.34 + 0.06 * frost),
                card_line: tint(0x1d3557, 0.17 + 0.09 * frost),
                rim: tint(0x1d3557, 0.15 + 0.08 * frost),
                fg: rgb(0x23242a).into(),
                muted: rgb(0x6d707b).into(),
                line: tint(0x355578, 0.10 + 0.08 * frost),
                dock_line: tint(0xffffff, 0.22 + 0.10 * frost),
                accent,
                accent_wash,
                frost_wash,
                scrim: tint(0x111523, 0.14 + 0.14 * frost),
                launchpad_scrim: tint(0x101522, 0.58 + 0.14 * frost),
                shadow: tint(0x1c2740, 0.12 + 0.12 * frost),
                frost,
            }
        }
    }
    /// Zero frost turns the compositor effect off rather than asking it for a
    /// zero-opacity blur that some compositors still apply to the whole output.
    fn frosted(&self) -> bool {
        self.frost > 0.01
    }
}

/// Icon tint for a battery state. Only the charge bar changes colour; the
/// outline keeps the foreground so the mark reads on both themes.
fn battery_color(tone: battery::BatteryTone, p: Palette) -> Hsla {
    match tone {
        battery::BatteryTone::Normal => p.fg,
        battery::BatteryTone::Charging => rgb(0x30d158).into(),
        battery::BatteryTone::Low => rgb(0xff9f0a).into(),
        battery::BatteryTone::Critical => rgb(0xff453a).into(),
        battery::BatteryTone::Muted => p.muted,
    }
}

/// A two-tone battery mark. Symbolic theme icons are single-colour by
/// design, so tinting one would paint the outline and the charge the same
/// green; drawing the shell lets the outline stay in the foreground colour
/// while the bar inside carries the charge and the state colour.
fn battery_mark(percent: f64, fill: Hsla, outline: Hsla, size: f32) -> AnyElement {
    let percent = percent.clamp(0., 1.) as f32;
    let height = (size * 0.54).max(8.);
    let border = (size * 0.07).clamp(1., 1.6);
    let inset = (border * 0.5).max(0.5);
    let inner_width = (size - 2. * (border + inset)).max(0.);
    let inner_height = (height - 2. * (border + inset)).max(1.);
    let radius = (height * 0.28).max(2.);
    let tip_width = (size * 0.09).clamp(1.5, 3.);
    let tip_height = (height * 0.34).max(3.);
    div()
        .h(px(height))
        .flex()
        .items_center()
        .gap(px(1.))
        .child(
            div()
                .w(px(size))
                .h(px(height))
                .rounded(px(radius))
                .border(px(border))
                .border_color(outline)
                .p(px(inset))
                .flex()
                .items_center()
                .child(
                    div()
                        .h_full()
                        .w(px(inner_width * percent))
                        .rounded(px((inner_height * 0.35).max(1.)))
                        .bg(fill),
                ),
        )
        .child(
            div()
                .w(px(tip_width))
                .h(px(tip_height))
                .rounded(px(tip_width / 2.))
                .bg(outline),
        )
        .into_any_element()
}

#[derive(Default)]
struct SliderGesture {
    dragging: bool,
    preview: Option<(f64, std::time::Instant)>,
    last_sent: Option<std::time::Instant>,
    last_sent_value: Option<f64>,
}

fn slider_value(bounds: Bounds<Pixels>, x: Pixels) -> f64 {
    let width = f32::from((bounds.size.width - px(16.)).max(px(1.)));
    f64::from((f32::from(x - bounds.left() - px(8.)) / width).clamp(0., 1.))
}

/// Visual size of the tray menu's submenu chevron. The row keeps its 26pt
/// rhythm; the glyph is allowed to use the row's padding rather than shrink.
pub(crate) const SUBMENU_CHEVRON_SIZE: f32 = 22.;

fn update_slider(
    gesture: &Entity<SliderGesture>,
    bounds: Bounds<Pixels>,
    x: Pixels,
    force: bool,
    window: &mut Window,
    cx: &mut App,
) -> Option<f64> {
    let value = slider_value(bounds, x);
    let send = gesture.update(cx, |state, cx| {
        let now = std::time::Instant::now();
        state.preview = Some((value, now));
        let send = state.last_sent_value != Some(value)
            && (force
                || state
                    .last_sent
                    .is_none_or(|sent| sent.elapsed() >= std::time::Duration::from_millis(80)));
        if send {
            state.last_sent = Some(now);
            state.last_sent_value = Some(value);
        }
        cx.notify();
        send
    });
    window.refresh();
    send.then_some(value)
}

/// The bar's scrim: a wallpaper-tinted glass that stays see-through. The
/// compositor frost has a rectangular edge, so the tint still has to read as a
/// surface, but the wallpaper underneath must remain recognisable.
fn bar_tint(dark: bool, band: Option<crate::wallpapers::BarBand>, frost: f32) -> Hsla {
    let frost = frost.clamp(0., 1.);
    let base: Hsla = if dark {
        rgb(0x171922).into()
    } else {
        rgb(0xffffff).into()
    };
    let tint = match band {
        // The wallpaper colours the panel instead of a fixed neutral, so the
        // frosted edge never meets a contrasting band of the desktop.
        Some(band) => {
            let sample: Hsla = rgb(u32::from_be_bytes([
                0,
                band.rgb[0],
                band.rgb[1],
                band.rgb[2],
            ]))
            .into();
            base.blend(sample.opacity(if dark { 0.32 } else { 0.28 }))
        }
        None => base,
    };
    // Only a whisper of tint: the compositor frost already separates the bar
    // from the desktop, and the hairline declares its edge. The frost slider
    // adds the last bit of body without turning the bar into a panel.
    tint.opacity(if dark {
        0.22 + 0.08 * frost
    } else {
        0.18 + 0.08 * frost
    })
}

/// The bar's text colour. Whatever sits behind the glyphs decides: the tint
/// over the wallpaper band when the background is on, the bare band when it is
/// off. At this transparency a fixed theme choice would vanish on some
/// wallpapers, so the bar follows the backdrop instead.
fn bar_foreground(
    dark: bool,
    background: bool,
    band: Option<crate::wallpapers::BarBand>,
    frost: f32,
) -> Hsla {
    let luminance = match (band, background) {
        (Some(band), true) => {
            let tint: Rgba = bar_tint(dark, Some(band), frost).into();
            let blend = |channel: f32, wall: u8| {
                ((channel * tint.a + f32::from(wall) / 255. * (1. - tint.a)) * 255.).round() as u8
            };
            crate::wallpapers::relative_luminance([
                blend(tint.r, band.rgb[0]),
                blend(tint.g, band.rgb[1]),
                blend(tint.b, band.rgb[2]),
            ])
        }
        (Some(band), false) => band.luminance,
        // Without a sampled wallpaper the tint itself decides: a dark theme
        // keeps light glyphs, a light theme keeps dark ones.
        (None, _) => {
            if dark {
                0.
            } else {
                1.
            }
        }
    };
    if luminance < 0.45 {
        rgb(0xf4f5fa).into()
    } else {
        rgb(0x23242a).into()
    }
}

/// The hairline that declares the scrim's lower edge. It borrows the bar's own
/// tint rather than a contrasting white or black, so the line reads as the
/// bottom of the same surface. A little extra alpha keeps the seam visible
/// against the translucent fill above it.
fn bar_hairline(tint: Hsla) -> Hsla {
    Hsla {
        a: (tint.a + 0.12).min(0.6),
        ..tint
    }
}

/// The bar's window backdrop. The clear mode paints no scrim, so asking the
/// compositor for frost would freeze a rectangle of wallpaper behind the bar.
fn bar_appearance(background: bool) -> WindowBackgroundAppearance {
    if background {
        WindowBackgroundAppearance::Blurred
    } else {
        WindowBackgroundAppearance::Transparent
    }
}

impl ShellView {
    /// The output this surface belongs to. Tests read it to prove which
    /// monitor a dispatched click opened its popup on.
    #[cfg(test)]
    pub(crate) fn output(&self) -> &str {
        &self.output
    }
    pub fn new(
        host: Entity<Host>,
        kind: Surface,
        output: String,
        state: Arc<ViewState>,
        cx: &mut Context<Self>,
    ) -> Self {
        let launchpad = state.panel == Some(Panel::Apps);
        let palette = state.panel == Some(Panel::Spotlight);
        let open_with = matches!(state.panel, Some(Panel::OpenWith { .. }));
        let input = cx.new(|cx| {
            if palette {
                // The palette's search line doubles as its title: boxless,
                // large, and inked by the real theme — forcing light text on
                // the pale light-theme card used to hide it.
                TextInput::new(cx)
                    .with_placeholder("搜索应用，或输入 / 执行命令")
                    .with_bare(state.dark())
            } else {
                let dark_input = launchpad || open_with || state.dark();
                let mut input = TextInput::new(cx).with_placeholder(if launchpad {
                    "搜索应用"
                } else if open_with {
                    "搜索任意应用"
                } else {
                    "搜索最近内容"
                });
                input = if launchpad || open_with {
                    input.with_capsule(dark_input)
                } else {
                    input.with_compact(dark_input)
                };
                input
            }
        });
        cx.subscribe(&input, |this, _, QueryChanged(query), cx| {
            this.query = query.clone();
            // A page slide describes the old result set; a new query starts
            // its pages from a clean slate.
            this.launchpad_slide = None;
            // A different draft means different rows under the card.
            this.spotlight_menu_open = false;
            this.spotlight_menu_selection = 0;
            // Every edit starts the slash completion over: Enter only runs the
            // highlighted row once the keyboard has actually moved in it.
            this.palette_slash_picked = false;
            // Keep the session's draft in step with the field so mode switches
            // and `Backspace` unwinding see the same text the user sees.
            let literal = this.palette.literal;
            this.palette = this.palette.clone().input(query.as_str(), literal, "");
            this.selection = 0;
            this.palette_error = None;
            this.scroll.set_offset(point(px(0.), px(0.)));
            this.palette_sync_sources(cx);
            cx.notify();
        })
        .detach();
        cx.subscribe(&input, |this, _, _: &BackspaceAtStart, cx| {
            if this.state.panel != Some(Panel::Spotlight) {
                return;
            }
            let inside = this.palette.can_backspace(BackspaceState {
                focused: true,
                ..Default::default()
            });
            if inside {
                let host = this.state.clone();
                this.palette_pop(&host, cx);
            }
        })
        .detach();
        cx.subscribe(&input, |this, _, _: &DeleteAtEnd, cx| {
            if this.state.panel != Some(Panel::Spotlight) {
                return;
            }
            let host = this.state.clone();
            this.palette_delete_selected(&host, cx);
        })
        .detach();
        let dock_motion = macos_dock::DockViewMotion::new(state.dock_revealed);
        let drawer = macos_dock::DockDrawerMotion::new();
        Self {
            host,
            state,
            dock_motion,
            drawer,
            kind,
            output,
            input,
            query: String::new(),
            palette: Session::new(Mode::Search, 0),
            palette_error: None,
            palette_category: None,
            palette_clipboard_filter: None,
            palette_file_filter: None,
            palette_slash_picked: false,
            spotlight_menu_open: false,
            spotlight_menu_selection: 0,
            filter: 0,
            selection: 0,
            scroll: ScrollHandle::new(),
            clipboard_scroll: ScrollHandle::new(),
            folder_scroll: ScrollHandle::new(),
            folder_grid_root: None,
            folder_fan_offset: 0,
            folder_fan_root: None,
            folder_fan_started: None,
            folder_fan_closing: None,
            folder_fan_closed: false,
            folder_fan_active: false,
            popup_motion: None,
            launchpad_slide: None,
            palette_glyph: None,
            tray_fold: None,
            popup_epoch: std::time::Instant::now(),
            folder_zoom_out: None,
            popup_exit_at: None,
            popup_exit_from: 1.,
            native_drag: false,
            folder_fan_region: None,
            panel_frost: None,
            panel_frost_radius: None,
            power_switch: RefCell::new(PowerSwitchAnim::default()),
            folder_drag_layer: false,
            dock_drag_seen: false,
            notification_drag: None,
            dock_hover_leave: None,
            dock_hover_pulse: std::time::Instant::now(),
            notification_stacks: Default::default(),
            notification_expanded: Default::default(),
            notification_heights: Default::default(),
            notification_arrivals: Default::default(),
            notification_drag_dismissed: Default::default(),
            calendar_month: Default::default(),
            calendar_day: Default::default(),
            notification_glass: Default::default(),
            focus: cx.focus_handle(),
            activated: false,
            bar_appearance: None,
            image_cache: Default::default(),
            tray_image_hashes: Default::default(),
            submenu_motion: Default::default(),
            popup_height_motion: None,
            launcher_menu: None,
            cached_snapshot: Default::default(),
            #[cfg(test)]
            render_count: 0,
        }
    }
    /// A launcher menu surface: one application's context menu as its own
    /// window over the launcher it was opened from.
    pub(crate) fn new_launcher_menu(
        host: Entity<Host>,
        output: String,
        state: Arc<ViewState>,
        id: String,
        anchor: (i32, i32),
        cx: &mut Context<Self>,
    ) -> Self {
        let mut view = Self::new(host, Surface::LauncherMenu, output, state, cx);
        view.launcher_menu = Some(LauncherMenu { id, anchor });
        view
    }
    /// The `Ctrl+B` card as its own surface over the sheet. The sheet's live
    /// selection, draft and mode come along in the snapshot, so the card shows
    /// exactly the commands the keyboard would have run.
    pub(crate) fn new_spotlight_menu(
        host: Entity<Host>,
        state: Arc<ViewState>,
        menu: spotlight::SpotlightMenuSnapshot,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut view = Self::new(host, Surface::SpotlightMenu, menu.output, state, cx);
        view.query = menu.query;
        view.palette = menu.palette;
        view.selection = menu.selection;
        view.palette_category = menu.category;
        view.palette_clipboard_filter = menu.clipboard_filter;
        view.palette_file_filter = menu.file_filter;
        view.spotlight_menu_open = true;
        view.spotlight_menu_selection = 0;
        view
    }
    /// The polkit dialog's own surface. Its field is a secure capsule, so the
    /// password is never shaped as itself and copy/cut are disabled.
    pub(crate) fn new_auth(
        host: Entity<Host>,
        output: String,
        state: Arc<ViewState>,
        cx: &mut Context<Self>,
    ) -> Self {
        let dark = state.dark();
        let input = cx.new(|cx| {
            TextInput::new(cx)
                .with_capsule(dark)
                .with_secure()
                .with_font_size(17.)
                .with_placeholder("密码")
        });
        let mut view = Self::new(host, Surface::Auth, output, state, cx);
        view.input = input;
        view
    }
    /// Host-side entry for a row clicked on the card's own surface: run it on
    /// the sheet, whose palette owns the live selection and results.
    pub(crate) fn run_spotlight_action(
        &mut self,
        index: usize,
        host: &ViewState,
        cx: &mut Context<Self>,
    ) {
        self.spotlight_run_action(index, host, cx);
    }
    /// Host-side entry for a step that arrived while the sheet, not the card,
    /// held the keyboard.
    pub(crate) fn step_spotlight_action(
        &mut self,
        forward: bool,
        host: &ViewState,
        cx: &mut Context<Self>,
    ) {
        self.spotlight_step_actions(host, forward, cx);
    }
    /// The card row the keyboard currently highlights.
    pub(crate) fn spotlight_menu_selection(&self) -> usize {
        self.spotlight_menu_selection
    }
    /// The visible card of the open launcher menu, if this surface shows one.
    fn launcher_menu_card(
        &self,
        host: &ViewState,
        width: f32,
        height: f32,
    ) -> Option<Bounds<Pixels>> {
        if !matches!(self.kind, Surface::LauncherMenu) {
            return None;
        }
        let menu = self.launcher_menu.as_ref()?;
        Some(crate::app::panels::launcher_menu_rect(
            host,
            &menu.id,
            menu.anchor,
            width,
            height,
        ))
    }
    /// The menu surface: a card over a full-window catcher. A click outside the
    /// card dismisses the menu and hands the keyboard back to the launcher
    /// underneath, which never leaves the screen.
    fn launcher_menu_surface(
        &self,
        host: &ViewState,
        p: Palette,
        width: f32,
        height: f32,
        cx: &Context<Self>,
    ) -> AnyElement {
        let Some(menu) = self.launcher_menu.as_ref() else {
            return div().size_full().into_any_element();
        };
        let card =
            crate::app::panels::launcher_menu_rect(host, &menu.id, menu.anchor, width, height);
        let view = cx.entity().downgrade();
        let dismiss = {
            let view = view.clone();
            move |_: &MouseDownEvent, _: &mut Window, cx: &mut App| {
                cx.stop_propagation();
                let _ = view.update(cx, |view, cx| view.invoke(Action::CloseMenu, cx));
            }
        };
        let backdrop = div()
            .id("launcher-menu-backdrop")
            .absolute()
            .left(px(0.))
            .top(px(0.))
            .w(px(width))
            .h(px(height))
            // A barely-there wash so the card reads as modal without dimming
            // the launcher it belongs to.
            .bg(rgba(0x00000001))
            .on_mouse_down(MouseButton::Left, dismiss.clone())
            .on_mouse_down(MouseButton::Right, dismiss);
        let card = div()
            .id("launcher-app-menu")
            .absolute()
            .left(card.origin.x)
            .top(card.origin.y)
            .w(card.size.width)
            .h(card.size.height)
            .rounded(px(12.))
            .bg(p.panel)
            .border_1()
            .border_color(p.line)
            // The same lift the launcher sheet gets: the card floats over the
            // launcher instead of sitting in its plane.
            .text_color(p.fg)
            .text_size(px(13.))
            .p(px(10.))
            .flex()
            .flex_col()
            .overflow_hidden()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .child(self.dock_menu(
                host,
                &menu.id,
                p,
                crate::app::panels::DOCK_MENU_WIDTH,
                false,
            ));
        div()
            .id("launcher-menu-layer")
            .size_full()
            .child(backdrop)
            .child(card)
            .into_any_element()
    }
    /// The action card's rectangle on its fullscreen surface: tucked into the
    /// sheet's bottom-right corner, aligned with the `快捷操作` trigger.
    fn spotlight_menu_rect(
        &self,
        host: &ViewState,
        width: f32,
        height: f32,
    ) -> Option<Bounds<Pixels>> {
        if !matches!(self.kind, Surface::SpotlightMenu) {
            return None;
        }
        let placement = crate::app::panels::placement(host, &Panel::Spotlight, width, height);
        let popup = placement.popup?;
        let w = spotlight::ACTION_MENU_W;
        let h = self.spotlight_action_card_height(host);
        // The sheet's 2px rim plus the strip's 24px content inset put the
        // card's right edge on the trigger's; the bottom clears the 42px
        // strip and its 8px gap.
        let rim = 2.;
        Some(Bounds::new(
            point(
                popup.origin.x + popup.size.width - px(rim + spotlight::ACTION_CARD_INSET) - px(w),
                popup.origin.y + popup.size.height - px(rim + spotlight::ACTION_MENU_GAP) - px(h),
            ),
            size(px(w), px(h)),
        ))
    }
    /// The `Ctrl+B` surface: a transparent catcher over the output and the
    /// frosted card itself. The card is a window because the compositor blurs
    /// only what lies behind a surface; painted inside the sheet it would show
    /// the result rows without any blur.
    fn spotlight_menu_surface(
        &self,
        host: &ViewState,
        p: Palette,
        width: f32,
        height: f32,
        cx: &Context<Self>,
    ) -> AnyElement {
        let Some(rect) = self.spotlight_menu_rect(host, width, height) else {
            return div().size_full().into_any_element();
        };
        let view = cx.entity().downgrade();
        let dismiss = {
            let view = view.clone();
            move |_: &MouseDownEvent, _: &mut Window, cx: &mut App| {
                cx.stop_propagation();
                let _ = view.update(cx, |view, cx| view.invoke(Action::CloseSpotlightMenu, cx));
            }
        };
        let backdrop = div()
            .id("spotlight-menu-backdrop")
            .absolute()
            .left(px(0.))
            .top(px(0.))
            .w(px(width))
            .h(px(height))
            .bg(rgba(0x00000001))
            .on_mouse_down(MouseButton::Left, dismiss.clone())
            .on_mouse_down(MouseButton::Right, dismiss);
        let card = div()
            .id("spotlight-menu-card")
            .absolute()
            .left(rect.origin.x)
            .top(rect.origin.y)
            .w(rect.size.width)
            .text_color(p.fg)
            .text_size(px(13.))
            .child(self.spotlight_action_card(host, p, cx));
        div()
            .id("spotlight-menu-layer")
            .size_full()
            .child(backdrop)
            .child(card)
            .into_any_element()
    }
    pub fn observe_activation(&self, window: &mut Window, cx: &mut Context<Self>) {
        cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() {
                this.activated = true;
            } else if this.activated
                && matches!(this.kind, Surface::Panel)
                && this.state.panel != Some(Panel::Preferences)
            {
                let host = this.host.clone();
                let view = cx.entity();
                let panel = this.state.panel.clone();
                cx.defer(move |cx| {
                    // A launcher's own menu surface sits over it and takes the
                    // keyboard; that is not the user leaving the launcher. The
                    // same is true of the polkit dialog, which is modal over
                    // whatever panel was open when a permission request arrived.
                    let menu_up = {
                        let host = host.read(cx);
                        host.menu.is_some()
                            || host.menu_opening
                            || host.spotlight_menu.is_some()
                            || host.spotlight_menu_opening
                            || host.auth.is_some()
                            || host.auth_window.is_some()
                    };
                    if menu_up {
                        return;
                    }
                    if host.read(cx).panel == panel {
                        view.update(cx, |this, cx| {
                            if this.state.panel == panel {
                                this.activated = false;
                                this.dismiss_folder_fan(cx);
                            }
                        });
                    }
                });
            }
        })
        .detach();
    }
    pub fn focus(&self, window: &mut Window, cx: &App) {
        let palette_field = (matches!(
            self.state.panel,
            Some(Panel::Apps | Panel::Spotlight | Panel::Recent)
        ) && !matches!(
            self.kind,
            Surface::LauncherMenu | Surface::SpotlightMenu | Surface::Auth
        )) || matches!(self.state.panel, Some(Panel::OpenWith { .. }));
        if palette_field || matches!(self.kind, Surface::Auth) {
            window.focus(&self.input.focus_handle(cx));
        } else {
            window.focus(&self.focus);
        }
    }
    /// Submit the secure field. The host owns the request cookie, so the view
    /// only hands over the secret and clears the field before the next frame.
    fn auth_submit(&mut self, cx: &mut Context<Self>) {
        let Some(auth) = self.state.auth.as_ref() else {
            return;
        };
        if auth.submitting {
            return;
        }
        let secret = self.input.read(cx).text();
        if secret.is_empty() {
            return;
        }
        self.input
            .update(cx, |input, cx| input.set_text("", false, cx));
        self.invoke(Action::AuthSubmit(secret), cx);
    }
    fn cache_images(&mut self, cx: &mut App) {
        use sha2::{Digest, Sha256};
        let snapshot = Arc::downgrade(&self.state);
        if std::sync::Weak::ptr_eq(&self.cached_snapshot, &snapshot) {
            return;
        }
        self.cached_snapshot = snapshot;
        let mut keep = std::collections::HashSet::new();
        for entry in self.state.history.iter() {
            if let Some(bytes) = &entry.thumbnail_png {
                let key = format!("history:{}", entry.id);
                keep.insert(key.clone());
                self.image_cache.entry(key).or_insert_with(|| {
                    Arc::new(Image::from_bytes(ImageFormat::Png, bytes.clone()))
                });
            }
        }
        for entry in self.state.wallpapers.iter() {
            if let Some(bytes) = &entry.thumbnail {
                let key = format!("wallpaper:{}", entry.path.display());
                keep.insert(key.clone());
                self.image_cache.entry(key).or_insert_with(|| {
                    Arc::new(Image::from_bytes(ImageFormat::Png, bytes.clone()))
                });
            }
        }
        for item in self.state.tray.iter() {
            if let Some(bytes) = &item.icon_png {
                let key = format!("tray:{}", item.id);
                keep.insert(key.clone());
                let hash: [u8; 32] = Sha256::digest(bytes).into();
                if self.tray_image_hashes.get(&key) != Some(&hash) {
                    self.image_cache.insert(
                        key.clone(),
                        Arc::new(Image::from_bytes(ImageFormat::Png, bytes.clone())),
                    );
                    self.tray_image_hashes.insert(key, hash);
                }
            }
        }
        if let Some(bytes) = self
            .state
            .system
            .media
            .as_ref()
            .and_then(|media| media.art_png.as_ref())
        {
            let hash: [u8; 32] = Sha256::digest(bytes).into();
            let key = format!("media-art:{}", icon_key(&hash));
            keep.insert(key.clone());
            self.image_cache
                .entry(key)
                .or_insert_with(|| Arc::new(Image::from_bytes(ImageFormat::Png, bytes.clone())));
        }
        // Menu rows carry their owner's device icons as bytes; key them by
        // content so a renaming tree still hits the same decoded image.
        let mut menu_icons: Vec<Vec<u8>> = Vec::new();
        collect_menu_icons(&self.state.tray_menu, &mut menu_icons);
        for bytes in menu_icons {
            let hash: [u8; 32] = Sha256::digest(&bytes).into();
            let key = format!("menu-icon:{}", icon_key(&hash));
            keep.insert(key.clone());
            self.image_cache
                .entry(key)
                .or_insert_with(|| Arc::new(Image::from_bytes(ImageFormat::Png, bytes)));
        }
        // Entries that left the snapshot must also leave GPUI's decoded-asset
        // store; dropping our `Arc<Image>` alone leaves the decoded pixels
        // cached there for the life of the process.
        let mut evicted = Vec::new();
        self.image_cache.retain(|key, image| {
            let keep_it = keep.contains(key);
            if !keep_it {
                evicted.push(image.clone());
            }
            keep_it
        });
        for image in evicted {
            ImageSource::Image(image).remove_asset(cx);
        }
        self.tray_image_hashes.retain(|key, _| keep.contains(key));
    }
    fn invoke(&self, action: Action, cx: &mut App) {
        let host = self.host.clone();
        cx.defer(move |cx| host.update(cx, |host, cx| host.handle(action, cx)));
    }
    fn button(
        &self,
        id: impl Into<SharedString>,
        text: impl Into<SharedString>,
        action: Action,
        p: Palette,
    ) -> AnyElement {
        let host = self.host.clone();
        let id = id.into();
        let selector = id.to_string();
        div()
            .id(id)
            .debug_selector(move || selector.clone())
            .min_w_0()
            .max_w_full()
            .px(px(8.))
            .py(px(5.))
            .rounded(px(5.))
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .text_color(p.fg)
            .text_size(px(13.))
            .cursor_pointer()
            .hover(move |s| s.bg(p.line))
            .child(text.into())
            .on_click(move |_, _, cx| host.update(cx, |host, cx| host.handle(action.clone(), cx)))
            .into_any_element()
    }
    /// The tray menu row: one compact metronome — 4pt vertical paddings, a
    /// fixed 18pt line under the 15pt type — so every row paints exactly the
    /// height the popup estimate grants it.
    fn row_button(
        &self,
        id: impl Into<SharedString>,
        text: String,
        action: Action,
        p: Palette,
        leading: Option<AnyElement>,
        trailing: Option<AnyElement>,
    ) -> AnyElement {
        let host = self.host.clone();
        let id = id.into();
        let selector = id.to_string();
        let row = div()
            .id(id.clone())
            .debug_selector(move || selector.clone())
            .min_w_0()
            .max_w_full()
            .flex()
            .items_center()
            .gap(px(5.))
            .px(px(8.))
            .py(px(4.))
            .rounded(px(7.))
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .text_color(p.fg)
            .text_size(px(15.))
            .line_height(px(18.))
            .cursor_pointer()
            .hover(move |s| s.bg(p.line));
        let row = if let Some(leading) = leading {
            row.child(leading).child(text)
        } else {
            row.child(text)
        };
        let row = if let Some(trailing) = trailing {
            row.child(div().flex_1()).child(trailing)
        } else {
            row
        };
        row.on_click(move |_, _, cx| host.update(cx, |host, cx| host.handle(action.clone(), cx)))
            .into_any_element()
    }
    /// The ring and dot of a checkable row. The state owns the colour: an
    /// active row shows the accent, an inactive one a quiet grey, so the
    /// toggled column reads the same on enabled and disabled rows.
    fn check_circle(&self, on: bool, p: Palette) -> AnyElement {
        let color = if on { p.accent } else { p.muted };
        let path = crate::icons::asset_svg(if on {
            "menu-check.svg"
        } else {
            "menu-ring.svg"
        });
        if path.is_file() {
            return svg()
                .path(path.to_string_lossy().into_owned())
                .size(px(16.))
                .text_color(color)
                .into_any_element();
        }
        // The assets did not ship: keep a plain ring so the column still aligns.
        let mut ring = div()
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .w(px(14.))
            .h(px(14.))
            .rounded(px(7.))
            .border_2()
            .border_color(color);
        if on {
            ring = ring.child(div().size(px(6.)).rounded(px(3.)).bg(color));
        }
        ring.into_any_element()
    }
    fn icon(&self, path: Option<PathBuf>, size: f32, p: Palette) -> AnyElement {
        if let Some(path) = path {
            img(path)
                .size(px(size))
                .object_fit(ObjectFit::Contain)
                .into_any_element()
        } else {
            div()
                .size(px(size))
                .rounded(px(12.))
                .bg(p.card)
                .flex()
                .items_center()
                .justify_center()
                .text_color(p.accent)
                .child("◇")
                .into_any_element()
        }
    }

    /// Dock icons are rasterised for the current physical slot before GPUI
    /// samples them. The generic `img(path)` path leaves a 64px SVG or 128px
    /// PNG to the atlas sampler, which has no mipmaps and visibly softens or
    /// aliases the rounded corners during magnification.
    fn dock_icon(
        &self,
        path: Option<PathBuf>,
        size: f32,
        scale: f32,
        p: Palette,
    ) -> AnyElement {
        let Some(path) = path else {
            return self.icon(None, size, p);
        };
        let physical = (size * scale).round().max(1.) as u32;
        match crate::icons::dock_image(&path, physical) {
            Some(image) => img(image)
                .size(px(size))
                .object_fit(ObjectFit::Contain)
                .into_any_element(),
            None => self.icon(Some(path), size, p),
        }
    }
    fn symbol(&self, name: &str, size: f32, p: Palette) -> AnyElement {
        self.symbol_rotated(name, size, 0., p)
    }
    fn symbol_rotated(&self, name: &str, size: f32, angle: f32, p: Palette) -> AnyElement {
        // UI glyphs prefer the desktop theme's symbolic icon so the shell's
        // controls match the installed icon set; the bundled file remains the
        // fallback for themes that do not carry the name.
        let path = crate::icons::symbolic(name)
            .and_then(crate::icons::resolve)
            .unwrap_or_else(|| crate::icons::asset_svg(name));
        self.glyph_rotated(&path, size, angle, p)
    }
    /// Resolve a glyph by its desktop-theme symbolic name. Themes that lack the
    /// name fall back to the bundled asset's own alias, then to the bundled
    /// file, so a missing mark degrades instead of blanking out.
    fn themed_glyph_path(&self, symbol: &str, fallback_asset: &str) -> PathBuf {
        crate::icons::resolve(symbol)
            .or_else(|| crate::icons::symbolic(fallback_asset).and_then(crate::icons::resolve))
            .unwrap_or_else(|| crate::icons::asset_svg(fallback_asset))
    }
    fn glyph(&self, path: &Path, size: f32, p: Palette) -> AnyElement {
        self.glyph_rotated(path, size, 0., p)
    }
    /// Paint a glyph turned about its own center. The hitbox and layout stay
    /// axis aligned; only the artwork follows the fan tangent, the same way the
    /// file cards do.
    fn glyph_rotated(&self, path: &Path, size: f32, angle: f32, p: Palette) -> AnyElement {
        if path.is_file() {
            svg()
                .path(path.to_string_lossy().into_owned())
                .size(px(size))
                .text_color(p.fg)
                .with_transformation(Transformation::rotate(radians(angle)))
                .into_any_element()
        } else {
            // A missing icon must still sit in the middle of its slot: a bare
            // text child lands on the baseline and sinks below the artwork.
            div()
                .size(px(size))
                .flex()
                .items_center()
                .justify_center()
                .child("◇")
                .into_any_element()
        }
    }
    /// The current theme's battery artwork. `img` keeps the SVG's own colours
    /// (green charge, amber/red low levels) instead of the monochrome tint the
    /// `svg` element would apply; the active theme already carries the light
    /// or dark outline chosen by `icons::set_dark`.
    fn battery_icon(
        &self,
        name: &str,
        percent: f64,
        tone: battery::BatteryTone,
        size: f32,
        p: Palette,
    ) -> AnyElement {
        let path = {
            let mut path = crate::icons::resolve(name);
            if path.is_none() && name.ends_with("-100-charging-symbolic") {
                // Sets that stop the charging family at 90 still have the
                // charged mark at 100; a full battery must look full.
                path = crate::icons::resolve("battery-level-100-charged-symbolic");
            }
            path.or_else(|| crate::icons::resolve("battery-symbolic"))
        };
        match path {
            Some(path) => img(path)
                .size(px(size))
                .object_fit(ObjectFit::Contain)
                .into_any_element(),
            // A theme with no battery artwork at all still gets a readable
            // two-tone mark instead of a hole in the status row.
            None => battery_mark(percent, battery_color(tone, p), p.fg, size),
        }
    }
    /// A monochrome version of the theme's battery mark. `battery_icon` keeps
    /// the artwork's own light/dark colours, which vanish when the mark sits
    /// on the charge-limit slider's always-white fill.
    fn battery_glyph(&self, percent: f64, color: Hsla, size: f32) -> AnyElement {
        let path = crate::icons::resolve("battery-symbolic");
        match path {
            Some(path) => svg()
                .path(path.to_string_lossy().into_owned())
                .size(px(size))
                .text_color(color)
                .into_any_element(),
            None => battery_mark(percent, color, color, size),
        }
    }
    /// The palette header's leading mark. `path` is the mark the body on screen
    /// calls for — the store mark for applications, the selected command's own
    /// icon for the command bodies. One spring swaps them: the outgoing mark
    /// shrinks and fades under the incoming one.
    fn spotlight_glyph(
        &mut self,
        path: PathBuf,
        host: &ViewState,
        window: &mut Window,
        p: Palette,
    ) -> AnyElement {
        const SIZE: f32 = 30.;
        let now = self.popup_epoch.elapsed();
        let reduced = host.prefs.reduce_motion;
        let glyph = self.palette_glyph.get_or_insert_with(|| PaletteGlyph {
            from: path.clone(),
            to: path.clone(),
            progress: crate::dock_motion::Motion::new(1.),
        });
        if glyph.to != path {
            glyph.from = std::mem::replace(&mut glyph.to, path);
            if reduced {
                glyph.progress.snap(1.);
            } else {
                glyph.progress.snap(0.);
                glyph.progress.retarget(1., now);
            }
        }
        if reduced {
            glyph.progress.snap(1.);
        }
        let sample = glyph.progress.sample(now);
        if sample.active {
            window.request_animation_frame();
        }
        let progress = sample.value.clamp(0., 1.);
        let from = glyph.from.clone();
        let to = glyph.to.clone();
        let mut stack = div().relative().w(px(SIZE)).h(px(SIZE));
        if progress < 0.999 {
            stack = stack.child(
                div()
                    .absolute()
                    .left(px(0.))
                    .top(px(0.))
                    .w(px(SIZE))
                    .h(px(SIZE))
                    .flex()
                    .items_center()
                    .justify_center()
                    .opacity(1. - progress)
                    .debug_selector(|| "spotlight-glyph-from".to_owned())
                    .child(self.glyph(&from, SIZE * (1. - 0.3 * progress), p)),
            );
        }
        if progress > 0.001 {
            stack = stack.child(
                div()
                    .absolute()
                    .left(px(0.))
                    .top(px(0.))
                    .w(px(SIZE))
                    .h(px(SIZE))
                    .flex()
                    .items_center()
                    .justify_center()
                    .opacity(progress)
                    .debug_selector(|| "spotlight-glyph-to".to_owned())
                    .child(self.glyph(&to, SIZE * (0.7 + 0.3 * progress), p)),
            );
        }
        stack.into_any_element()
    }
    fn glyph_button(&self, id: &str, name: &str, action: Action, p: Palette) -> AnyElement {
        let host = self.host.clone();
        div()
            .id(SharedString::from(id.to_owned()))
            .size(px(30.))
            .rounded(px(8.))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(move |s| s.bg(p.line))
            .child(self.symbol(name, 17., p))
            .on_click(move |_, _, cx| host.update(cx, |h, cx| h.handle(action.clone(), cx)))
            .into_any_element()
    }
    fn bar(
        &mut self,
        host: &ViewState,
        p: Palette,
        width: f32,
        window: &mut Window,
        cx: &App,
    ) -> AnyElement {
        // Menu-bar content sits on the compositor's live backdrop. In particular,
        // do not cover it with the old opaque application-panel background.
        // The bar carries its own scale: every glyph and the text ride the
        // bar height (40pt is the reference), macOS menu-bar style.
        let bar = host.prefs.bar_height as f32;
        let scale = (bar / 40.).clamp(0.7, 2.);
        // Status icons read as separate controls only when their hit area is
        // wider than the glyph. Keep the slot close to a square at the
        // reference height and give narrow bars a usable minimum.
        // Icons separate through their own slots: the 10px gap the bar used
        // to leave between controls moved into the slots, with only a 1px
        // seam between them. The slot pitch is unchanged.
        let tile = (bar * 0.92).round().clamp(26., 50.) + 9.;
        // One glyph size for the mark, tray icons and status buttons. The
        // slot stays wider than the glyph, so the controls read as separate
        // targets through their own padding instead of a large gap.
        let glyph = (bar * 0.55).round().clamp(14., 22.);
        let text = (18. * scale).clamp(12., 22.);
        let focused = host.desktop.windows.iter().find(|w| w.is_focused);
        let appname = focused
            .and_then(|w| w.app_id.as_deref())
            .map(|id| {
                if id == "io.github.clarion.DesktopPreferences" {
                    return "桌面与程序坞".into();
                }
                host.catalog
                    .apps()
                    .iter()
                    .find(|app| app.id.trim_end_matches(".desktop").eq_ignore_ascii_case(id))
                    .map(|app| app.name.clone())
                    .unwrap_or_else(|| id.to_owned())
            })
            .unwrap_or_else(|| "Home".into());
        let mark = crate::icons::asset(if host.dark() {
            "clarion-mark-white.png"
        } else {
            "clarion-mark-black.png"
        });
        // The mark now owns a menu like a tray icon, so it keeps the pressed
        // background while that menu is up on this monitor.
        let mark_menu_open = host.panel == Some(Panel::System)
            && host.panel_output.as_deref() == Some(self.output.as_str());
        let h = self.host.clone();
        let bar_output = self.output.clone();
        // With the scrim up the tint decides the text colour; without it the
        // wallpaper itself sits behind the menu, so the text flips against it.
        let background = host.prefs.bar_background;
        let tint = bar_tint(host.dark(), host.bar_band, p.frost);
        let fg = bar_foreground(host.dark(), background, host.bar_band, p.frost);
        let p = Palette {
            fg,
            muted: fg.opacity(0.78),
            ..p
        };
        let mut row = div()
            .id("macos-menu-bar")
            .size_full()
            .relative()
            .flex()
            .items_center()
            .px(px(10.))
            .gap(px(0.))
            .bg(if background {
                tint
            } else {
                rgba(0x00000000).into()
            })
            .text_color(p.fg)
            .text_size(px(text))
            .line_height(px((text * 1.4).round()))
            .child(
                div()
                    .id("clarion-menu-mark")
                    .w(px((32. * scale).round().max(28.)))
                    .h_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(4.))
                    .cursor_pointer()
                    .hover(move |s| s.bg(p.line))
                    .when(mark_menu_open, |this| this.bg(p.line))
                    .child(
                        img(mark)
                            .w(px(24.5 * scale))
                            .h(px(26.5 * scale))
                            .flex_shrink_0()
                            .object_fit(ObjectFit::Contain),
                    )
                    .on_click(move |event: &ClickEvent, _, cx| {
                        let x = f32::from(event.position().x);
                        h.update(cx, |h, cx| {
                            h.handle(
                                Action::on_output(
                                    bar_output.clone(),
                                    Action::AnchoredPanel(Panel::System, x),
                                ),
                                cx,
                            )
                        })
                    }),
            )
            .child(
                div()
                    .max_w(px(width * 0.28))
                    .px(px(9.))
                    .h_full()
                    .flex()
                    .items_center()
                    .overflow_hidden()
                    .text_ellipsis()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(menu_text(appname, FontWeight::SEMIBOLD, p.fg, cx)),
            )
            .child(div().flex_1());
        // This is deliberately an activity area, never application-exported
        // File/Edit/View menus or a Mission Control/workspace switcher.
        if width > 680. {
            let tray_items: Vec<&services::TrayItem> = host
                .tray
                .iter()
                .filter(|item| item.status != "Passive")
                .collect();
            let folded = tray_items.len() > crate::app::TRAY_BAR_SLOTS;
            let expanded = folded && host.tray_expanded;
            let now = self.popup_epoch.elapsed();
            let reduced = host.prefs.reduce_motion;
            let target = if folded && !expanded { 0. } else { 1. };
            let fold = self.tray_fold.get_or_insert_with(|| TrayFold {
                motion: crate::dock_motion::Motion::new(target),
                target,
            });
            if fold.target != target {
                fold.target = target;
                if reduced {
                    fold.motion.snap(target);
                } else {
                    fold.motion.retarget(target, now);
                }
            }
            if reduced {
                fold.motion.snap(target);
            }
            let sample = fold.motion.sample(now);
            if sample.active {
                window.request_animation_frame();
            }
            let open = sample.value.clamp(0., 1.);
            if folded {
                let h = self.host.clone();
                // The arrow leads the group and turns as the row unfolds: it
                // points out at the hidden icons and in once they are shown.
                let next = !expanded;
                row = row.child(
                    div()
                        .id("tray-overflow")
                        .debug_selector(|| "tray-overflow".to_string())
                        .w(px(tile))
                        .mr(px(1.))
                        .h_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(4.))
                        .cursor_pointer()
                        .hover(move |s| s.bg(p.line))
                        .child(self.symbol_rotated(
                            "chevron-right",
                            (glyph * 1.25).round(),
                            std::f32::consts::PI * open,
                            p,
                        ))
                        .on_click(move |_, _, cx| {
                            let h = h.clone();
                            h.update(cx, |h, cx| h.handle(Action::TrayExpand(next), cx))
                        }),
                );
            }
            let collapsed_slots = crate::app::TRAY_BAR_SLOTS - 1;
            let extra = tray_items.len().saturating_sub(collapsed_slots) as f32;
            for (index, item) in tray_items.iter().enumerate() {
                let reveal = if index < collapsed_slots {
                    1.
                } else {
                    (open * extra - (index - collapsed_slots) as f32).clamp(0., 1.)
                };
                if reveal <= 0. {
                    continue;
                }
                let left_id = item.id.clone();
                let right_id = item.id.clone();
                let menu = item.item_is_menu;
                let h = self.host.clone();
                // The bar exists on every output: a tray popup belongs to the
                // monitor whose bar was clicked, focused or not.
                let bar_output = self.output.clone();
                let icon = if let Some(image) = self.image_cache.get(&format!("tray:{}", item.id)) {
                    img(image.clone())
                        .size(px(glyph))
                        .object_fit(ObjectFit::Contain)
                        .into_any_element()
                } else if let Some(named) = self.bar_icon(&item.icon_name, glyph, p) {
                    // A status item that only publishes a freedesktop icon
                    // name (nm-applet, bluetooth applets) resolves through
                    // the theme instead of falling to the placeholder.
                    named
                } else {
                    self.symbol("circle", (glyph - 4.).max(10.), p)
                };
                row = row.child(
                    div()
                        .id(SharedString::from(format!("tray-{left_id}")))
                        .debug_selector({
                            let selector = format!("tray-{left_id}");
                            move || selector.clone()
                        })
                        .w(px(tile * reveal))
                        .mr(px(reveal))
                        .h_full()
                        .overflow_hidden()
                        .opacity(reveal)
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(px(4.))
                        .cursor_pointer()
                        .hover(move |s| s.bg(p.line))
                        .child(icon)
                        // A menu item opens its popup right under this icon, so
                        // an activation carries the pointer's bar-space x. The
                        // non-menu activation is a plain command.
                        .on_click(move |event: &ClickEvent, _, cx| {
                            h.update(cx, |h, cx| {
                                if menu {
                                    let x = f32::from(event.position().x);
                                    h.handle(
                                        Action::on_output(
                                            bar_output.clone(),
                                            Action::AnchoredPanel(Panel::Tray(left_id.clone()), x),
                                        ),
                                        cx,
                                    )
                                } else {
                                    h.handle(
                                        Action::Service(services::Command::TrayActivate {
                                            id: left_id.clone(),
                                            x: 0,
                                            y: 0,
                                        }),
                                        cx,
                                    )
                                }
                            })
                        })
                        .on_mouse_down(MouseButton::Right, {
                            let h = self.host.clone();
                            let bar_output = self.output.clone();
                            move |event: &MouseDownEvent, _, cx| {
                                let x = f32::from(event.position.x);
                                h.update(cx, |h, cx| {
                                    h.handle(
                                        Action::on_output(
                                            bar_output.clone(),
                                            Action::AnchoredPanel(Panel::Tray(right_id.clone()), x),
                                        ),
                                        cx,
                                    )
                                })
                            }
                        }),
                );
            }
        }
        row = row.child(self.status_button(
            "recent",
            "clipboard",
            Action::Panel(Panel::Recent),
            p,
            tile,
            glyph,
        ));
        if width > 520. {
            row = row.child(self.status_button(
                "capture",
                "scan",
                Action::Panel(Panel::Screenshot),
                p,
                tile,
                glyph,
            ));
        }
        if host.dnd {
            row = row.child(self.status_button(
                "dnd-active",
                "bell-off",
                Action::DoNotDisturb(false),
                p,
                tile,
                glyph,
            ));
        }
        if width > 800. {
            if let Some(battery) = host.system.battery {
                let state = battery::state(
                    host.system.battery,
                    host.system.battery_status,
                    host.system.ac_online,
                );
                let tone = battery::tone(state);
                let icon = battery::icon(state, host.system.battery);
                // The indicator opens the dedicated battery popup, anchored
                // under the clicked icon like the other status buttons.
                let h = self.host.clone();
                let bar_output = self.output.clone();
                // The battery owns the width of two ordinary icon slots: the
                // charge reads first, then the mark. The bare number keeps the
                // block compact and the glyph already carries the unit.
                let battery_glyph = (glyph * 1.4).round().clamp(18., 30.);
                let battery_text = (text + 2.).min(24.);
                let battery_width = 2. * tile + 1.;
                let indicator = div()
                    .id("menu-battery")
                    .debug_selector(|| "menu-battery".into())
                    .w(px(battery_width))
                    .mr(px(1.))
                    .h_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px((glyph * 0.55).round()))
                    .rounded(px(4.))
                    .cursor_pointer()
                    .hover(move |s| s.bg(p.line))
                    .on_click(move |event: &ClickEvent, _, cx| {
                        let x = f32::from(event.position().x);
                        h.update(cx, |h, cx| {
                            h.handle(
                                Action::on_output(
                                    bar_output.clone(),
                                    Action::AnchoredPanel(Panel::Battery, x),
                                ),
                                cx,
                            )
                        });
                    })
                    .child(
                        div()
                            .text_size(px(battery_text))
                            // Pin the line box to the glyph's optical centre;
                            // the bar's inherited 1.4x line height otherwise
                            // lifts the number a little.
                            .line_height(px((battery_text * 1.05).round()))
                            .font_weight(FontWeight::NORMAL)
                            .child(battery::percent_number(battery)),
                    )
                    .child(self.battery_icon(&icon, battery, tone, battery_glyph, p));
                row = row.child(indicator);
            }
        }
        // The launcher lives next to the control center, within reach of the
        // status row: one click opens the palette. It is deliberately the
        // popup launcher, not whatever the fullscreen preference says.
        let h = self.host.clone();
        let bar_output = self.output.clone();
        row = row.child(
            self.status_button_base("spotlight", "search", p, tile, glyph)
                .debug_selector(|| "menu-spotlight".into())
                .on_click(move |_, _, cx| {
                    h.update(cx, |h, cx| {
                        h.handle(
                            Action::on_output(bar_output.clone(), Action::Panel(Panel::Spotlight)),
                            cx,
                        )
                    });
                })
                .into_any_element(),
        );
        row = row.child(self.anchored_status_button(
            "controls",
            "control-center",
            Panel::Controls,
            p,
            tile,
            (glyph - 2.).max(12.),
        ));
        if background {
            // Declare the scrim's lower edge so the frosted panel reads as a
            // surface instead of a leak of the wallpaper.
            row = row.child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .h(px(1.))
                    .bg(bar_hairline(tint)),
            );
        }
        let clock = if host.prefs.clock_show_date && width > 880. {
            format!("{}  {}", host.system.date, host.system.clock)
        } else {
            host.system.clock.clone()
        };
        let h = self.host.clone();
        let bar_output = self.output.clone();
        row.child(
            div()
                .id("menu-clock")
                .h_full()
                .px(px(10. * scale))
                .flex()
                .items_center()
                .text_size(px(text))
                .font_weight(FontWeight::MEDIUM)
                .cursor_pointer()
                .rounded(px(4.))
                .hover(move |s| s.bg(p.line))
                .child(menu_text(clock, FontWeight::NORMAL, p.fg, cx))
                .on_click(move |_, _, cx| {
                    h.update(cx, |h, cx| {
                        h.handle(
                            Action::on_output(
                                bar_output.clone(),
                                Action::Panel(Panel::Notifications),
                            ),
                            cx,
                        )
                    })
                }),
        )
        .into_any_element()
    }
    fn status_button(
        &self,
        id: &str,
        name: &str,
        action: Action,
        p: Palette,
        tile: f32,
        icon_size: f32,
    ) -> AnyElement {
        let h = self.host.clone();
        // Bar buttons live on every output; a popup they open belongs to this
        // bar's monitor, not to whichever output holds keyboard focus.
        let action = Action::on_output(self.output.clone(), action);
        self.status_button_base(id, name, p, tile, icon_size)
            .on_click(move |_, _, cx| h.update(cx, |h, cx| h.handle(action.clone(), cx)))
            .into_any_element()
    }
    /// A status button whose popup drops from the button itself: the click
    /// carries the pointer's bar-space x with it.
    fn anchored_status_button(
        &self,
        id: &str,
        name: &str,
        panel: Panel,
        p: Palette,
        tile: f32,
        icon_size: f32,
    ) -> AnyElement {
        let h = self.host.clone();
        let output = self.output.clone();
        self.status_button_base(id, name, p, tile, icon_size)
            .on_click(move |event: &ClickEvent, _, cx| {
                let x = f32::from(event.position().x);
                h.update(cx, |h, cx| {
                    h.handle(
                        Action::on_output(output.clone(), Action::AnchoredPanel(panel.clone(), x)),
                        cx,
                    )
                })
            })
            .into_any_element()
    }
    fn status_button_base(
        &self,
        id: &str,
        name: &str,
        p: Palette,
        tile: f32,
        icon_size: f32,
    ) -> Stateful<Div> {
        div()
            .id(SharedString::from(id.to_owned()))
            .w(px(tile))
            .mr(px(1.))
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(4.))
            .cursor_pointer()
            .hover(move |s| s.bg(p.line))
            .child(self.symbol(name, icon_size, p))
    }
    fn empty(&self, title: &str, detail: &str, p: Palette) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .py_12()
            .gap_3()
            .child(self.symbol("circle", 30., p))
            .child(title.to_owned())
            .child(div().text_sm().text_color(p.muted).child(detail.to_owned()))
            .into_any_element()
    }
    fn recent(&self, host: &ViewState, p: Palette, cx: &Context<Self>) -> AnyElement {
        let mut rows = div().flex().flex_col().gap_3();
        let mut filters = div().flex().gap_2();
        for (i, label) in ["全部", "文本", "图片", "截图", "文件"].iter().enumerate() {
            filters = filters.child(
                div()
                    .id(("recent-filter", i))
                    .px_3()
                    .py_2()
                    .rounded(px(8.))
                    .text_xs()
                    .cursor_pointer()
                    .bg(if self.filter == i as u8 {
                        p.line
                    } else {
                        p.card
                    })
                    .child(*label)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.filter = i as u8;
                        cx.notify();
                    })),
            );
        }
        rows = rows.child(filters).child(
            div()
                .flex()
                .gap_2()
                .child(self.button(
                    "history-pause",
                    if host.clipboard_paused {
                        "恢复记录"
                    } else {
                        "暂停记录"
                    },
                    Action::Service(services::Command::Pause(!host.clipboard_paused)),
                    p,
                ))
                .child(self.button(
                    "history-clear",
                    "清空未置顶",
                    Action::Service(services::Command::Clear),
                    p,
                )),
        );
        if !host.clipboard_available {
            rows = rows.child(
                div()
                    .text_xs()
                    .text_color(p.muted)
                    .child("剪贴板服务尚未连接，已有内容会保留。"),
            );
        }
        let query = self.query.to_lowercase();
        let mut count = 0;
        for entry in host.history.iter() {
            if !query.is_empty() && !entry.text.to_lowercase().contains(&query) {
                continue;
            }
            if self.filter == 1 && !matches!(entry.kind, services::HistoryKind::Text) {
                continue;
            }
            if self.filter == 2
                && !matches!(
                    entry.kind,
                    services::HistoryKind::Image | services::HistoryKind::Screenshot
                )
            {
                continue;
            }
            if self.filter == 3 && !matches!(entry.kind, services::HistoryKind::Screenshot) {
                continue;
            }
            if self.filter == 4
                && !matches!(
                    entry.kind,
                    services::HistoryKind::Files | services::HistoryKind::Binary
                )
            {
                continue;
            }
            count += 1;
            let label = match entry.kind {
                services::HistoryKind::Text => "文字",
                services::HistoryKind::Image => "图片",
                services::HistoryKind::Screenshot => "截图",
                services::HistoryKind::Files | services::HistoryKind::Binary => "文件",
            };
            let mut card = div()
                .p_4()
                .rounded(px(12.))
                .bg(p.card)
                .flex()
                .flex_col()
                .gap_3()
                .child(div().text_xs().text_color(p.muted).child(format!(
                    "{}{}",
                    if entry.pinned { "已置顶 · " } else { "" },
                    label
                )));
            if let Some(image) = self.image_cache.get(&format!("history:{}", entry.id)) {
                card = card.child(
                    img(image.clone())
                        .w_full()
                        .max_h(px(150.))
                        .object_fit(ObjectFit::Contain),
                );
            } else if entry.kind == services::HistoryKind::Binary {
                card = card.child(
                    div()
                        .text_xs()
                        .text_color(p.muted)
                        .child(format!("{}（无法预览，可直接复制）", entry.mime)),
                );
            } else {
                card = card.child(
                    div()
                        .text_sm()
                        .max_h(px(120.))
                        .overflow_hidden()
                        .child(entry.text.chars().take(1000).collect::<String>()),
                );
            }
            let mut actions = div().flex().flex_wrap().gap_2();
            if host.clipboard_available {
                actions = actions.child(self.button(
                    format!("copy-{}", entry.id),
                    "复制",
                    Action::Service(services::Command::Copy(entry.id.clone())),
                    p,
                ));
            }
            actions = actions
                .child(self.button(
                    format!("pin-{}", entry.id),
                    if entry.pinned {
                        "取消置顶"
                    } else {
                        "置顶"
                    },
                    Action::Service(services::Command::Pin(entry.id.clone())),
                    p,
                ))
                .child(self.button(
                    format!("delete-{}", entry.id),
                    "移除",
                    Action::Service(services::Command::Delete(entry.id.clone())),
                    p,
                ));
            if let Some(path) = &entry.file_path {
                actions = actions.child(self.button(
                    format!("open-{}", entry.id),
                    if entry.kind == services::HistoryKind::Files {
                        "打开"
                    } else {
                        "打开原图"
                    },
                    Action::Backend(backend::Command::OpenPath(path.clone())),
                    p,
                ));
            }
            rows = rows.child(card.child(actions));
        }
        if count == 0 {
            rows = rows.child(self.empty(
                "这里还没有内容",
                "复制文字、图片或完成截图后，会在这里出现。",
                p,
            ));
        }
        rows.child(
            div()
                .text_xs()
                .text_color(p.muted)
                .child("记录保存在 ~/.local/state/clarion-shell。清空或移除记录不会删除截图原件。"),
        )
        .into_any_element()
    }
    fn tray_menu(&self, host: &ViewState, p: Palette) -> AnyElement {
        let Some(Panel::Tray(id)) = &host.panel else {
            return div().into_any_element();
        };
        // The entry rhythm matches the height estimate: `TOP_GAP` between the
        // top-level entries.
        let mut menu = div().flex().flex_col().gap(px(6.));
        if host.tray_menu.is_empty() {
            menu = menu.child("正在读取应用菜单…");
        }
        // Invisible entries never render, so the popup's height estimate and
        // the painted rows stay the same list.
        let items = host
            .tray_menu
            .iter()
            .filter(|item| item.visible)
            .collect::<Vec<_>>();
        for item in items {
            menu = menu.child(self.menu_entry(id, item, p, 0, &host.expanded_menus));
        }
        menu.into_any_element()
    }
    fn menu_entry(
        &self,
        id: &str,
        item: &services::MenuItem,
        p: Palette,
        depth: usize,
        expanded: &[i32],
    ) -> AnyElement {
        if !item.visible || depth > 5 {
            return div().into_any_element();
        }
        if item.separator {
            return div().h(px(1.)).my_2().bg(p.line).into_any_element();
        }
        // The nesting is drawn by the rounded child panels below; rows
        // themselves align in one clean column.
        let mut row = div().flex().flex_col().gap(px(3.));
        let label = item.label.replace('_', "");
        let children: Vec<_> = item.children.iter().filter(|child| child.visible).collect();
        // A submenu folds behind its chevron row; the tree belongs to the
        // shell, so opening it never reaches the application. A collapsing
        // card still paints while its fade rides out.
        let parent = !children.is_empty() && depth < 5;
        let open = parent && expanded.contains(&item.id);
        let collapsing = open && self.state.collapsing_menus.contains(&item.id);
        let action = if parent {
            Action::MenuExpand(item.id)
        } else {
            Action::Service(services::Command::MenuClick {
                id: id.into(),
                item: item.id,
            })
        };
        // The owner's icon (device type, signal, battery) leads the row; the
        // check ring follows so the toggled column stays aligned.
        let ring = item
            .toggle
            .map(|_| self.check_circle(item.toggle == Some(true), p));
        let leading = self.menu_item_icon(item, p).or(ring);
        let title = if item.enabled {
            let trailing = parent.then(|| self.chevron(open, p));
            self.row_button(
                format!("menu-{id}-{}", item.id),
                label,
                action,
                p,
                leading,
                trailing,
            )
        } else {
            // The same paddings as an enabled row so one row is always the
            // same height the popup was sized with. A disabled parent still
            // folds its children: the tree belongs to the shell.
            let mut line = div()
                .id(SharedString::from(format!("menu-{id}-{}", item.id)))
                .flex()
                .items_center()
                .gap(px(5.))
                .min_w_0()
                .max_w_full()
                .px(px(8.))
                .py(px(4.))
                .rounded(px(7.))
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_size(px(15.))
                .line_height(px(18.))
                .text_color(p.muted);
            if let Some(leading) = leading {
                line = line.child(leading);
            }
            line = line.child(label);
            if parent {
                let host = self.host.clone();
                let target = item.id;
                line = line
                    .cursor_pointer()
                    .child(div().flex_1())
                    .child(self.chevron(open, p))
                    .on_click(move |_, _, cx| {
                        host.update(cx, |host, cx| host.handle(Action::MenuExpand(target), cx))
                    });
            }
            line.into_any_element()
        };
        if open {
            // The expanded parent folds into its own card as the title row,
            // wearing the same card recipe as the control center tiles, and
            // the card aligns with the popup's other rows on both sides. The
            // card fades and settles with the shared response motion.
            let fade = self.submenu_fade(item.id, !collapsing);
            let mut card = macos_controls::card(p)
                .flex()
                .flex_col()
                .gap(px(3.))
                .px(px(4.))
                .py(px(3.))
                .child(title);
            let mut nested = div().flex().flex_col().gap(px(3.));
            for child in children {
                nested = nested.child(self.menu_entry(id, child, p, depth + 1, expanded));
            }
            card = card.child(nested);
            // The elastic swing reads twice: the card settles into its spot
            // (slightly above at rest, dipping past it on the overshoot) and
            // its content fades with the same spring.
            row = row.child(
                card.opacity(fade.clamp(0., 1.))
                    .mt(px(((1. - fade) * 6.).clamp(-8., 8.))),
            );
        } else {
            row = row.child(title);
        }
        row.into_any_element()
    }
    /// The owner's icon for a row: raw bytes first, then a resolved theme
    /// icon name. Theme svgs recolor to the palette; bitmaps stay as sent.
    fn menu_item_icon(&self, item: &services::MenuItem, p: Palette) -> Option<AnyElement> {
        use sha2::{Digest, Sha256};
        if let Some(bytes) = &item.icon_png {
            let hash: [u8; 32] = Sha256::digest(bytes).into();
            let key = format!("menu-icon:{}", icon_key(&hash));
            if let Some(image) = self.image_cache.get(&key) {
                return Some(
                    img(image.clone())
                        .size(px(16.))
                        .object_fit(ObjectFit::Contain)
                        .into_any_element(),
                );
            }
            return None;
        }
        self.named_icon(item.icon_name.as_deref()?, 16., p)
    }
    /// The bar's status icon. The bar reads one mono voice, so the theme's
    /// symbolic variant of the published name is preferred — a vendor badge
    /// silhouette (`blueman-active` is one filled squircle) would otherwise
    /// tint into a featureless block instead of a glyph.
    fn bar_icon(&self, name: &str, size: f32, p: Palette) -> Option<AnyElement> {
        if name.is_empty() {
            return None;
        }
        let path = if name.ends_with("symbolic") {
            crate::icons::resolve(name)
        } else {
            crate::icons::resolve(&format!("{name}-symbolic"))
                .or_else(|| crate::icons::resolve(name))
        }?;
        if path.extension().is_some_and(|ext| ext == "svg") {
            return Some(
                svg()
                    .path(path.to_string_lossy().into_owned())
                    .size(px(size))
                    .text_color(p.fg)
                    .into_any_element(),
            );
        }
        Some(
            img(path)
                .size(px(size))
                .object_fit(ObjectFit::Contain)
                .into_any_element(),
        )
    }
    /// A freedesktop icon name rendered at the given size. Theme svgs recolor
    /// to the palette so a status glyph keeps one voice with the row text.
    fn named_icon(&self, name: &str, size: f32, p: Palette) -> Option<AnyElement> {
        if name.is_empty() {
            return None;
        }
        let path = crate::icons::resolve(name)?;
        if path.extension().is_some_and(|ext| ext == "svg") {
            return Some(
                svg()
                    .path(path.to_string_lossy().into_owned())
                    .size(px(size))
                    .text_color(p.fg)
                    .into_any_element(),
            );
        }
        Some(
            img(path)
                .size(px(size))
                .object_fit(ObjectFit::Contain)
                .into_any_element(),
        )
    }
    /// The folding arrow of a submenu row: right while collapsed, down while
    /// expanded. The glyph uses the calendar arrow's full-foreground voice,
    /// one step larger than the 16pt calendar controls.
    fn chevron(&self, expanded: bool, p: Palette) -> AnyElement {
        let path = crate::icons::asset_svg(if expanded {
            "chevron-down.svg"
        } else {
            "chevron-right.svg"
        });
        if path.is_file() {
            // Keep the row's 26pt rhythm while the glyph grows: the fixed 18pt
            // box lets the 22pt icon use the row's vertical padding.
            return div()
                .size(px(18.))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    svg()
                        .path(path.to_string_lossy().into_owned())
                        .size(px(SUBMENU_CHEVRON_SIZE))
                        .text_color(p.fg),
                )
                .into_any_element();
        }
        div()
            .size(px(18.))
            .text_size(px(SUBMENU_CHEVRON_SIZE))
            .line_height(px(SUBMENU_CHEVRON_SIZE))
            .text_center()
            .text_color(p.fg)
            .child(if expanded { "⌄" } else { "›" })
            .into_any_element()
    }
    /// The open/close ride of a submenu card: 0 fully folded, 1 fully open.
    /// The spring overshoots its resting spot and swings back, so the fold
    /// reads elastic. A collapsing card keeps rendering while it rides out;
    /// the host drops the id from its expanded set once the timer has run.
    fn submenu_fade(&self, id: i32, open: bool) -> f32 {
        let reduce = self.state.prefs.reduce_motion;
        let mut map = self.submenu_motion.borrow_mut();
        let entry = map.entry(id).or_insert_with(|| {
            (
                std::time::Instant::now(),
                crate::dock_motion::Elastic::new(0.),
            )
        });
        let (start, spring) = entry;
        let target = if open { 1. } else { 0. };
        if spring.target() != target {
            if reduce {
                spring.snap(target);
            } else {
                spring.retarget(target, start.elapsed());
            }
        }
        spring.sample(start.elapsed()).value
    }
    /// The applications folded into the Dock's overflow tile, as a fixed 3x3
    /// grid. A click activates the application; a right click opens its Dock
    /// menu; a pinned application can be dragged to reorder the group.
    fn dock_overflow(
        &mut self,
        host: &ViewState,
        ids: &[String],
        icon_size: f32,
        p: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        use crate::view::macos_dock::{
            drawer_radius, drawer_rows, drawer_size, DrawerGeometry, DRAWER_COLUMNS, DRAWER_GAP,
            DRAWER_PAD,
        };
        let apps = host.dock_apps();
        // The fitted size the Dock row is drawing, so the drawer tiles match it.
        let icon = icon_size;
        let cell = icon + DRAWER_GAP;
        let radius = drawer_radius(icon);
        // The live arrangement: the dragged order when a reorder is in flight,
        // otherwise the overflow order the Dock handed us.
        let order: Vec<String> = self
            .drawer
            .drag
            .as_ref()
            .map(|drag| drag.order.clone())
            .unwrap_or_else(|| ids.to_vec());
        // The container is always three columns; the rows grow with the overflow.
        let rows = drawer_rows(order.len());
        let (container_w, container_h) = drawer_size(icon, order.len());
        // The grid is centered horizontally and starts from the top padding.
        let grid_x = (container_w - (DRAWER_COLUMNS as f32 * cell - DRAWER_GAP)) / 2.;
        let grid_y = DRAWER_PAD;
        let geometry = DrawerGeometry {
            x: grid_x,
            y: grid_y,
            cell,
            rows,
        };
        self.drawer.geometry = geometry;
        // While a reorder is in flight each untouched cell slides towards its new
        // grid position instead of jumping. Without a drag the motions collapse
        // back onto the resting cells, so the maps drain.
        let now = self.drawer.epoch.elapsed();
        // The drawer opens the way a Dock folder unfolds: the same curve, and
        // the same fold that closes the angular spread ahead of the radius, so
        // the grid gathers into the tile instead of scaling as one block.
        let open = if cfg!(test) || host.prefs.reduce_motion {
            1.
        } else {
            let started = *self
                .drawer
                .appeared_at
                .get_or_insert_with(std::time::Instant::now);
            let (open, active) = crate::view::dock_folder::folder_popup_progress(started.elapsed());
            if active {
                window.request_animation_frame();
            }
            open
        };
        let (spread, reach) = crate::view::dock_folder::fan_fold(open);
        let anchor = match host.prefs.dock_position {
            crate::preferences::DockPosition::Bottom => (container_w / 2., container_h),
            crate::preferences::DockPosition::Left => (0., container_h / 2.),
            crate::preferences::DockPosition::Right => (container_w, container_h / 2.),
        };
        let mut drawer_active = false;
        if self.drawer.drag.is_some() {
            let dragged = self.drawer.drag.as_ref().map(|drag| drag.id.clone());
            let positions: Vec<(String, f32, f32)> = order
                .iter()
                .enumerate()
                .filter(|(_, id)| dragged.as_deref() != Some(id.as_str()))
                .map(|(index, id)| {
                    let (tx, ty) = geometry.cell_origin(index);
                    (id.clone(), tx, ty)
                })
                .collect();
            drawer_active |= crate::dock_motion::track_reorder(
                &mut self.drawer.reorder_x,
                30.,
                positions.iter().map(|(id, tx, _)| (id.clone(), *tx)),
                now,
            );
            drawer_active |= crate::dock_motion::track_reorder(
                &mut self.drawer.reorder_y,
                30.,
                positions.iter().map(|(id, _, ty)| (id.clone(), *ty)),
                now,
            );
        } else {
            crate::dock_motion::drain_reorder(&mut self.drawer.reorder_x);
            crate::dock_motion::drain_reorder(&mut self.drawer.reorder_y);
        }
        let mut surface = div()
            .id("dock-drawer")
            .debug_selector(|| "dock-drawer".into())
            .relative()
            .w(px(container_w))
            .h(px(container_h))
            .rounded(px(radius))
            .on_mouse_move(cx.listener({
                let order = order.clone();
                move |this, event: &MouseMoveEvent, _, cx| {
                    let x = f32::from(event.position.x);
                    let y = f32::from(event.position.y);
                    if this.drawer.drag.is_some() {
                        this.drawer.track_drag(x, y);
                        cx.notify();
                    } else if this.drawer.press.as_ref().is_some_and(|press| press.pinned)
                        && {
                            let press = this.drawer.press.as_ref().unwrap();
                            (x - press.pointer).abs() >= crate::dock_motion::DRAG_THRESHOLD
                                || (y - press.pointer_y).abs() >= crate::dock_motion::DRAG_THRESHOLD
                        }
                        && this.drawer.begin_drag(x, y, &order)
                    {
                        cx.notify();
                    }
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    let Some(new_order) = this.drawer.end_drag() else {
                        return;
                    };
                    let h = this.host.clone();
                    cx.defer(move |cx| {
                        h.update(cx, |h, cx| {
                            let order = h.reorder_pinned_subset(&new_order);
                            h.handle(Action::DockOrder(order), cx)
                        })
                    });
                    cx.notify();
                }),
            )
            .on_hover(cx.listener(|this, hovered, _, _| {
                this.drawer.hovered = *hovered;
                if !*hovered {
                    this.drawer.abort_drag();
                }
            }));
        for (index, id) in order.iter().enumerate() {
            let dragging = self.drawer.drag.as_ref().is_some_and(|drag| &drag.id == id);
            if dragging {
                // The dragged tile floats above the grid; the grid keeps its
                // shape and the vacated cell stays empty.
                continue;
            }
            let app = apps.iter().find(|app| &app.id == id).cloned();
            let icon_path = app.as_ref().and_then(|app| app.icon.clone());
            // A sliding cell uses its animated origin; a resting cell uses the
            // grid origin directly.
            let (ox, oy) = match (self.drawer.reorder_x.get(id), self.drawer.reorder_y.get(id)) {
                (Some(mx), Some(my)) if self.drawer.drag.is_some() => {
                    (mx.sample(now).value, my.sample(now).value)
                }
                _ => geometry.cell_origin(index),
            };
            let activate = app.clone();
            let context = id.to_owned();
            let pressed_id = id.to_owned();
            let released_id = id.to_owned();
            let pinned = app.as_ref().is_some_and(|app| app.pinned);
            let size = icon * (0.7 + 0.3 * open);
            let (folded_x, folded_y) = crate::view::dock_folder::folded_point(
                anchor,
                (ox + icon / 2., oy + icon / 2.),
                spread,
                reach,
            );
            let left = folded_x - size / 2.;
            let top = folded_y - size / 2.;
            surface = surface.child(
                div()
                    .id(SharedString::from(format!("overflow-{id}")))
                    .debug_selector({
                        let context = id.to_owned();
                        move || format!("overflow-{context}")
                    })
                    .absolute()
                    .left(px(left))
                    .top(px(top))
                    .w(px(size))
                    .h(px(size))
                    .opacity(open.clamp(0., 1.))
                    .rounded(px(size * 0.24))
                    .cursor_pointer()
                    .active(|style| style.opacity(0.65))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, event: &MouseDownEvent, _, _| {
                            this.drawer.press(
                                pressed_id.clone(),
                                pinned,
                                f32::from(event.position.x),
                                f32::from(event.position.y),
                            );
                        }),
                    )
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(move |this, _, _, cx| {
                            // A reorder never launches the application.
                            if this.drawer.drag.is_some() {
                                return;
                            }
                            let held = this
                                .drawer
                                .press
                                .as_ref()
                                .is_some_and(|press| press.id == released_id);
                            if !held {
                                return;
                            }
                            if let Some(app) = &activate {
                                let h = this.host.clone();
                                let app = app.clone();
                                h.update(cx, |h, cx| {
                                    h.activate_app(&app, cx);
                                    // Activating from the drawer dismisses it, as
                                    // a Dock menu row does.
                                    h.handle(Action::Close, cx);
                                });
                            }
                        }),
                    )
                    .on_mouse_down(MouseButton::Right, {
                        let h = self.host.clone();
                        let surface_output = self.output.clone();
                        move |_, _, cx| {
                            h.update(cx, |h, cx| {
                                h.handle(
                                    Action::on_output(
                                        surface_output.clone(),
                                        Action::Panel(Panel::Dock(context.clone())),
                                    ),
                                    cx,
                                )
                            })
                        }
                    })
                    .child(self.icon(icon_path, size, p)),
            );
        }
        // The dragged application follows the pointer.
        if let Some(drag) = self.drawer.drag.clone() {
            if let Some(app) = apps.iter().find(|app| app.id == drag.id).cloned() {
                let x = f32::from(drag.pointer.x) - drag.grab.0;
                let y = f32::from(drag.pointer.y) - drag.grab.1;
                surface = surface.child(
                    div()
                        .id(SharedString::from(format!("drawer-drag-{}", app.id)))
                        .debug_selector({
                            let id = app.id.clone();
                            move || format!("drawer-drag-{id}")
                        })
                        .absolute()
                        .left(px(x))
                        .top(px(y))
                        .w(px(icon))
                        .h(px(icon))
                        .rounded(px(icon * 0.24))
                        .shadow(vec![BoxShadow {
                            color: rgba(0x00000052).into(),
                            offset: point(px(0.), px(6.)),
                            blur_radius: px(14.),
                            spread_radius: px(0.),
                        }])
                        .child(self.icon(app.icon.clone(), icon, p)),
                );
            }
        }
        if drawer_active {
            window.request_animation_frame();
        }
        surface.into_any_element()
    }
    /// The Dock's two menus: the hover popup is the window-preview row, while
    /// the click menu is the compact list of window and Dock actions. The
    /// launcher's application menu shares the click-menu layout.
    fn dock_menu(
        &self,
        host: &ViewState,
        id: &str,
        p: Palette,
        available_width: f32,
        preview: bool,
    ) -> AnyElement {
        if !preview {
            return self.dock_menu_text(host, id, p);
        }
        let apps = host.dock_apps();
        let Some(app) = apps.iter().find(|a| a.id == id) else {
            return div().into_any_element();
        };
        let metrics = crate::app::panels::dock_menu_metrics(host, id, available_width);
        // The preview is nothing but the thumbnail row: every action lives in
        // the click menu, and a preview is only opened for apps with windows.
        let mut cards = div()
            .flex()
            .gap(px(metrics.card_gap))
            .w(px(metrics.row_width));
        cards = if host.prefs.dock_hover_thumbnails {
            cards.flex_row()
        } else {
            cards.flex_col()
        };
        for window in app
            .windows
            .iter()
            .take(crate::app::panels::DOCK_MENU_MAX_CARDS)
        {
            cards = cards.child(self.dock_window_card(
                host,
                app,
                window,
                metrics.card_width,
                p,
                host.prefs.dock_hover_thumbnails,
            ));
        }
        cards.into_any_element()
    }

    /// A Dock click-menu row: the leading glyph plus the label, pinned to the
    /// exact height `DOCK_MENU_ROW` reserves so a long recent list cannot leave
    /// a dead band at the bottom of the popup.
    fn dock_menu_row(
        &self,
        id: impl Into<SharedString>,
        text: impl Into<SharedString>,
        action: Action,
        leading: Option<AnyElement>,
        p: Palette,
    ) -> AnyElement {
        let host = self.host.clone();
        let id = id.into();
        let selector = id.to_string();
        let mut row = div()
            .id(id)
            .debug_selector(move || selector.clone())
            .h(px(crate::app::panels::DOCK_MENU_ROW))
            .min_w_0()
            .max_w_full()
            .px(px(8.))
            .rounded(px(5.))
            .flex()
            .items_center()
            .gap(px(8.))
            .cursor_pointer()
            .hover(move |style| style.bg(p.line))
            .on_click(move |_, _, cx| host.update(cx, |host, cx| host.handle(action.clone(), cx)));
        // Every row reserves the icon/check column, so a row without a glyph
        // still starts its label at the same edge as the others.
        row = row.child(
            div()
                .flex_shrink_0()
                .w(px(16.))
                .flex()
                .items_center()
                .justify_center()
                .when_some(leading, |slot, leading| slot.child(leading)),
        );
        row.child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .text_size(px(13.))
                .text_color(p.fg)
                .child(text.into()),
        )
        .into_any_element()
    }

    /// Rows for the reusable `[Desktop Action ...]` entries of one app.
    fn dock_menu_action_rows(
        &self,
        app_id: &str,
        actions: &[clarion_launcher::catalog::DesktopAction],
        p: Palette,
    ) -> Vec<AnyElement> {
        actions
            .iter()
            .enumerate()
            .map(|(index, action)| {
                let leading = action
                    .icon_path
                    .clone()
                    .map(|path| self.icon(Some(path), 16., p))
                    .unwrap_or_else(|| {
                        self.menu_glyph(
                            "application-x-executable-symbolic",
                            "generic-application",
                            16.,
                            p,
                        )
                    });
                self.dock_menu_row(
                    format!("dock-action-{app_id}-{index}"),
                    action.name.clone(),
                    Action::RunDesktopEntry {
                        app: app_id.to_owned(),
                        action: action.id.clone(),
                    },
                    Some(leading),
                    p,
                )
            })
            .collect()
    }

    /// A menu action's leading glyph: the desktop theme's symbolic icon first,
    /// then the bundled asset named by `fallback` (a stem without extension).
    fn menu_glyph(&self, symbol: &str, fallback: &str, size: f32, p: Palette) -> AnyElement {
        self.glyph(&self.themed_glyph_path(symbol, fallback), size, p)
    }

    /// The Dock's click menu, also used by the launcher's application menu:
    /// the application's recent documents come first, the quick actions close
    /// the list. It carries no thumbnails, which belong to the hover preview.
    fn dock_menu_text(&self, host: &ViewState, id: &str, p: Palette) -> AnyElement {
        let apps = host.dock_apps();
        let app = apps.iter().find(|a| a.id == id);
        let mut row = div()
            .flex()
            .flex_col()
            .gap(px(crate::app::panels::DOCK_MENU_GAP));
        // The recent documents lead the menu; the quick actions close it.
        if !host.dock_recents.is_empty() {
            row = row.child(self.dock_recent_header(p));
            for (index, recent) in host.dock_recents.iter().enumerate() {
                row = row.child(self.dock_recent_row(id, index, recent, p));
            }
            row = row.child(
                div()
                    .h(px(1.))
                    .w_full()
                    .bg(p.line.opacity(0.55))
                    .debug_selector(|| "dock-recent-rule".into()),
            );
        }
        if let Some(app) = app {
            row = row.child(self.dock_menu_row(
                "launch-from-menu",
                "打开应用",
                Action::Launch(id.into()),
                Some(self.icon(app.icon.clone(), 16., p)),
                p,
            ));
            if let Some(entry) = host.catalog.get(id) {
                for action_row in self.dock_menu_action_rows(id, &entry.actions, p) {
                    row = row.child(action_row);
                }
            }
            if !app.windows.is_empty() {
                row = row.child(self.dock_menu_row(
                    "kill-app",
                    "结束进程",
                    Action::KillApp(id.into()),
                    Some(self.menu_glyph("system-suspend-symbolic", "x", 16., p)),
                    p,
                ));
            }
            row = row.child(self.dock_menu_row(
                "pin-app",
                if app.pinned {
                    "从 Dock 移除"
                } else {
                    "固定到 Dock"
                },
                Action::PinApp(id.into()),
                Some(if app.pinned {
                    self.menu_glyph("remove-symbolic", "x", 14., p)
                } else {
                    self.menu_glyph("pinned-symbolic", "menu-check", 16., p)
                }),
                p,
            ));
            row = row.child(self.dock_menu_row(
                "open-settings",
                "打开 Dock 栏设置",
                Action::DockSettings,
                Some(self.menu_glyph("preferences-system-symbolic", "settings", 16., p)),
                p,
            ));
        } else if let Some(app) = host.catalog.get(id) {
            row = row
                .child(self.dock_menu_row(
                    "launch-from-menu",
                    "打开应用",
                    Action::Launch(id.into()),
                    Some(self.icon(app.icon_path.clone(), 16., p)),
                    p,
                ))
                .child(self.dock_menu_row(
                    "pin-from-menu",
                    "固定到 Dock",
                    Action::PinApp(id.into()),
                    Some(self.menu_glyph("pinned-symbolic", "menu-check", 16., p)),
                    p,
                ));
            for action_row in self.dock_menu_action_rows(id, &app.actions, p) {
                row = row.child(action_row);
            }
        }
        row.into_any_element()
    }

    /// A muted section label above the recent-document rows. It occupies one
    /// standard menu row so the popup height arithmetic stays exact.
    fn dock_recent_header(&self, p: Palette) -> AnyElement {
        div()
            .h(px(crate::app::panels::DOCK_MENU_ROW))
            .flex()
            .items_center()
            .gap(px(8.))
            .px(px(8.))
            .debug_selector(|| "dock-recent-header".into())
            .child(div().w(px(16.)).flex_none())
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(p.muted)
                    .child("最近打开"),
            )
            .into_any_element()
    }

    /// One recent document or project: its own file/folder icon, the leaf name
    /// and the parent folder (with `~`), so the path stays readable inside the
    /// menu width. Clicking reopens it with the application that recorded it.
    fn dock_recent_row(
        &self,
        id: &str,
        index: usize,
        recent: &crate::recent_documents::RecentDocument,
        p: Palette,
    ) -> AnyElement {
        let selector = format!("dock-recent-{index}");
        let host = self.host.clone();
        let app_id = id.to_owned();
        let path = recent.path.clone();
        div()
            .id(SharedString::from(selector.clone()))
            .debug_selector(move || selector.clone())
            .flex()
            .items_center()
            .gap(px(8.))
            .px(px(8.))
            .h(px(crate::app::panels::DOCK_MENU_ROW))
            .min_w_0()
            .max_w_full()
            .overflow_hidden()
            .rounded(px(5.))
            .cursor_pointer()
            .hover(move |style| style.bg(p.line))
            .on_click(move |_, _, cx| {
                host.update(cx, |host, cx| {
                    host.handle(
                        Action::OpenRecentPath {
                            app_id: app_id.clone(),
                            path: path.clone(),
                        },
                        cx,
                    )
                })
            })
            .child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .child(crate::file_icons::icon(
                        Some(&recent.path),
                        recent.path.is_dir(),
                        &[],
                        16.,
                        0.,
                    )),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .max_w(px(120.))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_size(px(13.))
                    .text_color(p.fg)
                    .child(recent.name.clone()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_size(px(11.))
                    .text_color(p.muted)
                    .child(recent.parent.clone()),
            )
            .into_any_element()
    }

    /// A small control in a preview card's header. It stops the click before
    /// the card's focus handler so closing or minimizing never also focuses.
    fn card_action(
        &self,
        id: String,
        symbol: &str,
        fallback: &str,
        action: Action,
        p: Palette,
    ) -> AnyElement {
        let host = self.host.clone();
        let selector = id.clone();
        div()
            .id(SharedString::from(id))
            .debug_selector(move || selector.clone())
            .size(px(22.))
            .flex_shrink_0()
            .rounded(px(6.))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(move |style| style.bg(p.fg.opacity(0.12)))
            .child(self.menu_glyph(symbol, fallback, 14., p))
            .on_click(move |_, _, cx| {
                cx.stop_propagation();
                host.update(cx, |host, cx| host.handle(action.clone(), cx))
            })
            .into_any_element()
    }

    /// One window preview card: the app icon, title and per-window controls,
    /// then the thumbnail or an app-icon placeholder for a minimized window.
    /// Clicking the card itself focuses the window.
    fn dock_window_card(
        &self,
        host: &ViewState,
        app: &DockApp,
        window: &clarion_ipc::Window,
        card_width: f32,
        p: Palette,
        thumbnails: bool,
    ) -> AnyElement {
        let card_height = if thumbnails {
            crate::app::panels::dock_card_height(card_width)
        } else {
            crate::app::panels::dock_text_card_height()
        };
        let thumbnail_width = (card_width
            - 2. * (crate::app::panels::DOCK_CARD_PAD + crate::app::panels::DOCK_CARD_BORDER))
            .max(0.);
        let thumbnail_height = thumbnail_width / crate::app::panels::DOCK_CARD_ASPECT;
        let minimized = window.is_minimized;
        let title = window.title.clone().unwrap_or_else(|| app.name.clone());
        let window_id = window.id;
        let host_handle = self.host.clone();
        let focus_action = Action::Focus(window_id);
        let mut header = div()
            .flex()
            .items_center()
            .gap(px(6.))
            .h(px(crate::app::panels::DOCK_CARD_HEADER))
            .child(div().flex_shrink_0().flex().items_center().child(self.icon(
                app.icon.clone(),
                16.,
                p,
            )))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .text_size(px(12.))
                    .text_color(p.fg)
                    .debug_selector(move || format!("dock-card-title-{}", window_id))
                    .child(title),
            );
        if minimized {
            header = header.child(self.card_action(
                format!("restore-{}", window_id),
                "window-restore-symbolic",
                "window-restore",
                Action::Focus(window_id),
                p,
            ));
        } else {
            header = header.child(self.card_action(
                format!("minimize-{}", window_id),
                "window-minimize-symbolic",
                "window-minimize",
                Action::Minimize(window_id),
                p,
            ));
        }
        header = header.child(self.card_action(
            format!("close-{}", window_id),
            "window-close-symbolic",
            "window-close",
            Action::CloseWindow(window_id),
            p,
        ));

        let mut thumbnail = div()
            .w(px(thumbnail_width))
            .h(px(thumbnail_height))
            .rounded(px(5.))
            .overflow_hidden()
            .bg(p.fg.opacity(0.05))
            .flex()
            .items_center()
            .justify_center();
        if minimized {
            // A minimized window has no live frames. Always show the icon
            // placeholder, even if an older thumbnail is still cached.
            thumbnail = thumbnail.child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(4.))
                    .debug_selector(move || format!("dock-card-placeholder-{}", window_id))
                    .child(self.icon(app.icon.clone(), 30., p))
                    .child(
                        div()
                            .text_size(px(10.))
                            .text_color(p.fg.opacity(0.62))
                            .child("已最小化"),
                    ),
            );
        } else if let Some(image) = host.thumbnails.get(&window_id) {
            thumbnail = thumbnail.child(
                img(image.clone())
                    .size_full()
                    .object_fit(ObjectFit::Contain)
                    .debug_selector(move || format!("dock-card-image-{}", window_id)),
            );
        } else {
            let mut placeholder = div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(4.))
                .debug_selector(move || format!("dock-card-placeholder-{}", window_id))
                .child(self.icon(app.icon.clone(), 30., p));
            if !host.thumbnails_unavailable {
                placeholder = placeholder.child(
                    div()
                        .text_size(px(10.))
                        .text_color(p.fg.opacity(0.45))
                        .child("正在获取预览"),
                );
            }
            thumbnail = thumbnail.child(placeholder);
        }

        let mut card = div()
            .id(SharedString::from(format!("dock-card-{}", window_id)))
            .debug_selector(move || format!("dock-card-{}", window_id))
            .w(px(card_width))
            .h(px(card_height))
            .p(px(crate::app::panels::DOCK_CARD_PAD))
            .rounded(px(8.))
            .flex()
            .flex_col()
            .gap(px(crate::app::panels::DOCK_CARD_INNER_GAP))
            .bg(p.card)
            .border_1()
            .border_color(p.line)
            .overflow_hidden()
            .cursor_pointer()
            .hover(move |s| s.bg(p.line))
            .on_click(move |_, _, cx| {
                host_handle.update(cx, |host, cx| host.handle(focus_action.clone(), cx))
            })
            .child(header);
        if thumbnails {
            card = card.child(thumbnail);
        }
        card.into_any_element()
    }

    fn panel(
        &mut self,
        host: &ViewState,
        p: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.folder_fan_active = false;
        self.panel_frost = None;
        self.panel_frost_radius = None;
        let panel = host.panel.clone().unwrap_or(Panel::Apps);
        if self.folder_drag_layer && matches!(&panel, Panel::DockFolder { .. }) {
            return div()
                .size_full()
                .debug_selector(|| "folder-drag-layer".into())
                .into_any_element();
        }
        match &panel {
            Panel::Apps => return self.macos_launchpad(host, p, window, cx),
            Panel::Preferences => return self.macos_preferences(host, p),
            Panel::Notifications => return self.macos_notifications(host, p, window, cx),
            _ => {}
        }
        let viewport = window.viewport_size();
        let (width, height) = (f32::from(viewport.width), f32::from(viewport.height));
        // Menus read tighter than dashboards, so they use a smaller radius.
        let menu = matches!(
            &panel,
            Panel::Dock(_)
                | Panel::Tray(_)
                | Panel::System
                | Panel::DockFolder { .. }
                | Panel::DockFolderMenu { .. }
        );
        // A Dock menu and its overflow drawer are modal: the window covers the
        // whole output so a click outside the visible popup can dismiss it, and
        // the placement reports where the visible popup sits inside that window.
        // The bar popups (tray menus, control center, recent clipboard) share
        // that arrangement so clicking anywhere else on screen dismisses them.
        let modal = matches!(
            &panel,
            Panel::Dock(_)
                | Panel::DockOverflow { .. }
                | Panel::DockFolder { .. }
                | Panel::DockFolderMenu { .. }
                | Panel::Controls
                | Panel::Battery
                | Panel::Recent
                | Panel::Spotlight
                | Panel::Tray(_)
                | Panel::System
                | Panel::About
                | Panel::Info { .. }
                | Panel::OpenWith { .. }
        );
        let placement = if modal {
            Some(crate::app::panels::placement(host, &panel, width, height))
        } else {
            None
        };
        let arrow = placement.as_ref().and_then(|placement| placement.arrow);
        // A hover-opened Dock menu stays while the pointer is on the tile or
        // inside the card row. The modal surface covers the whole output, so
        // the tile is detected geometrically rather than through the Dock's
        // own hover state. Leaving both starts a short grace that lets the
        // pointer cross the arrow gap into the popup.
        if host.dock_hover_popup {
            if let Panel::Dock(id) = &panel {
                let now = std::time::Instant::now();
                if now.duration_since(self.dock_hover_pulse)
                    >= std::time::Duration::from_millis(150)
                {
                    self.dock_hover_pulse = now;
                    window.request_animation_frame();
                }
                let pointer = window.mouse_position();
                let inside_popup = placement
                    .as_ref()
                    .and_then(|placement| placement.popup)
                    .is_some_and(|rect| rect.contains(&pointer));
                let inside_tile = crate::app::panels::dock_tile_rect(host, id, width, height)
                    .is_some_and(|rect| rect.contains(&pointer));
                // The overlay owns the pointer, so the Dock cannot see when the
                // pointer leaves the tile. Report it, and let the magnifier
                // shrink while the card stays up.
                if window.is_window_hovered() && inside_tile != host.dock_hover_tile {
                    let h = self.host.clone();
                    let over = inside_tile;
                    cx.defer(move |cx| {
                        h.update(cx, |h, cx| h.handle(Action::DockPreviewTile(over), cx))
                    });
                }
                if window.is_window_hovered() && (inside_popup || inside_tile) {
                    self.dock_hover_leave = None;
                } else {
                    let now = std::time::Instant::now();
                    let since = *self.dock_hover_leave.get_or_insert(now);
                    if now.duration_since(since) >= std::time::Duration::from_millis(380) {
                        self.dock_hover_leave = None;
                        let h = self.host.clone();
                        cx.defer(move |cx| h.update(cx, |h, cx| h.handle(Action::Close, cx)));
                    } else {
                        window.request_animation_frame();
                    }
                }
            }
        }
        if let Panel::DockFolder { root } = &panel {
            if placement
                .as_ref()
                .is_some_and(|placement| placement.popup.is_none())
            {
                // The fan layout is a transparent full-output overlay. It is
                // rendered separately from the rectangular list/grid popup.
                return self.dock_folder_fan(host, root, width, height, p, window, cx);
            }
        }
        // The launcher sheet reads larger than the small menus, so it carries
        // a bigger radius; the rest keep their proven values.
        let popup_radius = if matches!(
            panel,
            Panel::Spotlight | Panel::OpenWith { .. } | Panel::About | Panel::Info { .. }
        ) {
            crate::app::panels::SPOTLIGHT_RADIUS
        } else if panel == Panel::Controls || panel == Panel::Battery {
            crate::app::panels::CONTROLS_RADIUS
        } else if menu {
            12.
        } else {
            16.
        };
        let mut body = div()
            .size_full()
            .rounded(px(popup_radius))
            .text_color(p.fg)
            .text_size(px(13.));
        if arrow.is_none() {
            if panel == Panel::Spotlight {
                // The launcher sheet's card is painted by the pop surface, but
                // the body keeps a same-width rim so its content still insets
                // inside the painted border exactly as it did before.
                body = body.border_2().border_color(rgba(0x00000000));
            } else if panel == Panel::Controls {
                // The control center paints its sheet and settings tab as one
                // silhouette, so the body itself stays fill-less.
            } else {
                // A modal popup draws its own outline so the body and the
                // pointer share one fill and one border.
                body = body.bg(p.panel).border_1().border_color(p.rim);
            }
        }
        if panel == Panel::Controls {
            // The control center rides the shared modal popup below.
        } else if panel == Panel::Screenshot {
            let mut tools = div().flex().items_center().gap(px(5.));
            for (id, label, symbol, mode) in [
                ("capture-screen", "整个屏幕", "capture-screen", 1),
                ("capture-window", "当前窗口", "capture-window", 2),
                ("capture-region", "所选部分", "capture-region", 0),
            ] {
                let h = self.host.clone();
                tools = tools.child(
                    div()
                        .id(id)
                        .w(px(96.))
                        .h(px(44.))
                        .rounded(px(7.))
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap(px(2.))
                        .cursor_pointer()
                        .hover(move |s| s.bg(p.line))
                        .child(self.symbol(symbol, 24., p))
                        .child(
                            div()
                                .text_size(px(10.))
                                .line_height(px(12.))
                                .child(menu_text(label.into(), FontWeight::NORMAL, p.fg, cx)),
                        )
                        .on_click(move |_, _, cx| {
                            h.update(cx, |h, cx| h.handle(Action::Screenshot(mode), cx))
                        }),
                );
            }
            return body
                .p(px(10.))
                .flex()
                .items_center()
                .gap(px(8.))
                .child(self.glyph_button("capture-close", "x", Action::Close, p))
                .child(div().w(px(1.)).h(px(28.)).bg(p.line))
                .child(tools)
                .into_any_element();
        }
        // The control center lays its rows out in explicit pixels; the popup's
        // visible rectangle is the only place that knows the width.
        let controls_width = placement
            .as_ref()
            .and_then(|placement| placement.popup)
            .map_or(399., |popup| f32::from(popup.size.width));
        let content = match &panel {
            Panel::Recent => self.recent(host, p, cx),
            Panel::Spotlight => self.spotlight_results(host, p, cx),
            Panel::Controls => self.macos_controls(host, p, controls_width),
            Panel::Battery => self.macos_battery(host, p, window),
            Panel::Tray(_) => self.tray_menu(host, p),
            Panel::System => self.system_menu(host, p),
            Panel::About => self.about_card(host, p),
            Panel::Info { path, title, rows } => self.info_card(path.as_deref(), title, rows, p),
            Panel::OpenWith { path, apps } => self.app_chooser_card(path, apps, p),
            Panel::Dock(id) => self.dock_menu(
                host,
                id,
                p,
                crate::app::panels::dock_menu_available_width(
                    host,
                    f32::from(window.viewport_size().width),
                    f32::from(window.viewport_size().height),
                ),
                host.dock_hover_popup,
            ),
            Panel::DockFolder { .. } => {
                self.dock_folder_content(host, p, f32::from(window.viewport_size().height), cx)
            }
            Panel::DockFolderMenu { path } => self.dock_folder_menu_content(host, path, p),
            Panel::DockOverflow { ids, icon_size } => {
                self.dock_overflow(host, ids, f32::from(*icon_size), p, window, cx)
            }
            _ => unreachable!(),
        };
        body = body.flex().flex_col().gap(px(8.));
        body = if panel == Panel::Controls {
            // The roomier control center keeps more air between its buttons
            // and the sheet they sit on. The top inset clears the settings tab
            // fused above the sheet.
            body.p(px(crate::app::panels::CONTROLS_PADDING)).pt(px(
                crate::app::panels::CONTROLS_SETTINGS_HEIGHT
                    + crate::app::panels::CONTROLS_SETTINGS_GAP
                    + crate::app::panels::CONTROLS_PADDING,
            ))
        } else if panel == Panel::Battery || matches!(panel, Panel::Tray(_) | Panel::System) {
            // The battery popup and menus share the compact surface recipe.
            body.p(px(12.))
        } else if panel == Panel::About
            || matches!(panel, Panel::Info { .. } | Panel::OpenWith { .. })
        {
            // These cards paint their own inner margins.
            body.p(px(0.))
        } else if panel == Panel::Spotlight {
            // The palette's rows keep a real margin around the grid and list,
            // and read a point larger than the menus. The status strip is a
            // full-bleed bottom bar, so the margin lives on the content
            // children instead of the sheet: its divider can then reach both
            // rounded edges.
            body.pt(px(16.)).text_size(px(14.))
        } else {
            body.p(px(10.))
        };
        if panel == Panel::Recent {
            body = body
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .pl(px(4.))
                        .child(menu_text("最近内容".into(), FontWeight::SEMIBOLD, p.fg, cx))
                        .child(self.glyph_button("recent-close", "x", Action::Close, p)),
                )
                .child(
                    div()
                        .h(px(28.))
                        .rounded(px(6.))
                        .bg(p.card)
                        .child(self.input.clone()),
                );
        }
        if panel == Panel::Spotlight {
            // The Applications-sheet header: leading glyph, the bare search
            // line, a round close control, then a hairline. The pill row rides
            // between two hairlines like the reference sheet, and the section
            // header carries the keyboard guide as its trailing note.
            let glyph_path = self.palette_glyph_path();
            let glyph = self.spotlight_glyph(glyph_path, host, window, p);
            body = body
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.))
                        .px(px(24.))
                        .font_weight(FontWeight::MEDIUM)
                        .child(glyph)
                        .child(
                            div()
                                .id("spotlight-search")
                                .flex_1()
                                .min_w_0()
                                .child(self.input.clone()),
                        )
                        .child(
                            // The reference sheet's trailing control. It is a
                            // static mark for now; a later version wires it to
                            // "back to the main search field".
                            div()
                                .debug_selector(|| "spotlight-header-help".to_owned())
                                .child(self.glyph(
                                    &self.themed_glyph_path("help-about-symbolic", "settings.svg"),
                                    34.,
                                    p,
                                )),
                        ),
                )
                .child(
                    div()
                        .h(px(1.))
                        .my(px(3.))
                        .mx(px(24.))
                        .debug_selector(|| "spotlight-rule-search".to_owned())
                        .bg(p.line),
                );
            if let Some(pills) = self.spotlight_pills(host, p, cx) {
                body = body.child(div().px(px(24.)).child(pills)).child(
                    div()
                        .h(px(1.))
                        .my(px(3.))
                        .mx(px(24.))
                        .debug_selector(|| "spotlight-rule-pills".to_owned())
                        .bg(p.line),
                );
            }
            if let Some(error) = &self.palette_error {
                body = body.child(
                    div()
                        .px(px(26.))
                        .text_size(px(12.))
                        .text_color(rgb(0xe5a87f))
                        .child(error.clone()),
                );
            }
        }
        if let Some(error) = &host.error {
            body = body.child(
                div()
                    .text_size(px(11.))
                    .text_color(rgb(0xe5a87f))
                    .child(error.clone()),
            );
        }
        if let Some(placement) = placement.as_ref() {
            let popup = placement
                .popup
                .expect("a modal panel carries its visible rectangle");
            let pw = f32::from(popup.size.width);
            let ph = f32::from(popup.size.height);
            if arrow.is_none() {
                // The battery sheet is a fixed, compact card stack: its height
                // is derived from the rows, so it must not sprout a scrollbar
                // over a point of rounding. The application chooser owns its
                // own list scroll (sharing this handle with an outer scroll
                // would make the inner list refuse to move); other bar
                // dashboards keep the inner scroll so a long list clips
                // instead of growing the window.
                if panel == Panel::Battery || matches!(panel, Panel::OpenWith { .. }) {
                    body = body.child(content);
                } else {
                    let mut scroll = div()
                        .id("panel-scroll")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .track_scroll(&self.scroll);
                    if panel == Panel::Spotlight {
                        // The status strip is full-bleed; the results keep the
                        // sheet's side margin themselves.
                        scroll = scroll.px(px(24.));
                    }
                    body = body.child(scroll.child(content));
                }
            } else {
                body = body.child(content);
            }
            if panel == Panel::Spotlight {
                body = body.child(self.spotlight_status_bar(host, p, cx));
            }
            // A pinned folder zooms out of its Dock tile and folds back into
            // it when the popup closes: the box grows from the tile's centre
            // while the content fades in with it. Every other arrow popup
            // keeps its static entrance.
            let folder_panel =
                matches!(panel, Panel::DockFolder { .. } | Panel::DockOverflow { .. })
                    && arrow.is_some();
            let (folder_reveal, folder_animating) =
                if folder_panel && !host.prefs.reduce_motion && !cfg!(test) {
                    if host.panel_exit {
                        let started = *self
                            .folder_zoom_out
                            .get_or_insert_with(std::time::Instant::now);
                        dock_folder::folder_popup_close_progress(started.elapsed())
                    } else {
                        dock_folder::folder_popup_progress(self.popup_epoch.elapsed())
                    }
                } else {
                    (1., false)
                };
            if folder_animating {
                window.request_animation_frame();
            }
            // Interpolate the visible popup rectangle between the folder tile
            // (the zoom's start) and the resting popup. The content keeps its
            // final coordinates on screen and is clipped by this rectangle, so
            // the box appears to grow out of the tile.
            let zoom_rect = if folder_panel {
                let tile = match &panel {
                    Panel::DockFolder { root } => {
                        crate::app::panels::folder_tile_center(host, root, width, height)
                    }
                    Panel::DockOverflow { .. } => Some(crate::app::panels::overflow_tile_center(
                        host, width, height,
                    )),
                    _ => None,
                };
                tile.map(|(tile_x, tile_y)| {
                    // End the zoom on the folder artwork itself rather than the full Dock
                    // tile box, so the box has visibly landed on the icon before the
                    // surface is released.
                    let start = host.prefs.dock_size as f32 * 0.85;
                    let end_x = f32::from(popup.origin.x) + pw / 2.;
                    let end_y = f32::from(popup.origin.y) + ph / 2.;
                    let center_x = tile_x + (end_x - tile_x) * folder_reveal;
                    let center_y = tile_y + (end_y - tile_y) * folder_reveal;
                    let zoom_w = start + (pw - start) * folder_reveal;
                    let zoom_h = start + (ph - start) * folder_reveal;
                    Bounds::new(
                        point(px(center_x - zoom_w / 2.), px(center_y - zoom_h / 2.)),
                        size(px(zoom_w), px(zoom_h)),
                    )
                })
            } else {
                None
            };
            let mut inner = body;
            if let Some(arrow) = arrow {
                use crate::app::panels::{ArrowEdge, DOCK_ARROW};
                // The content is laid out inside the visible popup, leaving the
                // strip the pointer occupies empty.
                inner = match arrow.edge {
                    ArrowEdge::Bottom => inner
                        .w(px(pw))
                        .h(px((ph - DOCK_ARROW).max(0.)))
                        .absolute()
                        .left(px(0.))
                        .top(px(0.)),
                    ArrowEdge::Left => inner
                        .w(px((pw - DOCK_ARROW).max(0.)))
                        .h(px(ph))
                        .absolute()
                        .left(px(DOCK_ARROW))
                        .top(px(0.)),
                    ArrowEdge::Right => inner
                        .w(px((pw - DOCK_ARROW).max(0.)))
                        .h(px(ph))
                        .absolute()
                        .left(px(0.))
                        .top(px(0.)),
                };
            }
            // The appear/disappear ride: the bar popups fade and sink into
            // place while opening and ride back up while closing, then the
            // Host's release timer frees the surface. Dock menus keep their
            // static entrance; their geometry tests click at settled coords.
            // The painted rectangle's height springs between the placement
            // heights the folding submenus produce, so the whole container
            // rides the internal change instead of snapping.
            let (ride, drawn_h) = if arrow.is_none() {
                let now = self.popup_epoch.elapsed();
                let motion = self.popup_motion.get_or_insert_with(|| {
                    let mut motion = crate::dock_motion::Motion::new(0.);
                    if host.prefs.reduce_motion {
                        motion.snap(1.);
                    } else {
                        motion.retarget(1., now);
                    }
                    motion
                });
                // The entrance springs in; the exit does not retarget that
                // spring to zero. Sampling a critically damped response late
                // leaves several percent of opacity on the frame before the
                // Host's release timer fires, so the card blinked out instead
                // of dissolving. The closing fade is its own fixed-duration
                // ease-out that reaches zero exactly, and it keeps asking for
                // frames until it does.
                let sample = motion.sample(now);
                let mut ride = sample.value;
                let mut animating = sample.active;
                if host.panel_exit {
                    if host.prefs.reduce_motion {
                        ride = 0.;
                    } else {
                        let started = match self.popup_exit_at {
                            Some(started) => started,
                            None => {
                                // A close mid-entrance keeps the opacity it
                                // already reached instead of flashing back up.
                                self.popup_exit_from = ride;
                                self.popup_exit_at = Some(now);
                                now
                            }
                        };
                        let (progress, running) =
                            crate::dock_motion::popup_exit_progress(now.saturating_sub(started));
                        ride = self.popup_exit_from * progress;
                        animating |= running;
                    }
                }
                if animating {
                    window.request_animation_frame();
                }
                let height = self.popup_height_motion.get_or_insert_with(|| {
                    let mut spring = crate::dock_motion::Elastic::new(ph);
                    if host.prefs.reduce_motion {
                        spring.snap(ph);
                    }
                    spring
                });
                if height.target() != ph {
                    if host.prefs.reduce_motion {
                        height.snap(ph);
                    } else {
                        height.retarget(ph, now);
                    }
                }
                let sprung = height.sample(now);
                if sprung.active {
                    window.request_animation_frame();
                }
                (ride.clamp(0., 1.), sprung.value.max(24.))
            } else {
                (1., ph)
            };
            // A hovered Dock tile's preview rises out of the Dock edge: the
            // card starts a little closer to the tile, fades in and lands with
            // a short overshoot. Closing runs the same path backwards. Every
            // other arrow popup keeps its static entrance, and geometry tests
            // settle it immediately.
            let dock_preview = host.dock_hover_popup && matches!(&panel, Panel::Dock(_));
            let preview = if dock_preview {
                if host.panel_exit {
                    let started = *self
                        .popup_exit_at
                        .get_or_insert_with(|| self.popup_epoch.elapsed());
                    let (progress, running) = crate::dock_motion::popup_exit_progress(
                        self.popup_epoch.elapsed().saturating_sub(started),
                    );
                    if running {
                        window.request_animation_frame();
                    }
                    progress
                } else if !host.prefs.reduce_motion && !cfg!(test) {
                    let (progress, running) =
                        crate::dock_motion::dock_preview_open_progress(self.popup_epoch.elapsed());
                    if running {
                        window.request_animation_frame();
                    }
                    progress
                } else {
                    1.
                }
            } else {
                1.
            };
            // A submenu card mid-fade needs its own frames even after the
            // popup ride has settled.
            if self
                .submenu_motion
                .borrow()
                .values()
                .any(|(start, motion)| motion.sample(start.elapsed()).active)
            {
                window.request_animation_frame();
            }
            // A hover preview swaps to its action menu on a right-click, so the
            // action list is reachable without dismissing the preview first.
            // The tile rect lets an outside right-click still dismiss it.
            let preview_dock = if host.dock_hover_popup {
                match &panel {
                    Panel::Dock(id) => crate::app::panels::dock_tile_rect(host, id, width, height)
                        .map(|tile| (id.clone(), tile)),
                    _ => None,
                }
            } else {
                None
            };
            // A fullscreen invisible catcher dismisses the panel on a click
            // outside the visible popup. It is an earlier sibling, so the popup
            // wins the hit test and clicks inside never reach it.
            let h = self.host.clone();
            let backdrop = div()
                .id("dock-menu-backdrop")
                .absolute()
                .left(px(0.))
                .top(px(0.))
                .w(px(width))
                .h(px(height))
                .bg(rgba(0x00000001));
            // The About and Info cards are dismissed by their own close
            // control only: an outside click stays a click on the backdrop.
            let pinned = matches!(
                panel,
                Panel::About | Panel::Info { .. } | Panel::OpenWith { .. }
            );
            let backdrop = if pinned {
                backdrop
            } else {
                let backdrop = backdrop.on_mouse_down(MouseButton::Left, move |_, _, cx| {
                    h.update(cx, |h, cx| h.handle(Action::Close, cx))
                });
                let h = self.host.clone();
                match &preview_dock {
                    Some((id, tile)) => {
                        let id = id.clone();
                        let tile = *tile;
                        let output = self.output.clone();
                        backdrop.on_mouse_down(MouseButton::Right, move |event, _, cx| {
                            // A right-click on the previewed tile opens its
                            // action menu; anywhere else still dismisses.
                            if tile.contains(&event.position) {
                                h.update(cx, |h, cx| {
                                    h.handle(
                                        Action::on_output(
                                            output.clone(),
                                            Action::Panel(Panel::Dock(id.clone())),
                                        ),
                                        cx,
                                    )
                                })
                            } else {
                                h.update(cx, |h, cx| h.handle(Action::Close, cx))
                            }
                        })
                    }
                    None => backdrop.on_mouse_down(MouseButton::Right, move |_, _, cx| {
                        h.update(cx, |h, cx| h.handle(Action::Close, cx))
                    }),
                }
            };
            let backdrop = if panel == Panel::Spotlight {
                // The launcher sheet dims the desktop behind it and rides the
                // same appear motion as the popup.
                backdrop.bg(p.scrim).opacity(ride)
            } else {
                backdrop
            };
            let overlay = div().id("panel-hover-surface").relative().size_full();
            // Only a hover-opened Dock menu needs pointer-driven re-renders;
            // adding these to every panel would repaint Spotlight, Preferences
            // and the bar menus on every mouse move.
            let overlay = if host.dock_hover_popup && matches!(&panel, Panel::Dock(_)) {
                overlay
                    .on_mouse_move(cx.listener(|_, _, _, cx| cx.notify()))
                    .on_hover(cx.listener(|_, _, _, cx| cx.notify()))
            } else {
                overlay
            }
            .child(backdrop);
            // The zooming folder draws a smaller box and clips the popup
            // content inside it; every other popup draws at its resting rect.
            // The launcher sheet also keeps its resting rectangle and springs
            // the whole card up from below, so its content moves with it.
            let resting =
                zoom_rect.unwrap_or_else(|| Bounds::new(popup.origin, size(px(pw), px(drawn_h))));
            // The launcher pops up as one unit: the card keeps its resting
            // size and the whole rectangle rides a spring from below. Nothing
            // is scaled, so the content is never revealed through a clip.
            let spotlight_pop = if panel == Panel::Spotlight
                && !host.panel_exit
                && !host.prefs.reduce_motion
                && !cfg!(test)
            {
                let (progress, running) =
                    crate::dock_motion::spotlight_pop_progress(self.popup_epoch.elapsed());
                if running {
                    window.request_animation_frame();
                }
                progress
            } else {
                1.
            };
            let box_rect = resting;
            let box_w = f32::from(box_rect.size.width);
            let box_h = f32::from(box_rect.size.height);
            let content_offset = point(
                px(f32::from(popup.origin.x) - f32::from(box_rect.origin.x)),
                px(f32::from(popup.origin.y) - f32::from(box_rect.origin.y)),
            );
            let content_height = if zoom_rect.is_some() { ph } else { drawn_h };
            let preview_alpha = if dock_preview {
                preview.clamp(0., 1.)
            } else {
                1.
            };
            // The painted box slides with the ride: the hover preview rises
            // from the tile side, while a bar popup sinks a few pixels from its
            // resting top and back. The frosted shape has to move with it or a
            // blurred strip sits beside the card mid-animation. The launcher
            // sheet springs up from below as a whole.
            let (slide_x, slide_y) = if panel == Panel::Spotlight {
                (
                    0.,
                    (1. - spotlight_pop) * crate::app::panels::SPOTLIGHT_POP_RISE,
                )
            } else if dock_preview {
                // Slide along the arrow so a side Dock pops out sideways.
                let distance = (1. - preview) * 18.;
                match arrow.map(|arrow| arrow.edge) {
                    Some(crate::app::panels::ArrowEdge::Left) => (-distance, 0.),
                    Some(crate::app::panels::ArrowEdge::Right) => (distance, 0.),
                    _ => (0., distance),
                }
            } else {
                (0., (1. - ride) * -8.)
            };
            // Blur is binary — a region cannot fade — so the compositor masks it
            // by the surface's own per-pixel alpha; it therefore arrives and
            // leaves exactly with the painted card instead of needing shell-side
            // gates. Folders keep their reveal gate, since the frosted box must
            // not shrink into the icon's silhouette while the fan retracts.
            let frost_rect = Bounds::new(
                point(
                    box_rect.origin.x + px(slide_x),
                    box_rect.origin.y + px(slide_y),
                ),
                box_rect.size,
            );
            let frost_visible = if folder_panel {
                // The blurred box belongs to the zoom from its first visible
                // frame to its last: dropping it earlier would make the popup
                // disappear while the box is still much larger than the icon.
                folder_reveal >= 0.02
            } else {
                true
            };
            self.panel_frost = frost_visible.then_some(frost_rect);
            if panel == Panel::Spotlight {
                // The sheet's corners shrink and swell with the box; the
                // compositor mask uses the radius painted this frame.
                self.panel_frost_radius = frost_visible.then_some(popup_radius);
            }
            let mut surfaced = div()
                .absolute()
                .left(box_rect.origin.x + px(slide_x))
                // The hover preview rises from the tile side and a bar popup
                // sinks a little from its resting top, both settling on zero.
                .top(box_rect.origin.y + px(slide_y))
                .w(px(box_w))
                .h(px(box_h))
                .relative()
                .overflow_hidden()
                // A closing folder stays opaque all the way down to its icon:
                // fading with the reveal made it dissolve at a large size
                // instead of landing on the tile.
                .opacity(
                    ride * preview_alpha
                        * if host.panel_exit && folder_panel {
                            1.
                        } else {
                            (folder_reveal * 2.5).clamp(0., 1.)
                        },
                )
                // The catcher covers the whole output, so a click inside the
                // visible popup must not also reach it.
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_mouse_up(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_mouse_up(MouseButton::Right, |_, _, cx| cx.stop_propagation());
            // Inside a hover preview a right-click swaps it for the same app's
            // action menu; the catcher must not see the press either way.
            match &preview_dock {
                Some((id, _)) => {
                    let h = self.host.clone();
                    let id = id.clone();
                    let output = self.output.clone();
                    surfaced = surfaced.on_mouse_down(MouseButton::Right, move |_, _, cx| {
                        cx.stop_propagation();
                        h.update(cx, |h, cx| {
                            h.handle(
                                Action::on_output(
                                    output.clone(),
                                    Action::Panel(Panel::Dock(id.clone())),
                                ),
                                cx,
                            )
                        });
                    });
                }
                None => {
                    surfaced = surfaced
                        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation());
                }
            }
            if panel == Panel::Spotlight {
                // The card's fill and rim sit behind the content at the
                // resting size; the whole surface, not a clip, carries the
                // entrance motion.
                let radius = crate::app::panels::SPOTLIGHT_RADIUS;
                surfaced = surfaced.child(
                    div()
                        .absolute()
                        .left(px(0.))
                        .top(px(0.))
                        .w(px(box_w))
                        .h(px(box_h))
                        .rounded(px(radius))
                        .bg(p.panel)
                        .border_2()
                        .border_color(p.fg.opacity(0.09)),
                );
            }
            if let Some(arrow) = arrow {
                surfaced = surfaced.child(popup_shape(arrow, box_w, box_h, p));
            }
            if panel == Panel::Controls {
                // One fill and one border for the sheet and its tab: separate
                // elements would leave a seam where the tab meets the sheet.
                surfaced = surfaced.child(control_center_shape(box_w, box_h, p));
            }
            let content = div()
                .absolute()
                .left(content_offset.x)
                .top(content_offset.y)
                .w(px(pw))
                .h(px(content_height))
                .relative()
                .child(inner);
            let mut surfaced = surfaced.child(content);
            if panel == Panel::Controls {
                // The tab's hit target rides above the sheet content.
                let tab_w = crate::app::panels::CONTROLS_SETTINGS_WIDTH;
                surfaced = surfaced.child(
                    div()
                        .absolute()
                        .left(px((box_w - tab_w) / 2.))
                        .top(px(0.))
                        .child(self.controls_settings_capsule(p)),
                );
            }
            return overlay.child(surfaced).into_any_element();
        }
        body.child(
            div()
                .id("panel-scroll")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .track_scroll(&self.scroll)
                .child(content),
        )
        .into_any_element()
    }
}
impl Render for ShellView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(test)]
        {
            self.render_count += 1;
        }
        self.cache_images(cx);
        let snapshot = self.state.clone();
        let host = snapshot.as_ref();
        let p = Palette::new(host);
        let width = f32::from(window.viewport_size().width);
        let height = f32::from(window.viewport_size().height);
        let content = match self.kind {
            Surface::Bar => {
                // Only the scrimmed bar borrows the compositor frost; a clear
                // bar must not freeze a band of the wallpaper. Repaints skip
                // the platform call when the backdrop has not changed.
                let appearance = bar_appearance(host.prefs.bar_background);
                if self.bar_appearance != Some(appearance) {
                    window.set_background_appearance(appearance);
                    self.bar_appearance = Some(appearance);
                }
                self.bar(host, p, width, window, cx)
            }
            Surface::Dock => self.macos_dock(host, p, window, cx),
            Surface::Panel => self.panel(host, p, window, cx),
            Surface::LauncherMenu => self.launcher_menu_surface(host, p, width, height, cx),
            Surface::SpotlightMenu => self.spotlight_menu_surface(host, p, width, height, cx),
            Surface::Auth => polkit::auth_surface(self, host, p, width, height, window, cx),
            Surface::Toast(id) => {
                if let Some(item) = host.notifications.iter().find(|n| n.id == id) {
                    self.macos_toast(item, host, p, window, cx)
                } else {
                    div().into_any_element()
                }
            }
            Surface::DockEdge => {
                let host = self.host.clone();
                div()
                    .id("dock-edge")
                    .size_full()
                    .bg(rgba(0x00000001))
                    .on_hover(move |hovered, _, cx| {
                        let host = host.clone();
                        let hovered = *hovered;
                        cx.defer(move |cx| {
                            host.update(cx, |host, cx| {
                                host.handle(Action::DockEdgeHover(hovered), cx)
                            })
                        });
                    })
                    .into_any_element()
            }
        };
        let menu_card = self.launcher_menu_card(host, width, height);
        // Notifications set their regions after layout, when wrapped card
        // heights and the clamped scroll offset are available.
        let modal = matches!(
            host.panel,
            Some(
                Panel::Dock(_)
                    | Panel::DockOverflow { .. }
                    | Panel::DockFolder { .. }
                    | Panel::DockFolderMenu { .. }
                    | Panel::Controls
                    | Panel::Battery
                    | Panel::Recent
                    | Panel::Spotlight
                    | Panel::Tray(_)
                    | Panel::System
                    | Panel::About
                    | Panel::Info { .. }
                    | Panel::OpenWith { .. }
            )
        );
        if matches!(self.kind, Surface::SpotlightMenu) {
            // Only the card is frosted; the full-output backdrop stays clear
            // so the sheet behind it keeps its own glass.
            let full = vec![Bounds::new(
                point(px(0.), px(0.)),
                size(px(width), px(height)),
            )];
            let regions = if p.frosted() {
                self.spotlight_menu_rect(host, width, height)
                    .map(|card| {
                        let mut regions = rounded_region(
                            f32::from(card.size.width),
                            f32::from(card.size.height),
                            11.,
                        );
                        translate_regions(
                            &mut regions,
                            f32::from(card.origin.x),
                            f32::from(card.origin.y),
                        );
                        regions
                    })
                    .unwrap_or_default()
            } else {
                Vec::new()
            };
            window.set_glass_region(Some(&regions));
            window.set_input_region(Some(&full));
        } else if matches!(self.kind, Surface::Auth) {
            // The dialog is semi-transparent: the compositor blurs exactly the
            // card's rounded rectangle, while the full-output catcher keeps the
            // surface modal. The scrim stays clear so the wallpaper and the
            // panel behind it remain visible around the prompt.
            let full = vec![Bounds::new(
                point(px(0.), px(0.)),
                size(px(width), px(height)),
            )];
            let regions = if p.frosted() {
                let (card_width, card_height) = polkit::auth_card_size(host, width);
                let mut regions = rounded_region(card_width, card_height, polkit::AUTH_RADIUS);
                translate_regions(
                    &mut regions,
                    (width - card_width) / 2.,
                    (height - card_height) / 2.,
                );
                regions
            } else {
                Vec::new()
            };
            window.set_glass_region(Some(&regions));
            window.set_input_region(Some(&full));
        } else if matches!(self.kind, Surface::LauncherMenu) {
            // The menu window is transparent except for its card: the catcher
            // covers the output for clicks, the frost only the card itself.
            let full = vec![Bounds::new(
                point(px(0.), px(0.)),
                size(px(width), px(height)),
            )];
            let regions = menu_card
                .filter(|_| p.frosted())
                .map(card_frost_region)
                .unwrap_or_default();
            window.set_glass_region(Some(&regions));
            window.set_input_region(Some(&full));
        } else if matches!(self.kind, Surface::Panel)
            && host.panel != Some(Panel::Notifications)
            && modal
        {
            // A modal Dock popup covers the whole output so it can catch a click
            // anywhere outside the visible popup. Frost only the popup itself,
            // never the transparent catcher, so the rest of the screen stays
            // untouched.
            let full = vec![Bounds::new(
                point(px(0.), px(0.)),
                size(px(width), px(height)),
            )];
            // Set the frost region first so the background effect never falls
            // back to blurring the whole fullscreen window for a frame.
            if !p.frosted() || self.folder_drag_layer {
                window.set_glass_region(Some(&[]));
            } else if let Some(panel) = host.panel.as_ref() {
                let placement = crate::app::panels::placement(host, panel, width, height);
                if placement.popup.is_some() {
                    // Frost the popup's actual outline. A plain rectangle would
                    // blur the transparent corners and the strip beside the
                    // pointer wedge, leaving a rectangular halo around it. The
                    // region's radius must match the painted radius — a squarer
                    // region lets the blur poke past the rounded corners. The
                    // launcher sheet keeps its resting radius while it springs
                    // into place, so the mask uses the same value.
                    let resting_radius = if matches!(
                        panel,
                        Panel::Spotlight
                            | Panel::OpenWith { .. }
                            | Panel::About
                            | Panel::Info { .. }
                    ) {
                        crate::app::panels::SPOTLIGHT_RADIUS
                    } else if matches!(panel, Panel::Controls | Panel::Battery) {
                        crate::app::panels::CONTROLS_RADIUS
                    } else {
                        POPUP_RADIUS
                    };
                    let radius = self.panel_frost_radius.unwrap_or(resting_radius);
                    // Follow the rect the panel painted this frame. The
                    // compositor masks the blur by this surface's own alpha, so
                    // reporting the region for the whole fade is safe: it
                    // disappears with the card instead of lingering.
                    let regions = if matches!(panel, Panel::Controls) {
                        // The tab, waist and sheet are three pieces of one
                        // outline; a single rounded rect would frost the air
                        // beside the tab and the sheet's upper corners.
                        self.panel_frost
                            .map(control_center_frost_regions)
                            .unwrap_or_default()
                    } else {
                        self.panel_frost
                            .map(|rect| popup_region(placement.arrow, rect, radius))
                            .unwrap_or_default()
                    };
                    window.set_glass_region(Some(&regions));
                } else if !matches!(panel, Panel::DockFolder { .. }) {
                    // `None` falls back to the full input region in the
                    // compositor, which would blur the whole output. Panels
                    // without a visible rectangle advertise an empty frost
                    // region — except the fan, which paints its own regions
                    // while rendering and must not be wiped here.
                    window.set_glass_region(Some(&[]));
                }
            }
            // A native drag must be able to target the application under the
            // pointer, so the fullscreen catcher shrinks to the popup itself.
            // Keeping the visible rect (instead of an empty region) means a
            // file dropped back onto the popup is caught here rather than
            // falling through to the window the popup covers.
            if self.native_drag {
                let popup_rect = if matches!(host.panel, Some(Panel::DockFolder { .. })) {
                    self.panel_frost.or(self.folder_fan_region)
                } else {
                    self.panel_frost
                };
                window.set_input_region(Some(popup_rect.as_slice()));
            } else {
                window.set_input_region(Some(&full));
            }
        } else if matches!(self.kind, Surface::Panel) && host.panel != Some(Panel::Notifications) {
            let is_apps = host.panel == Some(Panel::Apps);
            let (x, y, w, h, radius) = if is_apps {
                (0., 0., width, height, 0.)
            } else if matches!(host.panel, Some(Panel::Tray(_))) {
                (0., 0., width, height, 12.)
            } else {
                (0., 0., width, height, 16.)
            };
            let mut regions = if is_apps {
                macos_launchpad::backdrop_regions(width, height)
            } else {
                rounded_region(w, h, radius)
            };
            for region in &mut regions {
                region.origin.x += px(x);
                region.origin.y += px(y);
            }
            // For non-modal panels the input shape already follows the visible
            // container. Mirror it explicitly so the frost preference can also
            // switch the compositor effect off without falling back to a
            // full-window blur.
            if p.frosted() {
                window.set_glass_region(Some(&regions));
            } else {
                window.set_glass_region(Some(&[]));
            }
            window.set_input_region(Some(&regions));
        }
        if self.native_drag {
            // The platform reports the end of the drag the popup started: the
            // surface has to give the keyboard back and close like any other
            // one-shot panel, otherwise the drop target stays unfocused.
            let view = cx.entity().downgrade();
            window.on_mouse_event(
                move |_: &FileDragEndedEvent, _: DispatchPhase, window, cx| {
                    view.update(cx, |this, cx| this.finish_native_drag(window, cx))
                        .ok();
                },
            );
        }
        let surface = div()
            .id("clarion-surface")
            .size_full()
            .font_family(shell_font(cx))
            .text_color(p.fg)
            .key_context("ClarionPanel")
            .track_focus(&self.focus)
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                if this.folder_drag_layer {
                    this.forward_drag_move(event.position, event.modifiers, window, cx);
                }
                if let Some(drag) = this.notification_drag.as_mut() {
                    drag.dx = f32::from(event.position.x - drag.start.x);
                    drag.dy = f32::from(event.position.y - drag.start.y);
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, event: &MouseUpEvent, window, cx| {
                    this.finish_folder_drag_layer(event.position, event.modifiers, window, cx);
                    if let Some(drag) = this.notification_drag.take() {
                        let dismissed =
                            drag.dx.abs().max(drag.dy.abs()) >= macos_notifications::DISMISS_DRAG;
                        this.notification_drag_dismissed.set(dismissed);
                        if dismissed {
                            this.invoke(
                                Action::Service(services::Command::DismissNotification(drag.id)),
                                cx,
                            );
                        }
                        cx.notify();
                    }
                }),
            )
            .on_action(cx.listener(|this, _: &Dismiss, window, cx| {
                if this.input.read(cx).has_preedit() {
                    return;
                }
                if matches!(
                    this.state.panel,
                    Some(Panel::About) | Some(Panel::Info { .. })
                ) {
                    // These cards close through their own control only.
                    return;
                }
                if matches!(this.state.panel, Some(Panel::OpenWith { .. })) {
                    // The app chooser behaves like Spotlight: the first Escape
                    // clears the search, the next one closes the sheet.
                    if this.query.is_empty() {
                        this.invoke(Action::Close, cx);
                    } else {
                        this.palette_set_query(String::new(), cx);
                    }
                    return;
                }
                if matches!(this.kind, Surface::Auth) {
                    this.invoke(Action::AuthCancel, cx);
                    return;
                }
                if this.spotlight_menu_open || this.state.spotlight_menu_open {
                    // The action card is the topmost layer; the draft and the
                    // selection underneath are untouched.
                    this.spotlight_close_actions(cx);
                    return;
                }
                if this.launcher_menu.is_some() {
                    // The menu is its own surface: escape folds it away and
                    // leaves the launcher and its draft alone.
                    this.invoke(Action::CloseMenu, cx);
                    return;
                }
                if this.state.panel == Some(Panel::Spotlight) {
                    // The palette unwinds before it closes: leave a tool or the
                    // `>` command editor, then clear the draft.
                    let stacked = this.palette.tool.is_some()
                        || (this.palette.mode == Mode::Commands && this.palette.parent.is_some());
                    if stacked {
                        let host = this.state.clone();
                        this.palette_pop(&host, cx);
                        return;
                    }
                    if !this.query.is_empty() {
                        this.palette_error = None;
                        this.palette_set_query(String::new(), cx);
                        cx.notify();
                        return;
                    }
                    this.invoke(Action::Close, cx);
                    return;
                }
                if this.folder_drag_layer {
                    cx.stop_active_drag(window);
                    this.close_folder_now(cx);
                } else if this.folder_fan_active {
                    this.dismiss_folder_fan(cx)
                } else {
                    this.invoke(Action::Close, cx)
                }
            }))
            .on_action(cx.listener(|this, _: &Activate, _, cx| {
                if this.input.read(cx).has_preedit() || matches!(this.kind, Surface::LauncherMenu) {
                    return;
                }
                if matches!(this.kind, Surface::Auth) {
                    this.auth_submit(cx);
                    return;
                }
                if matches!(this.state.panel, Some(Panel::OpenWith { .. })) {
                    this.app_chooser_activate(cx);
                    return;
                }
                if this.state.panel == Some(Panel::Spotlight) {
                    if this.spotlight_menu_open || this.state.spotlight_menu_open {
                        this.invoke(Action::SpotlightMenuActivate, cx);
                        return;
                    }
                    let host = this.state.clone();
                    this.palette_activate(&host, false, cx);
                    return;
                }
                let id = match this.state.panel {
                    Some(Panel::Apps) => this
                        .state
                        .catalog
                        .search(&this.query)
                        .get(this.selection)
                        .map(|a| a.id.clone()),
                    _ => None,
                };
                if let Some(id) = id {
                    this.invoke(Action::Launch(id), cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ActivateKeepOpen, _, cx| {
                if this.input.read(cx).has_preedit() || matches!(this.kind, Surface::LauncherMenu) {
                    return;
                }
                if this.state.panel == Some(Panel::Spotlight) {
                    if this.spotlight_menu_open || this.state.spotlight_menu_open {
                        this.invoke(Action::SpotlightMenuActivate, cx);
                        return;
                    }
                    let host = this.state.clone();
                    this.palette_activate(&host, true, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &PaletteSearch, _, cx| {
                if this.state.panel == Some(Panel::Spotlight) && !this.input.read(cx).has_preedit()
                {
                    this.palette_switch_mode(Mode::Search, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &PaletteApps, _, cx| {
                if this.state.panel == Some(Panel::Spotlight) && !this.input.read(cx).has_preedit()
                {
                    this.palette_switch_mode(Mode::Apps, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &PaletteCommands, _, cx| {
                if this.state.panel == Some(Panel::Spotlight) && !this.input.read(cx).has_preedit()
                {
                    this.palette_switch_mode(Mode::Commands, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &PaletteWallpapers, _, cx| {
                if this.state.panel == Some(Panel::Spotlight) && !this.input.read(cx).has_preedit()
                {
                    this.palette_switch_mode(Mode::Wallpapers, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &PaletteClipboard, _, cx| {
                if this.state.panel == Some(Panel::Spotlight) && !this.input.read(cx).has_preedit()
                {
                    this.palette_switch_mode(Mode::Clipboard, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &PaletteFiles, _, cx| {
                if this.state.panel == Some(Panel::Spotlight) && !this.input.read(cx).has_preedit()
                {
                    this.palette_switch_mode(Mode::Files, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &PaletteNextMode, _, cx| {
                if this.state.panel == Some(Panel::Spotlight) && !this.input.read(cx).has_preedit()
                {
                    this.palette_cycle_mode(true, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &PalettePreviousMode, _, cx| {
                if this.state.panel == Some(Panel::Spotlight) && !this.input.read(cx).has_preedit()
                {
                    this.palette_cycle_mode(false, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &PaletteReveal, _, cx| {
                if this.state.panel == Some(Panel::Spotlight) && !this.input.read(cx).has_preedit()
                {
                    let host = this.state.clone();
                    this.palette_reveal_selected(&host, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &PaletteActions, _, cx| {
                if this.state.panel == Some(Panel::Spotlight) && !this.input.read(cx).has_preedit()
                {
                    this.spotlight_toggle_actions(cx);
                }
            }))
            .on_action(cx.listener(|this, _: &PaletteClipboardText, _, cx| {
                if !this.input.read(cx).has_preedit() {
                    this.palette_clipboard_shortcut(spotlight::ClipboardFilter::Text, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &PaletteClipboardImage, _, cx| {
                if !this.input.read(cx).has_preedit() {
                    // The key serves both bodies; each handler ignores the
                    // other mode.
                    this.palette_clipboard_shortcut(spotlight::ClipboardFilter::Image, cx);
                    this.palette_file_shortcut(spotlight::FileFilter::Image, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &PaletteClipboardFiles, _, cx| {
                if !this.input.read(cx).has_preedit() {
                    this.palette_clipboard_shortcut(spotlight::ClipboardFilter::Files, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &PaletteClipboardLayout, _, cx| {
                if !this.input.read(cx).has_preedit() {
                    if this.state.panel == Some(Panel::Spotlight)
                        && this.palette.mode == Mode::Clipboard
                    {
                        let host = this.state.clone();
                        this.palette_toggle_clipboard_layout(&host, cx);
                    }
                    // `Alt+D` is also the file body's document filter.
                    this.palette_file_shortcut(spotlight::FileFilter::Document, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &PaletteFileImage, _, cx| {
                if !this.input.read(cx).has_preedit() {
                    this.palette_file_shortcut(spotlight::FileFilter::Image, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &PaletteFileVideo, _, cx| {
                if !this.input.read(cx).has_preedit() {
                    this.palette_file_shortcut(spotlight::FileFilter::Video, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &PaletteFileAudio, _, cx| {
                if !this.input.read(cx).has_preedit() {
                    this.palette_file_shortcut(spotlight::FileFilter::Audio, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &PaletteFileDocument, _, cx| {
                if !this.input.read(cx).has_preedit() {
                    this.palette_file_shortcut(spotlight::FileFilter::Document, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &PaletteFileFolder, _, cx| {
                if !this.input.read(cx).has_preedit() {
                    this.palette_file_shortcut(spotlight::FileFilter::Folder, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &PaletteFileArchive, _, cx| {
                if !this.input.read(cx).has_preedit() {
                    this.palette_file_shortcut(spotlight::FileFilter::Archive, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &Previous, window, cx| {
                if !this.input.read(cx).has_preedit() {
                    if this.state.panel == Some(Panel::Spotlight)
                        && (this.spotlight_menu_open || this.state.spotlight_menu_open)
                    {
                        if matches!(this.kind, Surface::SpotlightMenu) {
                            let host = this.state.clone();
                            this.spotlight_step_actions(&host, false, cx);
                        } else {
                            this.invoke(Action::SpotlightMenuStep(false), cx);
                        }
                        return;
                    }
                    let before = this.selection;
                    this.selection = this.selection.saturating_sub(1);
                    this.launchpad_note_page_change(before, window);
                    if this.state.panel == Some(Panel::Spotlight) {
                        this.palette_note_slash_navigation();
                        this.palette_selection_into_view(&this.state);
                    } else if matches!(this.state.panel, Some(Panel::OpenWith { .. })) {
                        this.app_chooser_selection_into_view();
                    }
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|this, _: &Next, window, cx| {
                if !this.input.read(cx).has_preedit() {
                    if this.state.panel == Some(Panel::Spotlight)
                        && (this.spotlight_menu_open || this.state.spotlight_menu_open)
                    {
                        if matches!(this.kind, Surface::SpotlightMenu) {
                            let host = this.state.clone();
                            this.spotlight_step_actions(&host, true, cx);
                        } else {
                            this.invoke(Action::SpotlightMenuStep(true), cx);
                        }
                        return;
                    }
                    let count = match this.state.panel {
                        Some(Panel::Spotlight) => this.palette_row_count(&this.state),
                        Some(Panel::OpenWith { .. }) => this.app_chooser_visible().len(),
                        _ => this.state.catalog.search(&this.query).len(),
                    };
                    let before = this.selection;
                    this.selection = (this.selection + 1).min(count.saturating_sub(1));
                    this.launchpad_note_page_change(before, window);
                    if this.state.panel == Some(Panel::Spotlight) {
                        this.palette_note_slash_navigation();
                        this.palette_selection_into_view(&this.state);
                    } else if matches!(this.state.panel, Some(Panel::OpenWith { .. })) {
                        this.app_chooser_selection_into_view();
                    }
                    cx.notify();
                }
            }))
            .child(content);
        surface.into_any_element()
    }
}
fn menu_text(text: String, weight: FontWeight, color: Hsla, cx: &App) -> StyledText {
    static CJK: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let cjk = CJK.get_or_init(|| {
        let names = cx.text_system().all_font_names();
        let family = if names.iter().any(|name| name == "PingFang SC") {
            "PingFang SC".to_owned()
        } else {
            "Noto Sans CJK SC".to_owned()
        };
        eprintln!("Clarion UI CJK font: {family}");
        family
    });
    let latin = shell_font(cx);
    let mut runs: Vec<TextRun> = Vec::new();
    // Linux GPUI does not honor Font::fallbacks yet. Explicit UTF-8 runs keep
    // Chinese menu glyphs in PingFang rather than a random fontconfig fallback.
    for character in text.chars() {
        let family = if matches!(character as u32,
            0x2e80..=0xa4cf | 0xac00..=0xd7af | 0xf900..=0xfaff |
            0xff00..=0xffef | 0x20000..=0x3134f)
        {
            SharedString::from(cjk.clone())
        } else {
            latin.clone()
        };
        if let Some(last) = runs.last_mut().filter(|run| run.font.family == family) {
            last.len += character.len_utf8();
        } else {
            let mut face = font(family);
            face.weight = weight;
            runs.push(TextRun {
                len: character.len_utf8(),
                font: face,
                color,
                background_color: None,
                underline: None,
                strikethrough: None,
            });
        }
    }
    StyledText::new(text).with_runs(runs)
}

/// Width of a single-line label in the Shell UI font, for sizing containers
/// that must grow with their text (the Dock hover tooltip).
pub(crate) fn measure_label(text: &str, size: f32, window: &Window) -> f32 {
    let mut label_font = font(shell_font_for(&window.text_system().all_font_names()));
    label_font.weight = FontWeight::MEDIUM;
    let run = TextRun {
        len: text.len(),
        font: label_font,
        color: rgb(0xffffff).into(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    f32::from(
        window
            .text_system()
            .shape_line(text.to_owned().into(), px(size), &[run], None)
            .width,
    )
}

fn shell_font(cx: &App) -> SharedString {
    shell_font_for(&cx.text_system().all_font_names())
}

fn shell_font_for(available: &[String]) -> SharedString {
    static FAMILY: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    FAMILY
        .get_or_init(|| {
            let family = [
                "Clarion Big Sur Text",
                "SF Pro Text",
                ".SF NS Text",
                "System Font",
                ".SF NS",
                "SF Pro",
                "Inter",
                "Noto Sans",
            ]
            .into_iter()
            .find(|wanted| available.iter().any(|name| name == wanted))
            .unwrap_or("Noto Sans CJK SC")
            .to_owned();
            eprintln!("Clarion UI Latin font: {family}");
            family
        })
        .clone()
        .into()
}
/// Draw the whole popup — the rounded body plus the pointer wedge — as one
/// filled outline with one border. Painting a single shape keeps the arrow and
/// the panel exactly the same colour and removes the seam at the join, which
/// separate elements cannot achieve for an irregular outline.
fn popup_shape(
    arrow: crate::app::panels::Arrow,
    width: f32,
    height: f32,
    p: Palette,
) -> AnyElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let origin = bounds.origin;
            let mut fill = PathBuilder::fill();
            append_popup_path(&mut fill, arrow, origin, width, height);
            if let Ok(path) = fill.build() {
                window.paint_path(path, p.panel);
            }
            // A one-point stroke on the same inset outline sits fully inside the
            // window, so the popup has a crisp border all the way round.
            let mut stroke = PathBuilder::stroke(px(1.));
            append_popup_path(&mut stroke, arrow, origin, width, height);
            if let Ok(path) = stroke.build() {
                window.paint_path(path, p.rim);
            }
        },
    )
    .size_full()
    .absolute()
    .into_any_element()
}

/// The control center's silhouette: the sheet plus the settings tab fused to
/// its top edge, filled and stroked as one path. Painting the union keeps the
/// tab and the sheet at exactly the same colour with no seam at the join.
fn control_center_shape(width: f32, height: f32, p: Palette) -> AnyElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            use crate::app::panels::{CONTROLS_SETTINGS_HEIGHT, CONTROLS_SETTINGS_WIDTH};
            let origin = bounds.origin;
            let mut fill = PathBuilder::fill();
            append_control_center_path(
                &mut fill,
                origin,
                width,
                height,
                CONTROLS_SETTINGS_WIDTH,
                CONTROLS_SETTINGS_HEIGHT,
            );
            if let Ok(path) = fill.build() {
                window.paint_path(path, p.panel);
            }
            // Match Spotlight's translucent 2px rim instead of the older
            // hairline, so the sheet and its floating tab share one outline.
            let mut stroke = PathBuilder::stroke(px(2.));
            append_control_center_path(
                &mut stroke,
                origin,
                width,
                height,
                CONTROLS_SETTINGS_WIDTH,
                CONTROLS_SETTINGS_HEIGHT,
            );
            if let Ok(path) = stroke.build() {
                window.paint_path(path, p.fg.opacity(0.09));
            }
        },
    )
    .size_full()
    .absolute()
    .into_any_element()
}

/// Frost coverage for the control center's joined silhouette: the sheet, the
/// settings tab and the narrow waist between them. The gap beside the waist
/// stays unfrosted so the two shapes read as separate glass.
fn control_center_frost_regions(popup: Bounds<Pixels>) -> Vec<Bounds<Pixels>> {
    use crate::app::panels::{
        CONTROLS_RADIUS, CONTROLS_SETTINGS_GAP, CONTROLS_SETTINGS_HEIGHT, CONTROLS_SETTINGS_WIDTH,
    };
    let x = f32::from(popup.origin.x);
    let y = f32::from(popup.origin.y);
    let width = f32::from(popup.size.width);
    let height = f32::from(popup.size.height);
    let sheet_top = CONTROLS_SETTINGS_HEIGHT + CONTROLS_SETTINGS_GAP;
    let mut regions = rounded_region(width, (height - sheet_top).max(0.), CONTROLS_RADIUS);
    translate_regions(&mut regions, x, y + sheet_top);
    let mut tab = rounded_region(
        CONTROLS_SETTINGS_WIDTH,
        CONTROLS_SETTINGS_HEIGHT,
        CONTROLS_SETTINGS_HEIGHT / 2.,
    );
    translate_regions(&mut tab, x + (width - CONTROLS_SETTINGS_WIDTH) / 2., y);
    regions.extend(tab);
    regions
}

fn append_control_center_path(
    path: &mut PathBuilder,
    origin: Point<Pixels>,
    width: f32,
    height: f32,
    capsule_w: f32,
    capsule_h: f32,
) {
    use crate::app::panels::{CONTROLS_RADIUS, CONTROLS_SETTINGS_GAP};
    let x = f32::from(origin.x);
    let y = f32::from(origin.y);
    let capsule_top = y;
    let capsule_bottom = y + capsule_h;
    let sheet_top = capsule_bottom + CONTROLS_SETTINGS_GAP;
    let sheet_bottom = y + height;
    let capsule_left = x + (width - capsule_w) / 2.;
    let capsule_right = capsule_left + capsule_w;
    let at = |x: f32, y: f32| point(px(x), px(y));
    let k = 0.552_284_8;
    let corner = |path: &mut PathBuilder, a: (f32, f32), c: (f32, f32), b: (f32, f32)| {
        let c1 = (a.0 + (c.0 - a.0) * k, a.1 + (c.1 - a.1) * k);
        let c2 = (b.0 + (c.0 - b.0) * k, b.1 + (c.1 - b.1) * k);
        path.cubic_bezier_to(at(b.0, b.1), at(c1.0, c1.1), at(c2.0, c2.1));
    };
    let rounded =
        |path: &mut PathBuilder, left: f32, top: f32, right: f32, bottom: f32, radius: f32| {
            let r = radius.min((right - left) / 2.).min((bottom - top) / 2.);
            path.move_to(at(left + r, top));
            path.line_to(at(right - r, top));
            corner(path, (right - r, top), (right, top), (right, top + r));
            path.line_to(at(right, bottom - r));
            corner(
                path,
                (right, bottom - r),
                (right, bottom),
                (right - r, bottom),
            );
            path.line_to(at(left + r, bottom));
            corner(path, (left + r, bottom), (left, bottom), (left, bottom - r));
            path.line_to(at(left, top + r));
            corner(path, (left, top + r), (left, top), (left + r, top));
            path.close();
        };
    // Two independent silhouettes: the floating settings pill and the sheet.
    // Nothing joins them, so the seam of air runs all the way round.
    rounded(
        path,
        capsule_left,
        capsule_top,
        capsule_right,
        capsule_bottom,
        capsule_h / 2.,
    );
    rounded(path, x, sheet_top, x + width, sheet_bottom, CONTROLS_RADIUS);
}

/// Corner radius and inset of a Dock popup outline, shared by the painted path
/// and the frosted region so the two shapes cannot drift apart.
const POPUP_RADIUS: f32 = 12.;
const POPUP_INSET: f32 = 0.5;

/// Geometry shared by the painted outline and the frosted region: the body
/// rectangle, excluding the strip the pointer wedge lives in, as
/// `(x, y, width, height)` in popup-local coordinates.
fn popup_body(
    edge: crate::app::panels::ArrowEdge,
    width: f32,
    height: f32,
) -> (f32, f32, f32, f32) {
    use crate::app::panels::{ArrowEdge, DOCK_ARROW};
    match edge {
        ArrowEdge::Bottom => (
            POPUP_INSET,
            POPUP_INSET,
            width - 2. * POPUP_INSET,
            height - DOCK_ARROW - POPUP_INSET,
        ),
        ArrowEdge::Left => (
            DOCK_ARROW,
            POPUP_INSET,
            width - DOCK_ARROW - POPUP_INSET,
            height - 2. * POPUP_INSET,
        ),
        ArrowEdge::Right => (
            POPUP_INSET,
            POPUP_INSET,
            width - DOCK_ARROW - POPUP_INSET,
            height - 2. * POPUP_INSET,
        ),
    }
}

/// Keep the pointer clear of the rounded corners so the wedge base never
/// crosses a corner arc and folds the outline over itself.
fn clamp_pointer(value: f32, min: f32, max: f32) -> f32 {
    if min >= max {
        (min + max) * 0.5
    } else {
        value.clamp(min, max)
    }
}

fn translate_regions(regions: &mut [Bounds<Pixels>], x: f32, y: f32) {
    for region in regions {
        region.origin.x += px(x);
        region.origin.y += px(y);
    }
}

fn push_region(regions: &mut Vec<Bounds<Pixels>>, x: f32, y: f32, width: f32, height: f32) {
    if width > 0. && height > 0. {
        regions.push(Bounds::new(
            point(px(x), px(y)),
            size(px(width), px(height)),
        ));
    }
}

/// Append the closed outline of a popup with a pointer wedge on `arrow.edge`.
/// The outline is inset half a point so a one-point border stays on-screen.
fn append_popup_path(
    path: &mut PathBuilder,
    arrow: crate::app::panels::Arrow,
    origin: Point<Pixels>,
    width: f32,
    height: f32,
) {
    use crate::app::panels::{ArrowEdge, DOCK_ARROW};
    let k = 0.552_284_8;
    let at = |x: f32, y: f32| origin + point(px(x), px(y));
    // Body rectangle, excluding the strip the wedge lives in.
    let (bx, by, bw, bh) = popup_body(arrow.edge, width, height);
    let left = bx;
    let right = bx + bw;
    let top = by;
    let bottom = by + bh;
    let r = POPUP_RADIUS.min(bw / 2.).min(bh / 2.);
    let base = DOCK_ARROW;
    let corner = |path: &mut PathBuilder, a: (f32, f32), c: (f32, f32), b: (f32, f32)| {
        let c1 = (a.0 + (c.0 - a.0) * k, a.1 + (c.1 - a.1) * k);
        let c2 = (b.0 + (c.0 - b.0) * k, b.1 + (c.1 - b.1) * k);
        path.cubic_bezier_to(at(b.0, b.1), at(c1.0, c1.1), at(c2.0, c2.1));
    };
    match arrow.edge {
        ArrowEdge::Bottom => {
            let tip = clamp_pointer(arrow.offset, left + r + base, right - r - base);
            path.move_to(at(left + r, top));
            path.line_to(at(right - r, top));
            corner(path, (right - r, top), (right, top), (right, top + r));
            // Round the bottom corners as well: without this the body ends in
            // a straight edge above the wedge and looks clipped.
            path.line_to(at(right, bottom - r));
            corner(
                path,
                (right, bottom - r),
                (right, bottom),
                (right - r, bottom),
            );
            path.line_to(at(tip + base, bottom));
            path.line_to(at(tip, height - POPUP_INSET));
            path.line_to(at(tip - base, bottom));
            path.line_to(at(left + r, bottom));
            corner(path, (left + r, bottom), (left, bottom), (left, bottom - r));
            path.line_to(at(left, top + r));
            corner(path, (left, top + r), (left, top), (left + r, top));
            path.close();
        }
        ArrowEdge::Left => {
            let tip = clamp_pointer(arrow.offset, top + r + base, bottom - r - base);
            path.move_to(at(left + r, top));
            path.line_to(at(right - r, top));
            corner(path, (right - r, top), (right, top), (right, top + r));
            path.line_to(at(right, bottom - r));
            corner(
                path,
                (right, bottom - r),
                (right, bottom),
                (right - r, bottom),
            );
            path.line_to(at(left + r, bottom));
            corner(path, (left + r, bottom), (left, bottom), (left, bottom - r));
            path.line_to(at(left, tip + base));
            path.line_to(at(POPUP_INSET, tip));
            path.line_to(at(left, tip - base));
            path.line_to(at(left, top + r));
            corner(path, (left, top + r), (left, top), (left + r, top));
            path.close();
        }
        ArrowEdge::Right => {
            let tip = clamp_pointer(arrow.offset, top + r + base, bottom - r - base);
            path.move_to(at(left + r, top));
            path.line_to(at(right - r, top));
            corner(path, (right - r, top), (right, top), (right, top + r));
            path.line_to(at(right, tip - base));
            path.line_to(at(width - POPUP_INSET, tip));
            path.line_to(at(right, tip + base));
            path.line_to(at(right, bottom - r));
            corner(
                path,
                (right, bottom - r),
                (right, bottom),
                (right - r, bottom),
            );
            path.line_to(at(left + r, bottom));
            corner(path, (left + r, bottom), (left, bottom), (left, bottom - r));
            path.line_to(at(left, top + r));
            corner(path, (left, top + r), (left, top), (left + r, top));
            path.close();
        }
    }
}

pub fn rounded_region(width: f32, height: f32, radius: f32) -> Vec<Bounds<Pixels>> {
    if width <= 0. || height <= 0. {
        return vec![];
    }
    let r = radius.min(width / 2.).min(height / 2.).max(0.);
    let mut regions = vec![Bounds::new(
        point(px(0.), px(r)),
        size(px(width), px((height - 2. * r).max(0.))),
    )];
    for y in 0..r.ceil() as u32 {
        let d = r - y as f32 - 0.5;
        let inset = (r - (r * r - d * d).max(0.).sqrt()).ceil();
        let w = (width - 2. * inset).max(0.);
        for top in [y as f32, height - y as f32 - 1.] {
            regions.push(Bounds::new(point(px(inset), px(top)), size(px(w), px(1.))));
        }
    }
    regions
}

/// Rectangles covering a Dock popup's visible outline: its rounded body plus
/// the pointer wedge. Wayland background-effect regions are rectangle lists,
/// so the wedge is approximated with one-point bands, the same way
/// [`rounded_region`] approximates the corner arcs.
/// The frosted shape of a launcher menu card: the rounded outline the card
/// paints, moved to its window position.
fn card_frost_region(card: Bounds<Pixels>) -> Vec<Bounds<Pixels>> {
    let mut regions = rounded_region(f32::from(card.size.width), f32::from(card.size.height), 12.);
    translate_regions(
        &mut regions,
        f32::from(card.origin.x),
        f32::from(card.origin.y),
    );
    regions
}

pub fn popup_region(
    arrow: Option<crate::app::panels::Arrow>,
    popup: Bounds<Pixels>,
    radius: f32,
) -> Vec<Bounds<Pixels>> {
    use crate::app::panels::{ArrowEdge, DOCK_ARROW};
    let x = f32::from(popup.origin.x);
    let y = f32::from(popup.origin.y);
    let width = f32::from(popup.size.width);
    let height = f32::from(popup.size.height);
    if width <= 0. || height <= 0. {
        return Vec::new();
    }
    let Some(arrow) = arrow else {
        let mut regions = rounded_region(width, height, radius);
        translate_regions(&mut regions, x, y);
        return regions;
    };
    let (bx, by, bw, bh) = popup_body(arrow.edge, width, height);
    let radius = radius.min(bw / 2.).min(bh / 2.);
    let mut regions = rounded_region(bw.max(0.), bh.max(0.), radius);
    translate_regions(&mut regions, x + bx, y + by);
    let base = DOCK_ARROW;
    match arrow.edge {
        ArrowEdge::Bottom => {
            let body_bottom = by + bh;
            let tip_y = height - POPUP_INSET;
            let tip_x = clamp_pointer(arrow.offset, bx + radius + base, bx + bw - radius - base);
            // One-point rows narrowing from the base to the tip.
            let rows = (tip_y - body_bottom).ceil().max(0.) as u32;
            for row in 0..rows {
                let top = body_bottom + row as f32;
                let progress = ((top + 0.5 - body_bottom) / (tip_y - body_bottom)).clamp(0., 1.);
                let half = base * (1. - progress);
                let left = (tip_x - half).max(bx);
                let right = (tip_x + half).min(bx + bw);
                push_region(&mut regions, x + left, y + top, right - left, 1.);
            }
        }
        ArrowEdge::Left => {
            let tip_x = POPUP_INSET;
            let tip_y = clamp_pointer(arrow.offset, by + radius + base, by + bh - radius - base);
            let columns = (bx - tip_x).ceil().max(0.) as u32;
            for column in 0..columns {
                let left = tip_x + column as f32;
                let progress = ((left + 0.5 - tip_x) / (bx - tip_x)).clamp(0., 1.);
                let half = base * progress;
                let top = (tip_y - half).max(by);
                let bottom = (tip_y + half).min(by + bh);
                push_region(&mut regions, x + left, y + top, 1., bottom - top);
            }
        }
        ArrowEdge::Right => {
            let body_right = bx + bw;
            let tip_x = width - POPUP_INSET;
            let tip_y = clamp_pointer(arrow.offset, by + radius + base, by + bh - radius - base);
            let columns = (tip_x - body_right).ceil().max(0.) as u32;
            for column in 0..columns {
                let left = body_right + column as f32;
                let progress = ((left + 0.5 - body_right) / (tip_x - body_right)).clamp(0., 1.);
                let half = base * (1. - progress);
                let top = (tip_y - half).max(by);
                let bottom = (tip_y + half).min(by + bh);
                push_region(&mut regions, x + left, y + top, 1., bottom - top);
            }
        }
    }
    regions
}
/// The symbolic icon the palette header swaps to while the field routes a
/// slash command. Themes name this mark differently — re-point this one
/// constant to match the installed icon set.
const SPOTLIGHT_COMMAND_GLYPH: &str = "explore-symbolic";

/// Hex key for a content-hash so decoded menu icons cache by their bytes.
fn icon_key(hash: &[u8]) -> String {
    hash.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Collect every menu item's raw icon bytes, depth first.
fn collect_menu_icons(items: &[services::MenuItem], out: &mut Vec<Vec<u8>>) {
    for item in items {
        if let Some(bytes) = &item.icon_png {
            out.push(bytes.clone());
        }
        collect_menu_icons(&item.children, out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[::core::prelude::v1::test]
    fn rounded_hits_exclude_transparent_corners_and_keep_center() {
        let regions = rounded_region(400., 70., 16.);
        assert!(regions.len() <= 33);
        let contains = |x: f32, y: f32| {
            regions.iter().any(|r| {
                x >= f32::from(r.origin.x)
                    && y >= f32::from(r.origin.y)
                    && x < f32::from(r.origin.x) + f32::from(r.size.width)
                    && y < f32::from(r.origin.y) + f32::from(r.size.height)
            })
        };
        assert!(!contains(0., 0.));
        assert!(contains(200., 0.));
        assert!(contains(200., 35.));
        assert!(!contains(-1., 35.));
    }
    #[::core::prelude::v1::test]
    fn tiny_regions_never_have_negative_sizes() {
        for (w, h) in [(1., 1.), (20., 4.), (0., 30.)] {
            assert!(rounded_region(w, h, 16.)
                .iter()
                .all(|r| f32::from(r.size.width) >= 0. && f32::from(r.size.height) >= 0.));
        }
    }

    #[::core::prelude::v1::test]
    fn nested_cards_separate_from_the_popup_glass_in_both_appearances() {
        let accent = rgb(0x0a84ff).into();
        for dark in [true, false] {
            let p = Palette::styled(dark, accent, 0.68, 0.68, 0.82);
            // The card sits on the panel, so its own fill is only half the
            // story: what matters is how much extra wallpaper it covers.
            let panel = p.panel.a;
            let card = 1. - (1. - panel) * (1. - p.card.a);
            assert!(
                card - panel > 0.03,
                "the nested card must add enough fill in {}: {card} vs {panel}",
                if dark { "dark" } else { "light" }
            );
        }
    }

    #[::core::prelude::v1::test]
    fn the_bar_borrows_the_wallpaper_colour_as_a_light_glass() {
        let band = crate::wallpapers::BarBand {
            rgb: [0xd9, 0x3a, 0x2b],
            luminance: 0.24,
        };
        for dark in [true, false] {
            let tint = bar_tint(dark, Some(band), 0.8);
            assert!(
                (0.15..=0.35).contains(&tint.a),
                "the scrim must stay a whisper of tint: {tint:?}"
            );
            let neutral = bar_tint(dark, None, 0.8);
            assert!(
                (tint.s - neutral.s).abs() > 0.05,
                "the wallpaper must colour the {} bar: {tint:?} vs {neutral:?}",
                if dark { "dark" } else { "light" }
            );
        }
    }

    #[::core::prelude::v1::test]
    fn the_bar_hairline_borrows_the_scrim_colour() {
        let band = crate::wallpapers::BarBand {
            rgb: [0xd9, 0x3a, 0x2b],
            luminance: 0.24,
        };
        for dark in [true, false] {
            let tint = bar_tint(dark, Some(band), 0.8);
            let line = bar_hairline(tint);
            let (scrim, edge) = (Rgba::from(tint), Rgba::from(line));
            assert!(
                (scrim.r - edge.r).abs() < 0.001
                    && (scrim.g - edge.g).abs() < 0.001
                    && (scrim.b - edge.b).abs() < 0.001,
                "the {} hairline must reuse the bar colour instead of a contrasting line: {line:?} vs {tint:?}",
                if dark { "dark" } else { "light" }
            );
            assert!(
                line.a > tint.a && line.a <= 0.6,
                "the same colour needs a little extra body to read as an edge: {line:?}"
            );
        }
    }

    #[::core::prelude::v1::test]
    fn the_bar_foreground_flips_against_the_backdrop() {
        let dark_band = crate::wallpapers::BarBand {
            rgb: [0x10, 0x12, 0x18],
            luminance: 0.01,
        };
        let light_band = crate::wallpapers::BarBand {
            rgb: [0xfa, 0xfa, 0xf2],
            luminance: 0.95,
        };
        assert!(
            bar_foreground(true, false, Some(light_band), 0.8).l < 0.4,
            "a clear bar over a bright wallpaper needs dark text"
        );
        assert!(
            bar_foreground(false, false, Some(dark_band), 0.8).l > 0.7,
            "a clear bar over a dark wallpaper needs light text"
        );
        assert!(
            bar_foreground(true, true, Some(light_band), 0.8).l < 0.4,
            "a whisper of tint over a bright wallpaper still needs dark text"
        );
        assert!(
            bar_foreground(false, true, Some(dark_band), 0.8).l > 0.7,
            "a whisper of tint over a dark wallpaper still needs light text"
        );
    }

    #[::core::prelude::v1::test]
    fn clearing_the_bar_background_drops_the_compositor_frost() {
        assert_eq!(
            bar_appearance(true),
            WindowBackgroundAppearance::Blurred,
            "the scrimmed bar borrows the compositor frost"
        );
        assert_eq!(
            bar_appearance(false),
            WindowBackgroundAppearance::Transparent,
            "a clear bar must not freeze a rectangle of wallpaper"
        );
    }

    #[::core::prelude::v1::test]
    fn surface_opacity_only_fades_backgrounds_not_foreground_text() {
        for dark in [true, false] {
            for opacity in [0.3, 0.68, 1.0] {
                let palette = Palette::styled(dark, rgb(0x0a84ff).into(), opacity, opacity, 0.82);
                let panel = if dark {
                    opacity
                } else {
                    opacity * LIGHT_PANEL_ALPHA_SCALE
                };
                assert!((palette.panel.a - panel).abs() < 0.0001);
                assert!((palette.dock.a - opacity).abs() < 0.0001);
                assert_eq!(palette.fg.a, 1.0);
                assert_eq!(palette.muted.a, 1.0);
            }
        }
    }

    #[::core::prelude::v1::test]
    fn the_popup_frost_region_follows_the_rounded_outline_and_wedge() {
        use crate::app::panels::{Arrow, ArrowEdge};
        let popup = Bounds::new(point(px(50.), px(100.)), size(px(250.), px(200.)));
        let contains = |regions: &[Bounds<Pixels>], x: f32, y: f32| {
            regions.iter().any(|region| {
                x >= f32::from(region.origin.x)
                    && y >= f32::from(region.origin.y)
                    && x < f32::from(region.right())
                    && y < f32::from(region.bottom())
            })
        };
        for edge in [ArrowEdge::Bottom, ArrowEdge::Left, ArrowEdge::Right] {
            let regions = popup_region(Some(Arrow { edge, offset: 100. }), popup, POPUP_RADIUS);
            assert!(!regions.is_empty());
            assert!(regions.len() <= 256);
            for region in &regions {
                assert!(region.origin.x >= popup.origin.x && region.origin.y >= popup.origin.y);
                assert!(region.right() <= popup.right() && region.bottom() <= popup.bottom());
            }
            // The body still frosts its center, but not the transparent space
            // outside its rounded corners.
            assert!(contains(&regions, 175., 200.));
            assert!(!contains(&regions, 50.2, 100.2));
            assert!(!contains(&regions, 299.8, 100.2));
        }
        let regions = popup_region(
            Some(Arrow {
                edge: ArrowEdge::Bottom,
                offset: 125.,
            }),
            popup,
            POPUP_RADIUS,
        );
        // The wedge is frosted all the way to its tip, while the empty strip
        // on either side of it stays clear.
        assert!(contains(&regions, 175., 298.5));
        assert!(!contains(&regions, 190., 298.5));
        // The two bottom corners are rounded, not a square clipped edge.
        assert!(!contains(&regions, 51., 290.2));
        assert!(!contains(&regions, 298., 290.2));

        let regions = popup_region(None, popup, POPUP_RADIUS);
        assert!(contains(&regions, 175., 200.));
        assert!(!contains(&regions, 50.2, 100.2));
        assert!(!contains(&regions, 50.5, 290.2));
    }

    #[::core::prelude::v1::test]
    fn the_popup_outline_stays_inside_its_window() {
        use crate::app::panels::{Arrow, ArrowEdge};
        let (width, height) = (250., 200.);
        for (edge, offset) in [
            (ArrowEdge::Bottom, 125.),
            (ArrowEdge::Left, 100.),
            (ArrowEdge::Right, 100.),
        ] {
            let arrow = Arrow { edge, offset };
            // The single-shape outline must build for every edge; a failure here
            // would leave the popup unpainted.
            for stroke in [false, true] {
                let mut path = if stroke {
                    PathBuilder::stroke(px(1.))
                } else {
                    PathBuilder::fill()
                };
                append_popup_path(&mut path, arrow, point(px(0.), px(0.)), width, height);
                assert!(
                    path.build().is_ok(),
                    "the popup outline builds for {edge:?}"
                );
            }
        }
    }
}

#[cfg(test)]
#[path = "ui_tests.rs"]
mod ui_tests;

#[cfg(test)]
mod dock_folder_tests;
#[cfg(test)]
mod dock_tests;
