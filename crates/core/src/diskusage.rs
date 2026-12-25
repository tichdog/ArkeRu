// Copyright (C) 2026 Koimsurai
// SPDX-License-Identifier: AGPL-3.0-only
// Additional terms under section 7 of the license: see NOTICE.

//! The folder tree of the disk space analyzer: every folder under a root with what it holds,
//! counted once by walking the root on background threads.
//!
//! The tree is what the analyzer window draws: a folder's own files and the totals of everything
//! below it. Links and junctions are not followed, so nothing is counted twice and there are no
//! cycles. Folders nobody can read make their totals `partial`; the rest still counts.

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use parking_lot::{Condvar, Mutex};

use crate::fs::{Fs, SizeItem};

/// Threads listing folders at once, as [`crate::dirsize::usage`] walks with.
const WALKERS: usize = 4;

/// How often [`scan`] reports while its walkers work.
const PROGRESS_TICK: Duration = Duration::from_millis(100);

/// The root's id in any [`Tree`].
const ROOT: u32 = 0;

/// One folder in a scanned [`Tree`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Folder {
    /// Its name in the folder above it; the root's is the whole root path (`C:\`).
    pub name: Box<str>,
    /// The folder holding it; `None` for the root.
    pub parent: Option<u32>,
    /// Everything below it, with the files directly in it.
    pub bytes: u64,
    /// Files below it, recursively.
    pub files: u64,
    /// Folders below it, recursively (not itself).
    pub folders: u64,
    /// Bytes of the files directly in it.
    pub direct_bytes: u64,
    /// Files directly in it.
    pub direct_files: u64,
    /// Something below it could not be read: its totals are a lower bound.
    pub partial: bool,
}

impl Folder {
    fn new(name: impl Into<Box<str>>, parent: Option<u32>) -> Self {
        Self {
            name: name.into(),
            parent,
            bytes: 0,
            files: 0,
            folders: 0,
            direct_bytes: 0,
            direct_files: 0,
            partial: false,
        }
    }
}

/// Everything below a root, folders only, with the space each holds.
#[derive(Clone, Debug)]
pub struct Tree {
    /// All folders; the root is [`Tree::root`].
    folders: Vec<Folder>,
    /// Each folder's subfolders, biggest first.
    children: Vec<Vec<u32>>,
}

impl Tree {
    /// The root folder, the one [`scan`] started at.
    pub fn root(&self) -> &Folder {
        &self.folders[ROOT as usize]
    }

    /// The folder with this id.
    pub fn folder(&self, id: u32) -> Option<&Folder> {
        self.folders.get(id as usize)
    }

    /// The subfolders of `id`, biggest first.
    pub fn children(&self, id: u32) -> &[u32] {
        self.children.get(id as usize).map_or(&[], Vec::as_slice)
    }

    /// Every folder in the tree.
    pub fn folders(&self) -> &[Folder] {
        &self.folders
    }

    /// The full path of `id`, built from the root's name and the names below it.
    pub fn path(&self, id: u32) -> Option<PathBuf> {
        let mut names: Vec<&str> = Vec::new();
        let mut at = Some(id);
        while let Some(ix) = at {
            let folder = self.folders.get(ix as usize)?;
            if ix == ROOT {
                let mut path = PathBuf::from(&*folder.name);
                for name in names.iter().rev() {
                    path.push(name);
                }
                return Some(path);
            }
            names.push(&folder.name);
            at = folder.parent;
        }
        None
    }
}

/// What a scan has counted so far.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    /// Files found so far.
    pub files: u64,
    /// Folders found so far (the root not counted).
    pub folders: u64,
    /// Bytes of the files found so far.
    pub bytes: u64,
}

