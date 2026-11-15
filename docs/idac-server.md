# `wal-idacd`: the Initial D THE ARCADE game server on its own machine

By default the cabinet's payload answers the game itself: `amdaemon`'s ALL.Net and the game's
title server (`crates/payload-alls/src/idac.rs`) run inside the game's process, and the players'
cards are written to `Y:\idac\<aime id>.json` in the run directory. `wal-idacd` runs the same
answers as a standalone program, so one machine holds every cabinet's cards and any cabinet that
points at it shares them.

Nothing is reimplemented: the crate includes `crates/payload-alls/src/idac.rs` and its `idac/`
modules, the same code the payload's server calls. Only the listener, the players' directory and
the clock are its own.

## Build and run

```sh
cargo build --release -p wal-idacd
./target/release/wal-idacd --bind 0.0.0.0:31080 --players /var/lib/wal-idac --api douggle.us:31080
```

| flag | meaning |
|---|---|
| `--bind` | where to listen (default `0.0.0.0:31080`) |
| `--players` | the players' directory, one `<aime id>.json` per card (default `./players`) |
| `--api` | `host:port` the game posts its cards and results to — this server |
| `--router` | the cabinets' ALL.Net router as their profiles report it (`192.168.158.254` unless `WAL_ALLS_SUBNET` / `WAL_ALLS_ROUTER` say otherwise) |

`systemd`, two shapes:

* `tools/wal-idacd.service` — system-wide, a `wal-idac` user, cards in `/var/lib/wal-idac`.
* `tools/wal-idacd.user.service` — a user service, for an account without root: the binary in
  `~/bin/wal-idacd`, the cards in `~/wal-idac`, `systemctl --user enable --now wal-idacd` plus
  `loginctl enable-linger` so it survives logging out.

Deployed that second way on douggle.us (`douggle@douggle.us`): the binary is `~/bin/wal-idacd`, the
unit `~/.config/systemd/user/wal-idacd.service` (`--bind 0.0.0.0:31080 --players ~/wal-idac --api
douggle.us:31080`), the cards `~/wal-idac/<aime id>.json`, `Linger=yes`. Verified from outside the
LAN:

```console
$ curl -sS -X POST -H 'application: device_version="1.00.00"' -d '{}' \
    http://douggle.us:31080/310/initiald/Alive/Get
{"status_code":"0","server_status":1,"force_reboot_time":1794641405}
```

Open the port for the cabinets only: `31080/tcp` from their addresses (or reach it over a VPN).
The server has no authentication — anyone who can reach it can post as any Aime id.

## The two settings that make it remote

The game learns its URLs from the payload's ALL.Net `PowerOn` answer and then from
`Boot/GetConfigData`, which says `api = http://<host>/<version>/`. Both have to point at the
server, or only half the traffic moves:

| where | cabinet | server |
|---|---|---|
| `WAL_ALLS_TITLE_HOST` (the boot: `Alive/Get`, `Boot/GetConfigData`) | `http://douggle.us:31080/310/` | `--api` |
| the API base (`Boot/Bookkeep`, `Login/*`, `User/*`, results) | — | `--api douggle.us:31080` |

A cabinet sets the first in its `userprofiles/alls/initial-d-the-arcade-season-5.yaml`:

```yaml
env:
  WAL_ALLS_TITLE_HOST: http://douggle.us:31080/310/
```

Without `--api` the game is told to use the cabinet's router (`http://192.168.158.254/<version>/`),
which the cabinet's own payload answers: the boot goes to the server and the cards stay local.

Plain HTTP only: the base is composed as `http://<api>/<version>/`, so no TLS and no scheme in
`--api`. A reverse proxy in front must keep it on a plain-HTTP port the cabinets reach directly.

## Check it

```sh
curl -sS -X POST -H 'application: device_version="1.00.00"' -d '{}' \
  http://douggle.us:31080/310/initiald/Alive/Get
# {"status_code":"0","server_status":1,...}
```

Every request is logged (`idac: /100/initiald/User/CreateAccount {...} -> {...}`), and a player's
first registration writes `<players>/<aime id>.json` (the profile, cars, records), which is what a
second cabinet then reads.

## One card, one cabinet

The players' documents live on the server, and an Aime id is one document: two cabinets logged
into the same card write over each other's saves (the last one wins). A real cabinet locks the
card while it plays it, and this server tracks that too:

* the cabinet's request address is the lock's owner, and the lock lasts `WAL_IDACD_LOCK_TTL`
  seconds (default 300) after that cabinet's last request, so a killed cabinet does not hold it;
* `Login/Unlock` and `Login/Relock` let the card go at once.

By default a second cabinet is **allowed** through and the log says who else is playing:

```
idac: card 1000000001: also in play at the cabinet 192.168.1.189 (last writer wins; WAL_IDACD_LOCK=1 refuses it)
```

With `WAL_IDACD_LOCK=1` in the unit's `Environment=`, the second cabinet is refused instead
(`lock_result` 0, no session), which is what a real store does:

```
idac: card 1000000001: in play at the cabinet 192.168.1.189, refused (WAL_IDACD_LOCK)
```

Both paths are exercised by two `Login/CheckLock` calls from different source addresses; the
game's own wording for `lock_result` 0 has not been seen on a cabinet yet, so turn the refusal on
and check the card reader's message before using it in front of players.
