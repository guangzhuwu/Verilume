# Open in Verilume

Open huge files and logs from VS Code in [Verilume](https://guangzhuwu.github.io/Verilume/), the
free, open-source editor that opens 1–50+ GB text files without loading them into memory.

VS Code is great for code, but a multi-gigabyte log, CSV export or SQL dump is either refused
("the file is not displayed in the text editor because it is very large") or loaded into
memory. This extension hands such files to Verilume in one click.

![Verilume opens a 50 GB log file at once, jumps to its end and its middle, searches it with a regular expression and follows a growing log](https://raw.githubusercontent.com/guangzhuwu/Verilume/main/docs/img/demo.gif)

## Features

- **Open in Verilume** in the Explorer's context menu, on an editor tab and in the editor's
  context menu. From the editor, Verilume opens the file at the line the caret is on.
- **Open Folder in Verilume** for a folder in the Explorer (or the workspace, from the command
  palette): Verilume shows its files in its side bar.
- When VS Code opens a file larger than 50 MB (the `verilume.suggestAboveMB` setting), the
  extension offers to open it in Verilume instead, also when VS Code refuses to show it.
- Files go to the Verilume window that is already open.

## Requirements

[Verilume](https://guangzhuwu.github.io/Verilume/#download) itself, for Windows, Linux or macOS. The
extension finds it where its installer, Scoop, Homebrew, the `.deb` package, the AUR package or
`cargo install` put it, or on the `PATH`. For an AppImage or a portable copy, set its path:

| Setting | Default | |
| --- | --- | --- |
| `verilume.path` | empty | The Verilume program, e.g. `C:\Tools\Verilume\verilume.exe` or `~/Apps/verilume.AppImage` |
| `verilume.suggestAboveMB` | `50` | Offer Verilume for files larger than this; `0` turns the offer off |

## About Verilume

Verilume reads only what is on screen: a 50 GB log opens at once and uses about 100 MB of memory.
It searches at several GB/s, follows growing logs like `tail -F`, opens CSV files as tables,
compares huge files and saves edits atomically. It is free under the MIT license.

[Website](https://guangzhuwu.github.io/Verilume/) ·
[Source and issues](https://github.com/guangzhuwu/Verilume)