/// Scans everything below `root` into a [`Tree`], reporting as it goes.
///
/// [`WALKERS`] threads share the folders still to list, so a whole drive counts in a fraction of
/// the time one thread takes. `progress` runs on the calling thread every [`PROGRESS_TICK`].
/// `Err` with [`io::ErrorKind::Interrupted`] when cancelled; otherwise with the error that kept
/// the root itself from being read. Background threads only.
pub fn scan(
    fs: &dyn Fs,
    root: &Path,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(Progress),
) -> io::Result<Tree> {
    crate::fs::debug_assert_not_ui_thread("diskusage::scan", root);
    if cancel.load(Ordering::Relaxed) {
        return Err(io::ErrorKind::Interrupted.into());
    }
    let scan = Scan {
        state: Mutex::new(State {
            nodes: vec![Folder::new(root.display().to_string(), None)],
            children: vec![Vec::new()],
            todo: vec![Task {
                node: ROOT,
                path: root.to_path_buf(),
            }],
            busy: 0,
            walkers: WALKERS,
            files: 0,
            folders: 0,
            bytes: 0,
            root_error: None,
        }),
        work: Condvar::new(),
        finished: Condvar::new(),
    };
    run_walkers(fs, cancel, &scan, progress);
    if cancel.load(Ordering::Relaxed) {
        return Err(io::ErrorKind::Interrupted.into());
    }
    let mut state = scan.state.into_inner();
    if let Some(error) = state.root_error.take() {
        return Err(error);
    }
    finish(&mut state);
    Ok(Tree {
        folders: state.nodes,
        children: state.children,
    })
}

/// A folder still to list.
struct Task {
    /// Its node in [`State::nodes`].
    node: u32,
    path: PathBuf,
}

/// What [`scan`]'s walkers share.
struct Scan {
    state: Mutex<State>,
    /// More folders to list, or the walk is over.
    work: Condvar,
    /// Nothing left to list.
    finished: Condvar,
}

struct State {
    nodes: Vec<Folder>,
    children: Vec<Vec<u32>>,
    todo: Vec<Task>,
    /// Folders being listed right now.
    busy: usize,
    /// Walkers still running.
    walkers: usize,
    files: u64,
    folders: u64,
    bytes: u64,
    /// Why the root itself could not be read, if it couldn't.
    root_error: Option<io::Error>,
}

/// Runs the walkers until there is nothing left, cancelled or they are all gone, calling
/// `progress` now and then with what has been counted.
fn run_walkers(fs: &dyn Fs, cancel: &AtomicBool, scan: &Scan, progress: &mut dyn FnMut(Progress)) {
    std::thread::scope(|scope| {
        let mut walkers = Vec::with_capacity(WALKERS);
        for _ in 0..WALKERS {
            walkers.push(scope.spawn(|| walker(fs, cancel, scan)));
        }
        let mut state = scan.state.lock();
        while !(cancel.load(Ordering::Relaxed)
            || (state.todo.is_empty() && state.busy == 0)
            || state.walkers == 0)
        {
            scan.finished.wait_for(&mut state, PROGRESS_TICK);
            let shot = Progress {
                files: state.files,
                folders: state.folders,
                bytes: state.bytes,
            };
            drop(state);
            progress(shot);
            state = scan.state.lock();
        }
        let shot = Progress {
            files: state.files,
            folders: state.folders,
            bytes: state.bytes,
        };
        // A walker that ended by a panic left its folder unread (`Leaving`); the folders queued
        // after it never start. They count as unread too, not as empty.
        for task in std::mem::take(&mut state.todo) {
            if let Some(node) = state.nodes.get_mut(task.node as usize) {
                node.partial = true;
            }
        }
        drop(state);
        progress(shot);
        for walker in walkers {
            // Joined here so a walker's panic doesn't take the scan down with it: its folder is
            // already marked unread by `Leaving`.
            if walker.join().is_err() {
                log::warn!("a disk usage walker panicked");
            }
        }
    });
}

/// Keeps [`State`] true when a walker ends, also by a panic: the folder it was listing is no
/// longer busy and counts as unread, and once no walker is left the scan stops waiting for them.
struct Leaving<'a> {
    scan: &'a Scan,
    /// Between taking a folder and adding what was in it.
    listing: bool,
    /// The node being listed.
    node: u32,
}

impl Drop for Leaving<'_> {
    fn drop(&mut self) {
        let mut state = self.scan.state.lock();
        if self.listing {
            state.busy -= 1;
            if let Some(node) = state.nodes.get_mut(self.node as usize) {
                node.partial = true;
            }
            if self.node == ROOT {
                state.root_error = Some(io::Error::other("the drive could not be read"));
            }
        }
        state.walkers -= 1;
        drop(state);
        self.scan.work.notify_all();
        self.scan.finished.notify_all();
    }
}

