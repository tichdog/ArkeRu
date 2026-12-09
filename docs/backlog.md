# Backlog

The order below is a working plan, not a promise of dates. Each item names the issue it comes
from where there is one. Size is relative: **S** is a small change, **M** a feature of a few days,
**L** a subsystem that needs its own design.

## 0.13 — less friction

Status: done; the only thing left is elevating a single protected operation (see Ideas).

- [x] **Language follows Windows' display language (#1076)** — `System` uses
      `GetUserDefaultUILanguage`, not the regional format. **S**
- [x] **Full dates can use the Windows short-date format (#1073)** — ISO stays the default;
      System is the local `DD.MM.YYYY` / `MM/DD/YYYY` shape. **S**
- [x] **Tooltips in Details and Icons (#1072)** — a cut-off name shows in full; the tooltip adds
      type, size and modified date without reading the disk. **S**
- [x] **Per-folder grouping (#1075)** — grouping is saved with the folder's view and sort; the
      Settings switch is the default for folders that have no choice of their own, a date sort
      groups into Today, Yesterday and the rest by itself (as Downloads in Explorer), and the
      folder menu toggles it. **M**
- [x] **Favorites size (#1075)** — small, medium and large tiles from Settings. **S**
- [x] **Quick workspace switcher (#1065)** — Ctrl+Shift+O opens a searchable list of workspaces;
      Enter switches, Esc leaves the current one. **M**
- [x] **Live workspaces (#1064)** — per workspace: a snapshot (as now) or a session that saves its
      tabs while it is shown and before another workspace replaces it. **M**
- [x] **Protected folders say what is wrong (#1069)** — the error page explains access denied and
      offers Properties and File Explorer. Elevating a single operation is still to do. **S**
- [x] **Smooth scrolling (optional) (#1070)** — a setting, off by default; the wheel glides the
      list and precise touchpads keep their native path. **M**
- [x] **Window and pane restore (#1068)** — with "Last tabs" every window, its tabs and its split
      panes come back; other start modes open one window at its last place (tested with two
      windows). **M**
- [x] **Docs** — `docs/features.md` catches up with the fork: phone writes, Russian, text scale,
      icon sets. **S**

## 0.14 — a fuller File Explorer replacement

Status: done; archives, the integration API and phone import are in this branch.

- [x] **Archive browsing, first slice (#515, #1063, #1071)** — zip, 7z, tar, tar.gz and RAR
      open in a tab as read-only virtual folders; entries open, copy out or drag out through a
      temp extraction. **L**
- [x] **Zip editing** — add, delete and rename inside a zip, written to a new archive first and
      swapped in atomically. **L**
- [x] **Integration API 2.0** — folder and selection change notifications, and custom commands in
      the context menu and toolbar, run as external programs without a shell. **M**
- [x] **Community tools page** — examples for launchers and scripts built on the API, and for
      custom commands. **S**
- [x] **Phone import** — copy photos and videos from a phone into date folders, skip duplicates,
      background queue. **M**

## 0.15 — order in the files

Status: checksums, duplicates, batch rename, tags and saved searches are in this branch; tag
export/import and the sidebar list of saved searches follow ([tags](tags.md)).

- [x] **Duplicate finder** — name and size first, then SHA-256; groups, keep-one actions, hardlink
      and reflink aware, at low priority. **L**
- [x] **Advanced batch rename** — find and replace, regular expressions, numbering, EXIF and ID3
      dates, saved presets. **M**
- [x] **Checksums** — SHA-256, SHA-1 and MD5 for a selection, compare against a list, copy a hash. **S**
- [x] **Tags and saved searches (#312)** — a versioned tag store, the editor on Alt+T, the Tags
      column, `tag:` in the filter and both searches, and named saved searches. Tag export/import
      and the sidebar list are next ([tags](tags.md)). **L**

## Ideas, not scheduled

- ACL and owner editing with a UAC prompt for the one operation.
- Folder sync profiles with a dry run and a report.
- Preview for more formats (JSON tree, CSV table, SQLite, hex), still without running code.
- More languages and translation QA.
