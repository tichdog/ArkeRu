// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.

//! Drawing the disk space window: the drive row, the path of the folder in view, the folders of
//! that folder on the left and the sunburst on the right.

use std::rc::Rc;

use arke_core::diskusage::Tree;
use arke_core::format::{format_count, format_size};
use gpui::{
    AnyElement, ClickEvent, Context, IntoElement, SharedString, Window, WindowControlArea, div,
    prelude::*, px, svg, uniform_list,
};
use rust_i18n::t;

use super::sunburst::{self, share_text};
use super::{
    CloseDiskUsage, DiskUsage, DiskUsageRefresh, DiskUsageUp, DriveChoice, NextControl,
    PrevControl, sc,
};
use crate::a11y::A11yExt as _;
use crate::assets::Icon;
use crate::components::{Button, ButtonVariant, Segmented};
use crate::explorer::caption_buttons;
use crate::keynav::KeyStop;
use crate::theme::{self, UiFont as _};
use crate::workspace::TooltipBelowExt;

/// The left column at 100%: as wide as Filelight's folder table, and as tall as the window.
const TABLE_W: f32 = 408.;
const TABLE_W_MIN: f32 = 300.;

/// The window's frame, its parts.
pub(super) fn render(
    this: &mut DiskUsage,
    window: &mut Window,
    cx: &mut Context<DiskUsage>,
) -> AnyElement {
    let title = t!("disk_usage.title").into_owned();
    div()
        .id("disk-usage")
        .a11y_lazy(gpui::Role::Dialog, || title.clone())
        .key_context(super::CONTEXT)
        .track_focus(&this.focus)
        .on_action(cx.listener(|this, _: &CloseDiskUsage, window, cx| {
            this.close_window(window, cx);
        }))
        .on_action(cx.listener(|this, _: &DiskUsageUp, _, cx| this.go_up(cx)))
        .on_action(cx.listener(|this, _: &DiskUsageRefresh, _, cx| this.refresh(cx)))
        .on_action(|_: &NextControl, window, cx| window.focus_next(cx))
        .on_action(|_: &PrevControl, window, cx| window.focus_prev(cx))
        .size_full()
        .flex()
        .flex_col()
        .bg(theme::frame())
        .ui_font()
        .text_size(theme::fs_13())
        .text_color(theme::text())
        .child(title_bar(this, window))
        .child(toolbar(this, cx))
        .child(path_bar(this, cx))
        .child(body(this, cx))
        .into_any_element()
}

fn title_bar(this: &DiskUsage, window: &Window) -> AnyElement {
    let title = match this.current_drive() {
        Some(drive) => format!("{} - {}", t!("disk_usage.title"), drive.label),
        None => t!("disk_usage.title").into_owned(),
    };
    div()
        .flex_none()
        .h(px(sc(44.)))
        .flex()
        .items_center()
        .child(
            div()
                .id("du-titlebar")
                .window_control_area(WindowControlArea::Drag)
                .flex_1()
                .h_full()
                .px(theme::s_16())
                .flex()
                .items_center()
                .gap(theme::s_8())
                .child(
                    svg()
                        .path(Icon::PieChart.path())
                        .size(theme::icon())
                        .flex_none()
                        .text_color(theme::text_muted()),
                )
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_size(theme::fs_13())
                        .text_color(theme::text_muted())
                        .child(title),
                ),
        )
        .child(div().pr(theme::s_8()).child(caption_buttons(window)))
        .into_any_element()
}

/// The drives, and the scan's button.
fn toolbar(this: &mut DiskUsage, cx: &mut Context<DiskUsage>) -> AnyElement {
    let scanning = this.scanning.is_some();
    let mut track = Segmented::new();
    let choices = this.drives.clone();
    for (ix, drive) in choices.iter().enumerate() {
        track = track.child(drive_segment(this, ix, drive, cx));
    }
    let label: AnyElement = if choices.is_empty() {
        div()
            .px(theme::s_8())
            .text_size(theme::fs_12())
            .text_color(theme::text_subtle())
            .child(t!("disk_usage.finding_drives").into_owned())
            .into_any_element()
    } else {
        track.into_any_element()
    };
    let action = if scanning {
        Button::new("du-cancel", t!("disk_usage.cancel"))
            .icon(Icon::Close)
            .variant(ButtonVariant::Quiet)
            .key_stop()
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.cancel_scan(cx)))
            .into_any_element()
    } else {
        Button::new("du-refresh", t!("disk_usage.refresh"))
            .icon(Icon::Refresh)
            .disabled(this.root.is_none())
            .key_stop()
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.refresh(cx)))
            .into_any_element()
    };
    div()
        .flex_none()
        .px(theme::s_12())
        .py(theme::s_8())
        .flex()
        .items_center()
        .gap(theme::s_8())
        .border_b_1()
        .border_color(theme::line())
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(theme::s_6())
                .child(label),
        )
        .child(action)
        .into_any_element()
}

