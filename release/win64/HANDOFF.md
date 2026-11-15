# Handoff: Initial D THE ARCADE Season 5 — remote card server + Windows loader

Written from the Linux machine (`/home/douggle/windowsarcadeloader`, cabinet 1 at 192.168.1.127)
for the Freebuff session running on the Windows PC (cabinet 2 at 192.168.1.189).

## Where things stand

| thing | state |
|---|---|
| Season 5 runs (Launcher → `wal-loader64` → `GameProject-Win64-Shipping.exe`, payload `wal_alls.dll`) | working, verified by hand on both halves |
| Cards saved **on a server** instead of in the cabinet | working and verified: a live cabinet run created `/tmp/idacd-players/1000000001.json` (`"username":"ＤＯＵＧＬＥ"`) on the server machine, with the cabinet's own payload answering zero requests |
| `wal-idacd` deployed on douggle.us | **live**: user service as `douggle`, binary `~/bin/wal-idacd`, cards `~/wal-idac`, `--api 40.160.55.11:31080`; `Alive/Get` answers from outside the LAN, linger on |
| Windows loader copied to `C:\Users\douggles\Desktop\windows-loader` | done over SMB: 482 files (~62 MB), `arcade-launcher.exe`, `SDL3.dll`, 26 payload DLLs, `systemprofiles/`, `link/` verified in place |
| Two-cabinet Season 5 store network (cab 1 + cab 2 actually meeting) | **not verified** — cab 1 came up as the LAN install server (`192.168.1.127:40110`, UDP 40112) and waited; cab 2 was never started |
| `wal_alls32.dll` (32-bit ALLS payload) | now builds (see below); not yet run end to end |

## The remote game server (this is the new work)

`wal-idacd` is the *same* answer code the cabinet's payload runs, built as a standalone Linux
program: `crates/idacd` includes `crates/payload-alls/src/idac.rs` and its `idac/` modules by
`#[path]`, so `Alive`, `Boot`, `Login`, `User`, `Factory`, `TimeTrial`, `Team` and the rankings are
byte-for-byte the answers the payload gives. What the new program adds:

* `--players <dir>` — where the cards live (`<aime id>.json`); the payload's `store.rs` now takes
  its directory from there instead of the hard-coded `Y:\idac`.
* `--api <host:port>` — what `Boot/GetConfigData` tells the game its API base is. **This is the
  part that makes the cards remote**: without it the game switches back to the cabinet's own
  payload after boot (that is why an early run "worked" but saved nothing server-side).
* `--router <ipv4>` — the cabinets' ALL.Net router as their profile reports it
  (`192.168.158.254` unless `WAL_ALLS_SUBNET` / `WAL_ALLS_ROUTER` say otherwise).

Supporting changes, all built clean (`cargo build --release -p wal-idacd`, plus both Windows
payload targets):

* `crates/json` (`wal-json`) — the JSON value moved out of `payload-common` (which is Windows-only)
  so the Linux server can build the same answers. `wal_payload_common::json` re-exports it, so no
  call site changed.
* `crates/payload-alls/src/idac.rs` — `client()` is reachable, `set_dir()` added, `host()` honours
  `crate::api_base()`; the `idac/` modules are declared with `#[path]` so the second crate can
  include the tree.
* `crates/payload-alls/src/lib.rs` — `api_base()` (None: the payload *is* the server) and the
  `Json` / `log` re-exports the shared tree imports.
* 64-bit-only modules (`expmode`, `idac`, `indbind`, `indctl`, `indlog`, `indrecv`, `indrun`,
  `indstate`) are gated on `target_arch = "x86_64"` with a stub `idac_process()` logging that the
  32-bit payload has no cabinet for Initial D THE ARCADE — that is what unblocked
  `wal_alls32.dll` (the other blocker was `usize` literals `0x8000_0000_0000` in six files, now
  compared as `u64`).

Docs and artifacts: `docs/idac-server.md`, `tools/wal-idacd.service`, `dist/wal-idacd`,
`dist/wal-idacd.service`, and the payloads `dist/payloads/wal_alls.dll` / `wal_alls32.dll` are the
current builds.

## Deploying it on douggle.us (done 2026-11-15)

It is running there now as a **user** service (`tools/wal-idacd.user.service`), no root needed:
`~/bin/wal-idacd`, `~/.config/systemd/user/wal-idacd.service`, cards in `~/wal-idac`, `--api
40.160.55.11:31080`, `Linger=yes`. The system-wide variant below is kept for a machine where the
deploying account has root.

```sh
# from this Linux box
scp dist/wal-idacd dist/wal-idacd.service you@douggle.us:/tmp/
ssh you@douggle.us '
  sudo install -m755 /tmp/wal-idacd /usr/local/bin/wal-idacd
  sudo install -m644 /tmp/wal-idacd.service /etc/systemd/system/
  sudo useradd --system --home /var/lib/wal-idac --shell /usr/sbin/nologin wal-idac 2>/dev/null
  sudo systemctl daemon-reload
  sudo systemctl enable --now wal-idacd
  sudo ufw allow 31080/tcp      # or the provider firewall / security group
'
curl -sS -X POST -H 'application: device_version="1.00.00"' -d '{}' \
  https://douggle.us:31080/310/initiald/Alive/Get   # -> {"status_code":"0",...} (plain http)
```

