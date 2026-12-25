// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.

//! The disk space analyzer: pick a drive, see what takes up its space.
//!
//! A window of its own, like the Properties window. A background scan walks the drive and builds
//! a tree of folder sizes ([`arke_core::diskusage`]); the left side lists the folders of the
//! folder in view, biggest first, and the right side draws them as a sunburst. Clicking a folder
//! in either side goes into it; the center and Up go back out.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant};

use arke_core::diskusage::{self, Progress, Tree};
use gpui::{
    App, Bounds, Context, FocusHandle, Focusable, KeyBinding, Render, Subscription,
    TitlebarOptions, UniformListScrollHandle, Window, WindowBounds, WindowHandle, WindowOptions,
    actions, prelude::*, px, size,
};
use parking_lot::Mutex;
use rust_i18n::t;

use crate::explorer::{Services, spawn_thread};
use crate::scrollbar::{ScrollbarDrag, ScrollbarState};
use crate::shell::PlaceKind;
use crate::theme;
use crate::workspace::apply_theme;

mod sunburst;
mod view;

/// The window's keys.
const CONTEXT: &str = "DiskUsage";

actions!(
    disk_usage,
    [
        /// Closes the disk space window.
        CloseDiskUsage,
        /// Goes to the folder above the one in view.
        DiskUsageUp,
        /// Scans the drive again.
        DiskUsageRefresh,
        /// Tab: the window's next control.
        NextControl,
        /// Shift+Tab: the window's previous control.
        PrevControl,
        /// The command that opens the window.
        OpenDiskUsage
    ]
);

pub(crate) fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("escape", CloseDiskUsage, Some(CONTEXT)),
        KeyBinding::new("ctrl-w", CloseDiskUsage, Some(CONTEXT)),
        KeyBinding::new("backspace", DiskUsageUp, Some(CONTEXT)),
        KeyBinding::new("alt-up", DiskUsageUp, Some(CONTEXT)),
        KeyBinding::new("f5", DiskUsageRefresh, Some(CONTEXT)),
        KeyBinding::new("ctrl-r", DiskUsageRefresh, Some(CONTEXT)),
        KeyBinding::new("tab", NextControl, Some(CONTEXT)),
        KeyBinding::new("shift-tab", PrevControl, Some(CONTEXT)),
    ]);
}

/// A local drive the window can scan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DriveChoice {
    /// As places name it ("Local Disk (C:)").
    pub(crate) label: String,
    /// The root (`C:\`).
    pub(crate) path: PathBuf,
    /// Free and total bytes, 0 when unknown.
    pub(crate) free: u64,
    pub(crate) total: u64,
}

impl DriveChoice {
    /// The letter, with its colon ("C:").
    fn letter(&self) -> String {
        self.path
            .to_string_lossy()
            .trim_end_matches(['\\', '/'])
            .to_owned()
    }

    /// [`DriveChoice::letter`], or the whole path when it isn't one.
    fn letter_or_path(&self) -> String {
        let letter = self.letter();
        if letter.len() <= 3 && letter.ends_with(':') {
            letter
        } else {
            self.path.display().to_string()
        }
    }
}

/// What a background scan reports.
enum Msg {
    Drives(Vec<DriveChoice>),
    Progress { generation: u64, progress: Progress },
    Done { generation: u64, tree: Arc<Tree> },
    Cancelled { generation: u64 },
    Failed { generation: u64, error: String },
}

/// A scan in progress.
struct Scanning {
    root: PathBuf,
    generation: u64,
    cancel: Arc<AtomicBool>,
    progress: Progress,
    started: Instant,
}

/// A scanned drive and its tree.
type CachedTree = (PathBuf, Arc<Tree>);

/// The last completed scan, kept for the next window (one drive at a time: a whole tree can be
/// tens of megabytes).
static CACHE: LazyLock<Mutex<Option<CachedTree>>> = LazyLock::new(Mutex::default);

pub(crate) struct DiskUsage {
    services: Services,
    focus: FocusHandle,
    drives: Vec<DriveChoice>,
    /// The drive whose tree is shown or being counted.
    root: Option<PathBuf>,
    scanning: Option<Scanning>,
    tree: Option<Arc<Tree>>,
    /// The folder in view; `0` is the root.
    current: u32,
    /// The folder picked before, one per level, for Up.
    history: Vec<u32>,
    error: Option<String>,
    cancelled: bool,
    /// How long the last completed scan took, and whether anything was unreadable.
    elapsed: Option<Duration>,
    partial: bool,
    /// The chart's arc under the pointer, for its highlight and the label over the chart.
    hover: Option<sunburst::Hit>,
    /// The built sunburst, kept between frames: moving the pointer over the window must not
    /// rebuild thousands of paths.
    chart_cache: Rc<sunburst::ChartCache>,
    tx: flume::Sender<Msg>,
    generation: u64,
    scroll: UniformListScrollHandle,
    scrollbar: ScrollbarDrag,
    shown_title: String,
    _subscriptions: Vec<Subscription>,
}