fn drive_segment(
    this: &mut DiskUsage,
    ix: usize,
    drive: &DriveChoice,
    cx: &mut Context<DiskUsage>,
) -> AnyElement {
    let on = this.root.as_deref() == Some(drive.path.as_path());
    let path = drive.path.clone();
    let letter = drive.letter_or_path();
    let name = drive
        .label
        .strip_suffix(&format!(" ({letter})"))
        .unwrap_or(&drive.label)
        .to_string();
    let tip = if drive.total > 0 {
        t!(
            "disk_usage.drive_space",
            free = format_size(drive.free),
            total = format_size(drive.total)
        )
        .into_owned()
    } else {
        drive.label.clone()
    };
    let colour = if on {
        theme::signal()
    } else {
        theme::text_muted()
    };
    div()
        .id(("du-drive", ix))
        .a11y_lazy(gpui::Role::RadioButton, || drive.label.clone())
        .aria_toggled(crate::a11y::toggled(on))
        .key_stop()
        .h(theme::h_ctl_sm())
        .px(theme::s_8())
        .flex()
        .items_center()
        .gap(theme::s_6())
        .cursor_pointer()
        .map(|d| crate::components::segment(d, on, theme::text_muted()))
        .child(
            svg()
                .path(Icon::Drive.path())
                .flex_none()
                .size(theme::icon_sm())
                .text_color(colour),
        )
        .child(
            div()
                .flex_none()
                .text_size(theme::fs_12())
                .font_weight(theme::FW_STRONG)
                .child(letter),
        )
        .when(!name.is_empty(), |d| {
            d.child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_size(theme::fs_12())
                    .text_color(theme::text_muted())
                    .child(name),
            )
        })
        .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.pick_drive(path.clone(), cx)))
        .tooltip_below(tip)
        .into_any_element()
}

/// Up, where the folder in view is, and what it holds.
fn path_bar(this: &mut DiskUsage, cx: &mut Context<DiskUsage>) -> AnyElement {
    let Some(tree) = this.tree.clone() else {
        return div()
            .flex_none()
            .h(px(sc(38.)))
            .border_b_1()
            .border_color(theme::line())
            .into_any_element();
    };
    let current = this.current;
    let folder = tree.folder(current);
    let (bytes, files, folders) = folder.map_or((0, 0, 0), |f| (f.bytes, f.files, f.folders));
    let up = Button::new("du-up", t!("disk_usage.up"))
        .icon(Icon::ArrowUp)
        .variant(ButtonVariant::Subtle)
        .disabled(folder.is_none_or(|f| f.parent.is_none()) && this.history.is_empty())
        .key_stop()
        .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.go_up(cx)));
    let crumbs = path_crumbs(this, cx);
    let counts = t!(
        "props.contains",
        files = tn!("props.n_files", super::count(files)),
        folders = tn!("props.n_folders", super::count(folders))
    )
    .into_owned();
    let took = this
        .elapsed
        .filter(|d| !d.is_zero())
        .map(|d| t!("disk_usage.took", time = crate::op_center::duration_text(d)).into_owned());
    let mut summary = vec![format_size(bytes), counts];
    if let Some(took) = took {
        summary.push(took);
    }
    div()
        .flex_none()
        .h(px(sc(38.)))
        .px(theme::s_12())
        .flex()
        .items_center()
        .gap(theme::s_8())
        .border_b_1()
        .border_color(theme::line())
        .child(up)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(theme::s_2())
                .child(crumbs),
        )
        .child(
            div()
                .flex_none()
                .text_size(theme::fs_12())
                .text_color(theme::text_muted())
                .child(summary.join(" · ")),
        )
        .into_any_element()
}

