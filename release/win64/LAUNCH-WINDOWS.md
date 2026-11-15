# Launching Initial D THE ARCADE Season 5 on this PC (cabinet 2, 192.168.1.189)

The loader is this folder (`arcade-launcher.exe` + `SDL3.dll` + `dist\payloads`); the game dump is
`C:\IDAS5` (moved off the Desktop: a short path without spaces keeps the `subst` drives and the
loader's quoting simple), whose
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
.\arcade-launcher.exe run "C:\IDAS5" `
  --profile link/initial-d-the-arcade-season-5-cab2.yaml `
  --profile link/remote-cards.yaml
```

Use forward slashes in `--profile` (quoted backslashes work too). **A profile path that does not
exist is ignored without an error:** the launch then runs as a single seat (`WAL_ALLS_DIPSW=07`,
`192.168.158.0`) and looks fine. Confirm the layer was applied in the launch output:

    profile layers: ["...\systemprofiles\alls\initial-d-the-arcade-season-5.yaml", "...\userprofiles\alls\initial-d-the-arcade-season-5.yaml", "link/initial-d-the-arcade-season-5-cab2.yaml", "link/remote-cards.yaml"]
    WAL_ALLS_DIPSW=0A
    WAL_ALLS_SUBNET=192.168.1.0
    WAL_ALLS_HOST=189
    WAL_ALLS_ROUTER=127

`--dry-run` prints the same lines (and the final command) without starting anything:

```powershell
.\arcade-launcher.exe run "C:\IDAS5" `
  --profile link/initial-d-the-arcade-season-5-cab2.yaml --dry-run
```

`link\remote-cards.yaml` is the card saving: `WAL_ALLS_TITLE_HOST` toward the `wal-idacd` card
server on douggle.us (40.160.55.11), so the player's data is saved server-side and every cabinet
that points at it shares it. Cabinet 2's own layer already carries the same line, so the launch
above plays on the shared cards with or without the extra layer; keep it as the separate argument
for any other cabinet's layer, where adding or dropping the cards is one `--profile`.

Clicking instead: run `arcade-launcher.exe` with no arguments, choose the game, choose the
`initial-d-the-arcade-season-5-cab2` profile.

## What the cab-2 layer sets

DIP switches `0A` (not the LAN server, seat 2 of the store network, the SWDC-style Aime reader),
cabinet address `192.168.1.189`, store router `192.168.1.127` (cabinet 1, which serves the LAN
install here). amdaemon starts first, the game second,
both with the payload; the game window is a borderless 1920×1080 screen after ~60–90 s of black.

## Single seat instead (no store network)

`link\initial-d-the-arcade-season-5-single.yaml` keeps this cabinet's own address and cards but has
it play alone: DIP `07` (the LAN server, the SWDC Aime reader, single seat, no seat bits) with
`192.168.1.189` and router `192.168.1.254`, the single seat's own gateway (`config_seat_single`
wants `.254`):

```powershell
.\arcade-launcher.exe run "C:\IDAS5" --profile link/initial-d-the-arcade-season-5-single.yaml
```

The trade is versus: a single seat has no store network. Dropping `--profile` altogether is not the
same thing — the system profile's own `WAL_ALLS_DIPSW: "07"` runs the cabinet's factory single seat
at `192.168.158.5` with the payload's own cards (`AppData\idac\<aime id>.json`), not this machine's
`.189` and not douggle.us.

## To make the pair meet

* Start this cabinet within a few seconds of cabinet 1 (192.168.1.127, the LAN server here):
  the negotiation is timing-sensitive and a late cabinet stays single.
* Let the boot's network error pass with the view-change button (Y on the pad), the game continues.
* Allow `arcade-launcher.exe` through Windows Firewall on the private network, UDP both ways.
* Cabinet 1's side: TCP 40110, UDP 40112, its log `wal-alls.log` in its run directory.

## Windows prerequisites (installed on this PC)

* Visual C++ 2015-2022 x64 and 2012 x64 runtimes — without them the game exits `0xc0000135` on
  `MSVCP140` / `VCRUNTIME140` and amdaemon on `msvcp110` / `msvcr110`.
* DirectX end-user runtime (June 2010) — the game statically imports `xinput1_3.dll`,
  `X3DAudio1_7.dll`, `XAPOFX1_5.dll`, `XAudio2_7.dll` and `d3dx9_43.dll`, none of which Windows 11
  ships.

## The cabinet's E: and Y: drives must be mapped

