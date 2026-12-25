// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.

//! The disk space chart: a sunburst of the folder in view, as Filelight draws one. The first ring
//! is its folders and the files directly in it; each ring out is a level deeper. Pointing at a
//! segment says what it is, clicking a folder goes into it, and the center goes back up.

use std::cell::RefCell;
use std::f32::consts::{PI, TAU};
use std::rc::Rc;
use std::sync::Arc;

use arke_core::diskusage::Tree;
use arke_core::format::format_size;
use gpui::{
    Bounds, Context, IntoElement, MouseButton, MouseDownEvent, MouseExitEvent, MouseMoveEvent,
    Path, PathBuilder, Pixels, Window, canvas, div, point, prelude::*, px,
};
use rust_i18n::t;

use super::{DiskUsage, sc};
use crate::a11y::A11yExt as _;
use crate::theme;

/// A ring's width at 100%.
const RING_W: f32 = 26.;
/// The center hole at 100%, at least as big as the text it holds.
const HOLE: f32 = 64.;
/// How many rings at most, so a small window doesn't get hairlines.
const RINGS: usize = 7;
/// The margin between the chart and its box.
const MARGIN: f32 = 18.;
/// A segment narrower than this (at 100%) is not drawn, and its folder's contents are left out:
/// a whole drive has far more folders than a window has pixels, and every one of them used to be
/// a path to build and paint on every frame.
const MIN_SLICE: f32 = 2.5;
/// How many segments a chart may hold at all, a last guard for a tree that is wide as well as
/// deep (the per-ring size already keeps the usual ones far below this).
const MAX_ARCS: usize = 3000;

/// The segment under the pointer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Hit {
    /// A folder in the tree.
    Folder {
        /// Its id.
        id: u32,
        /// The top-level folder whose color it wears.
        color: usize,
        /// Its ring (0: a folder directly in the one in view).
        depth: usize,
    },
    /// The files directly in folder `parent`, as one segment.
    Files {
        /// The folder holding them.
        parent: u32,
        /// The top-level folder whose color it wears.
        color: usize,
        /// Its ring.
        depth: usize,
    },
}

impl Hit {
    /// The folder the label names (a files segment names the folder holding the files).
    pub(super) const fn folder(self) -> u32 {
        match self {
            Self::Folder { id, .. } => id,
            Self::Files { parent, .. } => parent,
        }
    }

    /// What the segment holds, in bytes (looked up from the tree by the caller).
    pub(super) const fn is_files(self) -> bool {
        matches!(self, Self::Files { .. })
    }
}

/// One drawn segment.
#[derive(Clone, Debug)]
struct Segment {
    hit: Hit,
    /// Radians, 0 at the top, clockwise.
    start: f32,
    end: f32,
    inner: f32,
    outer: f32,
    /// Its filled shape, built once with the chart instead of on every frame.
    path: Path,
}

/// The chart of one folder, in the box it is drawn in.
#[derive(Debug)]
struct Chart {
    arcs: Vec<Segment>,
    cx: f32,
    cy: f32,
    hole: f32,
    outer: f32,
}

impl Chart {
    /// The segment at `at`, or `None` outside the rings (the center included).
    fn hit(&self, at: gpui::Point<Pixels>) -> Option<Hit> {
        let (x, y) = (f32::from(at.x) - self.cx, f32::from(at.y) - self.cy);
        let r = x.hypot(y);
        if !(self.hole..=self.outer).contains(&r) {
            return None;
        }
        let angle = angle_at(x, y);
        self.arcs
            .iter()
            .find(|arc| r >= arc.inner && r <= arc.outer && angle >= arc.start && angle <= arc.end)
            .map(|arc| arc.hit)
    }

    /// Whether `at` is on the center disc (which goes up).
    fn in_center(&self, at: gpui::Point<Pixels>) -> bool {
        let (x, y) = (f32::from(at.x) - self.cx, f32::from(at.y) - self.cy);
        x.hypot(y) <= self.hole
    }
}

/// The angle of a point from the middle: 0 at the top, clockwise, in `[0, TAU)`.
fn angle_at(x: f32, y: f32) -> f32 {
    (y.atan2(x) + PI / 2.).rem_euclid(TAU)
}

