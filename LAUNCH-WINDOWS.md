# Launching Initial D THE ARCADE Season 5 on this PC (cabinet 2, 192.168.1.189)

The loader is this folder (`arcade-launcher.exe` + `SDL3.dll` + `dist\payloads`); the game dump is
`C:\Users\douggles\Desktop\Initial D The Arcade Season 5`, whose
`initial-d-the-arcade-season-5.windowsloader` marker names
`App/DAC/WindowsNoEditor/GameProject/Binaries/Win64/GameProject-Win64-Shipping.exe` (the 64-bit exe —
the 32-bit `GameProject.exe` bootstrapper wants `wal_alls32.dll`, which builds but has not been run).

## Before the first launch

* **Dump marker.** The dump root must hold `initial-d-the-arcade-season-5.windowsloader` with the
  exe path above (it does). Without it the launcher does not recognise the folder as a dump.
* **Firewall.** Allow `arcade-launcher.exe` on the private network (UDP both ways): the two
  cabinets' link packets leave this machine's own address, and Windows blocks them silently.
* **Xbox 360 controller.** Wired, or wireless with a Play & Charge / wireless receiver, connected
  before start. The mapping layer is `userprofiles\alls\initial-d-the-arcade-season-5.yaml` (merged
  at every launch, GUI or command line):

  | Pad | Cabinet |
  |---|---|
  | left stick left / right | wheel |
  | RT / LT | gas / brake |
  | A or RB | shift up |
  | B or LB | shift down |
  | Y | view change |
  | d-pad | up / down / left / right (menus, test menu) |
  | Start / Back | start / coin |
  | L3 / R3 | service / test menu |

  The cabinet's 6-speed H shifter is a 6-position lever; a pad shifts sequentially with A / B, the
  same inputs a wheel's paddles use.

## Cabinet 2 of the store network (the normal launch)

```powershell
cd $env:USERPROFILE\Desktop\windows-loader
.\arcade-launcher.exe run "$env:USERPROFILE\Desktop\Initial D The Arcade Season 5" --profile link/initial-d-the-arcade-season-5-cab2.yaml
```

Use forward slashes in `--profile` (quoted backslashes work too). **A profile path that does not
exist is ignored without an error:** the launch then runs as a single seat (`WAL_ALLS_DIPSW=07`,
`192.168.158.0`) and looks fine. Confirm the layer was applied in the launch output:

    profile layers: ["...\systemprofiles\alls\initial-d-the-arcade-season-5.yaml", "link/initial-d-the-arcade-season-5-cab2.yaml"]
    WAL_ALLS_DIPSW=0A
    WAL_ALLS_SUBNET=192.168.1.0
    WAL_ALLS_HOST=189
    WAL_ALLS_ROUTER=1

`--dry-run` prints the same lines (and the final command) without starting anything:

```powershell
.\arcade-launcher.exe run "$env:USERPROFILE\Desktop\Initial D The Arcade Season 5" `
  --profile link/initial-d-the-arcade-season-5-cab2.yaml --dry-run
```

Cabinet 2's own layer already carries the store's card server (`WAL_ALLS_TITLE_HOST`
toward douggle.us), so the single `--profile link/initial-d-the-arcade-season-5-cab2.yaml` launch
above plays on the shared cards. The separate layer is for any other cabinet (see
`link\remote-cards.yaml`):

```powershell
.\arcade-launcher.exe run "$env:USERPROFILE\Desktop\Initial D The Arcade Season 5" `
  --profile link/initial-d-the-arcade-season-5-cab2.yaml `
  --profile link/remote-cards.yaml
```

Clicking instead: run `arcade-launcher.exe` with no arguments, choose the game, choose the
`initial-d-the-arcade-season-5-cab2` profile.

## What the cab-2 layer sets

DIP switches `0A` (not the LAN server, seat 2 of the store network, the SWDC-style Aime reader),
cabinet address `192.168.1.189`, store router `192.168.1.1`. amdaemon starts first, the game second,
both with the payload; the game window is a borderless 1920×1080 screen after ~60–90 s of black.

## Single seat instead (no second cabinet)

Drop the `--profile` argument: the system profile's own `WAL_ALLS_DIPSW: "07"` runs this machine as
one standalone cabinet at `192.168.158.5`, router `.254` — no neighbour to wait for.

## To make the pair meet

* Start this cabinet within a few seconds of cabinet 1 (192.168.1.127, the LAN server here):
  the negotiation is timing-sensitive and a late cabinet stays single.
* Let the boot's network error pass with the view-change button (Y on the pad), the game continues.
* Allow `arcade-launcher.exe` through Windows Firewall on the private network, UDP both ways.
* Cabinet 1's side: TCP 40110, UDP 40112, its log `wal-alls.log` in its run directory.

## Known blockers on this PC (found 2026-11-15, not resolved yet)

The launch applies the network configuration and starts amdaemon, but the game does not run
on Windows yet:

* `GameProject-Win64-Shipping.exe` exits with `0xc0000135` before its payload logs anything. Its
  static imports name the missing modules: the DirectX June 2010 runtime's `xinput1_3.dll`,
  `X3DAudio1_7.dll`, `XAPOFX1_5.dll`, `XAudio2_7.dll` and `d3dx9_43.dll`, none of which Windows 11
  ships. Install the DirectX end-user runtime (June 2010) and retry.
* The Visual C++ runtimes were installed for this test (2015-2022 x64 and 2012 x64): without them
  the game failed at `0xc0000135` on `MSVCP140` / `VCRUNTIME140`, and amdaemon on its 2012 pair.
* `amdaemon.exe` then aborts on its own: `am::platform::Manager::initialize ...
  amPlatformGetPlatformInformation(). ErrCode 0` (`libamw/src/amw_platform_manager.cpp:142`).
* A relaunch after any run fails with `removing ...\AppData: Access is denied`: the loader cannot
  delete the directory links it creates in the run directory. Remove the links (links only, never
  their targets) before launching again:

  ```powershell
  $rd = "$env:LOCALAPPDATA\WindowsArcadeLoader\wal\alls\initial-d-the-arcade-season-5"
  Get-ChildItem $rd -Recurse -Force -Directory |
    Where-Object { $_.Attributes -match 'ReparsePoint' } |
    ForEach-Object { cmd /c rmdir $_.FullName }
  ```

The network side does apply: the payload log printed
`alls: network 192.168.1.189 (router 192.168.1.1)`, and the launch output showed
`WAL_ALLS_DIPSW=0A` for the cab-2 layer.

## Logs

* launcher console (the window that stays open)
* `%LOCALAPPDATA%\WindowsArcadeLoader\wal\alls\initial-d-the-arcade-season-5\wal-alls.log`

Cards are saved in that run directory's `AppData\idac\<aime id>.json` when the cabinet answers
itself, or on the game server when `link\remote-cards.yaml` is used.

## Fixed in this copy of the loader

`arcade-launcher.exe` here removes the run directory's folder links with `RemoveDirectory` (the
junction's own path), not `RemoveFile`: the `removing ...\AppData: Access is denied` that blocked
every relaunch after a run is gone, so the PowerShell cleanup below is only needed for a loader
older than this one.
