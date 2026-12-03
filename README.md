# KoalaRegionMirror

Lightweight Borderless Picture-in-Picture (PiP) & Region Mirror for Windows, powered by **Rust** and Windows **DWM (`DwmRegisterThumbnail`)** for near-zero CPU overhead while gaming.

## Features
- **Region Crop & Mirror:** Drag to select any region of any open window (YouTube, walkthroughs, Discord chat, etc.) — even if that window sits behind your game.
- **Borderless Always-On-Top PiP:** Freely move, resize from any edge/corner, double-click to reset aspect ratio, and scroll to adjust opacity.
- **Auto-Ghost Mode:** Automatically becomes semi-transparent and click-through (`WS_EX_TRANSPARENT`) when your cursor leaves the PiP window; turns interactive again when hovered.
- **Hard Ghost Mode (`Ctrl+Shift+G`):** Locks click-through on at all times so game mouse movement/clicks never get intercepted.
- **System Tray Controls:** Quick access to region selection, Ghost modes, opacity presets, and exit.

## Hotkeys
| Shortcut | Action |
|---|---|
| `Ctrl + Shift + R` | Select / crop a new window region |
| `Ctrl + Shift + G` | Toggle Hard Ghost (always click-through) mode |

## Build from Source
Requirements: Rust (`rustup`) + Visual Studio C++ Build Tools, and optionally Inno Setup 6 for the `.exe` installer.

```powershell
cargo build --release
```

To build the Windows installer (`dist\KoalaRegionMirror-Setup.exe`):
```powershell
ISCC.exe installer.iss
```