/// One of [`scan`]'s threads: lists folders until there are none left (and none being listed that
/// could add more), adding what it finds to the shared tree.
#[expect(
    clippy::significant_drop_tightening,
    reason = "the lock is taken back after each folder; waiting releases it"
)]
fn walker(fs: &dyn Fs, cancel: &AtomicBool, scan: &Scan) {
    let mut leaving = Leaving {
        scan,
        listing: false,
        node: ROOT,
    };
    let mut state = scan.state.lock();
    loop {
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        let Some(task) = state.todo.pop() else {
            if state.busy == 0 {
                return;
            }
            scan.work.wait(&mut state);
            continue;
        };
        state.busy += 1;
        leaving.listing = true;
        leaving.node = task.node;
        drop(state);
        let mut direct_bytes = 0u64;
        let mut direct_files = 0u64;
        let mut subdirs: Vec<OsString> = Vec::new();
        let mut unreadable = false;
        let result = fs.scan_sizes(&task.path, &mut |item| match item {
            SizeItem::File(bytes) => {
                direct_bytes = direct_bytes.saturating_add(bytes);
                direct_files += 1;
            }
            SizeItem::Dir { name, .. } => subdirs.push(name),
            SizeItem::Link | SizeItem::Skip => {}
            SizeItem::Unreadable => unreadable = true,
        });
        state = scan.state.lock();
        if let Some(node) = state.nodes.get_mut(task.node as usize) {
            node.direct_bytes = node.direct_bytes.saturating_add(direct_bytes);
            node.direct_files += direct_files;
            node.partial |= unreadable;
        }
        state.files += direct_files;
        state.bytes = state.bytes.saturating_add(direct_bytes);
        if let Err(error) = result {
            if let Some(node) = state.nodes.get_mut(task.node as usize) {
                node.partial = true;
            }
            if task.node == ROOT {
                state.root_error = Some(error);
            }
        }
        let mut added = 0usize;
        for name in subdirs {
            let Ok(child) = u32::try_from(state.nodes.len()) else {
                if let Some(node) = state.nodes.get_mut(task.node as usize) {
                    node.partial = true;
                }
                break;
            };
            let mut path = task.path.clone();
            path.push(&name);
            let child_node = Folder::new(name.to_string_lossy(), Some(task.node));
            state.nodes.push(child_node);
            state.children.push(Vec::new());
            if let Some(list) = state.children.get_mut(task.node as usize) {
                list.push(child);
            }
            state.todo.push(Task { node: child, path });
            added += 1;
        }
        state.folders += u64::try_from(added).unwrap_or(u64::MAX);
        state.busy -= 1;
        leaving.listing = false;
        if added > 0 {
            scan.work.notify_all();
        } else if state.todo.is_empty() && state.busy == 0 {
            scan.work.notify_all();
            scan.finished.notify_all();
        }
    }
}

