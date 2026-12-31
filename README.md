# MV-22B FLIR

An unofficial add-on that gives Cypher's MV-22B Osprey mod for DCS World a working FLIR picture. It
draws a live infrared view on the FLIR page and behind the VSD, using the opening the mod leaves for
add-ons.

> [!WARNING]
> **This add-on is in a grey area of the DCS World EULA. Use it at your own risk.**
>
> - It loads its own DLL into DCS and uses internal DCS functions that Eagle Dynamics doesn't document
>   or support. Working out how those functions behave meant inspecting DCS's own files.
> - EULA clause 3.1 restricts modifying DCS, combining it with other programs, and reverse engineering
>   it. It has an exception for interoperability, but whether that covers this add-on is untested.
> - Clause 8.2 lets the licensor end your DCS licence if you break the terms.
>
> It doesn't change any file in the DCS install folder, and it includes no DCS files. Read the EULA
> (`Doc\license_en.txt` in your DCS folder) and decide for yourself. This notice isn't legal advice.
>
> **THIS MATERIAL IS NOT MADE OR SUPPORTED BY TFC**, Eagle Dynamics or Cypher. Please don't send them
> bug reports about it.

## Compatibility

| | Version |
|---|---|
| DCS World | 2.9.34.31370 |
| Cypher's MV-22B | 0.9.3.6 |

The DLL only runs on the DCS build it was made for. On any other build it stays off, and the FLIR page
shows `FLIR INOP`. See [After a DCS update](#after-a-dcs-update).

Multiplayer and multicrew are untested, including servers with integrity checks.

## Build

You need Windows, an installed copy of DCS World, and:

- [Rust](https://rustup.rs), with the default `x86_64-pc-windows-msvc` toolchain. Tested with 1.98.
- [Visual Studio Build Tools](https://visualstudio.microsoft.com/downloads/), with the
  **Desktop development with C++** workload.
- [uv](https://docs.astral.sh/uv/getting-started/installation/), which fetches the Python packages used
  to check your DCS files.

From the repository folder, in PowerShell, run this with the path to your own DCS install:

```powershell
powershell -ExecutionPolicy Bypass -File src\build.ps1 -Dcs "C:\Program Files\Eagle Dynamics\DCS World"
```

The script checks your DCS build, tests that the DLL loads safely with your DCS files, builds it and puts
the finished add-on in `out\`.
It only reads from the DCS folder. If a step fails, `out\` is left as it was.

## Install

Build the add-on first or grab it from the [Releases](https://github.com/quinchs/mv22-flir-addon/releases), install Cypher's MV-22B, and **close DCS**. Then use one of the two methods below,
not both.

The add-on goes in `Saved Games\DCS`, not in the DCS install folder. It adds seven files and replaces
none of the MV-22B's:

```
Saved Games\DCS\
  Mods\aircraft\CyphersOsprey\Cockpit\Scripts\FlirPort\   (5 Lua files)
  Scripts\Hooks\OspreyFlir.lua
  Scripts\OspreyFlir\OspreyFlir.dll
```

### With a mod manager (Open Mod Manager, OvGME or similar)

1. In your mod manager, use a configuration whose target folder is `Saved Games\DCS`. Create one if you
   only have one for the DCS install folder.
2. Make a copy of the `out` folder and rename the copy to `MV-22B-FLIR`.
3. Right-click the `MV-22B-FLIR` folder and compress it to a zip file. Keep the name `MV-22B-FLIR.zip`.
4. Move the zip into that configuration's library (mods) folder.
5. Refresh the mod list and enable **MV-22B-FLIR**.

Zip the folder itself, not the files inside it. The zip must hold a single folder with the same name as
the zip, with `Mods` and `Scripts` inside it. Open Mod Manager rejects other layouts.

**To update:** disable the mod, replace the zip, and enable it again.
**To remove:** disable the mod.

### Manually

1. Open the `out` folder and copy the `Mods` and `Scripts` folders inside it.
2. Paste them into `Saved Games\DCS`, which is in your Windows user folder. Windows merges them with the
   folders already there.

**To update:** do the same again. This overwrites `flir_config.lua`, so save your changes to it first.
**To remove:** delete these from `Saved Games\DCS`:

- `Mods\aircraft\CyphersOsprey\Cockpit\Scripts\FlirPort`
- `Scripts\Hooks\OspreyFlir.lua`
- `Scripts\OspreyFlir`

### Check that it works

Start an MV-22B mission with a **hot start** and open the FLIR page. You should see an infrared picture.
After a cold start, the FLIR needs 180 seconds to cool down first.

## Settings

`FlirPort\flir_config.lua` sets the camera's position, gain, level and sharpness. Restart the mission
after changing it. You don't need to rebuild.

## Troubleshooting

If the page shows `FLIR INOP` or has no picture, look in `Saved Games\DCS\Logs`:

| What you find | Meaning |
|---|---|
| No `OspreyFlir.log` | The DLL didn't load. Search `dcs.log` for `OspreyFlir` |
| `unknown build of ...` in `OspreyFlir.log` | Your DCS version doesn't match. See below |
| Any other `ERROR` in `OspreyFlir.log` | The line says what failed |

If your mod manager can't delete `OspreyFlir.dll`, DCS is still running. Close it and try again.

### After a DCS update

Run the build again. Its first step compares the add-on with your updated DCS files:

- **Everything passes:** reinstall from `out\`.
- **"This DCS version isn't on the add-on's list yet":** the parts the add-on uses haven't moved. Add the
  lines it prints to `BUILDS` in `src/camera/src/dcs.rs`, then build and reinstall.
- **"DCS has changed something the add-on depends on":** the code needs updating first. The message names
  what no longer matches. Don't just add the new version to the list, because that could crash DCS.

## Licence

This add-on's code is under the [MIT License](LICENSE). That covers only this repository, not DCS World
or Cypher's MV-22B, which have their own terms.