/// The key a built chart is reused by: the tree, the folder in view, and the box it fills.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ChartKey {
    /// The tree's address: a scanned tree never changes while it is shown.
    tree: usize,
    /// The folder whose contents the chart shows.
    pub(super) node: u32,
    origin_x: u32,
    origin_y: u32,
    width: u32,
    height: u32,
}

impl ChartKey {
    fn of(tree: &Tree, node: u32, bounds: Bounds<Pixels>) -> Self {
        Self {
            tree: std::ptr::from_ref(tree) as usize,
            node,
            origin_x: f32::from(bounds.origin.x).to_bits(),
            origin_y: f32::from(bounds.origin.y).to_bits(),
            width: f32::from(bounds.size.width).to_bits(),
            height: f32::from(bounds.size.height).to_bits(),
        }
    }
}

/// A chart kept between frames, so moving the pointer over the window doesn't rebuild thousands
/// of paths each time.
pub(super) struct CachedChart {
    key: ChartKey,
    chart: Rc<Chart>,
}

/// The chart cache lives with the window, not with one frame's element tree.
pub(super) type ChartCache = RefCell<Option<CachedChart>>;

/// The chart of the folder in view, or `None` when the box is too small to draw one.
fn build(tree: &Tree, node: u32, bounds: Bounds<Pixels>) -> Option<Chart> {
    let width = f32::from(bounds.size.width);
    let height = f32::from(bounds.size.height);
    let outer = (width.min(height) / 2. - sc(MARGIN)).max(0.);
    if outer < sc(60.) {
        return None;
    }
    let hole = (outer * 0.3).max(sc(HOLE)).min(outer - sc(12.));
    let rings = (((outer - hole) / sc(RING_W)).floor() as usize).clamp(1, RINGS);
    let ring_w = (outer - hole) / rings as f32;
    let cx = f32::from(bounds.origin.x) + width / 2.;
    let cy = f32::from(bounds.origin.y) + height / 2.;
    let mut arcs = Vec::new();
    let folder = tree.folder(node)?;
    if folder.bytes > 0 {
        let mut layout = Layout {
            tree,
            arcs: &mut arcs,
            hole,
            outer,
            ring_w,
            rings,
            cx,
            cy,
        };
        layout.add(node, 0., TAU, 0, 0);
    }
    Some(Chart {
        arcs,
        cx,
        cy,
        hole,
        outer,
    })
}

/// Builds the arcs of one folder's contents in `[start, end)` of ring `depth`.
struct Layout<'a> {
    tree: &'a Tree,
    arcs: &'a mut Vec<Segment>,
    hole: f32,
    outer: f32,
    ring_w: f32,
    rings: usize,
    cx: f32,
    cy: f32,
}