/// Where the folder in view is: a crumb per level, the last one not a link.
fn path_crumbs(this: &mut DiskUsage, cx: &mut Context<DiskUsage>) -> AnyElement {
    let mut crumbs = div().flex().items_center().gap(theme::s_2());
    let chain = this.crumbs();
    let last = chain.len().saturating_sub(1);
    for (ix, (id, name)) in chain.into_iter().enumerate() {
        if ix > 0 {
            crumbs = crumbs.child(
                svg()
                    .path(Icon::ChevronRight.path())
                    .size(theme::icon_sm())
                    .flex_none()
                    .text_color(theme::text_subtle()),
            );
        }
        let text = if ix == 0 {
            name.trim_end_matches(['\\', '/']).to_string()
        } else {
            name
        };
        if ix == last {
            crumbs = crumbs.child(
                div()
                    .id(("du-crumb-current", ix))
                    .a11y(gpui::Role::Heading, text.clone())
                    .min_w_0()
                    .truncate()
                    .text_size(theme::fs_12())
                    .text_color(theme::text())
                    .child(text),
            );
        } else {
            crumbs = crumbs.child(
                div()
                    .id(("du-crumb", ix))
                    .a11y(gpui::Role::Link, text.clone())
                    .min_w_0()
                    .truncate()
                    .cursor_pointer()
                    .text_size(theme::fs_12())
                    .text_color(theme::text_muted())
                    .hover(|s| s.underline().text_color(theme::text()))
                    .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.go_into(id, cx);
                    }))
                    .child(text),
            );
        }
    }
    crumbs.into_any_element()
}

/// The window's content: the scan's state, or the folders and the chart.
#[expect(
    clippy::too_many_lines,
    reason = "one body for each state of the scan, read top to bottom"
)]
fn body(this: &mut DiskUsage, cx: &mut Context<DiskUsage>) -> AnyElement {
    if let Some(error) = this.error.clone() {
        return state_message(
            Icon::Info,
            t!("disk_usage.failed", error = error).into_owned(),
            t!("disk_usage.try_again").into_owned(),
            cx,
        );
    }
    if this.cancelled {
        return state_message(
            Icon::PieChart,
            t!("disk_usage.cancelled").into_owned(),
            t!("disk_usage.try_again").into_owned(),
            cx,
        );
    }
    if let Some(scanning) = &this.scanning {
        let progress = scanning.progress;
        let drive = this
            .current_drive()
            .map_or_else(|| scanning.root.display().to_string(), |d| d.label);
        let counts = t!(
            "props.contains",
            files = tn!("props.n_files", super::count(progress.files)),
            folders = tn!("props.n_folders", super::count(progress.folders))
        )
        .into_owned();
        return div()
            .flex_1()
            .min_h_0()
            .mx(theme::s_8())
            .mb(theme::s_8())
            .rounded(theme::r_12())
            .bg(theme::paper())
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(theme::s_8())
            .child(spinner())
            .child(
                div()
                    .text_size(theme::fs_20())
                    .font_weight(theme::FW_STRONG)
                    .child(t!("disk_usage.scanning", drive = drive).into_owned()),
            )
            .child(
                div()
                    .text_size(theme::fs_13())
                    .text_color(theme::text_muted())
                    .child(format!("{} · {counts}", format_size(progress.bytes))),
            )
            .child(
                div()
                    .max_w(px(sc(430.)))
                    .text_center()
                    .text_size(theme::fs_12())
                    .text_color(theme::text_subtle())
                    .child(t!("disk_usage.scanning_hint").into_owned()),
            )
            .child(
                Button::new("du-cancel-state", t!("disk_usage.cancel"))
                    .key_stop()
                    .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.cancel_scan(cx))),
            )
            .into_any_element();
    }
    let Some(tree) = this.tree.clone() else {
        return div()
            .flex_1()
            .min_h_0()
            .mx(theme::s_8())
            .mb(theme::s_8())
            .rounded(theme::r_12())
            .bg(theme::paper())
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(theme::s_8())
            .child(
                svg()
                    .path(Icon::Drive.path())
                    .size(theme::icon_empty())
                    .text_color(theme::text_subtle()),
            )
            .child(
                div()
                    .text_size(theme::fs_15())
                    .text_color(theme::text_muted())
                    .child(t!("disk_usage.choose_drive").into_owned()),
            )
            .into_any_element();
    };
    let current = this.current;
    let total = tree.folder(current).map_or(0, |f| f.bytes);
    div()
        .flex_1()
        .min_h_0()
        .mx(theme::s_8())
        .mb(theme::s_8())
        .flex()
        .flex_col()
        .rounded(theme::r_12())
        .bg(theme::paper())
        .overflow_hidden()
        .when(this.partial, |d| {
            d.child(
                div()
                    .flex_none()
                    .px(theme::s_12())
                    .py(theme::s_4())
                    .flex()
                    .items_center()
                    .gap(theme::s_4())
                    .text_size(theme::fs_11())
                    .text_color(theme::danger())
                    .child(
                        svg()
                            .path(Icon::Info.path())
                            .flex_none()
                            .size(theme::icon_sm())
                            .text_color(theme::danger()),
                    )
                    .child(t!("disk_usage.partial").into_owned()),
            )
        })
        .child(
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .child(folder_table(this, &tree, total, cx))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .relative()
                        .child(sunburst::chart(this, cx)),
                ),
        )
        .into_any_element()
}

