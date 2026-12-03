// SPDX-License-Identifier: GPL-3.0-or-later
//! The desktop context menu lives in an overlay surface of its own.
//!
//! A card painted into the desktop window can never be frosted: the compositor
//! blurs what lies *behind* a surface, never that surface's own wallpaper and
//! icons. Opening the menu as a full-screen transparent overlay (the same shape
//! the launcher's application menu uses) lets the compositor blur the real
//! desktop underneath the card while outside clicks still land on its backdrop.
use std::path::PathBuf;

use gpui::prelude::*;
use gpui::*;

use crate::app::OpenWithApp;
use crate::desktop::{DesktopAction, DesktopView};
use crate::preferences::SurfaceAppearance;

/// The compact fixed card. Every row and divider is a known size, so the frost
/// mask can be requested for the exact painted outline before layout.
pub(crate) const DESKTOP_MENU_WIDTH: f32 = 218.;
pub(crate) const DESKTOP_MENU_ROW_H: f32 = 26.;
pub(crate) const DESKTOP_MENU_SEPARATOR_H: f32 = 9.;
pub(crate) const DESKTOP_MENU_PADDING: f32 = 8.;
pub(crate) const DESKTOP_MENU_RADIUS: f32 = 12.;
pub(crate) const DESKTOP_MENU_ICON: f32 = 16.;

/// The Open With flyout sits to the side of the primary card, one row below
/// its top edge so the submenu's first row lines up with the parent row.
pub(crate) const DESKTOP_SUBMENU_GAP: f32 = 4.;
const DESKTOP_SUBMENU_TOP: f32 = DESKTOP_MENU_PADDING + DESKTOP_MENU_ROW_H;

const HINT_COPY: &[&str] = &["⌘", "C"];
const HINT_CUT: &[&str] = &["⌘", "X"];
const HINT_PASTE: &[&str] = &["⌘", "V"];
const HINT_TRASH: &[&str] = &["⌘", "⌫"];

pub(crate) fn context_menu_height(
    selected: bool,
    image: bool,
    entry: bool,
    can_paste: bool,
) -> f32 {
    let (rows, separators) = if entry {
        // Open, Open With, Copy, Cut, Paste, Info, Quick Look, Trash,
        // Show in Files.
        (8 + usize::from(can_paste), 3)
    } else if selected {
        (14 + usize::from(image) + usize::from(can_paste), 4)
    } else {
        (6 + usize::from(can_paste), 1 + usize::from(can_paste))
    };
    DESKTOP_MENU_PADDING * 2.
        + rows as f32 * DESKTOP_MENU_ROW_H
        + separators as f32 * DESKTOP_MENU_SEPARATOR_H
        // The one-point border is inside the fixed height too.
        + 2.
}

/// The Open With flyout's fixed height. It lists every matching application,
/// one row per app, a rule and the chooser escape hatch.
pub(crate) fn open_with_menu_height(apps: usize) -> f32 {
    DESKTOP_MENU_PADDING * 2.
        + (apps as f32 + 1.) * DESKTOP_MENU_ROW_H
        + DESKTOP_MENU_SEPARATOR_H
        + 2.
}

/// Rectangle masks for every painted card, in surface-local pixels. The
/// primary menu and an open flyout are separate rounded outlines.
pub(crate) fn menu_frost_regions(cards: &[Bounds<Pixels>]) -> Vec<Bounds<Pixels>> {
    let mut regions = Vec::new();
    for card in cards {
        let mut card_regions = crate::view::rounded_region(
            f32::from(card.size.width),
            f32::from(card.size.height),
            DESKTOP_MENU_RADIUS,
        );
        for region in &mut card_regions {
            region.origin.x += card.origin.x;
            region.origin.y += card.origin.y;
        }
        regions.append(&mut card_regions);
    }
    regions
}

/// The tint, ink and rules shared by the context menu and the desktop's inline
/// rename field, so the two controls read as one material.
#[derive(Clone, Copy)]
pub(crate) struct MenuColors {
    appearance: SurfaceAppearance,
}

impl MenuColors {
    pub(crate) fn new(appearance: SurfaceAppearance) -> Self {
        Self { appearance }
    }

