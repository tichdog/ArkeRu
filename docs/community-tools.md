# Community tools

Ready-made ways to connect other programs to Arke. The two interfaces are the
[Integration API](integration.md) (JSON for launchers and scripts) and
[custom commands](integration.md#custom-commands) (`%APPDATA%\Arke\commands.json`, programs in the
context menu). Neither runs code inside Arke: every tool is an ordinary external program.

## Custom command examples

Put these in `%APPDATA%\Arke\commands.json` and restart Arke. Paths with spaces are fine; the
program is started directly, without a shell, so `.cmd` and `.bat` shims don't work — point
`program` at the real `.exe`.

### Open in Visual Studio Code

```json
{
  "commands": [
    {
      "name": "Open in Visual Studio Code",
      "program": "C:\\Users\\you\\AppData\\Local\\Programs\\Microsoft VS Code\\Code.exe",
      "arguments": ["{path}"],
      "scope": "both"
    }
  ]
}
```

### Git Bash here

```json
{
  "name": "Git Bash here",
  "program": "C:\\Program Files\\Git\\git-bash.exe",
  "arguments": ["--cd={dir}"],
  "scope": "both"
}
```

### Windows Terminal here

```json
{
  "name": "Windows Terminal here",
  "program": "wt.exe",
  "arguments": ["-d", "{dir}"],
  "scope": "folders"
}
```

### Everything: find this name

```json
{
  "name": "Find in Everything",
  "program": "C:\\Program Files\\Everything\\Everything.exe",
  "arguments": ["-s", "{name}"],
  "extensions": ["txt", "pdf", "docx", "xlsx", "png", "jpg"]
}
```

### 7-Zip: add to a zip beside it

```json
{
  "name": "Add to a zip",
  "program": "C:\\Program Files\\7-Zip\\7zG.exe",
  "arguments": ["a", "-tzip", "{dir}\\{stem}.zip", "{path}"]
}
```

### ImageMagick: make a half-size copy

```json
{
  "name": "Make a half-size copy",
  "program": "magick.exe",
  "arguments": ["{path}", "-resize", "50%", "{dir}\\{stem}-small.png"],
  "extensions": ["png", "jpg", "jpeg", "webp", "bmp"]
}
```

## Launcher snippets

### AutoHotkey: jump to the folder in Arke

A dialog helper or a hotkey can send `open` to the window used last, then select the file it was
working with:

```ahk
ArkeAsk(WinExist("ahk_class ArkeWindow")
    , '{"v":1,"cmd":"open","path":"D:\\Work","select":["report.docx"]}')
```

The `ArkeAsk` function is in the [Integration API guide](integration.md#autohotkey).

### PowerShell: list every open folder

```powershell
[Console]::OutputEncoding = [Text.Encoding]::UTF8
$state = arke.exe --api '{"v":1,"cmd":"state"}' | ConvertFrom-Json
$state.windows.tabs.panes.location |
    Where-Object kind -eq 'folder' |
    Select-Object -ExpandProperty path
```

### PowerShell: open a folder and run a command

```powershell
$request = @{ v = 1; cmd = 'open'; path = 'D:\Work'; new_tab = $true } | ConvertTo-Json -Compress
arke.exe --api $request

$run = @{ v = 1; cmd = 'run'; id = 'select_all' } | ConvertTo-Json -Compress
arke.exe --api $run
```

Command ids are the ones in Settings › Keyboard shortcuts and in the palette. `arke.exe --api
'{"v":1,"cmd":"commands"}'` lists them.

## Ideas that fit the same interfaces

- A hotkey that sends the selected file to a scripts folder, a chat window or an uploader.
- A launcher entry that opens today's Downloads folder in Arke.
- A custom command that runs a formatter, a checksum tool or a media converter on the selection.
- A script that reads Arke's selection and writes it to a build file or a playlist.

Have a snippet worth sharing? Open an issue with the JSON or script and what it does. Arke has no
code for any single tool: examples stay here, outside the program.
