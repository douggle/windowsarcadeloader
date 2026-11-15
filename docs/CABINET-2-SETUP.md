# Cabinet 2: the Windows machine

The store's second cabinet is the Windows PC at **192.168.1.189**; cabinet 1 is the Linux machine
at **192.168.1.127**. Both run the same dumps and the same payloads; the difference between them
is the per-cabinet layer each one launches with (seat, address, pair) and where the cards live.

This is the checklist for standing cabinet 2 up, game by game, and for checking it after a change.
Every path below is on that machine; `/mnt/LinuxShiz`, `/mnt/Gamesdrive` and `smbclient` are this
(Linux) side's.

## 1. The loader itself

`C:\Users\douggles\Desktop\windows-loader`

| File | What it should be |
|---|---|
| `arcade-launcher.exe` | 14,187,529 bytes, sha256 `6bcd6d514a2dfe6de737…` (x86-64, the build with the E:/Y: `subst` reclaim and the run-directory cleanup) |
| `SDL3.dll` | 5,384,859 bytes |
| `dist\payloads\` | the payload programs the launcher injects: `wal_alls.dll` (3,120,811), `wal-loader.exe`, `wal_ringedge.dll`, `wal_namcoes3.dll` with `wal_bngrw.dll` (installed as Mario Kart's `bngrw.dll`), the rest |
| `systemprofiles\`, `userprofiles\` | the profiles (the cabinet's own layers live in `userprofiles\`) |
| `link\` | the two-cabinet layers (`initial-d-the-arcade-season-5-cab{1,2}.yaml`, `initial-d-arcade-stage-8-cab{1,2}.yaml`, `remote-cards.yaml`) and this cabinet's Mario Kart layer, `mario-kart-arcade-gp-dx-cab2.yaml` |
| `play-initial-d.ps1`, `reset-run.ps1` | the double-click Season 5 launch and the run-directory reset it calls |

The same bundle is in the repo at `release/win64/` (branch `win64`), and this machine builds it to
`dist/windows-loader/`.

Renaming a running launcher's exe fails, so update it by renaming the old file first and then
copying the new one in: `arcade-launcher.old.exe`, `.prev.exe` and `.prev2.exe` beside it are
leftovers of exactly that. Delete them once the new build is confirmed.

## 2. The dumps

Each dump needs its `<game id>.windowsloader` file at its root (first line: the game's exe). The
launcher finds a dump by that file, and the file's name selects the profile.

| Game | Dump on cabinet 2 | Marker → exe |
|---|---|---|
| Initial D THE ARCADE Season 5 | `C:\IDAS5` | `initial-d-the-arcade-season-5.windowsloader` → `App/DAC/WindowsNoEditor/GameProject.exe` |
| Initial D Arcade Stage 6 AA | `Desktop\Initial D Arcade Stage 6 AA` | `initial-d-arcade-stage-6.windowsloader` → `id6_dump_.exe` |
| Initial D Arcade Stage 7 AAX | `Desktop\Initial D Arcade Stage 7 AAX` | `initial-d-arcade-stage-7.windowsloader` → `InitialD7_GLW_RE_SBYD.exe` |
| Initial D Stage 7 Double Ace Cross | `Desktop\Initial D arcade Stage 7 AA` | same marker → `InitialD7_GLW_RE_SBYD.exe` (that release's dumped exe; the encrypted original is `… old.exe`) |
| Initial D Arcade Stage 8 Infinity | `Desktop\Initial D arcade Stage 8 Infinity` | `initial-d-arcade-stage-8.windowsloader` → `InitialD8_GLW_RE_SBZZ_redumped_.exe` |
| Initial D ARCADE STAGE Zero Ver.2 | `Desktop\Initial D Arcade Stage Zero Ver.2 (V2.30.00) (V-M's)\Initial D Arcade Stage Zero Ver.2` | `initial-d-arcade-stage-zero-ver-2.windowsloader` → `InitialD0_DX11_Nu.exe` |
| Mario Kart Arcade GP DX 1.18.16 | `Desktop\Mario Kart Arcade GP DX` | `mario-kart-arcade-gp-dx.windowsloader` → `MK_AGP3_FINAL.exe` |

The Zero dump is the V-M's **flat** layout: `amdaemon.exe`, `InitialD0_DX11_Nu.exe`, the
`configDHCP_*.json` files and `data\` all sit at the dump root, with no `package\` folder. Its
profile is written for that (the `config_wal.json` it installs goes beside `amdaemon.exe`).

Mario Kart's dump has its cabinet data in `F*` folders (`FBookkeeping`, `FDongleData`, `Fincome`,
`Fplaydata`, `Fsystem`, `FTestMode`) and `AMCUS\`, which the profile maps as the cabinet's `F:` and
`G:` drives.

## 3. The servers on douggle.us (40.160.55.11)

Cards are **not** saved on the cabinets. Two services on `douggle.us` hold them, and neither
cabinet works fully without the one its game uses.

| Service | Unit | Address | What it is |
|---|---|---|---|
| `wal-idacd` | user unit (`systemctl --user wal-idacd`) | `0.0.0.0:31080` | the Initial D THE ARCADE game server: the players' Aime cards, `--players ~/wal-idac` |
| `mkdx-card-server` | **system** unit (`/etc/systemd/system/mkdx-card-server.service`) | `0.0.0.0:49200` | the Mario Kart Arcade GP DX card server: one profile per Banapass card |

`wal-idacd`'s unit runs `%h/bin/wal-idacd --bind 0.0.0.0:31080 --players %h/wal-idac --api
40.160.55.11:31080`. The `--api` is not optional: without it the server hands the game this
cabinet's own payload as the API base and the cards stay local.

Check them from here:

    ssh -i ~/.ssh/wal_douggle douggle@douggle.us \
      'systemctl --user is-active wal-idacd; systemctl is-active mkdx-card-server; \
       curl -s -o /dev/null -w "%{http_code}\n" http://127.0.0.1:49200/'

`active` / `active` / `200` is the healthy answer. The Mario Kart unit is the *system* one — the
user unit of the same name exists and is disabled, so `systemctl --user` reporting it dead is not
a fault. Logs: `journalctl --user -u wal-idacd` and `journalctl -u mkdx-card-server`.

## 4. Initial D THE ARCADE Season 5 (the store network)

The seat and the cabinet's role are its system DIP switches; amdaemon matches them against the
dump's `config_seat_*` / `config_laninstall_*` files.

| DIP | Value | Meaning |
|---|---|---|
| 1 | 1 | this cabinet is the store network's LAN install server |
| 2 | 2 | the SWDC cabinet's Aime reader (837-15396) |
| 3 | 4 | single seat (one cabinet alone, at .5) |
| 4-6 | mask 28 | the seat of a store network: 0 seat 1, 8 seat 2, 16 seat 3, 24 seat 4 |

- **Cabinet 1 (Linux)**: `03` — LAN server, Aime reader, seat 1.
- **Cabinet 2 (Windows)**: `0A` — Aime reader, seat 2.
- A lone cabinet is `07`; `06` makes it a LAN install *client* and its boot fails with `Error 3002`
  ("Single seat setting failed").

The cabinet 2 layer `link\initial-d-the-arcade-season-5-cab2.yaml` sets:

| Variable | Value | Why |
|---|---|---|
| `WAL_ALLS_DIPSW` | `0A` | Aime reader + seat 2 |
| `WAL_ALLS_SUBNET` | `192.168.1.0` | the payload's adapter, so packets match the real network |
| `WAL_ALLS_HOST` | `189` | this machine's address as the game sees its own |
| `WAL_ALLS_ROUTER` | `127` | the store's location router = cabinet 1, which serves the install |
| `WAL_ALLS_TITLE_HOST` | `http://40.160.55.11:31080/310/` | the cards (also in `link\remote-cards.yaml`) |
| `WAL_ALLS_STORE_NAME` | `Douggle` | the store name on the card's screen and the rankings (`store_name`, ALL.Net's place name). The payload defaults to `WindowsArcadeLoader`; while the cards come from `wal-idacd`, **its** `WAL_ALLS_STORE_NAME` (an `Environment=` line in the unit) is the one the game shows, so set it on both. |