impl Layout<'_> {
    fn add(&mut self, node: u32, start: f32, end: f32, depth: usize, color: usize) {
        if self.arcs.len() >= MAX_ARCS {
            return;
        }
        let Some(folder) = self.tree.folder(node) else {
            return;
        };
        let total = folder.bytes;
        if total == 0 || depth >= self.rings || end <= start {
            return;
        }
        let span_all = end - start;
        let (inner, outer) = self.ring(depth);
        let min_span = sc(MIN_SLICE) / inner.midpoint(outer).max(1.);
        let mut at = start;
        // The children first, then what is in them: a tree much wider than the chart is deep
        // gives every folder of a ring its slice before any one folder's contents use the room.
        let mut below: Vec<(u32, f32, f32, usize, bool)> = Vec::new();
        let children = self.tree.children(node);
        for (ix, &child) in children.iter().enumerate() {
            let Some(child_folder) = self.tree.folder(child) else {
                continue;
            };
            if child_folder.bytes == 0 {
                continue;
            }
            let child_color = if depth == 0 { ix } else { color };
            let span = span_all * (child_folder.bytes as f32 / total as f32);
            let child_end = if ix + 1 == children.len() && folder.direct_bytes == 0 {
                end
            } else {
                at + span
            };
            let wide = depth == 0 || span >= min_span;
            if wide && let Some(path) = self.arc_path(inner, outer, at, child_end) {
                self.arcs.push(Segment {
                    hit: Hit::Folder {
                        id: child,
                        color: child_color,
                        depth,
                    },
                    start: at,
                    end: child_end,
                    inner,
                    outer,
                    path,
                });
            }
            below.push((child, at, child_end, child_color, wide));
            at = child_end;
        }
        if folder.direct_bytes > 0 {
            let span = span_all * (folder.direct_bytes as f32 / total as f32);
            if (depth == 0 || span >= min_span)
                && let Some(path) = self.arc_path(inner, outer, at, end)
            {
                self.arcs.push(Segment {
                    hit: Hit::Files {
                        parent: node,
                        color,
                        depth,
                    },
                    start: at,
                    end,
                    inner,
                    outer,
                    path,
                });
            }
        }
        for (child, start, end, color, wide) in below {
            if wide {
                self.add(child, start, end, depth + 1, color);
            }
        }
    }

    fn ring(&self, depth: usize) -> (f32, f32) {
        let inner = self.hole + self.ring_w * depth as f32;
        (inner, (inner + self.ring_w).min(self.outer))
    }

    /// The filled shape of the segment from `start` to `end` between rings `inner` and `outer`.
    fn arc_path(&self, inner: f32, outer: f32, start: f32, end: f32) -> Option<Path> {
        let span = end - start;
        if span <= 0.0001 {
            return None;
        }
        // A gap between neighbors, and between one ring and the next, so the pieces read apart.
        let pad = (0.9 / outer.max(1.)).min(span * 0.08);
        let (a0, a1) = (start + pad, end - pad);
        if a1 <= a0 {
            return None;
        }
        let (r0, r1) = ((inner + 0.7).min(outer), (outer - 0.7).max(inner));
        if r1 <= r0 {
            return None;
        }
        let steps = ((a1 - a0) * r1 / 2.5).ceil().clamp(2., 240.) as usize;
        let at = |r: f32, a: f32| point(px(self.cx + r * a.sin()), px(self.cy - r * a.cos()));
        let mut path = PathBuilder::fill();
        path.move_to(at(r0, a0));
        for step in 1..=steps {
            let a = a0 + (a1 - a0) * step as f32 / steps as f32;
            path.line_to(at(r0, a));
        }
        for step in (0..=steps).rev() {
            let a = a0 + (a1 - a0) * step as f32 / steps as f32;
            path.line_to(at(r1, a));
        }
        path.close();
        path.build().ok()
    }
}

/// The chart in `cache` when it is for `tree` and `node`, else `None` (the next paint builds the
/// one for the folder in view).
fn cached(cache: &ChartCache, tree: &Tree, node: u32) -> Option<Rc<Chart>> {
    let store = cache.borrow();
    let cached = store.as_ref()?;
    (cached.key.tree == std::ptr::from_ref(tree) as usize && cached.key.node == node)
        .then(|| Rc::clone(&cached.chart))
}

