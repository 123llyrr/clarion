// SPDX-License-Identifier: GPL-3.0-or-later
//! The shared application chooser sheet.
//!
//! It is deliberately not an Open With-only card: any future "pick an
//! application" flow can hand it a list and a path. The sheet follows the
//! Spotlight geometry and keyboard model (Up/Down, Ctrl-J/K, Ctrl-N/P and
//! Enter) so the two surfaces feel like one component family.

use super::*;
use crate::app::OpenWithApp;
use crate::backend::Command;

/// Match Spotlight's row rhythm so keyboard stepping and scrolling agree with
/// the palette users already know.
const APP_ROW_H: f32 = 54.;
const APP_ROW_GAP: f32 = 4.;
const APP_ROW_PITCH: f32 = APP_ROW_H + APP_ROW_GAP;
const APP_SIDE: f32 = 24.;
/// The title bar centres both corner buttons on the card's 31px corner arc:
/// their centres sit at (R, R) and (W-R, R), so the diagonal centreline from
/// each outer corner passes through the button's own centre.
const APP_CORNER: f32 = crate::app::panels::SPOTLIGHT_RADIUS;
const APP_CLOSE: f32 = super::POPUP_CLOSE_SIZE;
const APP_LINK: f32 = 28.;
const APP_HEADER_H: f32 = APP_CORNER * 2.;

pub(super) fn visible_apps<'a>(query: &str, apps: &'a [OpenWithApp]) -> Vec<&'a OpenWithApp> {
    let query = query.trim().to_lowercase();
    apps.iter()
        .filter(|app| query.is_empty() || app.name.to_lowercase().contains(&query))
        .collect()
}

impl ShellView {
    pub(super) fn app_chooser_visible(&self) -> Vec<&OpenWithApp> {
        match &self.state.panel {
            Some(Panel::OpenWith { apps, .. }) => visible_apps(&self.query, apps),
            _ => Vec::new(),
        }
    }

    /// Keep the keyboard selection in the sheet's scrollport. The rows use the
    /// same fixed pitch as Spotlight's application list.
    pub(super) fn app_chooser_selection_into_view(&self) {
        let viewport = f32::from(self.scroll.bounds().size.height);
        if viewport <= 0. {
            return;
        }
        let scrolled = (-f32::from(self.scroll.offset().y)).max(0.);
        let top = (scrolled / APP_ROW_PITCH).floor() as usize;
        let visible = (viewport / APP_ROW_PITCH).floor().max(1.) as usize;
        let row = self.selection;
        let first = if row < top {
            row
        } else if row >= top + visible {
            row + 1 - visible
        } else {
            return;
        };
        self.scroll
            .set_offset(point(px(0.), px(-(first as f32 * APP_ROW_PITCH))));
    }

    pub(super) fn app_chooser_activate(&mut self, cx: &mut Context<Self>) {
        let Some(Panel::OpenWith { path, apps }) = self.state.panel.clone() else {
            return;
        };
        let visible = visible_apps(&self.query, &apps);
        let Some(app) = visible.get(self.selection) else {
            return;
        };
        let desktop = app.desktop_file.clone();
        self.invoke(
            Action::Backend(Command::LaunchDesktopWithPaths(desktop, vec![path])),
            cx,
        );
        self.invoke(Action::Close, cx);
    }