The title host must be the server's **address**, never `douggle.us`: the payload answers every DNS
name a game asks with the cabinet's own network, so a name makes the game post to the router and
fail with error 6503.

Launch: `play-initial-d.ps1` (or the desktop shortcut) — it stops a previous cabinet, re-maps `E:`
to `C:\IDAS5\AMFS` and `Y:` to `C:\IDAS5\AppData`, clears the run directory, then runs

    arcade-launcher.exe run C:\IDAS5 `
        --profile link\initial-d-the-arcade-season-5-cab2.yaml `
        --profile link\remote-cards.yaml

Cabinets must start within about half a minute of each other: the first one sits in `Advertise`
until its partner appears. What a good boot looks like in the launcher console:

    Process state: Advertise
    start LAN install - server.          (cabinet 1)
    start LAN install - client.          (cabinet 2)
    server: payload 'alls' connected (protocol v1)

and in `wal-alls.log` (the run directory): `alls: system DIP switches 03` (or `0a`), `idac: cards at
http://40.160.55.11:31080/310/`. Cabinet 1 listens on `192.168.1.127:40110` (TCP) and `40112`
(UDP).

## 5. Initial D Arcade Stage 6 / 7 / 8 (the game's own pair mode)

These are RingEdge titles: no store network, no title server. Their offline pair mode writes two
addresses and a seat into the run directory's `initialD.ini`, and each cabinet holds the other's
address.