/// The chart column of the window: the sunburst, the folder's total in the middle, and the label
/// of the segment under the pointer.
#[expect(
    clippy::too_many_lines,
    reason = "one layout: the canvas, the center and the pointer's label"
)]
pub(super) fn chart(this: &mut DiskUsage, cx: &mut Context<DiskUsage>) -> impl IntoElement {
    let Some(tree) = this.tree() else {
        return div().into_any_element();
    };
    let node = this.current;
    let Some(folder) = tree.folder(node) else {
        return div().into_any_element();
    };
    let total = folder.bytes;
    let hover = this.hover;
    let hovered = hover;
    let prepaint_tree = Arc::clone(&tree);
    let hover_tree = Arc::clone(&tree);
    let click_tree = Arc::clone(&tree);
    // The chart is kept between frames: a pointer move must not rebuild thousands of paths.
    let cache = Rc::clone(&this.chart_cache);
    let hover_box = hover.map(|hit| {
        let id = hit.folder();
        let bytes = if hit.is_files() {
            tree.folder(id).map_or(0, |f| f.direct_bytes)
        } else {
            tree.folder(id).map_or(0, |f| f.bytes)
        };
        let name = if hit.is_files() {
            t!("disk_usage.files").into_owned()
        } else {
            tree.folder(id)
                .map_or_else(String::new, |f| f.name.to_string())
        };
        (name, bytes, hit_color(hit))
    });
    let built = Rc::clone(&cache);
    let chart = canvas(
        move |bounds, _, _| {
            let key = ChartKey::of(&prepaint_tree, node, bounds);
            if let Some(cached) = built.borrow().as_ref().filter(|cached| cached.key == key) {
                return Some(Rc::clone(&cached.chart));
            }
            let chart = build(&prepaint_tree, node, bounds).map(Rc::new);
            if let Some(chart) = &chart {
                *built.borrow_mut() = Some(CachedChart {
                    key,
                    chart: Rc::clone(chart),
                });
            }
            chart
        },
        move |_, chart: Option<Rc<Chart>>, window, _| {
            if let Some(chart) = chart {
                paint(&chart, hovered.as_ref(), window);
            }
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full();
    let folder_name = folder.name.to_string();
    let total_text = format_size(total);
    let hint = t!("disk_usage.chart_hint").into_owned();
    let label = hover_box.map_or_else(
        || {
            div()
                .id("du-chart-hint")
                .absolute()
                .a11y(gpui::Role::Label, hint.clone())
                .left(px(sc(14.)))
                .top(px(sc(12.)))
                .text_size(theme::fs_12())
                .text_color(theme::text_subtle())
                .child(hint)
                .into_any_element()
        },
        |(name, bytes, color)| {
            let spoken = format!("{name}, {}", format_size(bytes));
            div()
                .id("du-chart-hover")
                .absolute()
                .a11y(gpui::Role::Label, spoken)
                .left(px(sc(14.)))
                .top(px(sc(12.)))
                .max_w(px(sc(300.)))
                .px(theme::s_8())
                .py(theme::s_6())
                .rounded(theme::r_8())
                .bg(theme::overlay())
                .shadow(theme::elev_float())
                .flex()
                .items_center()
                .gap(theme::s_6())
                .child(
                    div()
                        .size(px(sc(8.)))
                        .flex_none()
                        .rounded(theme::R_FULL)
                        .bg(color),
                )
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_size(theme::fs_12())
                        .child(name),
                )
                .child(
                    div()
                        .flex_none()
                        .text_size(theme::fs_12())
                        .text_color(theme::text_muted())
                        .child(format_size(bytes)),
                )
                .child(
                    div()
                        .flex_none()
                        .text_size(theme::fs_12())
                        .text_color(theme::text_subtle())
                        .child(share_text(bytes, total)),
                )
                .into_any_element()
        },
    );
    let hover_cache = Rc::clone(&cache);
    let click_cache = Rc::clone(&cache);
    div()
        .id("du-chart")
        .debug_selector(|| "du-chart".to_owned())
        .relative()
        .size_full()
        .cursor_pointer()
        .on_mouse_move(cx.listener(move |this, e: &MouseMoveEvent, _, cx| {
            let segment =
                cached(&hover_cache, &hover_tree, node).and_then(|chart| chart.hit(e.position));
            this.set_hover(segment, cx);
        }))
        .on_mouse_exit(cx.listener(|this, _: &MouseExitEvent, _, cx| this.set_hover(None, cx)))
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                let Some(chart) = cached(&click_cache, &click_tree, node) else {
                    return;
                };
                match chart.hit(e.position) {
                    Some(Hit::Folder { id, .. }) => this.go_into(id, cx),
                    // The files of a folder below: open that folder.
                    Some(Hit::Files { parent, .. }) => this.go_into(parent, cx),
                    None if chart.in_center(e.position) => this.go_up(cx),
                    None => {}
                }
            }),
        )
        .child(chart)
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .w(px(sc(150.)))
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(theme::s_2())
                        .child(
                            div()
                                .w_full()
                                .truncate()
                                .text_align(gpui::TextAlign::Center)
                                .text_size(theme::fs_12())
                                .text_color(theme::text_muted())
                                .child(folder_name),
                        )
                        .child(
                            div()
                                .text_size(theme::fs_20())
                                .font_weight(theme::FW_STRONG)
                                .text_color(theme::text())
                                .child(total_text),
                        ),
                ),
        )
        .child(label)
        .into_any_element()
}

/// The color of a segment: its folder's top-level hue at its ring. Files directly in a folder
/// wear the same hue, a step paler, so a folder's files read as part of it.
fn hit_color(hit: Hit) -> gpui::Rgba {
    match hit {
        Hit::Folder { color, depth, .. } => theme::chart(color, depth),
        Hit::Files { color, depth, .. } => theme::chart(color, depth + 1),
    }
}

