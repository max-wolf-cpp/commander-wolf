<p align="center">
  <img src="logo.png" alt="Commander Wolf logo" width="180">
</p>

<h1 align="center">Commander Wolf</h1>

<p align="center">
  <a href="Cargo.toml"><img src="https://img.shields.io/badge/version-0.2.0-cba6f7?style=flat&amp;labelColor=313244" alt="Version 0.2.0"></a>
  <a href="https://github.com/max-wolf-cpp/commander-wolf/actions/workflows/release.yml"><img src="https://github.com/max-wolf-cpp/commander-wolf/actions/workflows/release.yml/badge.svg?branch=master" alt="Release build status"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-a6e3a1?style=flat&amp;labelColor=313244" alt="MIT license"></a>
</p>

<p align="center">
  <a href="docs/building.md"><img src="https://img.shields.io/badge/platforms-Windows%20%7C%20Linux%20%7C%20macOS-89b4fa?style=flat&amp;labelColor=313244" alt="Windows, Linux and macOS"></a>
  <a href="Cargo.toml"><img src="https://img.shields.io/badge/Rust-2024-fab387?style=flat&amp;labelColor=313244&amp;logo=rust&amp;logoColor=cdd6f4" alt="Rust 2024 edition"></a>
  <a href="docs/architecture.md"><img src="https://img.shields.io/badge/C%2B%2B-23-89b4fa?style=flat&amp;labelColor=313244&amp;logo=cplusplus&amp;logoColor=cdd6f4" alt="C++23"></a>
  <a href="docs/user-guide.md#user-configuration"><img src="https://img.shields.io/badge/Lua-5.5-cba6f7?style=flat&amp;labelColor=313244&amp;logo=lua&amp;logoColor=cdd6f4" alt="Lua 5.5 configuration"></a>
  <a href="https://ratatui.rs/"><img src="https://img.shields.io/badge/UI-Ratatui-a6e3a1?style=flat&amp;labelColor=313244&amp;logo=ratatui&amp;logoColor=cdd6f4" alt="Ratatui"></a>
</p>

A dual-pane terminal file manager with Vim-style navigation, Lua configuration, and built-in image, video, audio, and document previews. The command is **`cwolf`** (`cwolf.exe` on Windows).

Commander Wolf is written in Rust with Ratatui. Its native media engine, **Fox Media Term**, is a separate C++23 library included in this repository and built automatically by Cargo.

<p align="center">
  <a href="docs/building.md"><img src="https://img.shields.io/badge/Build%20instructions-89b4fa?style=for-the-badge" alt="Build instructions"></a>
  <a href="docs/user-guide.md"><img src="https://img.shields.io/badge/User%20guide-a6e3a1?style=for-the-badge" alt="User guide"></a>
  <a href="docs/architecture.md"><img src="https://img.shields.io/badge/Architecture-cba6f7?style=for-the-badge" alt="Architecture"></a>
  <a href="docs/releases.md"><img src="https://img.shields.io/badge/Release%20builds-fab387?style=for-the-badge" alt="Release builds"></a>
</p>

[![Commander Wolf showing a gray wolf photograph alongside file sizes, modification dates, and metadata](docs/Media/image-preview.png)](docs/Media/image-preview.png)

*Press Space, then `p`, to preview the selected file. Shown with Catppuccin Mocha and the modern style.*

## Features

