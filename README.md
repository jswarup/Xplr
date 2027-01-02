# Xplr

Xplr is a Rust desktop file manager for Windows, macOS and Linux. It uses a shared egui interface with native file associations, system trash and terminal launchers.

## Run

Install stable Rust and the native build tools for your platform. On Windows use the MSVC toolchain with the Visual Studio C++ build tools. The Linux desktop build supports X11 and Wayland.

```sh
cargo run --locked
cargo run --locked -- .
cargo build --release --locked
```

With no argument, Xplr starts at **This PC** on Windows or **/** on macOS and Linux. Pass a folder path to start elsewhere. The Windows release executable is `target/release/xplr.exe`.

## Browse and manage files

Try opening **Documents** under **Quick access** on the left. Click a text file once. Its row is highlighted and the folder stays open. Press **Space** to read the file in Xplr, then **Escape** to return to the folder. Double-click a file to open it in its default application or double-click a folder to go inside.

- Open **View** to choose **Details**, **List**, **Tiles**, **Medium icons** or **Large icons**. Try **Details** to see file sizes, then use **Sort → Size**. The two buttons at the bottom right switch between Details and Large icons. Xplr remembers a separate layout for **This PC**, which starts in Tiles.
- Use **View → Compact view** for shorter rows in Details, List and the folder tree. **Hidden items** shows hidden entries. **File name extensions** controls whether a name like `notes.txt` appears as `notes.txt` or `notes`. Search and rename always use the full name. Windows supplies the initial choices for these three settings. Changes are saved in Xplr and leave Windows settings alone.
- Right-click empty space in a folder to reach **View** and **Sort by**. Click a folder name in the address bar to go back to that folder. The Back and Forward buttons on a mouse also work.
- Use **Options** at the bottom left to switch between the Windows 11 command bar and Windows 10 ribbon. The choice is saved under the platform configuration directory in `Xplr/appearance`. Narrow windows use compact buttons.
- Choose **Options → File icon theme** to preview **Xplr** (the default), **Paper** (folded pages), **Labels** (short file extensions) or **Ink** (monochrome symbols). Xplr draws the icons offline in the tree, list and grid. It saves your choice in `Xplr/file-icon-theme`. If a saved theme is unavailable, Xplr uses the default.
- Click a folder in the left tree to list its contents on the right. Use the chevrons to expand or collapse branches without changing the open folder. Drag the divider to resize the tree. **Options → Show Quick Access** controls the common folders above the root. This setting is on by default and saved between sessions.
- To preview a text file or image with one click, enable **Options → Preview files on single click**. While previewing, the current folder in the tree also lists its immediate files, including files outside the filename filter. The hidden-items setting still applies. Click another file there to switch previews. Use **Back**, Escape or the current folder to return to the list. Save unsaved text changes before switching, or use Back to discard them.
- Right-click a file for commands including **Open** in its default application. Use the information button for properties.
- Click an image to enlarge it. Use **Rotate left**, **Rotate right** and **Save PNG copy** to export the rotated image beside the original. The copy uses the full-resolution image loaded for the preview, even if another application changes the original. Xplr will not overwrite an existing copy. PNG, JPEG, GIF, WebP, BMP, TIFF and ICO are supported, with still previews and size limits.
- The terminal button opens the selected folder or the current folder. On Linux, a supported terminal emulator must be installed.
- Use Ctrl for individual selection and Shift for a range. On macOS, use Command for Ctrl shortcuts.

| Shortcut | Action |
| --- | --- |
| Arrow keys, Shift+Arrow | Move the selection or extend it without opening a preview |
| Space | Preview the selected text file or image |
| Enter | Browse a folder or ZIP, preview a file inside a ZIP, or open another file in its default application |
| Alt+Left, Alt+Right, Alt+Up | Go back, forward or up |
| Ctrl+L or Alt+D | Edit the path |
| Ctrl+F | Filter names in the current folder |
| Ctrl+Shift+F or Ctrl+H | Find and replace in the selected file or folder, or the current folder when nothing is selected |
| Ctrl+Shift+N | Create a folder |
| Ctrl+A | Select visible items |
| Ctrl+X, Ctrl+C, Ctrl+V | Cut, copy and paste within Xplr |
| Ctrl+Shift+C | Copy paths as text |
| Ctrl+M | Move to an existing folder by path |
| F2, F4, F5 | Rename, edit text or refresh |
| Delete | Confirm a move to the system trash |

Transfers refuse to overwrite existing destinations. Moving works within a filesystem. For other volumes, copy the files and verify them before removing the originals. Recursive copies skip no content silently. Encountering a link, reparse point or unsupported file type stops that copy. Earlier completed items in a batch remain at the destination. File transfers use an in-app clipboard. Other applications receive plain-text paths.

## Browse a ZIP file

Suppose you downloaded `project.zip` and want to check `docs/notes.txt` before unpacking it. Double-click `project.zip`, then double-click **docs**. The toolbar shows **ZIP · Read-only**. Select `notes.txt` and press **Space** to read it. Press **Escape** to return to **docs**, then press **Alt+Up** twice to return to the folder containing the ZIP.

Use the usual folder tree, name filter and sort controls inside a ZIP. **Size** shows how large a file would be after unpacking. Choose the ZIP in **Recent files** to browse it again. To use another program to extract or change the archive, right-click the ZIP in its containing folder and choose **Open in default app**.

Xplr reads previews in memory and leaves the ZIP unchanged. It previews UTF-8 text up to 4 MiB and supported images up to 64 MiB, subject to image decoding limits. Previews work for unencrypted files stored directly or compressed with Deflate. Links and ZIP files inside another ZIP cannot be opened.

## Recent files, folders and inputs

Open a file, then go to another folder. Choose **Recent files** above the folder tree and select the file to reopen it. The name appears above the path so you can distinguish files with the same name. An arrow pointing up and right means the file opens in its default application.

Use the down arrow at the right of the address bar to revisit a folder. The same menu lists paths you typed. Choosing a typed path fills the address bar so you can edit it before pressing **Enter**.

The folder filter, **Find**, **With**, **New folder**, **Rename** and **Move to folder** each have their own dropdown. For example, type `report` into **Find**, press **Enter**, then open another file. Use the arrow beside **Find** to reuse `report`. Choosing a replacement fills **With**. You still decide when to press **Replace** or **Replace all**.

Click **×** on the right of a history entry to forget just that entry. **Clear list** forgets all entries in that list. Both actions leave your files and current input unchanged.

Xplr keeps distinct nonempty values, most recent first. It saves completed inputs and paths locally without encryption in `Xplr/history` under your configuration folder (`%APPDATA%\Xplr\history` on Windows). Search and replacement text can include sensitive information. The history excludes document contents and individual keystrokes.

## Text editing and replacement

Select a text file and press **F4**. Try opening a C++ file such as `widget.cpp` and look for **C++** beside **Save**. Xplr uses different colors for keywords, strings, comments and other parts of the code. A shared `.h` header opens as C. If it contains C++ code, choose **C++** from the same menu to highlight words such as `class` and `template`. The choice lasts until you close the document and leaves the file contents unchanged.

Xplr recognizes C, C++, Rust, JSON, TOML and Markdown. Select **Plain text** to turn colors off. Files larger than 512 KiB and text requiring more than 32,768 separate color runs use plain text to keep memory use down. The 4 MiB editing limit still applies.

Use Ctrl+F to focus Find, F3 for the next match and Ctrl+S to save. Replace and Replace all change the editor buffer. Leaving with unsaved edits requires confirmation.

Switching files in the tree keeps your Find and Replace settings, including when you preview an image along the way. If you opened a folder search result, **Back** or Escape returns to the results. Changing the search query or saving a file clears those results.

Select a folder and press **Ctrl+Shift+F** to search recursively. Search folder shows matching files, counts and the first three matching excerpts per file. Click a result to open the file at that match. Uncheck any files you want to exclude, then confirm **Replace in selected files**. Confirming writes each file separately. There is no batch undo. Xplr checks the original content again before replacing each file and skips stale results.

Both scopes support match case, whole words, regular expressions and preserve case. In literal mode, replacement text is inserted as typed unless you enable preserve case.

In regex mode, try finding `(item)-(\d+)` and replacing it with `\U$1 $2`. The text `item-42` becomes `ITEM 42`. The parentheses capture the two parts, and `\U` capitalizes the first capture.

| Replacement | Result |
| --- | --- |
| `$0` or `$&` | The entire match |
| `$1` through `$99` | A numbered capture. An unmatched optional group inserts nothing. |
| `\u` or `\l` | Uppercase or lowercase the next capture’s first character |
| `\U` or `\L` | Uppercase or lowercase the entire next capture |
| `$$`, `\\`, `\n`, `\t` | A dollar sign, backslash, newline or tab |

Preserve case follows the matched text when the replacement contains no capture references. It can also match individual words in names such as `first_NAME` or `first-NAME`.

Editing and folder search cover regular UTF-8 files up to 4 MiB. Folder search skips links, binary files, unreadable files and nested `.git`, `.svn`, `.hg`, `target` and `node_modules` directories. Hidden files can be included. Replacement is disabled if the preview exceeds 20,000 matches or 64 MiB of matched file contents. Saves replace the file with a temporary file and may change filesystem-specific metadata or break hard-link relationships.

## Development

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

The desktop workflow runs these checks and a build on Windows, Linux and macOS. GUI tests use egui input events with temporary folders. They do not invoke external applications or send files to the system trash.