/// `bytes` of `total` as the list and the label say it.
pub(super) fn share_text(bytes: u64, total: u64) -> String {
    if total == 0 || bytes == 0 {
        return String::new();
    }
    let percent = (bytes as f64 / total as f64 * 100.).round() as u32;
    if percent == 0 {
        t!("disk_usage.share_small").into_owned()
    } else {
        t!("disk_usage.share", percent = percent.min(100)).into_owned()
    }
}

/// Draws the arcs, the center disc, and a pointer over the segment under the pointer.
fn paint(chart: &Chart, hover: Option<&Hit>, window: &mut Window) {
    for arc in &chart.arcs {
        let color = if hover == Some(&arc.hit) {
            match arc.hit {
                Hit::Folder { color, depth, .. } => theme::chart_hover(color, depth),
                Hit::Files { color, depth, .. } => theme::chart_hover(color, depth + 1),
            }
        } else {
            hit_color(arc.hit)
        };
        window.paint_path(arc.path.clone(), color);
    }
    // The center: a disc over the innermost ring, its edge a hairline.
    paint_circle(chart.cx, chart.cy, chart.hole, theme::overlay(), window);
    let mut edge = PathBuilder::stroke(px(1.));
    edge.move_to(point(px(chart.cx + chart.hole), px(chart.cy)));
    // A circle as four arcs, so the stroke follows it exactly.
    let r = chart.hole;
    edge.arc_to(
        point(px(r), px(r)),
        px(0.),
        false,
        true,
        point(px(chart.cx - r), px(chart.cy)),
    );
    edge.arc_to(
        point(px(r), px(r)),
        px(0.),
        false,
        true,
        point(px(chart.cx + r), px(chart.cy)),
    );
    if let Ok(edge) = edge.build() {
        window.paint_path(edge, theme::line());
    }
}

fn paint_circle(cx: f32, cy: f32, r: f32, color: gpui::Rgba, window: &mut Window) {
    let mut path = PathBuilder::fill();
    path.move_to(point(px(cx + r), px(cy)));
    path.arc_to(
        point(px(r), px(r)),
        px(0.),
        false,
        true,
        point(px(cx - r), px(cy)),
    );
    path.arc_to(
        point(px(r), px(r)),
        px(0.),
        false,
        true,
        point(px(cx + r), px(cy)),
    );
    path.close();
    if let Ok(path) = path.build() {
        window.paint_path(path, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use arke_core::diskusage::scan;
    use arke_core::entry::{Entry, EntryKind};
    use arke_core::fake::FakeFs;
    use gpui::{point, px, size};
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;

    #[test]
    fn the_biggest_folder_is_where_it_is_drawn() {
        let fs = FakeFs::new();
        fs.insert_dir(
            r"C:\a",
            vec![Entry::new("a.bin", EntryKind::File, 100, None, 0)],
        );
        fs.insert_dir(
            r"C:\b",
            vec![Entry::new("b.bin", EntryKind::File, 300, None, 0)],
        );
        let tree = Arc::clone(&fs);
        let tree = std::thread::spawn(move || {
            scan(
                &*tree,
                std::path::Path::new(r"C:\"),
                &AtomicBool::new(false),
                &mut |_| {},
            )
        })
        .join()
        .expect("the scan thread")
        .expect("the tree");
        let bounds = Bounds::new(point(px(0.), px(0.)), size(px(600.), px(600.)));
        let chart = build(&tree, 0, bounds).expect("a chart");
        let hit = chart.hit(point(px(400.), px(300.)));
        assert!(
            matches!(hit, Some(Hit::Folder { .. })),
            "the right side of the chart is a folder: {hit:?} in {chart:?}"
        );
        assert!(chart.in_center(point(px(300.), px(300.))));
    }

    use gpui::Bounds;

    #[test]
    fn angles_start_at_the_top_and_go_clockwise() {
        assert!((angle_at(0., -1.) - 0.).abs() < 1e-6);
        assert!((angle_at(1., 0.) - PI / 2.).abs() < 1e-6);
        assert!((angle_at(0., 1.) - PI).abs() < 1e-6);
        assert!((angle_at(-1., 0.) - PI * 1.5).abs() < 1e-6);
    }

    #[test]
    fn shares_read_as_percents() {
        assert_eq!(share_text(25, 100), "25%");
        assert_eq!(share_text(0, 100), "");
        assert_eq!(share_text(100, 100), "100%");
        assert!(!share_text(1, 1000).is_empty());
    }
}
