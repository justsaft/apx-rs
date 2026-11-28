# Differences from the original apx / apx-gui

apx-rs keeps the command tree, output formats, YAML definitions, container
naming (`apx-<name>`), labels and the Distrobox backend of apx v3. These are
the deliberate deviations, all fixes for rough edges.

## CLI

| Original | apx-rs |
|---|---|
| Failed commands exit `0` | Failures exit `1`; a child's exit code is passed through silently |
| `-y` on `stacks/pkgmanagers update` blanked unspecified fields | `-y` keeps existing values |
| `--need-sudo` could only turn sudo on | Tri-state: `--need-sudo false` works |
| Unknown flags on `install`/`remove`/… were rejected | Forwarded to the package manager |
| `install`/`remove`/`purge` ran with no packages | Require at least one package |
| `export`/`unexport` took only `--app`/`--bin` | Also accept positional apps |
| Names were joined into paths and labels unchecked | Validated (no traversal, no label injection) |
| Import errors fell through to a success message | Reported; right message per kind (stack/pkgmanager) |
| Stacks/pkgmanagers in use could be deleted | In-use check before removal |
| `purge`/`autoremove` with `-y` could fail on managers lacking the command | Falls back to the remove command |
| Subsystem list loaded before every command | Lazy lookup; unknown subsystem prints `Unknown command: X` |
| `--json` lists could print `null` | Always `[]` |
| Messages and data mixed on stdout | Messages on stderr, data on stdout |

## GUI

| Original | apx-rs |
|---|---|
| Sidebar used selection: a closed tab could not be reopened | Row activation reopens tabs |
| Stack packages were read-only | Packages can be added and removed |
| Sudo switch fired on every state sync | Reacts to `notify::active` (user changes only) |
| No init option when creating a subsystem | Init switch in the create dialog |
| Events matched on display name | Matched on internal name |
| Saves rewrote YAML as text | Typed saves through `apx-core` |
| Errors went to the console only | Shown in dialogs |
| Startup blocked on `apx` calls | Loaded in the background |
| Home path accepted relative paths | Must be absolute |
| Typo in an icon name | Fixed |
| Window buttons of a left-hand layout were drawn over the view switcher | Buttons sit in the sidebar header; the switcher row is clear |
| One tab looked like a title bar | Compact, inline tabs |
| Status icon came from GNOME System Monitor (missing on many themes) | Play/stop icon, green while running |
| Custom action icons only worked once installed | Bundled into the binary |
| Python + JSON scraping of the `apx` CLI | Links `apx-core` directly; only subsystem creation and the console run the CLI inside VTE |

## Stacks

- A stack file without `pkgmanager` (or with an empty one) loads with `apt` instead of being rejected, and the New Stack dialog preselects `apt`.
- `apx stacks import --flatpak` / `apx pkgmanagers import --flatpak` (and *Import from Flatpak Apx* in the GUI) copy your own definitions from `~/.var/app/org.vanillaos.ApxGUI/data/apx/` into `~/.local/share/apx/`. Existing names, built-ins and unreadable files are skipped and listed; nothing is overwritten.

## Packaging

- Ships `apx`, `apx-gui`, man page, locale files, desktop file, metainfo, icons and `/etc/apx/apx.json`.
- Does **not** ship stacks, package managers or Distrobox: they stay with the system's existing `/usr/share/apx`, so apx-rs is a drop-in binary replacement.
