// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.

//! GPUI tests for the disk space window: a drive is scanned on a background thread, the folders
//! of the folder in view are listed biggest first, and a row or a chart segment opens that folder.

use super::screen::{self, Screen};
use super::*;
use crate::disk_usage::DiskUsage;

fn drive_fs() -> Arc<FakeFs> {
    let fs = FakeFs::new();
    fs.insert_dir(
        r"C:\alpha",
        vec![Entry::new("a.bin", EntryKind::File, 100, None, 0)],
    );
    fs.insert_dir(
        r"C:\beta",
        vec![Entry::new("b.bin", EntryKind::File, 300, None, 0)],
    );
    // A name far longer than the column: its row's cells still line up with the others'.
    fs.insert_dir(
        r"C:\a-very-long-folder-name-that-does-not-fit",
        vec![Entry::new("c.bin", EntryKind::File, 1, None, 0)],
    );
    fs
}

fn drive_shell() -> Arc<FakeShell> {
    let shell = FakeShell::default();
    shell.extra_places.lock().push(Place {
        label: "Local Disk (C:)".into(),
        path: PathBuf::from(r"C:\"),
        kind: PlaceKind::Drive {
            remote: false,
            space: Some((1000, 2000)),
        },
    });
    Arc::new(shell)
}

fn services(fs: &Arc<FakeFs>, shell: &Arc<FakeShell>) -> Services {
    Services {
        fs: Arc::clone(fs) as Arc<dyn arke_core::fs::Fs>,
        shell: Arc::clone(shell) as Arc<dyn Shell>,
        remotes: crate::remote_shell::test_remotes(),
    }
}

fn wait_for_scan(cx: &mut VisualTestContext) {
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        cx.run_until_parked();
        if cx.debug_bounds("du-chart").is_some() {
            return;
        }
        assert!(Instant::now() < deadline, "the scan did not finish");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn heading(cx: &mut VisualTestContext) -> Option<String> {
    let screen = Screen::read(cx);
    screen
        .with_role("Heading")
        .next()
        .map(|node| node.label().to_owned())
}

#[gpui::test]
fn a_drive_is_scanned_and_a_row_opens_its_folder(cx: &mut TestAppContext) {
    arke_core::fs::mark_ui_thread();
    rust_i18n::set_locale("en");
    cx.executor().allow_parking();
    cx.update(crate::explorer::bind_keys);
    let fs = drive_fs();
    let shell = drive_shell();
    let services = services(&fs, &shell);
    let (_view, cx) = cx.add_window_view(move |window, cx| {
        DiskUsage::new(services, Some(PathBuf::from(r"C:\")), window, cx)
    });
    wait_for_scan(cx);
    screen::connect(cx);
    assert_eq!(heading(cx).as_deref(), Some("C:"));
    assert!(cx.debug_bounds("du-chart").is_some(), "the chart is drawn");
    assert!(
        cx.debug_bounds("du-row-0").is_some(),
        "the folders of the drive are listed"
    );
    // A long name must not push a row's size column out of the table's.
    let short = cx.debug_bounds("du-size-0").expect("the first row's size");
    let long = cx
        .debug_bounds("du-size-2")
        .expect("the long name's row size");
    assert!(
        (short.origin.x - long.origin.x).abs() < gpui::px(1.)
            && (short.size.width - long.size.width).abs() < gpui::px(1.),
        "the size columns line up: {short:?} and {long:?}"
    );

    let beta = cx
        .debug_bounds("du-row-0")
        .expect("the biggest folder's row")
        .center();
    cx.simulate_click(beta, gpui::Modifiers::none());
    cx.run_until_parked();
    assert_eq!(heading(cx).as_deref(), Some("beta"));

    // Up brings the drive back, and the chart's biggest slice opens beta too.
    let up = cx.debug_bounds("du-up").expect("the Up button").center();
    cx.simulate_click(up, gpui::Modifiers::none());
    cx.run_until_parked();
    assert_eq!(heading(cx).as_deref(), Some("C:"));

    let chart = cx.debug_bounds("du-chart").expect("the chart");
    let mut over = None;
    for fraction in [0.1, 0.14, 0.18, 0.22, 0.26, 0.3] {
        let at = gpui::point(
            chart.center().x + chart.size.width * fraction,
            chart.center().y,
        );
        cx.simulate_mouse_move(at, None, gpui::Modifiers::none());
        cx.run_until_parked();
        let screen = Screen::read(cx);
        if screen.nodes().any(|node| node.label().starts_with("beta,")) {
            over = Some(at);
            break;
        }
    }
    assert!(over.is_some(), "the pointer names the segment under it");
    let hint = t!("disk_usage.chart_hint").into_owned();
    assert!(
        Screen::read(cx).find(&hint).is_none(),
        "the hint gives way to the segment's name"
    );

    let at = over.expect("a chart segment under the pointer");
    cx.simulate_click(at, gpui::Modifiers::none());
    cx.run_until_parked();
    assert_eq!(
        heading(cx).as_deref(),
        Some("beta"),
        "the chart's slice opens its folder"
    );
}

#[gpui::test]
fn tab_reaches_the_drives_and_the_buttons(cx: &mut TestAppContext) {
    arke_core::fs::mark_ui_thread();
    rust_i18n::set_locale("en");
    cx.executor().allow_parking();
    cx.update(crate::explorer::bind_keys);
    let fs = drive_fs();
    let shell = drive_shell();
    let services = services(&fs, &shell);
    let (_view, cx) = cx.add_window_view(move |window, cx| {
        DiskUsage::new(services, Some(PathBuf::from(r"C:\")), window, cx)
    });
    wait_for_scan(cx);
    screen::connect(cx);
    let before = Screen::read(cx).focused().is_some();
    cx.simulate_keystrokes("tab");
    let screen = Screen::read(cx);
    let after = screen.focused();
    assert!(before || after.is_some(), "Tab reaches a control");
    assert!(
        after.is_some_and(|node| matches!(node.role(), "RadioButton" | "Button")),
        "Tab goes to a drive or a button, not nowhere"
    );
}