On Windows the loader does not map the profile's `drives:` — its own output says `native: cabinet
 drives e, y are Wine drive mappings: not mapped` — and putting `drives:` in a user profile changes
nothing. Without them the cabinet has no AMFS: the payload logs `E:\ICF1: The system cannot find
 the path specified` and `no E:\sysfile.dat yet (amdaemon's first start)`, amdaemon fails
`amAppFileInitEx(). ErrCode -5`, and the game never leaves the boot level.

Map them before launching (no administrator needed; the mapping is per logon session, so repeat it
after every reboot):

```powershell
subst E: /d 2>$null; subst Y: /d 2>$null
subst E: "C:\IDAS5\AMFS"
subst Y: "C:\IDAS5\AppData"
```

`AMFS\` must already hold the cabinet's ICF pair: `ICF1` and `ICF2`, 320 bytes each and
byte-identical, plus `ICF1.stub` (192 B, the file amdaemon writes over). An AMFS without them stops
the boot at `SetupRecords()` with error 4105 (see below). With the pair there the payload reports
the switches it read: `alls: system DIP switches 0a, free play true` (or `07` for a single seat), and
`alls: network 192.168.1.189 (router 192.168.1.127)`. `AMFS\sysfile.dat` is the cabinet's saved
state — keep it; deleting it puts the cabinet back to "amdaemon's first start".

## HKLM\SYSTEM\SEGA\SystemProperty

amdaemon reads this key while it starts. Without it amdaemon aborts with
`am::platform::Manager::initialize ... amPlatformGetPlatformInformation(). ErrCode 0`
(`libamw/src/amw_platform_manager.cpp:142`) and the payload logs `registry key ...: error 5`
(access denied), because it can only create the key when the loader runs elevated. This PC now has
the key (one elevated launch created it). On a fresh machine create it once from an administrator
prompt:

```powershell
reg add "HKLM\SYSTEM\SEGA\SystemProperty" /v OSVersion /t REG_SZ /d 0_0_0 /f
```

## Error 4105: amdaemon needs write access to HKLM\SYSTEM\SEGA

The game reaches `ABootSequence::SetupRecords()` and stops at
`LogTemp: Error: AppLibrary: Error 4105 / Unexpected Error Occurred`. `SetupRecords()` asks
amdaemon for the cabinet's backup records, and amdaemon has none: `Y:\amdaemon.log` shows, on every
run, `amSysFileInitEx(). ErrCode -5`, `amAppFileInitEx(). ErrCode -5`, `nvram.create(). ErrCode 1`,
`SystemRecord::load ... Not initialized` and `Beroken system data`.

The -5 is not the file. amdaemon's `amsSystemPropertyGetMountAmfs` (amdaemon.exe +0x2A2E40) opens
`HKLM\System\SEGA\SystemProperty\mount` with access mask `0x2001F` (read **and write**) before it
ever touches `E:\sysfile.dat`. A cabinet runs as administrator; here the launcher is not elevated,
the key only grants `BUILTIN\Users` read, the open fails with access denied and the init returns
-5. The same denial is the payload's `alls: registry key mount: error 5` (and `keychip`, `static`,
`Master`, ...) in `wal-alls.log`. Opening `sysfile.dat` with amdaemon's own flags works, and the
keys' contents are right (`AMFS = E:\`, `APPDATA = Y:\`): only the access is missing. The card
server, the DIP switches and ALL.Net accounting have nothing to do with it.

Fix, once, from an **administrator** PowerShell (gives this account write access to the SEGA key
only, inherited by its subkeys):

```powershell
$a = Get-Acl 'HKLM:\SYSTEM\SEGA'; $a.AddAccessRule((New-Object Security.AccessControl.RegistryAccessRule('DESKTOP-FPGTQ48\douggles','FullControl','ContainerInherit','None','Allow'))); Set-Acl 'HKLM:\SYSTEM\SEGA' $a
```

Confirmed by a launch after the command: `wal-alls.log` has no `registry key ...: error 5` lines,
`amdaemon.log` gains no new errors, the payload logs `alls: amdaemon opens E:\sysfile.dat` and
amdaemon creates its 8 MB `Y:\SDGT\appfile.dat`.

### A real ICF pair, not an empty AMFS

The key access above only lets amdaemon reach its backup; the records themselves need a cabinet's
ICF pair. This copy's AMFS (`C:\IDAS5\AMFS`) now holds `ICF1` and `ICF2`, 320 bytes each and
byte-identical, with `ICF1.stub` (192 B) as amdaemon's fallback, and error 4105 has not come back:
amdaemon writes `sysfile.dat` there and its 8 MB `Y:\SDGT\appfile.dat` on every start. A short dump
path made no difference to the old failure, so the pair, not the path, was what `SetupRecords()`
was missing.

**Do not run `arcade-launcher.exe` as administrator instead** — see error 0032 below: an elevated
amdaemon's `netsh` would really change a network interface of this PC.

## Error 0032 "Main board Malfunctioning": amdaemon runs netsh

Once its backup works, amdaemon's console prints `Process state: Advertise` / `Error 32` and the
game shows 0032. In `am_resources\*error.english.dll` error 32 carries `tag=network`: at startup
amdaemon applies its seat's address by starting

    netsh interface ipv4 set address 1 static 192.168.158.5 255.255.255.0 192.168.158.254

(`amyNetworkExecuteNetsh`, amdaemon.exe +0x2A4FB0; seen as a child process of amdaemon). Wine's
netsh is a stub that answers 0; the real one fails without administrator rights. The system profile
now patches that function to report success without starting anything
(`WAL_ALLS_DAEMON_PATCHES: "...,0x2A4FB0:B801000000C3"`); the payload log confirms it with
`patches: 6 bytes at +0x2a4fb0`. With it the boot passes `SetupRecords()` / `CheckRecords()`,
reaches the card server and shows the steering adjustment screen.

## Races ending early: the rebuilt payload and its `INDRUN` switches

`dist\payloads\wal_alls.dll` here is built from the fork's master
(`douggle/windowsarcadeloader`, commits `c17e5e9` and `dfe8983`); the payload it replaced is kept
beside it as `wal_alls.dll.bak-20261115-0614`. Its `indstate` watches the race engine: `IndRun.dll`
retires a running race early (`RetireRace(type=1)` at `IndRun.dll+0x5ede0`, writing `-1` into the
race's remaining-time field at `+0x538`), which is why races used to end after a few seconds. Two
switches, in a profile's `env:` block, arm the filter:

| Variable | Effect |
|---|---|
| `WAL_ALLS_INDRUN_RETIRE: "1"` | ignores every `RetireRace(1)` of a race that still has time (`<ms>`: only that long after the start) |
| `WAL_ALLS_INDRUN_RESET: "1"` | refunds the race budget at the green light, so the clock starts full |

Armed, a time attack runs its whole length and ends `RaceFinish … eNORMAL`, and `wal-alls.log` shows
`indstate: RetireRace(type=1) state=4 race_age=… rem=… -> ignored`. The switches are **not** set in
`userprofiles\alls\initial-d-the-arcade-season-5.yaml` in this folder right now (that file is the
cab-2 layer), so add both lines to its `env:` block to get the fixed races back; the background is
the fork's `IDAC_S5_TIMEATTACK_FINDINGS.md`.

## Relaunching: run reset-run.ps1 first

When the game is closed the launcher exits but `amdaemon.exe` and its `wal-loader.exe` keep
running, and the run directory keeps its folder links; the next launch then stops at
`error: removing ...\AMFS: Access is denied`. Before a relaunch:

```powershell
.\reset-run.ps1
```

It stops those leftover processes and removes the run directory's junctions (links only, never
the dump they point to); the launcher recreates them.

The launcher logs to the console it was started from. From Git Bash, with the output captured:

```bash
cd /c/Users/douggles/Desktop/windows-loader
taskkill //IM GameProject-Win64-Shipping.exe //T //F
taskkill //IM amdaemon.exe //T //F
rm -rf "$LOCALAPPDATA/WindowsArcadeLoader/wal/alls/initial-d-the-arcade-season-5"
subst                       # E: and Y: must still be there
./arcade-launcher.exe run "C:/IDAS5" \
  --profile link/initial-d-the-arcade-season-5-cab2.yaml \
  --profile link/remote-cards.yaml > "$TEMP/idac-link.log" 2>&1
```

Removing the whole run directory (rather than only its links) works too: the launcher rebuilds it
from the dump at the next start.

The network side does apply: the payload log prints `alls: network 192.168.1.189 (router
 192.168.1.127)` and `alls: system DIP switches 0a, free play true` for the cab-2 layer.

## Logs

* launcher console (the window that stays open)
* `%LOCALAPPDATA%\WindowsArcadeLoader\wal\alls\initial-d-the-arcade-season-5\wal-alls.log`

Cards are saved in that run directory's `AppData\idac\<aime id>.json` when the cabinet answers
itself, or on the game server when `link\remote-cards.yaml` is used.

## Fixed in this copy of the loader

`arcade-launcher.exe` here removes the run directory's folder links with `RemoveDirectory` (the
junction's own path), not `RemoveFile`: the `removing ...\AppData: Access is denied` that blocked
every relaunch after a run is gone: a loader older than this one still needs its run directory's
folder links removed by hand before a relaunch, links only, never their targets.