`link\initial-d-arcade-stage-8-cab{1,2}.yaml` does this for Stage 8:

| Variable | Cabinet 1 | Cabinet 2 |
|---|---|---|
| `WAL_RINGEDGE_OFFLINE` | `0` | `0` (the pair needs the game's network on) |
| `WAL_RINGEDGE_PAIR` | `192.168.1.189` | `192.168.1.127` |
| `WAL_RINGEDGE_SEAT` | `A1` | `A2` |

which becomes `[ Network ] PAIR_CABINET_ADDR`, `[ Assignments ] USE_SERVER_BOX = 0` and
`[ Assignments ] SEAT_NUMBER` in `initialD.ini`. **Stage 6 and Stage 7 understand the same three
settings** (`WAL_RINGEDGE_PAIR`, `WAL_RINGEDGE_SEAT`, `WAL_RINGEDGE_OFFLINE`), but only Stage 8 has
worked-out layers in `link\` yet — for 6 and 7, use Stage 8's pair with its own profile name.

Symptoms and what they mean (from `wal-ringedge.log`, `WAL_RINGEDGE_NETLOG=1`):

| Log | Meaning |
|---|---|
| `sendto <peer>` and `recvfrom <peer>` on both cabinets | they found each other |
| `sendto` only, nothing `recvfrom` | announced, unanswered: the peer's address, network, firewall or seat |
| `connect … failed` / `sendto … failed` | the network refused it: addresses, subnet or firewall |

Cards on 6/7/8 are the cabinet's own: the games keep progress on a server that no longer exists, so
each cabinet's `card.bin` / `card.ic` (`WAL_RINGEDGE_SAVE`, default `sv\`) is the card. Nothing to
set on the server side.

## 6. Initial D ARCADE STAGE Zero Ver.2

- Profile: `systemprofiles/seganu/initial-d-arcade-stage-zero-ver-2.yaml` (system-wide, no cabinet
  layer needed).
- Cards: **local** — the payload's own game server (`idz.rs`) keeps one JSON file per Aime id under
  the run directory's `Y:\idz` (`AppData\idz` in the dump). There is no remote store for Zero.
- Aime: the profile asks for the 837-15286 reader on `COM10` (`WAL_ALLS_AIME_PORT: COM10`,
  `WAL_AIME_READER: "15286"`) because that is the port this amdaemon polls; the other titles'
  reader defaults to COM3.
- `ServerBoxD8_Nu_x64.exe` (the cabinet's store server) is started with the payload through
  `WAL_ALLS_CHILDREN`.

Known open issue: the game boots to `Process state: Advertise` and its userdb comes up
(`idz: userdb on 127.0.0.1:<port>`), but its title-server messages log as
`idz: bad magic … data dropped`, so the handshake is not being read. Not yet diagnosed.

## 7. Mario Kart Arcade GP DX

Profile `systemprofiles/namcoes3/mario-kart-arcade-gp-dx.yaml`, payload `bngrw.dll` (32-bit).

| Setting | Value | Why |
|---|---|---|
| `WAL_NAMCOES3_CARD_SERVER` | `douggle.us:49200` | the per-card profiles on douggle.us; progress follows the card between machines |
| `WAL_NAMCOES3_PROFILE_SERVER` | `0` | `1` would use the server built into the loader instead, on `127.0.0.1:49200` |
| `WAL_NAMCOES3_AUTO_CARD` | `1` | the card goes in by itself on the card screen |
| `WAL_NAMCOES3_JVS_PORT` | `COM1,COM3` | the I/O board's two ports |
| `WAL_NAMCOES3_IC_PATCH` | `1` | this dump's I/O library never consumes the board's revision reply; the E23-02 check is skipped |
| `WAL_NAMCOES3_CAMERA` | `1` | NamCam frames come from the launcher's camera (V4L2 on Linux) |
| `WAL_NAMCOES3_AUTO_ACCEL` | `0` | the kart only moves with the pedal |

Mario Kart has no cabinet linking here: each cabinet is a complete 1-2 player machine, and the
shared part is the card server.

### What this cabinet has to override

`userprofiles\namcoes3\mario-kart-arcade-gp-dx.yaml` on cabinet 2 differs from the system profile
in two ways, both because it is the Windows machine:

| Setting | Value | Why |
|---|---|---|
| `pre_launch` | `[]` | the profile's `PreprocessAmAuth.exe` is 32-bit and stops with `ERROR : INI file writing failed. key = mode` writing `.\AMCUS\AMConfig.ini`; it exits 1 and the launch ends. The game starts without it. |
| `WAL_NAMCOES3_CAMERA` | `"0"` | the NamCam is captured on the **Linux** side (V4L2 in the launcher, frames sent to the payload's Media Foundation device). The Windows launcher has no capture path — its binary has no camera code at all — so with the camera on nothing reaches the device, the boot check polls ~600 frames and raises 0x47 (`namcam error`), and the camera never initialises. Off, the payload leaves Media Foundation alone and the profile patches that check out: no photos, everything else unchanged. |

The same camera-off layer is kept in the repo as `link\mario-kart-arcade-gp-dx-cab2.yaml` for
launches that pass `--profile` explicitly.

Healthy boot (launcher console and `wal-namcoes3.log`):

    launcher: running pre-launch helper PreprocessAmAuth.exe
    Checking.ErrorCode : 0
    outPath : WritableConfig.ini
    Ok!
    camera: first frame (614400 bytes -> 1228800 bytes RGB32)
    wal-loader: payload C:\wal\namcoes3\mario-kart-arcade-gp-dx\bngrw.dll queued at entry point …
    server: payload 'namcoes3-mariokart' connected (protocol v1)

`namcoes3: skipped v1.18.16 offline Content Router check (router-error-…)` and `hooked error
registrar (diagnostic)` in that log are the expected offline suppressions, not faults.

## 8. Where everything is at run time

| What | Path |
|---|---|
| Run directory (per system and game) | `%LOCALAPPDATA%\WindowsArcadeLoader\wal\<system>\<game>` |
| Payload log, Initial D THE ARCADE | that directory's `wal-alls.log` |
| Payload log, RingEdge titles | that directory's `wal-ringedge.log` |
| Payload log, Mario Kart | that directory's `wal-namcoes3.log`, the game's own in `mkdx-game.log` |
| amdaemon's log | the dump's `AppData\amdaemon.log` (`Y:`) |
| Launcher console log | `%TEMP%\idac-test2*.log` for the scripts that redirect it |

Copying dozens of gigabytes over SMB goes faster from this side with one recursive `mput` per dump:

    smbclient //192.168.1.189/Users -U 'douggles%<password>' -m SMB3 -D 'douggles/Desktop' \
      -c 'mkdir "Mario Kart Arcade GP DX"; recurse ON; prompt OFF;
          cd "Mario Kart Arcade GP DX"; lcd "/path/to/Mario Kart Arcade GP DX"; mput *'

then check that the file count on both sides matches — the earlier transfers of Stage 6 (3,821
files), Stage 7 (4,258) and Mario Kart (18,740) each came over with no `NT_STATUS` errors.

## See also

`docs/link/README.md` (the two-cabinet layers and the Stage 8 link's log), `docs/idac-server.md`
(`wal-idacd`, the card store and `--api`), and `LAUNCH-WINDOWS.md` (the manual Season 5 launch on
that machine).