fn spinner() -> AnyElement {
    let layer = |path: SharedString| {
        svg()
            .absolute()
            .top_0()
            .left_0()
            .size(px(sc(32.)))
            .path(path)
    };
    div()
        .relative()
        .flex_none()
        .size(px(sc(32.)))
        .child(layer(crate::assets::RING_TRACK.into()).text_color(theme::line_strong()))
        .child(layer(crate::assets::ring_arc(0.22).into()).text_color(theme::signal()))
        .into_any_element()
}

fn state_message(
    icon: Icon,
    text: String,
    action: String,
    cx: &mut Context<DiskUsage>,
) -> AnyElement {
    div()
        .flex_1()
        .min_h_0()
        .mx(theme::s_8())
        .mb(theme::s_8())
        .rounded(theme::r_12())
        .bg(theme::paper())
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(theme::s_8())
        .child(
            svg()
                .path(icon.path())
                .size(theme::icon_empty())
                .text_color(theme::text_subtle()),
        )
        .child(
            div()
                .max_w(px(sc(460.)))
                .text_center()
                .text_size(theme::fs_13())
                .text_color(theme::text_muted())
                .child(text),
        )
        .child(
            Button::new("du-retry", action)
                .key_stop()
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.refresh(cx))),
        )
        .into_any_element()
}

/// The left column: the folders of the folder in view, biggest first, and the files directly in
/// it as the last row.
fn folder_table(
    this: &mut DiskUsage,
    tree: &Tree,
    total: u64,
    cx: &mut Context<DiskUsage>,
) -> AnyElement {
    let current = this.current;
    let folder = tree.folder(current);
    let children = tree.children(current).len();
    let rows = children + usize::from(folder.is_some_and(|f| f.direct_bytes > 0));
    let list = uniform_list(
        "du-folders",
        rows,
        cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
            this.folder_rows(range, total, cx)
        }),
    )
    .track_scroll(&this.scroll)
    .flex_1();
    div()
        .flex_none()
        .w(px(sc(TABLE_W)))
        .min_w(px(sc(TABLE_W_MIN)))
        .flex()
        .flex_col()
        .border_r_1()
        .border_color(theme::line())
        .child(table_header())
        .when(rows == 0, |d| d.child(empty_folder()))
        .when(rows > 0, |d| {
            d.child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .child(list)
                    .child(crate::scrollbar::scrollbar(
                        this.scroll.0.borrow().base_handle.clone(),
                        Rc::clone(&this.scrollbar),
                    )),
            )
        })
        .into_any_element()
}

fn table_header() -> AnyElement {
    let cell = |text: String, width: Option<f32>| {
        let mut d = div()
            .text_size(theme::fs_11())
            .text_color(theme::text_subtle());
        if let Some(width) = width {
            d = d.flex_none().w(px(sc(width))).text_right();
        } else {
            d = d.flex_1().min_w_0();
        }
        d.child(text)
    };
    div()
        .flex_none()
        .h(theme::h_ctl_sm())
        .px(theme::s_12())
        .flex()
        .items_center()
        .gap(theme::s_8())
        .border_b_1()
        .border_color(theme::line())
        // The dot, the gap and the folder icon the rows have before their name.
        .child(div().flex_none().w(px(sc(31.))))
        .child(cell(t!("disk_usage.folder").into_owned(), None))
        .child(cell(t!("disk_usage.items").into_owned(), Some(70.)))
        .child(cell(t!("disk_usage.size").into_owned(), Some(78.)))
        .child(cell(t!("disk_usage.column_share").into_owned(), Some(48.)))
        .into_any_element()
}