    pub(super) fn app_chooser_card(
        &self,
        path: &Path,
        apps: &[OpenWithApp],
        p: Palette,
    ) -> AnyElement {
        let host = self.host.clone();
        let visible = visible_apps(&self.query, apps);
        let empty = visible.is_empty();
        let mut rows = div().w_full().flex().flex_col().gap(px(APP_ROW_GAP));
        for (index, app) in visible.iter().enumerate() {
            let selected = index == self.selection;
            let desktop = app.desktop_file.clone();
            let target = path.to_path_buf();
            let host = host.clone();
            let selector = format!("open-with-{}", app.desktop_file.display());
            let icon = self.icon(app.icon.clone(), 36., p);
            let name = app.name.clone();
            rows = rows.child(
                div()
                    .id(SharedString::from(selector.clone()))
                    .debug_selector(move || selector.clone())
                    .h(px(APP_ROW_H))
                    .flex_shrink_0()
                    .px(px(12.))
                    .rounded(px(14.))
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .when(selected, |row| row.bg(p.accent.opacity(0.20)))
                    .hover(move |row| row.bg(p.line))
                    .cursor_pointer()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(icon)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .text_size(px(14.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.fg)
                            .child(name),
                    )
                    .when(selected, |row| {
                        row.child(
                            div()
                                .text_size(px(10.))
                                .text_color(p.muted)
                                .child("↵"),
                        )
                    })
                    .on_click(move |_, _, cx| {
                        host.update(cx, |host, cx| {
                            host.handle(
                                Action::Backend(Command::LaunchDesktopWithPaths(
                                    desktop.clone(),
                                    vec![target.clone()],
                                )),
                                cx,
                            );
                            host.handle(Action::Close, cx);
                        });
                    }),
            );
        }
        if empty {
            rows = rows.child(
                div()
                    .id("open-with-empty")
                    .debug_selector(|| "open-with-empty".into())
                    .py(px(48.))
                    .w_full()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(5.))
                    .child(
                        div()
                            .text_size(px(14.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.fg)
                            .child("没有匹配的应用"),
                    )
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(p.muted)
                            .child("试试其他名称"),
                    ),
            );
        }

        div()
            .id("open-with-card")
            .debug_selector(|| "open-with-card".into())
            .size_full()
            .flex()
            .flex_col()
            .child(self.app_chooser_header(p))
            .child(
                div()
                    .id("open-with-search")
                    .debug_selector(|| "open-with-search".into())
                    .mx(px(APP_SIDE))
                    .mt(px(4.))
                    .h(px(42.))
                    .rounded_full()
                    // Keep the field quiet: a faint wash instead of a raised
                    // card, so the application rows stay the focus.
                    .bg(p.line.opacity(0.35))
                    .flex()
                    .items_center()
                    .gap(px(10.))
                    .px(px(14.))
                    .child(
                        div()
                            .flex_none()
                            .opacity(0.62)
                            .child(self.glyph(
                                &self.themed_glyph_path("system-search-symbolic", "search.svg"),
                                17.,
                                p,
                            )),
                    )
                    .child(div().flex_1().min_w_0().child(self.input.clone())),
            )
            .child(
                div()
                    .id("open-with-list")
                    .debug_selector(|| "open-with-list".into())
                    .mx(px(APP_SIDE))
                    .mt(px(14.))
                    .pb(px(24.))
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .child(rows),
            )
            .into_any_element()
    }

    fn app_chooser_header(&self, p: Palette) -> AnyElement {
        let close = self.host.clone();
        // Equal horizontal and vertical insets put each button's centre on the
        // diagonal through its card corner. Both centres share y = APP_CORNER,
        // so the title's centreline crosses both as well.
        let close_inset = APP_CORNER - APP_CLOSE / 2.;
        let link_inset = APP_CORNER - APP_LINK / 2.;
        div()
            .id("open-with-title-bar")
            .debug_selector(|| "open-with-title-bar".into())
            .relative()
            .w_full()
            .h(px(APP_HEADER_H))
            .flex_shrink_0()
            .child(
                div()
                    .id("open-with-close")
                    .debug_selector(|| "open-with-close".into())
                    .absolute()
                    .left(px(close_inset))
                    .top(px(close_inset))
                    .size(px(APP_CLOSE))
                    .rounded_full()
                    .bg(rgb(0xff5f57))
                    .cursor_pointer()
                    .on_click(move |_, _, cx| {
                        close.update(cx, |host, cx| host.handle(Action::Close, cx))
                    }),
            )
            .child(
                div()
                    .id("open-with-title")
                    .debug_selector(|| "open-with-title".into())
                    .absolute()
                    .left(px(0.))
                    .right(px(0.))
                    .top(px(APP_CORNER - 10.))
                    .text_center()
                    .text_size(px(15.))
                    .line_height(px(20.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("选择应用打开"),
            )
            .child(
                div()
                    .id("open-with-link")
                    .debug_selector(|| "open-with-link".into())
                    .absolute()
                    .right(px(link_inset))
                    .top(px(link_inset))
                    .size(px(APP_LINK))
                    .rounded_full()
                    .bg(rgba(0x00000022))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(self.glyph(
                        &self.themed_glyph_path("external-link-symbolic", "external-link.svg"),
                        14.,
                        p,
                    )),
            )
            .into_any_element()
    }
}
