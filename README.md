# Fast Files (Rust + egui)

Dual-pane dark file manager for Android with a built-in code editor.

## Build the APK with GitHub
1. Create a new GitHub repo and upload everything in this folder (including the hidden `.github` folder).
2. Open the repo -> Actions -> "Build APK" -> Run workflow (it also runs on every push).
3. When it finishes, download the `FastFM-apk` artifact, unzip, install the APK.
4. On first launch, grant "All files access" in the settings page that opens.

## Use
- Tap a folder to open it, tap a file to edit it.
- Long-press an item: Copy / Move to the other panel, Rename, Delete, Select.
- Tap a panel to make it active; bulk actions in the bottom bar always target the other panel.

## Notes
- Move inside the same storage = instant rename. Cross-mount = parallel copy + delete.
- Copy and delete walk folders in parallel (rayon) on a background thread.
- Highlighting: Rust, C, C++, C#, Java, Kotlin, Go, JS/TS, JSON, Python, Lua, Luau, HTML/XML, CSS, Shell, TOML/YAML.
- The signing key is regenerated on every CI build, so uninstall the old app before installing a new APK
  (or add a fixed keystore as a GitHub secret later).

## Arabic / RTL
- File names, paths and menus are shaped and reordered (src/arabic.rs).
- The editor and the rename/new dialogs use a custom RTL-aware text engine (src/edit.rs):
  letter joining, bidi ordering, correct caret placement and tapping inside Arabic text.
- Typing uses the built-in keyboard (English, Arabic, Arabic extras + diacritics + Persian letters, symbols),
  because Android NativeActivity cannot receive system-keyboard composition text.
  A physical keyboard also works. Use the keyboard button in the editor bar to hide/show it.
- Not implemented yet: text selection, copy/paste, undo.