fn empty_folder() -> AnyElement {
    div()
        .flex_1()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(theme::s_6())
        .child(
            svg()
                .path(Icon::Folder.path())
                .size(theme::icon_empty())
                .text_color(theme::text_subtle()),
        )
        .child(
            div()
                .text_size(theme::fs_13())
                .text_color(theme::text_muted())
                .child(t!("disk_usage.empty").into_owned()),
        )
        .into_any_element()
}

impl DiskUsage {
    /// The rows `range` of the folder list: its folders, then the files directly in it.
    fn folder_rows(
        &mut self,
        range: std::ops::Range<usize>,
        total: u64,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let Some(tree) = self.tree.clone() else {
            return Vec::new();
        };
        let current = self.current;
        let Some(folder) = tree.folder(current) else {
            return Vec::new();
        };
        let children = tree.children(current);
        range
            .filter_map(|ix| {
                if let Some(&id) = children.get(ix) {
                    let child = tree.folder(id)?;
                    Some(folder_row(
                        ix,
                        id,
                        child.name.to_string(),
                        child.files.saturating_add(child.folders),
                        child.bytes,
                        total,
                        true,
                        cx,
                    ))
                } else if ix == children.len() && folder.direct_bytes > 0 {
                    Some(folder_row(
                        ix,
                        current,
                        t!("disk_usage.files").into_owned(),
                        folder.direct_files,
                        folder.direct_bytes,
                        total,
                        false,
                        cx,
                    ))
                } else {
                    None
                }
            })
            .collect()
    }
}

/// One row of the folder table. `folder`: click it to go in (the files row doesn't).
fn folder_row(
    ix: usize,
    id: u32,
    name: String,
    files: u64,
    bytes: u64,
    total: u64,
    folder: bool,
    cx: &mut Context<DiskUsage>,
) -> AnyElement {
    let spoken = name.clone();
    let row = div()
        .id(("du-row", ix))
        .debug_selector(move || format!("du-row-{ix}"))
        .when(folder, |d| d.a11y(gpui::Role::Button, spoken.clone()))
        .w_full()
        .h(theme::h_row())
        .px(theme::s_12())
        .flex()
        .items_center()
        .gap(theme::s_8())
        .rounded(theme::r_8())
        .when(folder, |d| {
            d.cursor_pointer()
                .hover(|s| s.bg(theme::wash()))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.go_into(id, cx);
                }))
        })
        .child(
            div()
                .size(px(sc(7.)))
                .flex_none()
                .rounded(theme::R_FULL)
                .bg(if folder {
                    theme::chart(ix, 0)
                } else {
                    theme::text_subtle()
                }),
        )
        .child(
            svg()
                .path(Icon::Folder.path())
                .flex_none()
                .size(theme::icon())
                .text_color(theme::text_subtle()),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_size(theme::fs_13())
                .child(name),
        )
        .child(
            div()
                .debug_selector(move || format!("du-objects-{ix}"))
                .flex_none()
                .w(px(sc(70.)))
                .text_right()
                .text_size(theme::fs_12())
                .text_color(theme::text_subtle())
                .child(format_count(super::count(files))),
        )
        .child(
            div()
                .debug_selector(move || format!("du-size-{ix}"))
                .flex_none()
                .w(px(sc(78.)))
                .text_right()
                .text_size(theme::fs_12())
                .text_color(theme::text_muted())
                .child(format_size(bytes)),
        )
        .child(
            div()
                .debug_selector(move || format!("du-share-{ix}"))
                .flex_none()
                .w(px(sc(48.)))
                .text_right()
                .text_size(theme::fs_12())
                .text_color(theme::text_subtle())
                .child(share_text(bytes, total)),
        );
    row.into_any_element()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    #[test]
    fn a_drive_label_drops_its_letter() {
        let drive = DriveChoice {
            label: "Local Disk (C:)".into(),
            path: PathBuf::from(r"C:\"),
            free: 1,
            total: 2,
        };
        assert_eq!(drive.letter_or_path(), "C:");
    }
}