/// Opens the disk space window, on the monitor of the window that asked and with `drive` picked
/// (`None`: the first local drive).
pub(crate) fn open(
    services: Services,
    drive: Option<PathBuf>,
    cx: &mut App,
) -> Option<WindowHandle<DiskUsage>> {
    let title = t!("disk_usage.title").into_owned();
    let source = cx.active_window().and_then(|handle| {
        handle
            .update(cx, |_, window, cx| Source {
                bounds: window.bounds(),
                display: window.display(cx).map(|d| d.id()),
            })
            .ok()
    });
    let bounds = start_bounds(source.as_ref(), cx);
    let opened = cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            display_id: source.as_ref().and_then(|s| s.display),
            titlebar: Some(TitlebarOptions {
                title: Some(title.into()),
                appears_transparent: true,
                ..Default::default()
            }),
            focus: true,
            window_min_size: Some(size(px(sc(860.)), px(sc(560.)))),
            window_background: if theme::mica() {
                gpui::WindowBackgroundAppearance::MicaBackdrop
            } else {
                gpui::WindowBackgroundAppearance::Opaque
            },
            ..Default::default()
        },
        move |window, cx| {
            if let Some(hwnd) = crate::shell::window_ref(window) {
                crate::platform::sys::label_app_window(hwnd);
            }
            cx.new(|cx| DiskUsage::new(services, drive, window, cx))
        },
    );
    match opened {
        Ok(handle) => Some(handle),
        Err(err) => {
            log::error!("cannot open the disk space window: {err:#}");
            None
        }
    }
}

/// The window a disk space window is opened from.
struct Source {
    bounds: Bounds<gpui::Pixels>,
    display: Option<gpui::DisplayId>,
}

fn start_bounds(source: Option<&Source>, cx: &mut App) -> Bounds<gpui::Pixels> {
    let size = size(px(sc(1120.)), px(sc(740.)));
    let display = source
        .and_then(|s| s.display)
        .and_then(|id| cx.find_display(id))
        .or_else(|| cx.primary_display());
    let Some(display) = display else {
        return Bounds::centered(None, size, cx);
    };
    let area = display.visible_bounds();
    let center = source.map_or_else(|| area.center(), |s| s.bounds.center());
    let half = size / 2.;
    let x = (center.x - half.width)
        .max(area.left())
        .min(area.right() - size.width);
    let y = (center.y - half.height)
        .max(area.top())
        .min(area.bottom() - size.height);
    Bounds::new(gpui::point(x, y), size)
}

/// One of the window's sizes at the interface scale.
fn sc(base: f32) -> f32 {
    f32::from(theme::scaled_px(base))
}

/// A count as the plural rules want it, capped where `usize` can't hold it.
pub(super) fn count(n: u64) -> usize {
    usize::try_from(n).unwrap_or(usize::MAX)
}

/// `C:\` for anything on drive C, for opening the window from the folder in view.
pub(crate) fn drive_of(path: &Path) -> Option<PathBuf> {
    let root: PathBuf = path.components().take(2).collect();
    (root.components().count() == 2 && root.to_string_lossy().ends_with('\\')).then_some(root)
}

impl Focusable for DiskUsage {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl DiskUsage {
    pub(crate) fn new(
        services: Services,
        drive: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        apply_theme(window, cx);
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let (tx, rx) = flume::unbounded::<Msg>();
        let subscriptions = vec![
            cx.observe_window_appearance(window, |_, window, cx| {
                apply_theme(window, cx);
                window.refresh();
            }),
            // A control that goes away with the scan (its Cancel button) would leave nothing
            // focused, and then Tab has nowhere to start: the window's root takes the keyboard
            // back, as the Properties window does.
            cx.on_focus_lost(window, |this, window, cx| {
                if window.focused(cx).is_none() {
                    window.focus(&this.focus, cx);
                }
            }),
        ];
        let mut this = Self {
            services,
            focus,
            drives: Vec::new(),
            root: drive.clone(),
            scanning: None,
            tree: None,
            current: 0,
            history: Vec::new(),
            error: None,
            cancelled: false,
            elapsed: None,
            partial: false,
            hover: None,
            chart_cache: Rc::new(RefCell::new(None)),
            tx,
            generation: 0,
            scroll: UniformListScrollHandle::new(),
            scrollbar: std::rc::Rc::new(ScrollbarState::default()),
            shown_title: String::new(),
            _subscriptions: subscriptions,
        };
        cx.spawn(async move |this, cx| {
            while let Ok(first) = rx.recv_async().await {
                let mut batch = vec![first];
                batch.extend(rx.try_iter());
                if this
                    .update(cx, |this, cx| this.handle_batch(batch, cx))
                    .is_err()
                {
                    return;
                }
            }
        })
        .detach();
        this.load_drives(cx);
        if let Some(root) = drive {
            this.start_scan(root, cx);
        }
        this
    }