    pub(crate) fn surface(&self) -> Hsla {
        let appearance = self.appearance;
        let base: Hsla = if appearance.dark {
            rgb(0x222431).into()
        } else {
            rgb(0xf8f8fd).into()
        };
        let frost = appearance.frost.clamp(0., 1.);
        // With a blur behind it the card can use the same translucency as
        // every other shell surface. Without the compositor effect the fallback
        // stays denser so text never disappears into a busy wallpaper.
        let alpha = if frost > 0.01 {
            appearance.surface_opacity.clamp(0.3, 1.)
        } else {
            (0.55 + 0.45 * appearance.surface_opacity).clamp(0., 1.)
        };
        let wash = Hsla::from(rgb(0xffffff)).opacity(if appearance.dark {
            0.012 + 0.04 * frost
        } else {
            0.03 + 0.06 * frost
        });
        base.opacity(alpha).blend(wash)
    }

    pub(crate) fn text(&self) -> Hsla {
        if self.appearance.dark {
            rgb(0xf4f5fa).into()
        } else {
            rgb(0x23242a).into()
        }
    }

    pub(crate) fn line(&self) -> Hsla {
        Hsla::from(rgb(if self.appearance.dark {
            0xd9e3ff
        } else {
            0x355578
        }))
        .opacity(0.12 + 0.06 * self.appearance.frost)
    }

    pub(crate) fn hover(&self) -> Hsla {
        Hsla::from(rgb(if self.appearance.dark {
            0xffffff
        } else {
            0x344966
        }))
        .opacity(0.07 + 0.04 * self.appearance.frost)
    }

    pub(crate) fn shadow(&self) -> Hsla {
        Hsla::from(rgb(0x000000)).opacity(0.20 + 0.12 * self.appearance.frost)
    }
}

pub(crate) struct DesktopMenuView {
    desktop: WindowHandle<DesktopView>,
    position: Point<Pixels>,
    width: f32,
    height: f32,
    reserved: [f32; 4],
    appearance: SurfaceAppearance,
    has_selection: bool,
    has_image: bool,
    can_paste: bool,
    /// Applications that claim the selected file's MIME type. An empty list
    /// keeps the parent row as a direct chooser action instead of a flyout.
    apps: Vec<OpenWithApp>,
    selected: Option<PathBuf>,
    /// `Some` when the menu was opened for one file outside the desktop
    /// directory (a Dock folder entry): only the file rows are offered.
    target: Option<PathBuf>,
    /// Whether the Open With flyout is painted beside the primary card.
    submenu: bool,
    focus: FocusHandle,
    /// The surface regions currently frost-requested from the compositor.
    pub(crate) glass: Option<Vec<Bounds<Pixels>>>,
}

