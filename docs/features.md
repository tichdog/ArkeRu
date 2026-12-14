# Features

What Arke does, in more detail than the [README](../README.md). What changed when is in the
[changelog](../CHANGELOG.md), every shortcut in the [keyboard guide](keyboard.md).

*Experimental* features are covered by automated tests and local test servers but not yet widely
used. Feedback in [issues](https://github.com/Koimsurai/Arke/issues) is welcome.

## Browse

- Details, List, icons (any size up to 256 px, Ctrl+mouse wheel), columns and Photos views. In
  Details, folders can expand in place, and you can sort by several columns, reorder columns and
  show link targets or picture dimensions. Items can be grouped by the sort column or another one
  ("Group by" under Sort), with folders as a group of their own if you like; a click on a group's
  header collapses it, and its right-click menu collapses or expands them all. A list sorted by a
  date groups by itself into Today, Yesterday and the rest.
- Shortcuts (`.lnk`, `.url`) are shown by their name alone, even with file extensions shown, as in
  File Explorer.
- File icons of Arke's own that tell about 40 kinds of file apart by shape; source code, PDF and
  scripts say what they are even in a list, and zip, rar and 7z differ in color. In the icons view
  they carry the icon of the app that opens the file in a corner. Types Arke has no icon for get
  Windows' icon, or their extension on a page when Windows has none. A choice of file and folder
  icon sets is in Settings: Arke's own, Windows 10, Windows 11 or Linux.
- The Photos view (Ctrl+Shift+9) lays pictures out in close columns at their own shapes, none
  cropped, with the month on top and the years along the scrollbar.
- The List view (Ctrl+Shift+5), as in File Explorer: small icons and names running down a column
  and on into the next, so a folder of hundreds of files fits on a few screens side by side. It
  scrolls sideways, the mouse wheel too; Left and Right move between the columns. Every column is
  as wide as the folder's longest name needs, up to a limit; a longer name is cut off and shows
  whole when you point at it.
- Each folder remembers its view, sort, grouping, where its folders go and its Details columns
  (which ones, their order and widths). A folder you never set takes them from the nearest folder
  above it that you did. Folders that are mostly pictures and videos open in Icons unless you
  picked another view there. Hovering a row or tile shows the whole name, type, size and date
  modified. An optional smooth scrolling setting makes the wheel glide.
- Dates follow Windows' regional format, or ISO when chosen in Settings, and the Size column can
  show every size in KB, like File Explorer.
- Tabs you can pin, name or save as workspaces, in the sidebar, on top or in the title bar. A saved
  workspace can stay live and follow the tabs opened in it. Middle-click or Ctrl+click a folder in
  the sidebar, on Home or in the address bar to open it in a new tab (Ctrl+double-click in the file
  list); Ctrl+middle-click opens it and switches to it.
- Split a tab into two panes with one shared preview, synchronized browsing and folder compare. Each
  pane has its own row with Up, its path and its view buttons, so each side keeps its own filter.
- Drag a tab out to give it a window of its own, or drop files on a tab to copy or move them into
  its folder.
- Favorites at the top of the sidebar and on Home, as tiles and a list, or all as a list ("Show
  all as list" on the Favorites heading): add a folder or a tab from its menu, or drag it there,
  and a file from its menu (a row of the list that opens it).
  Drag them to reorder or out to remove them, and rename them without renaming the folder. The
  tiles can be small, medium or large. Folders pinned to Quick Access in File Explorer show up in
  the list too. Their menus (and the drives' and places') open a folder in a tab, a window or a
  split pane.
- A Home page with your favorites, recent files, drives and network locations, each with its own
  right-click menu (drives get eject, Format, Disk Cleanup and Properties).
- Spring-loaded folders, and a shelf for collecting files from different folders.
- One window by default: folders from other apps, Win+E and starting Arke again add a tab to the
  window you used last. Turn off "Single window" in Settings for a window each.
- With "New windows open to: Last tabs", the windows open when you quit Arke (or Windows shuts
  down) come back with their tabs. A window you close while others stay open isn't kept.
- The › before the drive in the path bar jumps to Home, Documents, any drive or a network share you
  opened; the ⌄ at its end lists the folders you visited last.
- Swipe with two fingers on a touchpad to go back and forward, pinch to size the icons.
- A status row under the list: the item count, and for a selection its count and size, with the
  modified and created dates when it is one item. With folder sizes off, "Calculate size" works
  out just the selected folders', and the preview pane's folder size waits for a click too.

## Arrange the window

- The layout editor, the pen beside Refresh: drag the pane bar's buttons and the sidebar's sections
  where you want them and hide what you don't use, Back, Forward and the sidebar's button too (with
  all of them gone, the sidebar's top row goes). It works from the keyboard too, and Reset all puts
  everything back.
- The sidebar can be made wider by dragging its edge and collapses to a column of icons (Ctrl+B,
  or its edge dragged most of the way in; the column's edge drags it open again), which can open
  over the content when you rest the pointer at the window's left edge (off by default). Its
  sections collapse with a click on their heading, and the folder tree follows the folder you're
  in. The Recycle Bin and the Shelf are sections of their own, and network drives show how full
  they are like local ones. Any drive, the user folder, a cloud folder or a WSL distribution can be
  hidden on its own from its menu. A favorite removed by mistake comes back with Undo, and the
  Favorites heading's menu adds back Desktop, Downloads and Windows' other folders, wherever they
  are kept. In a narrow window Settings' categories turn to icons too, and resting the pointer on
  them shows their names.
- Light, dark, dark gray and Windows Explorer themes, accent colors, a background tint or image,
  and a choice of file and folder icon sets: Arke's own, Windows 10, Windows 11 or Linux.
- Interface scale from 80% to 150%, on top of Windows' own scale, and a separate text scale when
  only the text should grow.
- A command palette (Ctrl+Shift+P) for every command, Ctrl+Shift+O for a searchable list of saved
  workspaces, and shortcuts you can change. "Invert selection" is one of them, without a key until
  you give it one.

## Preview

- A resizable preview pane and Quick Look (Space) for images (SVG too), camera raw files, PDF, Word,
  Excel and PowerPoint, text and code with syntax highlighting, Markdown, archives, `.gz` files and
  folders. Quick Look also plays videos and audio files.
- Camera raw files (CR2, CR3, NEF, ARW, DNG, RAF, ORF, RW2 and more) show the preview they carry,
  with the camera and exposure, without any raw codec installed.
- Text in a preview can be selected and copied.
- Videos show a frame, PDFs their first page and EPUB books their cover as their thumbnail.
- In the icons view a folder shows the pictures it holds on its icon, or frames of its videos (on
  local drives).
- Quick Look zooms text, documents and PDF pages (Ctrl+wheel), and Space can go to another preview
  program, such as QuickLook, instead.

## Search

- As you type, in this folder, its subfolders or the whole computer, with fuzzy matching and filters
  for type, size and date ([search syntax](search.md)).
- Search inside files, including PDF and Office documents, in a folder and its subfolders.
- Files and folders you open often come first in whole-computer results. What Arke remembers (what
  you open, the folders you visit, the commands you run) has a switch each in Settings, and Home's
  recent files can be hidden.

## Files

- Copy and move through the Windows shell engine with progress, undo and redo. Large copies on the
  same drive queue up, while deletes and small copies go straight ahead; the queue can be paused,
  and so can each running job and resumed where it stopped, with optional verify after copy or
  hand-off to another copy program
  such as TeraCopy (experimental). Many small files between local SSDs are copied several at a time,
  much faster than one by one; to and from Windows network shares too, four at a time, asking the
  network to compress files that aren't compressed already (text, code, disk images).
- Big folders go to the Recycle Bin at once on local drives, since Windows doesn't check every file
  first. Restore works as usual, and anything Arke can't vouch for (network drives, OneDrive, files
  in use, policies) is left to Windows. It can be turned off in Settings. Loose files take a few
  milliseconds each, still two to six times faster than Windows.
- Ctrl+drag in the same folder makes a copy beside the files ("name - Copy"), as in File Explorer.
- Batch rename, "Move to new folder", and a move/copy/shortcut menu when you drag with the right mouse
  button or drop with Alt held.
- Pasting a picture or text makes a new file of it.
- A Properties window of its own (Alt+Enter): sizes, where a folder's space goes, attributes, the app
  a file opens with, SHA-256 and unblocking downloaded files. Windows' own is one click away. A whole
  drive is counted in seconds, from the search index or, with the search service, from the drive's
  file table the way WizTree does.
- A disk space window in the style of Filelight: pick a local drive and see a sunburst of what fills
  it, with the folders of the folder in view on the left, biggest first. Click a segment or a row to
  go into that folder, the center or Up to come back; the scan can be stopped and repeated. It opens
  from the command palette, or from a drive's menu ("Disk space usage").
- Checksums from the context menu: copy SHA-256, SHA-1 or MD5 for the selection (just the hash for
  one file, `hash  name` lines for several), and check a list from a `.sha256`, `.sha1` or `.md5`
  file or the clipboard; mismatches are listed one by one.
- Find duplicate files in the folder shown (subfolders too): same name and size first, then
  SHA-256. The dialog groups them, lets you keep one per group, and deletes the rest to the
  Recycle Bin. Hardlinks are left out, since deleting one frees no space.
- Batch rename from the context menu: find and replace (plain or regular expression), a new-name
  format with `{name}`, `{ext}`, `{n}` and `{date}`, numbering, a live preview, and named presets.
  `{date}` is a photo's EXIF or an audio file's ID3 date when there is one, else the modified
  date.

## Places

- Network shares that fail fast when a server is offline and show the last known contents;
  `\\server` lists its shares. SFTP and WebDAV locations (experimental; plain http only after you
  allow it for that location). Mapped drives and network places can get names of their own, kept in
  Arke only.
- Files on a server or a phone can be dragged to other programs. Those that read the contents (File
  Explorer, browsers, VS Code) get them straight from there; for the others Arke downloads the files
  (up to 4 GB) as you let go, with progress and Cancel.
- OneDrive and other cloud folders with sync status. Previews never download online-only files.
- Phones and other devices connected by USB show under This PC: browse them, open files, and copy
  files both ways. A phone's folder can also be imported with one command: its photos and videos
  are copied into `Pictures\Phone\<year>\<month>` by date, in the background with Cancel, and
  files already imported are skipped.
- A BitLocker drive that is locked has an Unlock button where its contents would be, which shows
  Windows' own dialog and opens the drive once it is unlocked.
- A folder you have no permission to open offers "Get access permanently…", File Explorer's
  Continue: after administrator approval your account is added to the folder's permissions and
  the folder opens. Windows' own folders, which File Explorer can't open either, say so instead.
- Archives: open a zip, 7z, tar or RAR in a tab and browse it like a folder; files and folders
  inside open, copy out or drag to other programs by being extracted to the temp folder (RAR and
  the compressed tars use Windows' libarchive). A zip on this PC can also be changed in place:
  paste files into it, make folders, rename and delete entries; the archive is rewritten and
  swapped in, so a failure leaves it as it was. Preview and extract archives (password-protected
  ones too), tar (.gz, .xz, .bz2, .zst) and RAR, compress to zip. RAR and the xz / bzip2 / zstd
  tars need Windows 11 (they use the libarchive built into it; 23H2 and later reads them all).

## Windows

- A context menu of its own, with the full Windows menu under "More options" or, if you like, in the
  main menu. Windows commands you pin (Git Bash, Windows Terminal, VS Code, 7-Zip, NanaZip...) show as
  soon as the menu opens, and Shift+right-click shows the whole Windows menu at once, extended
  commands included, as in File Explorer.
  "Copy path" writes paths in quotes, as they are, or with forward slashes, as you choose.
- Optionally (experimental) open folders in Arke instead of File Explorer (folders opened from other
  apps included), also "Show in folder" from browsers and "Open file location" from other apps. File
  Explorer you start yourself (Win+E, the taskbar, Start) stays File Explorer unless you also turn on
  "Win+E and the File Explorer icon open Arke too". On a PC where Windows opens File Explorer
  directly from its taskbar icon, Settings says so under the option: pin Arke to the taskbar
  instead (#1281). See [what it changes](system-changes.md#open-folders-in-arke).
- Launchers and scripts (Listary, ALTRun, AutoHotkey, PowerShell) can read Arke's windows, tabs and
  selection, follow folder and selection changes, search the whole computer and open folders
  through one JSON interface ([integration](integration.md)). Programs of your own can also be
  added to the context menu and the pane bar's custom-commands button from
  `%APPDATA%\Arke\commands.json`, running without a shell. Ready-made snippets are in
  [community tools](community-tools.md).
- Updates download quietly in the background and install the next time Arke restarts, never while
  files are being copied and never over a metered connection.
- Quiet when idle: nothing on screen changing means nothing redrawn, minimized included. Folder sizes,
  indexing and the search service run at low priority in Windows' efficiency mode, and with only the
  tray icon left Arke frees its caches.
- File operations show their progress on Arke's taskbar button, yellow while one waits for your
  answer.
- Taskbar jump list, safe USB eject, system tray, settings backup. x64 and ARM64 builds, both tested
  on real hardware.

## Accessibility

Arke works with Windows screen readers through UI Automation, the interface Narrator and NVDA use;
JAWS should work too. It has been checked with NVDA and with UI Automation tools. Feedback from people
who use a screen reader every day is very welcome, other screen readers included.

The interface is translated into English, Russian, German, Spanish, Portuguese, French, Japanese,
Korean, Traditional Chinese and Simplified Chinese. "System" follows Windows' display language (or
`ARKE_LANG`), not the regional format.

What works, from the keyboard and with a screen reader: the file list, the sidebar, tabs, the path
bar, the toolbar, search, Settings, menus and the Properties window. F6 and Shift+F6 move between the
areas. Some dialogs haven't been checked yet. If something can't be reached or isn't announced, please
[open an issue](https://github.com/Koimsurai/Arke/issues) and mention your screen reader and its
version.
