# Tags and saved searches: storage and portability

Status: design. Nothing here is built yet.

## What this is for

People file the same documents and photos in many folders. Tags cut across folders: "tax 2025",
"client: Acme", "keep". Saved searches turn a query into a place in the sidebar, so "invoices
from this year" is one click away.

Both must survive the things a file manager does to files: renames, moves between folders, a
drive letter that changes, and Arke being reinstalled or moved to another PC.

## What is stored

### Tags

`%APPDATA%\Arke\tags.json`, a versioned JSON file next to `settings.json`:

```json
{
  "version": 1,
  "tags": [
    { "id": { "volume": 264281, "file": 1122334455 }, "path": "D:\\Work\\report.docx",
      "tags": ["tax 2025", "client: Acme"], "tagged": "2026-01-04T10:11:12Z" }
  ]
}
```

- `id` is the file's volume serial and file index (the pair duplicates already use). It survives
  a rename or a move on the same volume, which a path does not.
- `path` is the last known full path. It is the fallback where the identity can't be read
  (FAT, some network shares, phones and servers), and what an export hands to another PC.
- Tags are plain strings, trimmed, case-insensitive for matching but kept as typed for display.
  A tag is at most 64 characters; at most 32 tags per file; `\` and control characters are
  refused. There are no tag colors or hierarchy in the first version: a tag is a name.
- Entries with no tags are removed. An entry whose file is gone stays for 30 days (a tombstone),
  so a moved file found again by path gets its tags back; then it is dropped.

Why not NTFS alternate data streams? They are invisible, lost when a file is copied to FAT, a
network share or a phone, and some backup and antivirus tools drop them. A sidecar file next to
each file pollutes the folder and breaks when files are moved. A central file is the only place
that works for every file system Arke browses.

### Saved searches

In `settings.json`, with the settings they belong to:

```json
{
  "saved_searches": [
    { "name": "Invoices this year", "query": "invoice dm:thisyear ext:pdf", "scope": "D:\\Work" },
    { "name": "Big videos", "query": "ext:mp4 size:>1gb", "scope": null }
  ]
}
```

`scope` is `null` for the whole computer, else a folder the search starts in. The query is
stored as typed; the search syntax may add keywords, but only the documented English ones are
guaranteed to keep working.

## How they are used

- **Tags**: `Alt+T` (or the context menu) opens a small tag editor for the selection: existing
  tags with check marks, a field for a new one. `tag:tax` in the search box matches files with
  that tag. Tags are shown as a column in Details and as small chips in the preview pane.
- **Saved searches**: "Save this search" in the search box's menu asks for a name. Saved
  searches appear in the sidebar above favorites; a click opens the search in a new tab. A
  right-click offers Rename and Remove. They are also in the command palette.
- Both are read into memory once and written back atomically (temp file, flush, rename), like
  the saved workspaces.

## Portability

- `Tags › Export…` writes a JSON file with paths and tags (no identities, which are local to a
  PC): `{ "version": 1, "files": [ { "path": "D:\\Work\\report.docx", "tags": [...] } ] }`.
- `Tags › Import…` merges by path; an existing file keeps the union of its tags, and the import
  report says how many were added, merged, or not found.
- Moving to a new PC: copy the files, import the export, and tags follow. A same-PC reinstall
  can restore `tags.json` directly.
- The settings backup includes saved searches (they are settings), not tags; the tag export is
  separate because it describes files, not Arke's configuration.

## Renames and moves

- Arke's own rename and move operations update the path and keep the identity, so tags follow
  even across volumes (the path is updated; the identity is re-read after the move).
- Changes made in other programs are seen by the folder watchers: a rename keeps the file's
  identity, so the entry is updated rather than lost. A delete tombstones the entry.
- A volume serial that no longer exists (a reformatted drive) is reported in the tag export as
  path-only entries; nothing is guessed.

## Limits and failure cases

- 100,000 tagged files and 2 MB file size per first version; beyond that, writes fail with a
  clear message instead of truncating.
- A damaged `tags.json` is moved aside (`tags.json.bad-<timestamp>`) and an empty store is used;
  tags are never silently overwritten.
- Tags are plain text: no quotes, no leading/trailing spaces, no case-only duplicates
  (`Tax` and `tax` are one tag).
- Saved searches are capped at 100 per settings file.

## Work plan

1. The tag store and identity: load, save, merge, tombstones, export/import. Core tests.
2. Reading and writing tags: the editor, the Details column, the search `tag:` term.
3. Saved searches: settings, sidebar section, save/rename/remove, palette entries.
4. Docs and the settings backup note.

## Not in this design

- Tag colors, hierarchy, or aliases.
- Syncing tags between PCs automatically: an export/import is the portable path. Cloud sync of
  `tags.json` would need conflict rules first.
- Tags on files inside archives: entries have no stable identity, and the archive may change.
- Using Windows' own file tags: they exist only for some file types and only where the property
  system stores them, so they are not a general answer.