impl DesktopMenuView {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        desktop: WindowHandle<DesktopView>,
        position: Point<Pixels>,
        width: f32,
        height: f32,
        reserved: [f32; 4],
        appearance: SurfaceAppearance,
        has_selection: bool,
        has_image: bool,
        can_paste: bool,
        apps: Vec<OpenWithApp>,
        selected: Option<PathBuf>,
        target: Option<PathBuf>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            desktop,
            position,
            width,
            height,
            reserved,
            appearance,
            has_selection,
            has_image,
            can_paste,
            apps,
            selected,
            target,
            submenu: false,
            focus: cx.focus_handle(),
            glass: None,
        }
    }

    pub(crate) fn focus_handle(&self) -> FocusHandle {
        self.focus.clone()
    }

    pub(crate) fn set_appearance(&mut self, appearance: SurfaceAppearance, cx: &mut Context<Self>) {
        if self.appearance != appearance {
            self.appearance = appearance;
            cx.notify();
        }
    }

    fn colors(&self) -> MenuColors {
        MenuColors::new(self.appearance)
    }

    fn card(&self) -> Bounds<Pixels> {
        let [top, bottom, left, right] = self.reserved;
        let height = context_menu_height(
            self.has_selection,
            self.has_image,
            self.target.is_some(),
            self.can_paste,
        )
        .min((self.height - top - bottom - 16.).max(80.));
        Bounds::new(
            point(
                px(f32::from(self.position.x).clamp(
                    left + 8.,
                    (self.width - right - DESKTOP_MENU_WIDTH - 8.).max(left + 8.),
                )),
                px(f32::from(self.position.y)
                    .clamp(top + 8., (self.height - bottom - height - 8.).max(top + 8.))),
            ),
            size(px(DESKTOP_MENU_WIDTH), px(height)),
        )
    }

    fn open_with_path(&self) -> Option<PathBuf> {
        self.target.clone().or_else(|| self.selected.clone())
    }

    /// The flyout's painting rectangle. It prefers the right of the parent
    /// card and flips to the left when the output edge is too close; the
    /// vertical anchor starts at the Open With row and is pushed up only as
    /// far as the screen requires.
    fn submenu_card(&self) -> Bounds<Pixels> {
        let card = self.card();
        let [top, bottom, left, right] = self.reserved;
        let height = open_with_menu_height(self.apps.len())
            .min((self.height - top - bottom - 16.).max(80.));
        let mut x = f32::from(card.right()) + DESKTOP_SUBMENU_GAP;
        if x + DESKTOP_MENU_WIDTH > self.width - right - 8. {
            x = f32::from(card.left()) - DESKTOP_MENU_WIDTH - DESKTOP_SUBMENU_GAP;
        }
        let x = x.clamp(
            left + 8.,
            (self.width - right - DESKTOP_MENU_WIDTH - 8.).max(left + 8.),
        );
        let max_bottom = self.height - bottom - 8.;
        let mut y = f32::from(card.origin.y) + DESKTOP_SUBMENU_TOP;
        if y + height > max_bottom {
            y = (max_bottom - height).max(top + 8.);
        }
        Bounds::new(
            point(px(x), px(y)),
            size(px(DESKTOP_MENU_WIDTH), px(height)),
        )
    }

    fn dismiss(&self, cx: &mut Context<Self>) {
        let desktop = self.desktop;
        let _ = desktop.update(cx, |desktop, _, cx| desktop.close_menu(cx));
    }

    /// A menu prefix glyph: the desktop theme's symbolic mark when it exists,
    /// otherwise the bundled monochrome fallback.
    fn icon(&self, themed: &'static str, fallback: &'static str) -> AnyElement {
        self.icon_at(themed, fallback, DESKTOP_MENU_ICON)
    }

    fn icon_at(&self, themed: &'static str, fallback: &'static str, size: f32) -> AnyElement {
        let path = crate::icons::resolve(themed).unwrap_or_else(|| crate::icons::asset(fallback));
        if path.is_file() {
            svg()
                .path(path.to_string_lossy().into_owned())
                .size(px(size))
                .text_color(self.colors().text())
                .into_any_element()
        } else {
            div().size(px(size)).into_any_element()
        }
    }

    fn separator(&self, id: &'static str) -> AnyElement {
        let line = self.colors().line();
        div()
            .debug_selector(move || id.to_owned())
            .h(px(DESKTOP_MENU_SEPARATOR_H))
            .px(px(6.))
            .flex()
            .items_center()
            .child(div().h(px(1.)).w_full().bg(line))
            .into_any_element()
    }

    /// One menu command. The icon column is always reserved, so a secondary
    /// row without an icon still aligns its label with the primary rows. The
    /// shortcut hint is pushed to the trailing edge.
    fn command_row(
        &self,
        cx: &mut Context<Self>,
        id: &'static str,
        label: &'static str,
        icon: Option<(&'static str, &'static str)>,
        hint: Option<&'static [&'static str]>,
        action: impl Fn(&mut DesktopView, &mut Window, &mut Context<DesktopView>) + 'static,
    ) -> AnyElement {
        self.command_row_body(id, label, icon, hint, action)
            .on_hover(cx.listener(|this, hovered, _, cx| {
                // Moving onto a sibling row leaves the submenu behind, like a
                // native menu bar. Crossing from the parent row into the
                // flyout never touches another row, so it stays open.
                if *hovered && this.submenu {
                    this.submenu = false;
                    cx.notify();
                }
            }))
            .into_any_element()
    }

    fn command_row_body(
        &self,
        id: &'static str,
        label: &'static str,
        icon: Option<(&'static str, &'static str)>,
        hint: Option<&'static [&'static str]>,
        action: impl Fn(&mut DesktopView, &mut Window, &mut Context<DesktopView>) + 'static,
    ) -> Stateful<Div> {
        let hover = self.colors().hover();
        let hint_color = self.colors().text().opacity(0.55);
        let desktop = self.desktop;
        div()
            .id(id)
            .debug_selector(move || id.to_owned())
            .h(px(DESKTOP_MENU_ROW_H))
            .px(px(4.))
            .flex()
            .items_center()
            .gap(px(8.))
            .rounded(px(5.))
            .text_size(px(13.))
            .line_height(px(16.))
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .child(
                div()
                    .debug_selector(move || format!("desktop-menu-icon-{id}"))
                    .size(px(DESKTOP_MENU_ICON))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .when_some(icon, |slot, icon| slot.child(self.icon(icon.0, icon.1))),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(label),
            )
            .when_some(hint, |row, hint| {
                row.child(
                    div()
                        .debug_selector(move || format!("desktop-menu-hint-{id}"))
                        .flex_none()
                        .flex()
                        .items_center()
                        .gap(px(3.))
                        .text_size(px(12.))
                        .text_color(hint_color)
                        .children(hint.iter().map(|part| div().child(*part))),
                )
            })
            .on_click(move |_, _, cx| {
                let _ = desktop.update(cx, |desktop, window, cx| action(desktop, window, cx));
            })
    }

    fn row(
        &self,
        cx: &mut Context<Self>,
        id: &'static str,
        label: &'static str,
        icon: (&'static str, &'static str),
        action: impl Fn(&mut DesktopView, &mut Window, &mut Context<DesktopView>) + 'static,
    ) -> AnyElement {
        self.command_row(cx, id, label, Some(icon), None, action)
    }

    /// The Open With parent row. With no matching apps it stays a plain
    /// command; otherwise it grows a chevron and reveals the flyout on hover
    /// or click.
    fn open_with_row(&self, cx: &mut Context<Self>, path: PathBuf) -> AnyElement {
        let icon = ("software-store-symbolic", "menu-open.svg");
        if self.apps.is_empty() {
            return self.row(
                cx,
                "desktop-open-with",
                "打开方式",
                icon,
                move |desktop, _, cx| desktop.send(DesktopAction::OpenWith(path.clone()), cx),
            );
        }
        let hover = self.colors().hover();
        let chevron = self.colors().text().opacity(0.55);
        div()
            .id("desktop-open-with")
            .debug_selector(|| "desktop-open-with".into())
            .h(px(DESKTOP_MENU_ROW_H))
            .px(px(4.))
            .flex()
            .items_center()
            .gap(px(8.))
            .rounded(px(5.))
            .text_size(px(13.))
            .line_height(px(16.))
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .on_hover(cx.listener(|this, hovered, _, cx| {
                if *hovered && !this.submenu {
                    this.submenu = true;
                    cx.notify();
                }
            }))
            .on_click(cx.listener(|this, _, _, cx| {
                if !this.submenu {
                    this.submenu = true;
                    cx.notify();
                }
            }))
            .child(
                div()
                    .debug_selector(|| "desktop-menu-icon-desktop-open-with".into())
                    .size(px(DESKTOP_MENU_ICON))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(self.icon(icon.0, icon.1)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child("打开方式"),
            )
            .child(
                div()
                    .debug_selector(|| "desktop-menu-submenu-chevron".into())
                    .flex_none()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(chevron)
                    .child(self.icon_at("go-next-symbolic", "chevron-right.svg", 12.)),
            )
            .into_any_element()
    }

    /// The file rows offered for a Dock folder entry. The desktop's own
    /// layout rows (new folder, wallpaper, settings) do not apply to a folder
    /// outside the desktop, so this scope keeps only file actions.
    fn entry_contents(&self, cx: &mut Context<Self>, path: PathBuf) -> AnyElement {
        let mut menu = div()
            .id("desktop-menu-content")
            .w_full()
            .h_full()
            .overflow_y_scroll()
            .p(px(DESKTOP_MENU_PADDING))
            .flex()
            .flex_col();
        let open = path.clone();
        let copy = path.clone();
        let cut = path.clone();
        let paste = path.clone();
        let quick = path.clone();
        let inspect = path.clone();
        let trash = path.clone();
        let reveal = path.clone();
        menu = menu
            .child(self.row(
                cx,
                "desktop-open",
                "打开",
                ("help-about-symbolic", "menu-open.svg"),
                move |desktop, _, cx| desktop.send(DesktopAction::Open(open.clone()), cx),
            ))
            .child(self.open_with_row(cx, path))
            .child(self.separator("desktop-menu-separator-0"))
            .child(self.command_row(
                cx,
                "desktop-copy",
                "复制",
                Some(("edit-copy-symbolic", "clipboard.svg")),
                Some(HINT_COPY),
                move |desktop, _, cx| desktop.copy_path(copy.clone(), false, cx),
            ))
            .child(self.command_row(
                cx,
                "desktop-cut",
                "剪切",
                Some(("edit-cut-symbolic", "menu-pencil.svg")),
                Some(HINT_CUT),
                move |desktop, _, cx| desktop.copy_path(cut.clone(), true, cx),
            ));
        if self.can_paste {
            menu = menu.child(self.command_row(
                cx,
                "desktop-paste",
                "粘贴",
                Some(("edit-paste-symbolic", "clipboard.svg")),
                Some(HINT_PASTE),
                move |desktop, _, cx| desktop.paste_path(paste.clone(), cx),
            ));
        }
        menu = menu
            .child(self.separator("desktop-menu-separator-1"))
            .child(self.row(
                cx,
                "desktop-info",
                "显示简介",
                ("dialog-information-symbolic", "menu-info.svg"),
                move |desktop, _, cx| desktop.inspect_path(inspect.clone(), cx),
            ))
            .child(self.row(
                cx,
                "desktop-quick-look",
                "快速查看",
                ("zoom-fit-best-symbolic", "menu-eye.svg"),
                move |desktop, _, cx| desktop.send(DesktopAction::Preview(quick.clone()), cx),
            ))
            .child(self.separator("desktop-menu-separator-2"))
            .child(self.row(
                cx,
                "desktop-trash",
                "移到废纸篓",
                ("user-trash-symbolic", "menu-trash.svg"),
                move |desktop, _, cx| desktop.send(DesktopAction::Trash(trash.clone()), cx),
            ))
            .child(self.row(
                cx,
                "desktop-open-directory",
                "在文件管理器中显示",
                ("folder-open-symbolic", "menu-folder-open.svg"),
                move |desktop, _, cx| desktop.send(DesktopAction::Reveal(reveal.clone()), cx),
            ));
        menu.into_any_element()
    }

    fn card_contents(&self, cx: &mut Context<Self>) -> AnyElement {
        if let Some(path) = self.target.clone() {
            return self.entry_contents(cx, path);
        }
        let mut menu = div()
            .id("desktop-menu-content")
            .w_full()
            .h_full()
            .overflow_y_scroll()
            .p(px(DESKTOP_MENU_PADDING))
            .flex()
            .flex_col();
        if self.has_selection {
            let selected = self.selected.clone();
            menu = menu
                .child(self.row(
                    cx,
                    "desktop-open",
                    "打开",
                    ("help-about-symbolic", "menu-open.svg"),
                    |desktop, window, cx| desktop.activate(window, cx),
                ))
                .child(self.open_with_row(cx, selected.clone().unwrap_or_default()))
                .child(self.separator("desktop-menu-separator-0"))
                .child(self.command_row(
                    cx,
                    "desktop-copy",
                    "复制",
                    Some(("edit-copy-symbolic", "clipboard.svg")),
                    Some(HINT_COPY),
                    |desktop, _, cx| desktop.copy_selection(false, cx),
                ))
                .child(self.command_row(
                    cx,
                    "desktop-cut",
                    "剪切",
                    Some(("edit-cut-symbolic", "menu-pencil.svg")),
                    Some(HINT_CUT),
                    |desktop, _, cx| desktop.copy_selection(true, cx),
                ));
            if self.can_paste {
                menu = menu.child(self.command_row(
                    cx,
                    "desktop-paste",
                    "粘贴",
                    Some(("edit-paste-symbolic", "clipboard.svg")),
                    Some(HINT_PASTE),
                    |desktop, _, cx| desktop.paste(cx),
                ));
            }
            menu = menu
                .child(self.command_row(
                    cx,
                    "desktop-trash",
                    "移到废纸篓",
                    Some(("user-trash-symbolic", "menu-trash.svg")),
                    Some(HINT_TRASH),
                    |desktop, _, cx| desktop.trash(cx),
                ))
                .child(self.separator("desktop-menu-separator-1"))
                .child(self.command_row(
                    cx,
                    "desktop-info",
                    "显示简介",
                    Some(("dialog-information-symbolic", "menu-info.svg")),
                    None,
                    |desktop, _, cx| desktop.inspect(false, cx),
                ))
                .child(self.command_row(
                    cx,
                    "desktop-quick-look",
                    "快速查看",
                    Some(("zoom-fit-best-symbolic", "menu-eye.svg")),
                    None,
                    |desktop, _, cx| desktop.inspect(true, cx),
                ))
                .child(self.command_row(
                    cx,
                    "desktop-rename",
                    "重命名…",
                    Some(("document-edit-symbolic", "menu-pencil.svg")),
                    None,
                    |desktop, window, cx| desktop.begin_rename(window, cx),
                ));
            if self.has_image {
                menu = menu.child(self.command_row(
                    cx,
                    "desktop-wallpaper-file",
                    "设为桌面壁纸",
                    Some(("preferences-desktop-wallpaper-symbolic", "wallpaper.svg")),
                    None,
                    move |desktop, _, cx| {
                        if let Some(path) = selected.clone() {
                            desktop.send(DesktopAction::Wallpaper(Some(path)), cx)
                        }
                    },
                ));
            }
            menu = menu.child(self.separator("desktop-menu-separator-2"));
        }
        if self.can_paste && !self.has_selection {
            menu = menu
                .child(self.command_row(
                    cx,
                    "desktop-paste",
                    "粘贴",
                    Some(("edit-paste-symbolic", "clipboard.svg")),
                    Some(HINT_PASTE),
                    |desktop, _, cx| desktop.paste(cx),
                ))
                .child(self.separator("desktop-menu-separator-paste"));
        }
        menu = menu
            .child(self.command_row(
                cx,
                "desktop-auto-arrange",
                "自动整理",
                Some(("view-grid-symbolic", "grid.svg")),
                None,
                |desktop, _, cx| desktop.auto_arrange(cx),
            ))
            .child(self.command_row(
                cx,
                "desktop-new-folder",
                "新建文件夹…",
                Some(("folder-new-symbolic", "menu-folder-plus.svg")),
                None,
                |desktop, window, cx| desktop.begin_new_folder(window, cx),
            ))
            .child(self.command_row(
                cx,
                "desktop-refresh",
                "刷新桌面",
                Some(("view-refresh-symbolic", "menu-refresh.svg")),
                None,
                |desktop, _, cx| desktop.refresh(cx),
            ))
            .child(self.command_row(
                cx,
                "desktop-open-directory",
                "打开桌面文件夹",
                Some(("folder-open-symbolic", "menu-folder-open.svg")),
                None,
                |desktop, _, cx| desktop.open_desktop_folder(cx),
            ))
            .child(self.separator("desktop-menu-separator-3"))
            .child(self.command_row(
                cx,
                "desktop-wallpaper",
                "更换壁纸…",
                Some(("preferences-desktop-wallpaper-symbolic", "wallpaper.svg")),
                None,
                |desktop, _, cx| desktop.send(DesktopAction::Wallpaper(None), cx),
            ))
            .child(self.command_row(
                cx,
                "desktop-settings",
                "桌面设置…",
                Some(("preferences-system-symbolic", "settings.svg")),
                None,
                |desktop, _, cx| desktop.send(DesktopAction::Settings, cx),
            ));
        menu.into_any_element()
    }

    fn app_icon(&self, app: &OpenWithApp) -> AnyElement {
        match &app.icon {
            Some(path) => img(path.clone())
                .size(px(DESKTOP_MENU_ICON))
                .object_fit(ObjectFit::Contain)
                .into_any_element(),
            None => self.icon("application-x-executable-symbolic", "menu-open.svg"),
        }
    }

    /// One application row in the Open With flyout. The icon comes from the
    /// catalog (a rasterized theme icon) and the click launches that entry
    /// directly, without the modal chooser in between.
    fn submenu_app_row(
        &self,
        index: usize,
        app: &OpenWithApp,
        path: PathBuf,
    ) -> AnyElement {
        let hover = self.colors().hover();
        let desktop = self.desktop;
        let desktop_file = app.desktop_file.clone();
        let selector = format!("desktop-menu-open-with-{index}");
        div()
            .id(SharedString::from(selector.clone()))
            .debug_selector(move || selector.clone())
            .h(px(DESKTOP_MENU_ROW_H))
            .px(px(4.))
            .flex()
            .items_center()
            .gap(px(8.))
            .rounded(px(5.))
            .text_size(px(13.))
            .line_height(px(16.))
            .cursor_pointer()
            .hover(move |style| style.bg(hover))
            .child(
                div()
                    .debug_selector(move || format!("desktop-menu-icon-desktop-open-with-{index}"))
                    .size(px(DESKTOP_MENU_ICON))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(self.app_icon(app)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(app.name.clone()),
            )
            .on_click(move |_, _, cx| {
                let _ = desktop.update(cx, |desktop, _, cx| {
                    desktop.send(
                        DesktopAction::LaunchWith {
                            desktop_file: desktop_file.clone(),
                            path: path.clone(),
                        },
                        cx,
                    )
                });
            })
            .into_any_element()
    }

    fn submenu_contents(&self, path: PathBuf) -> AnyElement {
        let mut menu = div()
            .id("desktop-submenu-content")
            .w_full()
            .h_full()
            .overflow_y_scroll()
            .p(px(DESKTOP_MENU_PADDING))
            .flex()
            .flex_col();
        for (index, app) in self.apps.iter().enumerate() {
            menu = menu.child(self.submenu_app_row(index, app, path.clone()));
        }
        let other = path;
        menu.child(self.separator("desktop-menu-submenu-separator"))
            .child(
                self.command_row_body(
                    "desktop-open-with-other",
                    "其他应用…",
                    Some(("application-x-executable-symbolic", "menu-open.svg")),
                    None,
                    move |desktop, _, cx| {
                        desktop.send(DesktopAction::OpenWith(other.clone()), cx)
                    },
                )
                .into_any_element(),
            )
            .into_any_element()
    }

    fn submenu_surface(&self, card: Bounds<Pixels>) -> AnyElement {
        let colors = self.colors();
        let path = self.open_with_path().unwrap_or_default();
        div()
            .id("desktop-context-submenu")
            .debug_selector(|| "desktop-context-submenu".into())
            .absolute()
            .left(card.origin.x)
            .top(card.origin.y)
            .w(card.size.width)
            .h(card.size.height)
            .rounded(px(DESKTOP_MENU_RADIUS))
            .bg(colors.surface())
            .text_color(colors.text())
            .border_1()
            .border_color(colors.line())
            .shadow(vec![BoxShadow {
                color: colors.shadow(),
                offset: point(px(0.), px(8.)),
                blur_radius: px(24.),
                spread_radius: px(0.),
            }])
            .overflow_hidden()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .child(self.submenu_contents(path))
            .into_any_element()
    }
}

impl Render for DesktopMenuView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let card = self.card();
        let flyout = (self.submenu && !self.apps.is_empty()).then(|| self.submenu_card());
        let cards = match flyout {
            Some(flyout) => vec![card, flyout],
            None => vec![card],
        };
        let desired = (self.appearance.frost > 0.01).then(|| cards.clone());
        if self.glass != desired {
            if self.appearance.frost > 0.01 {
                // Set the shape before asking for the effect so the compositor
                // never blurs the whole output for one frame.
                window.set_glass_region(Some(&menu_frost_regions(&cards)));
                window.set_background_appearance(WindowBackgroundAppearance::Blurred);
            } else {
                window.set_glass_region(Some(&[]));
                window.set_background_appearance(WindowBackgroundAppearance::Transparent);
            }
            self.glass = desired;
        }
        let colors = self.colors();
        let backdrop = div()
            .id("desktop-menu-backdrop")
            .absolute()
            .inset_0()
            // A barely-there wash so the card reads as modal without dimming
            // the desktop it belongs to.
            .bg(rgba(0x00000001))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.dismiss(cx)),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _, _, cx| this.dismiss(cx)),
            );
        let menu = div()
            .id("desktop-context-menu")
            .debug_selector(|| "desktop-context-menu".into())
            .absolute()
            .left(card.origin.x)
            .top(card.origin.y)
            .w(card.size.width)
            .h(card.size.height)
            .rounded(px(DESKTOP_MENU_RADIUS))
            .bg(colors.surface())
            .text_color(colors.text())
            .border_1()
            .border_color(colors.line())
            .shadow(vec![BoxShadow {
                color: colors.shadow(),
                offset: point(px(0.), px(8.)),
                blur_radius: px(24.),
                spread_radius: px(0.),
            }])
            .overflow_hidden()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .child(self.card_contents(cx));
        let mut layer = div()
            .id("desktop-menu-layer")
            .size_full()
            .key_context("ClarionDesktopMenu")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    // Escape backs out one level at a time, like a native
                    // submenu, before taking the whole menu down.
                    if this.submenu {
                        this.submenu = false;
                        cx.notify();
                    } else {
                        this.dismiss(cx);
                    }
                }
            }))
            .child(backdrop)
            .child(menu);
        if let (Some(flyout), true) = (flyout, self.submenu) {
            layer = layer.child(self.submenu_surface(flyout));
        }
        layer.into_any_element()
    }
}