    fn load_drives(&self, _cx: &mut Context<Self>) {
        let services = self.services.clone();
        let tx = self.tx.clone();
        spawn_thread("disk-usage-drives", move || {
            let drives = services
                .shell
                .load_places()
                .into_iter()
                .filter_map(|place| match place.kind {
                    PlaceKind::Drive {
                        remote: false,
                        space,
                    } => {
                        let (free, total) = space.unwrap_or((0, 0));
                        (total > 0).then_some(DriveChoice {
                            label: place.label,
                            path: place.path,
                            free,
                            total,
                        })
                    }
                    _ => None,
                })
                .collect();
            let _ = tx.send(Msg::Drives(drives));
        });
    }

    fn handle_batch(&mut self, batch: Vec<Msg>, cx: &mut Context<Self>) {
        // Of several progress reports, only the last one matters.
        let last_progress = batch
            .iter()
            .rposition(|msg| matches!(msg, Msg::Progress { .. }));
        let mut changed = false;
        for (ix, msg) in batch.into_iter().enumerate() {
            match msg {
                Msg::Progress { .. } if Some(ix) != last_progress => {}
                Msg::Drives(drives) => {
                    self.drives = drives;
                    // A drive opened from its menu may be missing from the list (a network place
                    // or an optical drive without media): show it anyway.
                    if let Some(root) = self.root.clone()
                        && !self.drives.iter().any(|d| d.path == root)
                    {
                        self.drives.push(DriveChoice {
                            label: root.display().to_string(),
                            path: root,
                            free: 0,
                            total: 0,
                        });
                    }
                    if self.root.is_none()
                        && let Some(first) = self.drives.first().cloned()
                    {
                        self.start_scan(first.path, cx);
                    }
                    changed = true;
                }
                Msg::Progress {
                    generation,
                    progress,
                } => {
                    if let Some(scanning) = self
                        .scanning
                        .as_mut()
                        .filter(|s| s.generation == generation)
                    {
                        scanning.progress = progress;
                        changed = true;
                    }
                }
                Msg::Done { generation, tree } => {
                    if let Some(scanning) = self.scanning.take_if(|s| s.generation == generation) {
                        self.elapsed = Some(scanning.started.elapsed());
                        self.partial = tree.root().partial;
                        self.tree = Some(tree);
                        self.current = 0;
                        self.history.clear();
                        self.error = None;
                        self.cancelled = false;
                        self.hover = None;
                        self.scroll.scroll_to_item(0, gpui::ScrollStrategy::Top);
                        changed = true;
                    }
                }
                Msg::Cancelled { generation } => {
                    if self
                        .scanning
                        .take_if(|s| s.generation == generation)
                        .is_some()
                    {
                        self.cancelled = true;
                        changed = true;
                    }
                }
                Msg::Failed { generation, error } => {
                    if self
                        .scanning
                        .take_if(|s| s.generation == generation)
                        .is_some()
                    {
                        self.error = Some(error);
                        changed = true;
                    }
                }
            }
        }
        if changed {
            cx.notify();
        }
    }

