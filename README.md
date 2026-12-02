# RDR2 Wheel Zoom

A mod for RDR2 that adds camera zoom controls like in Genshin Impact

## Installation

1. Install [Script Hook RDR2](https://www.dev-c.com/rdr2/scripthookrdr2/) and the [ASI Loader](https://www.rdr2mods.com/downloads/rdr2/tools/9-rdr-2-asi-loader/)
2. Download `WheelZoom.asi` from [**Releases**](../../releases) and place it next to `RDR2.exe`
3. Rebind **Next Weapon** and **Previous Weapon** in the control settings. To zoom only while holding **F10**, create a file named `WheelZoom.ini` next to `RDR2.exe` and add the line `wheel_only=false`

## Build

```powershell
cargo build --locked --release --target x86_64-pc-windows-msvc
Copy-Item target/x86_64-pc-windows-msvc/release/rdr2_wheel_zoom_controls.dll WheelZoom.asi
```