/// Adds each folder's subfolders to its totals (children were created after their parents, so
/// going backwards visits a folder's descendants first) and puts the biggest subfolder first.
fn finish(state: &mut State) {
    for node in &mut state.nodes {
        node.bytes = node.direct_bytes;
        node.files = node.direct_files;
    }
    for id in (1..state.nodes.len()).rev() {
        let Some(parent) = state.nodes[id].parent else {
            continue;
        };
        let node = &state.nodes[id];
        let (bytes, files, folders, partial) = (node.bytes, node.files, node.folders, node.partial);
        let Some(parent) = state.nodes.get_mut(parent as usize) else {
            continue;
        };
        parent.bytes = parent.bytes.saturating_add(bytes);
        parent.files = parent.files.saturating_add(files);
        parent.folders = parent.folders.saturating_add(folders).saturating_add(1);
        parent.partial |= partial;
    }
    for list in &mut state.children {
        list.sort_by(|&a, &b| {
            let (a, b) = (&state.nodes[a as usize], &state.nodes[b as usize]);
            b.bytes
                .cmp(&a.bytes)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entry::{Entry, EntryKind};
    use crate::fake::FakeFs;
    use std::sync::Arc;

    fn file(name: &str, size: u64) -> Entry {
        Entry::new(name, EntryKind::File, size, None, 0)
    }

    fn folder(fs: &FakeFs, path: &str, entries: Vec<Entry>) {
        fs.insert_dir(path, entries);
    }

    fn ids(tree: &Tree, id: u32) -> Vec<String> {
        tree.children(id)
            .iter()
            .map(|&child| {
                tree.folder(child)
                    .map_or(String::new(), |f| f.name.to_string())
            })
            .collect()
    }

    #[test]
    fn totals_add_up_from_the_files_up() {
        let fs = FakeFs::new();
        folder(&fs, r"C:\a", vec![file("one.bin", 10), file("two.bin", 20)]);
        folder(&fs, r"C:\b\inner", vec![file("deep.bin", 100)]);
        let root = Path::new(r"C:\");
        let cancel = AtomicBool::new(false);
        let tree = scan(&*fs, root, &cancel, &mut |_| {}).unwrap();

        assert_eq!(tree.root().bytes, 130);
        assert_eq!(tree.root().files, 3);
        assert_eq!(tree.root().folders, 3);
        assert_eq!(tree.root().direct_bytes, 0);
        assert_eq!(ids(&tree, ROOT), ["b", "a"]);
        let b = tree.children(ROOT)[0];
        assert_eq!(tree.folder(b).unwrap().bytes, 100);
        assert_eq!(tree.folder(b).unwrap().folders, 1);
        let a = tree.children(ROOT)[1];
        assert_eq!(tree.folder(a).unwrap().bytes, 30);
        assert_eq!(tree.folder(a).unwrap().direct_bytes, 30);
        assert_eq!(tree.path(a).as_deref(), Some(root.join("a").as_path()));
    }

    #[test]
    fn folders_come_biggest_first_and_empty_ones_last() {
        let fs = FakeFs::new();
        folder(&fs, r"C:\small", vec![file("s.bin", 1)]);
        folder(&fs, r"C:\big", vec![file("b.bin", 100)]);
        folder(&fs, r"C:\empty", Vec::new());
        let tree = scan(
            &*fs,
            Path::new(r"C:\"),
            &AtomicBool::new(false),
            &mut |_| {},
        )
        .unwrap();
        assert_eq!(ids(&tree, ROOT), ["big", "small", "empty"]);
    }

    #[test]
    fn links_are_not_followed() {
        let fs = FakeFs::new();
        folder(
            &fs,
            r"C:\a",
            vec![
                file("real.bin", 7),
                Entry::new("link", EntryKind::Link { is_dir: true }, 0, None, 0),
            ],
        );
        folder(&fs, r"C:\a\link", vec![file("nope.bin", 50)]);
        let tree = scan(
            &*fs,
            Path::new(r"C:\"),
            &AtomicBool::new(false),
            &mut |_| {},
        )
        .unwrap();
        assert_eq!(tree.root().bytes, 7);
        assert_eq!(tree.root().folders, 1);
    }

    #[test]
    fn a_whole_root_that_cannot_be_read_is_an_error() {
        let fs = FakeFs::new();
        let error = scan(
            &*fs,
            Path::new(r"C:\missing"),
            &AtomicBool::new(false),
            &mut |_| {},
        )
        .expect_err("no such folder");
        assert_ne!(error.kind(), io::ErrorKind::Interrupted);
    }

    #[test]
    fn progress_counts_every_file_once() {
        let fs = FakeFs::new();
        folder(&fs, r"C:\a", vec![file("one.bin", 10)]);
        folder(&fs, r"C:\a\b", vec![file("two.bin", 20)]);
        let seen = Arc::new(Mutex::new(Progress::default()));
        let seen_in = Arc::clone(&seen);
        let tree = scan(
            &*fs,
            Path::new(r"C:\"),
            &AtomicBool::new(false),
            &mut |progress| *seen_in.lock() = progress,
        )
        .unwrap();
        assert_eq!(tree.root().bytes, 30);
        let last = *seen.lock();
        assert_eq!(last.files, 2);
        assert_eq!(last.bytes, 30);
        assert_eq!(last.folders, 2);
    }

    #[test]
    fn cancelling_stops_the_scan() {
        let fs = FakeFs::new();
        folder(&fs, r"C:\a", vec![file("one.bin", 10)]);
        let cancel = AtomicBool::new(true);
        let error = scan(&*fs, Path::new(r"C:\"), &cancel, &mut |_| {}).expect_err("cancelled");
        assert_eq!(error.kind(), io::ErrorKind::Interrupted);
    }
}