- **Two independent panels** keep their own directories, selections, cursor positions, scroll positions, and sort orders. Both refresh automatically when directory contents change.
- **File details** include optional size and modification time columns, timestamps and attributes below each list, and a selection count in the status line. Long paths keep the current folder visible. Symbolic links show their targets and flag broken destinations.
- **Vim-style controls** include modes, counts, multi-key mappings, a Space leader, incremental search, and a command line with completion and persistent history.
- **File operations** let you create, rename, copy, move, and delete items. Deletion uses the [system Trash](docs/user-guide.md#trash-and-permanent-deletion) by default. Permanent deletion has a separate command.
- **Copy and move dialogs** compare conflicting files by path, size, and modification time. You can cancel transfers in progress. Copies and cross-filesystem moves show transferred bytes, smoothed speed, and estimated time remaining.
- **Directory editing** works like an Oil-style text buffer. Create, rename, or remove multiple entries and review the batch before applying it.
- **Search and navigation** include a directory tree that loads on demand and a recursive glob finder. Browse and preview matches while the search runs.
- **Rich previews** show syntax-highlighted text, metadata, directory and archive listings, images, and video thumbnails. Play video or listen to audio with a visualizer.
- **Document previews** support paging through PDF, DjVu, and CBZ files and reflowing text in EPUB, MOBI/PRC, AZW3, KFX, and FB2 ebooks.
- **Archive tools** create ZIP files and extract ZIP, uncompressed TAR, and 7z archives without external archivers.
- **Lua configuration** supports custom mappings, commands, file associations, themes, and layouts. The executable includes all defaults.
- **Themes and styles** combine Catppuccin variants, Far, terminal-derived colors, and other palettes with framed, borderless, or compact layouts. Choose Nerd Font icons, Unicode symbols, or plain text.
- **Desktop integration** lets you copy paths and names to the clipboard, reveal entries in the system file manager, open external applications, and run shell commands with captured output.

Windows, Linux, and macOS have native build presets. Graphics output detects terminal capabilities and chooses Kitty, iTerm2, Sixel, true-color half blocks, 256-color half blocks, or ASCII fallback.

## See it in action

These examples use **Catppuccin Mocha + modern** on Windows.
Click a screenshot to view it at full size. Both video clips include sound.

### Sort and select files

Use `:sort size desc` to put the largest files first in the active panel.
Press `v` and move the cursor to select a range. The status line shows the sort
direction and selection count. The other panel keeps its own order.

[![Three media files selected by size on the left, with source files sorted by name on the right](docs/Media/panels.png)](docs/Media/panels.png)

### Video and audio previews

Start playback with `p` and toggle mute with `m`, without leaving the file manager.

#### Video playback with sound · 16 seconds

https://github.com/user-attachments/assets/eece7d8d-ffe5-4f7a-9408-c3e091aa4afa

*Sintel* — © copyright Blender Foundation | [www.sintel.org](https://www.sintel.org/), [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/). [Download MP4](docs/Media/video-preview.mp4).

#### Audio playback and visualization · 12 seconds

https://github.com/user-attachments/assets/767f2576-ebea-4461-aad4-f3a09435b97f

*"Cipher"* — Kevin MacLeod ([incompetech.com](https://incompetech.com/music/royalty-free/index.html?isrc=USUAN1100844)), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). [Download MP4](docs/Media/audio-preview.mp4).

### Edit a directory like text

Press `i` to rename files, add a line to create a file, or clear a line to
send a file to Trash. Press Esc to review the batch. Use `y` to apply it,
`n` to discard it, or Esc to keep editing.

![Editing file names and reviewing the planned create, rename, and Trash operations](docs/Media/directory-edit.gif)

### Find a name in the current panel

Type `/catalog` to highlight matches in the current directory. Press Enter,
then `n` or `N` to move forward or backward. The preview follows the cursor.

![Local search for catalog, followed by navigation between matching files](docs/Media/local-search.gif)

### Preview documents and source code

Read PDF pages and syntax-highlighted code alongside the directory listing.
Use `]` / `[` to turn document pages.

| PDF pages and metadata | Syntax-highlighted C++ |
|---|---|
| [![Page two of the Commander Wolf keyboard guide in the PDF preview](docs/Media/pdf-preview.png)](docs/Media/pdf-preview.png) | [![C++ source code with syntax highlighting in the preview panel](docs/Media/code-preview.png)](docs/Media/code-preview.png) |

### Search through subdirectories

Press Space, `f`, `f`, type `*.{pdf,md}`, and press Enter to find PDF and
Markdown files. Use `j` and `k` to preview matches as they arrive. Press Enter
to reveal the selected file in its panel, or Esc to stop the search and keep
the results so far.

[![Finder showing six PDF and Markdown matches from three folders, with a preview of the selected PDF](docs/Media/finder.png)](docs/Media/finder.png)

[Demonstration media credits and licenses](docs/Media/CREDITS.md).

## Install and run

### Scoop (Windows x64)

With [Scoop](https://scoop.sh/) and Git installed:

```powershell
scoop bucket add max-wolf https://github.com/max-wolf-cpp/scoop-bucket
scoop install max-wolf/cwolf
```

This installs the complete release and makes `cwolf` available in the terminal.
For updates, run `scoop update`, then `scoop update cwolf`.

### Homebrew (macOS Apple Silicon)

With [Homebrew](https://brew.sh/) installed on an Apple Silicon Mac running
macOS 14 (Sonoma) or newer:

```sh
brew tap max-wolf-cpp/tap
brew trust --formula max-wolf-cpp/tap/cwolf
brew install max-wolf-cpp/tap/cwolf
```

The [tap](https://github.com/max-wolf-cpp/homebrew-tap) installs the complete
prebuilt release with its native libraries. The trust command authorizes only
this formula. The binaries are ad-hoc signed and are not notarized.

For updates, run `brew update`, then `brew upgrade max-wolf-cpp/tap/cwolf`.

### Release archives

If you use an archive from [Releases](https://github.com/max-wolf-cpp/commander-wolf/releases), extract the **entire archive** into one folder. Keep the executable and its accompanying shared libraries together. This is currently a multi-file application; copying only `cwolf.exe` is insufficient.

### Run

Run it from a terminal:

```sh
cwolf
cwolf /path/to/directory
cwolf /path/to/file
cwolf --clean .
cwolf --protocol hb-tc .
```

A file argument selects that file in its containing directory. `--clean` ignores user configuration and does not read or write session/history state. `--protocol` overrides automatic graphics selection; accepted values are `auto`, `kty`, `it2`, `sxl`, `hb-tc`, `hb-256`, and `ag`.

On Windows, use `.\cwolf.exe` when launching from its folder in PowerShell. On Linux and macOS, use `./cwolf` if it is not on `PATH`.

A Nerd Font 3.3 or newer is needed for the default icons. Use `:icons unicode` or `:icons none` if your font does not include those glyphs. Graphics quality and playback speed depend on the terminal and selected protocol.

## Build from source

Build prerequisites:

| Component | Requirement |
|---|---|
| Rust | Current stable Rust with Cargo and Rust 2024 edition support |
| Native build | CMake 3.24+, Git, and a bootstrapped vcpkg checkout |
| Windows | Clang-CL, Ninja, MSVC C++ build tools, and the Windows SDK; use an x64 Visual Studio developer shell |
| Linux | Clang 19+ with a compatible libstdc++ (or another C++23-capable standard library), Ninja, and native build tools |
| macOS | Full Xcode 26+ with AppleClang and a C++23-capable standard library |

Set `VCPKG_ROOT` to your vcpkg checkout, then run:

```sh
git clone https://github.com/max-wolf-cpp/commander-wolf.git
cd commander-wolf
cargo build --release --locked
cargo run --release --locked -- .
```

The resulting executable is `target/release/cwolf.exe` on Windows or `target/release/cwolf` on Linux/macOS. `cargo build` produces a Debug build under `target/debug` instead.

Cargo builds Fox Media Term through CMake, installs it into Cargo's build output, and stages its shared library beside the executables. On Windows it also stages app-local native dependencies. **There is no separate manual media-library build step.** The first build downloads and compiles dependencies and can take a while.

See [Building and testing](docs/building.md) for platform setup, vcpkg bootstrap commands, native dependencies, runtime libraries, native tests, and common build failures. [Release builds](docs/releases.md) covers local Windows packaging and the manually dispatched GitHub Actions matrix, which only runs in a public repository and prepares draft releases.

## Essential controls

The default leader is **Space**. Press the keys in a sequence one after another; for example, Space then `p` toggles preview.

| Key | Action |
|---|---|
| `?` | Show all active key bindings |
| `Tab` | Switch panels |
| `j` / `k`, Down / Up | Move; counts such as `10j` are supported |
| `h` / `l` | Go up / enter a directory. Use `2h` to go up two levels |
| `gh` / `:root` | Go to the drive, share, or filesystem root |
| `:sync` | Open the active directory in the other panel and keep focus here |
| `:sort name`, `:sort date desc`, `:sort size desc` | Sort this panel alphabetically, newest first, or largest first |
| `:sort reverse` | Reverse the current sort order |
| `:panel-info off`, `:status-info off` | Hide file details below both lists or in the status line. Use `on` to restore them. |
| `gg` / `G` | First / last entry |
| Enter | Enter a directory, view an image, or open a file externally |
| Space, `s` / `v` | Toggle a mark / begin visual selection |
| `F5` / `F6` | Copy / move the selection to the other panel |
| Space, `r` | Rename the current entry |
| `F8` / `Del` | Move to the system Trash by default (`:delete`). Use `:trash` to request Trash explicitly. |
| `Shift+F8` / `Shift+Del` | Request permanent deletion (`:delete!`) |
| `i` | Edit directory entries as text |
| `/`, `n` / `N` | Search this panel, then next / previous match |
| Space, `f`, `f` / Space, `t` | Recursive finder / directory tree |
| Space, `p` | Toggle preview |
| `p` / `m` | Start or stop preview playback / toggle mute |
| `]` / `[` | Next / previous document page |
| Space, `y`, `p` / Space, `y`, `n` | Copy full path / name |
| Space, `z`, `a` / Space, `z`, `x` | Create a ZIP / extract an archive |
| `:` | Enter a command; `:!command` runs a shell command |
| Esc | Cancel or close the active interaction |
| `q` / `:q` | Quit from the main view |

The [user guide](docs/user-guide.md) covers commands, selection rules, conflict handling, cancellation, finder patterns, playback, and all configuration options.

## Themes and styles

Choose colors and presentation independently. These screenshots show the same
file and preview in three combinations; click a screenshot to view it at full size.

| Catppuccin Mocha · modern | Far · classic | Tokyo Night · nvim |
|---|---|---|
| [![Catppuccin Mocha with rounded modern frames and C++ syntax highlighting](docs/Media/theme-catppuccin-modern.png)](docs/Media/theme-catppuccin-modern.png) | [![Far colors with classic double frames, colored file names, and no icons](docs/Media/theme-far-classic.png)](docs/Media/theme-far-classic.png) | [![Tokyo Night with borderless nvim panels and C++ syntax highlighting](docs/Media/theme-tokyonight-nvim.png)](docs/Media/theme-tokyonight-nvim.png) |
| `:theme catppuccin_mocha`<br>`:style modern` | `:theme far`<br>`:style classic` | `:theme tokyonight_night`<br>`:style nvim` |

Use these commands to try a combination for the current session, or set it in Lua
as shown below. `modern` uses rounded frames; `classic` uses double panel frames,
colored file names, and no icons; `nvim` keeps the main panels and footer borderless.

## Configuration

Configuration is optional and **Lua-only**. Create `init.lua` at:

| Platform | Location |
|---|---|
| Windows | `%LOCALAPPDATA%/commander-wolf/init.lua` |
| Linux and macOS | `$XDG_CONFIG_HOME/commander-wolf/init.lua`, or `~/.config/commander-wolf/init.lua` when unset |

```lua
local wolf = require("commander_wolf")

wolf.theme.use("catppuccin_mocha") -- Also try "far" or "terminal".
wolf.style.use("modern") -- modern, nvim, classic
wolf.style.icons = "nerd_font" -- nerd_font, unicode, none
wolf.option.set("workspace.show_hidden", true)
wolf.option.set("workspace.show_size", true)
wolf.option.set("workspace.show_modified", true)
wolf.option.set("workspace.show_panel_info", true)
wolf.option.set("workspace.sort_by", "name")
wolf.option.set("workspace.sort_order", "asc")
wolf.option.set("files.delete_to_trash", true)
wolf.option.set("files.confirm_trash", true)
wolf.option.set("files.confirm_delete", true)
wolf.option.set("status.show_file_info", true)
wolf.option.set("session.remember_directories", true)

-- Optional: an explicit text editor for text files and Space, o, c.
wolf.file_association.set_text_editor("nvim")
```

The default combination is Catppuccin Mocha with the modern style. Themes and styles are independent, and all defaults work without a configuration file. A broken configuration falls back to shipped defaults and reports the error. Use `cwolf --clean` to diagnose configuration problems.

See the [Lua configuration reference](docs/user-guide.md#user-configuration) for keymaps, custom commands, file associations, theme definitions, and the public `wolf` API.

## Current scope

- Mouse buttons and the wheel do not control the application; keyboard control is the supported workflow.
- Audio and video never autoplay. Playback supports start/stop and mute, with no seeking, pause/resume, or playlist.
- Document previews are lightweight views, not full document readers. Ebook layout is reflowed text; DRM and encrypted PDFs are unsupported.
- Archive creation produces new ZIP files. RAR, password-protected archives, and compressed TAR extraction are unsupported.
- Deletion uses the system Trash by default, including in the directory editor. If Trash is unavailable, permanent deletion requires a separate decision for that entry. Restore items through your desktop. See [Trash and permanent deletion](docs/user-guide.md#trash-and-permanent-deletion).
- Clipboard and system-file-manager actions need the corresponding desktop services. Shell command output is captured; interactive terminal programs should be opened through the editor/file-association integration.

## Development and bug reports

```sh
cargo fmt --all --check
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
```

Native C++ tests are run separately through CTest; see [Building and testing](docs/building.md#native-library-and-tests). The [architecture overview](docs/architecture.md) describes the Rust/native boundary and state/effect model.

Please report problems in [Issues](https://github.com/max-wolf-cpp/commander-wolf/issues), including your OS, terminal and version, Commander Wolf version, reproduction steps, and expected versus actual behavior. For rendering problems, include the protocol shown in the footer and whether `--clean` changes the result. Small sample files and screenshots are useful when relevant.

## License and acknowledgements

Commander Wolf's original code, including the included Fox Media Term sources and Rust bindings, is licensed under the [MIT License](LICENSE), copyright © 2026 Max Wolf.

Third-party components retain their own licenses. Vendored `nvim-web-devicons` data includes its [original MIT license](Vendor/NvimWebDevicons/LICENSE). See [Third-party notices](THIRD_PARTY_NOTICES.md) for dependency sources and licensing information.

The photographs, film, and music shown in the README retain their own licenses; see [Demonstration media credits](docs/Media/CREDITS.md).
