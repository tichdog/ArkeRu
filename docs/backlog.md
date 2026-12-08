# Backlog

The order below is a working plan, not a promise of dates. Each item names the issue it comes
from where there is one. Size is relative: **S** is a small change, **M** a feature of a few days,
**L** a subsystem that needs its own design.

## 0.13 — less friction

Status: in progress; the checked items are in this branch.

- [x] **Language follows Windows' display language (#1076)** — `System` uses
      `GetUserDefaultUILanguage`, not the regional format. **S**
- [x] **Full dates can use the Windows short-date format (#1073)** — ISO stays the default;
      System is the local `DD.MM.YYYY` / `MM/DD/YYYY` shape. **S**
- [x] **Tooltips in Details and Icons (#1072)** — a cut-off name shows in full; the tooltip adds
      type, size and modified date without reading the disk. **S**
- [x] **Per-folder grouping (#1075)** — grouping is saved with the folder's view and sort; the
      Settings switch is the default for folders that have no choice of their own, and the folder
      menu toggles it. **M**
- [x] **Favorites size (#1075)** — small, medium and large tiles from Settings. **S**
- [x] **Quick workspace switcher (#1065)** — Ctrl+Shift+O opens a searchable list of workspaces;
      Enter switches, Esc leaves the current one. **M**
- [x] **Live workspaces (#1064)** — per workspace: a snapshot (as now) or a session that saves its
      tabs while it is shown and before another workspace replaces it. **M**
- [x] **Protected folders say what is wrong (#1069)** — the error page explains access denied and
      offers Properties and File Explorer. Elevating a single operation is still to do. **S**
- [x] **Smooth scrolling (optional) (#1070)** — a setting, off by default; the wheel glides the
      list and precise touchpads keep their native path. **M**
- [ ] **Window and pane restore (#1068)** — with "Last tabs" every window, its tabs and its split
      panes come back; other start modes open one window at its last place. Check two windows on
      Windows and decide whether the default should change. **M**
- [x] **Docs** — `docs/features.md` catches up with the fork: phone writes, Russian, text scale,
      icon sets. **S**

## 0.14 — a fuller File Explorer replacement

Status: started; archive browsing's first read-only slice is in this branch.

- [x] **Archive browsing, first slice (#515, #1063, #1071)** — zip, 7z, tar, tar.gz and RAR
      open in a tab as read-only virtual folders; entries open or copy out through a temp
      extraction. Remaining: drag out. **L**
- [ ] **Zip editing** — add, delete and rename inside a zip, written to a new archive first and
      swapped in atomically. **L**
- [ ] **Integration API 2.0** — folder and selection change notifications, and custom commands in
      the context menu and toolbar, run as external programs without a shell. **M**
      Context-menu custom commands (`commands.json`) are done; notifications and toolbar buttons
      remain.
- [x] **Community tools page** — examples for launchers and scripts built on the API, and for
      custom commands. **S**
- [ ] **Phone import** — copy photos and videos from a phone into date folders, skip duplicates,
      background queue. **M**

## 0.15 — order in the files

- [ ] **Duplicate finder** — name and size first, then SHA-256; groups, keep-one actions, hardlink
      and reflink aware, at low priority. **L**
- [ ] **Advanced batch rename** — find and replace, regular expressions, numbering, EXIF and ID3
      dates, saved presets. **M**
- [ ] **Checksums** — SHA-256, SHA-1 and MD5 for a selection, compare against a list, copy a hash. **S**
- [ ] **Tags and saved searches (#312)** — needs a storage and portability design first: metadata
      store, rename and move handling, index integration. **L**

## Ideas, not scheduled

- ACL and owner editing with a UAC prompt for the one operation.
- Folder sync profiles with a dry run and a report.
- Preview for more formats (JSON tree, CSV table, SQLite, hex), still without running code.
- More languages and translation QA.