    /// Scans `root` (unless the last scan of it is still in memory), replacing whatever was shown.
    fn start_scan(&mut self, root: PathBuf, cx: &mut Context<Self>) {
        if let Some(scanning) = &self.scanning {
            scanning.cancel.store(true, Ordering::Relaxed);
        }
        self.scanning = None;
        self.tree = None;
        self.error = None;
        self.cancelled = false;
        self.elapsed = None;
        self.partial = false;
        self.current = 0;
        self.history.clear();
        self.hover = None;
        self.root = Some(root.clone());
        self.scroll.scroll_to_item(0, gpui::ScrollStrategy::Top);
        // A fresh display of the same folder tree: nothing to scan.
        let cached = CACHE.lock().clone().filter(|(at, _)| *at == root);
        if let Some((_, tree)) = cached {
            self.partial = tree.root().partial;
            self.tree = Some(tree);
            self.elapsed = Some(Duration::ZERO);
            cx.notify();
            return;
        }
        self.generation += 1;
        let generation = self.generation;
        let cancel = Arc::new(AtomicBool::new(false));
        self.scanning = Some(Scanning {
            root: root.clone(),
            generation,
            cancel: Arc::clone(&cancel),
            progress: Progress::default(),
            started: Instant::now(),
        });
        let services = self.services.clone();
        let tx = self.tx.clone();
        spawn_thread("disk-usage-scan", move || {
            let result = diskusage::scan(&*services.fs, &root, &cancel, &mut |progress| {
                let _ = tx.send(Msg::Progress {
                    generation,
                    progress,
                });
            });
            let msg = match result {
                Ok(tree) => {
                    let tree = Arc::new(tree);
                    *CACHE.lock() = Some((root, Arc::clone(&tree)));
                    Msg::Done { generation, tree }
                }
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {
                    Msg::Cancelled { generation }
                }
                Err(error) => Msg::Failed {
                    generation,
                    error: error.to_string(),
                },
            };
            let _ = tx.send(msg);
        });
        cx.notify();
    }

    /// Cancels the scan in progress (the window then says so and offers to try again).
    fn cancel_scan(&mut self, cx: &mut Context<Self>) {
        if let Some(scanning) = &self.scanning {
            scanning.cancel.store(true, Ordering::Relaxed);
        }
        cx.notify();
    }

    /// The drive picked in the toolbar: scan it, or show its cached tree.
    fn pick_drive(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        if self.root.as_deref() == Some(path.as_path())
            && (self.scanning.is_some() || self.tree.is_some())
        {
            return;
        }
        self.start_scan(path, cx);
    }

    /// The chart segment under the pointer, or `None` when it leaves one.
    fn set_hover(&mut self, hit: Option<sunburst::Hit>, cx: &mut Context<Self>) {
        if self.hover != hit {
            self.hover = hit;
            cx.notify();
        }
    }

    /// Goes into folder `id`: the chart's slice, the list's row, or the center's parent.
    fn go_into(&mut self, id: u32, cx: &mut Context<Self>) {
        let Some(tree) = self.tree.as_deref() else {
            return;
        };
        if tree.folder(id).is_none() || id == self.current {
            return;
        }
        self.history.push(self.current);
        self.current = id;
        self.hover = None;
        self.scroll.scroll_to_item(0, gpui::ScrollStrategy::Top);
        cx.notify();
    }

    /// Up: the folder above the one in view.
    fn go_up(&mut self, cx: &mut Context<Self>) {
        let Some(tree) = self.tree.as_deref() else {
            return;
        };
        let parent = tree.folder(self.current).and_then(|f| f.parent);
        match parent {
            Some(parent) => {
                self.current = parent;
                self.history.pop();
                self.hover = None;
                self.scroll.scroll_to_item(0, gpui::ScrollStrategy::Top);
                cx.notify();
            }
            None => {
                self.history.pop();
            }
        }
    }

    fn close_window(&mut self, window: &mut Window, _: &mut Context<Self>) {
        if let Some(scanning) = &self.scanning {
            scanning.cancel.store(true, Ordering::Relaxed);
        }
        window.remove_window();
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        if let Some(root) = self.root.clone() {
            if self.tree.is_some() {
                *CACHE.lock() = None;
            }
            self.start_scan(root, cx);
        }
    }

    /// The folder at the path from the root (the crumbs): its id and how far down it is.
    fn crumbs(&self) -> Vec<(u32, String)> {
        let Some(tree) = self.tree.as_deref() else {
            return Vec::new();
        };
        let mut chain = Vec::new();
        let mut at = Some(self.current);
        while let Some(id) = at {
            let Some(folder) = tree.folder(id) else {
                break;
            };
            chain.push((id, folder.name.to_string()));
            at = folder.parent;
        }
        chain.reverse();
        chain
    }

    /// The drive whose tree is shown, if the list of drives has it.
    fn current_drive(&self) -> Option<DriveChoice> {
        let root = self.root.as_deref()?;
        self.drives.iter().find(|drive| drive.path == root).cloned()
    }

    fn tree(&self) -> Option<Arc<Tree>> {
        self.tree.clone()
    }
}

impl Render for DiskUsage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::a11y::sync(window);
        crate::redraw::drawing(cx.entity_id());
        let title = match self.root.as_deref() {
            Some(root) => format!("{} - {}", t!("disk_usage.title"), root.display()),
            None => t!("disk_usage.title").into_owned(),
        };
        if title != self.shown_title {
            self.shown_title.clone_from(&title);
            window.set_window_title(&title);
        }
        view::render(self, window, cx)
    }
}