The unit runs `--bind 0.0.0.0:31080 --players /var/lib/wal-idac --api 40.160.55.11:31080`; the cards
end up as `/var/lib/wal-idac/<aime id>.json`. The base URL is composed as
`http://<api>/<version>/`, so the port must speak **plain HTTP** and be reachable directly from the
cabinets — no TLS, no Cloudflare proxy in front of that port.

## Pointing a cabinet at it

In `userprofiles/alls/initial-d-the-arcade-season-5.yaml` on each cabinet:

```yaml
env:
  WAL_ALLS_TITLE_HOST: http://40.160.55.11:31080/310/
```

That covers the boot (`Alive/Get`, `Boot/GetConfigData`); `--api` on the server covers everything
after it (`Boot/Bookkeep`, `Login/*`, `User/*`, results). Use the server's **address**, not its
name: the payload's resolver answers every name a game asks with the cabinet's own network, and a
hostname as the API base made the game post to its router instead of douggle.us (error 6503).
With the address, cabinet 1 played a full registration through the internet and
`User/CreateAccount` wrote `~/wal-idac/1000000001.json` on douggle.us, with the cabinet's payload
answering nothing.

Note `127.0.0.1`/`localhost` in `WAL_ALLS_TITLE_HOST` do **not** work for testing: the payload
treats those as ALL.Net and redirects them to its own in-process server. Use the machine's LAN
address.

## Windows loader on that PC

The bundle is `dist/windows-loader` here: `arcade-launcher.exe`, `SDL3.dll`, `systemprofiles/`,
`dist/payloads/`, `link/` (482 files, ~62 MB), and it is already at
`C:\Users\douggles\Desktop\windows-loader` — copied over the `\\192.168.1.189\Users` share with
the `douggles` account (`C$` is refused: that account is not an administrator). This file
(`HANDOFF.md`) sits in the same Desktop folder.

Running a cabinet there:

```powershell
cd $env:USERPROFILE\Desktop\windows-loader
.\arcade-launcher.exe run "<the Season 5 dump folder>" --profile link\initial-d-the-arcade-season-5-cab2.yaml
```

The dump's `initial-d-the-arcade-season-5.windowsloader` marker must name
`App/DAC/WindowsNoEditor/GameProject/Binaries/Win64/GameProject-Win64-Shipping.exe` (the 64-bit
exe; the 32-bit `GameProject.exe` bootstrapper needs `wal_alls32.dll`, which now builds but has not
been run).

## Open items

1. Deploy `wal-idacd` on douggle.us (above) and set both cabinets' `WAL_ALLS_TITLE_HOST`.
2. Two-cabinet store network: cabinet 1 = `docs/link/initial-d-the-arcade-season-5-cab1.yaml`
   (DIP `03`, server), cabinet 2 = `-cab2.yaml` (DIP `0A`). Start both within a few seconds; cab 1
   then listens on TCP 40110 / UDP 40112 and its log should show the second seat.
3. Decide where the cards live long-term: `douggle.us:/var/lib/wal-idac` (remote) vs each cabinet's
   `Y:\idac` (local, the payload's default).
4. National/online versus and rankings are **not** possible for Season 5: the only public ALL.Net
   emulator (ARTEMiS) implements Initial D THE ARCADE **Season 2**, and SEGA's own ALL.Net is
   suspended anyway. In-store battles are the pair/LAN-install path above.

## The Windows PC's copy (2026-11-15 00:00)

The bundle at `C:\Users\douggles\Desktop\windows-loader` was brought back in line over SMB:

| file | now |
|---|---|
| `arcade-launcher.exe` | 14,175,064 B — rebuilt here, its junction cleanup fixed (`remove_dir`, not `remove_file`: the `removing ...\AppData: Access is denied` that blocked every relaunch) |
| `dist\payloads\wal_alls.dll` | 3,114,078 B — this build: the title host resolved by name, the card lock's logging |
| `link\remote-cards.yaml` | `WAL_ALLS_TITLE_HOST: http://40.160.55.11:31080/310/` (the address, not the name) |
| `LAUNCH-WINDOWS.md` | the Windows session's rewrite (pad map, firewall, the blockers it found), plus the note on the cleanup fix |
| `userprofiles\alls\initial-d-the-arcade-season-5.yaml` | the Xbox 360 pad map it added, copied back here so a re-upload keeps it |

Its own findings, kept as found: the game exits `0xc0000135` until the DirectX End-User Runtime
(June 2010) is installed (`xinput1_3`, `X3DAudio1_7`, `XAPOFX1_5`, `XAudio2_7`, `d3dx9_43`),
`amdaemon.exe` then aborts in `am::platform::Manager::initialize` (`ErrCode 0`), and the network
side does apply (`alls: network 192.168.1.189 (router 192.168.1.1)`, `WAL_ALLS_DIPSW=0A`).
