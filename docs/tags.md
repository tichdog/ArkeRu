# Tags and saved searches: storage and portability

Status: tags and saved searches are built in this branch. Export/import of tags is not built yet;
the sidebar section for saved searches is replaced by a dialog for now (see the work plan).

## What this is for

People file the same documents and photos in many folders. Tags cut across folders: "tax 2025",
"client: Acme", "keep". Saved searches turn a query into a name, so "invoices from this year" is
one command away.

Both must survive the things a file manager does to files: renames, moves between folders, a
drive letter that changes, and Arke being reinstalled or moved to another PC.

## What is stored

### Tags

`%APPDATA%\Arke\tags.json`, a versioned JSON file next to `settings.json`:

```json
{
  "version": 1,
  "tags": [
    { "path": "D:\\Work\\report.docx", "id": { "volume": 264281, "file": 1122334455 },
      "tags": ["tax 2025", "client: Acme"], "tagged": 1796810000 }
  ]
}
```

- `path` is the key: tag lookups, the `tag:` filter and the column read it, in memory.
- `id` is the file's volume serial and file index (the pair duplicates already use), read by the
  background save thread and kept beside the path. It survives a rename or a move on the same
  volume, and tells apart two files with the same name on the PC that made an export.
- `tagged` is when the entry last changed, in Unix seconds. An entry whose file is gone stays as
  a tombstone for 30 days, so a file moved by another program gets its tags back when it is
  tagged again by path; then it is dropped. Only entries older than the month are checked for
  existence at startup, so a large store never stats every tagged file on every launch.
- Tags are plain strings, trimmed, case-insensitive for matching but kept as typed for display.
  A tag is at most 64 characters; at most 32 tags per file; `\` and control characters are
  refused. There are no tag colors or hierarchy: a tag is a name.
- Entries with no tags are removed. The store holds at most 100,000 tagged paths; past that,
  adding tags to an untagged file is refused instead of dropping another file's tags.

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
guaranteed to keep working. At most 100 searches are kept.

## How they are used

- **Tags**: `Alt+T` (or the context menu's "Tags…") opens the tag editor for the selection:
  the tags on it with check marks (mixed when only some files have one), one-click buttons for
  tags used elsewhere, and a field for a new one. Changes are saved at once.
- `tag:tax` in the filter box keeps the files in the folder that have the tag; a name term or
  other filters apply next to it. `tag:"tax 2025"` for a tag with a space. The same term works
  in the subfolder search (and filters This PC results); a search that is only tags asks for
  every name.
- Tags are shown in the **Tags** Details column (off by default; the header's right-click menu
  and the column headers switch it on) and as a row in the preview pane's details.
- **Saved searches**: the "Saved searches" command opens a dialog with the list; click one and
  Open. "Save this search" saves what the box has now, with the folder it starts in. The same
  dialog renames and removes them. A sidebar section and running one in a new tab are the next
  step.

## Renames and moves

- Arke's own rename, batch rename and move operations update the path and keep the tags, using
  the undo record of the operation (what actually happened, including a name Windows changed).
- Changes made in other programs are not seen as renames: a file renamed outside Arke loses its
  tags unless it is tagged again by path, or its path is imported (export/import comes next).
- A move to another volume is a copy and a delete to the file system; Arke's own move still
  keeps the tags because it updates the entry by path.

## Limits and failure cases

- 100,000 tagged files; beyond that, adding tags to an untagged file is refused with a message
  instead of truncating. A damaged `tags.json` is moved aside (`tags.json.bad-<timestamp>.json`)
  and an empty store is used; tags are never silently overwritten.
- Tags are plain text: no quotes, no leading/trailing spaces, no case-only duplicates (`Tax`
  and `tax` are one tag).
- Saved searches are capped at 100 per settings file.
- Tags on files inside archives are not kept: archive entries have no stable identity and the
  archive may change.

## Work plan

1. The tag store: load, save, tombstones, capacity, Arke's renames and moves. **Done.**
2. Reading and writing tags: the editor, the Details column, the preview row, the `tag:` term in
   the folder filter and both searches. **Done.**
3. Saved searches: settings, save/rename/remove dialog, running one. **Done**, sidebar and
   palette entries next.
4. Export/import of tags for another PC. **Next.**
5. Docs and the settings backup note. **Done.**

## Not in this design

- Tag colors, hierarchy, or aliases.
- Syncing tags between PCs automatically: an export/import is the portable path. Cloud sync of
  `tags.json` would need conflict rules first.
- Using Windows' own file tags: they exist only for some file types and only where the property
  system stores them, so they are not a general answer.
