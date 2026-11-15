# Linking two Initial D Arcade Stage 8 Infinity cabinets

Two cabinets race each other through the game's own in-shop versus, its *offline pair* mode: each
cabinet is told the other cabinet's address and its own seat, and the game finds its pair from
there. Nothing is patched — this launcher only writes the pair into the run directory's
`initialD.ini` at every launch:

```ini
[ Network ]
PAIR_CABINET_ADDR     = 192.168.1.189   ; the other cabinet
[ Assignments ]
USE_SERVER_BOX = 0                      ; offline pair (not the store's server box)
SEAT_NUMBER = A1                        ; this cabinet: A1 left, A2 right
```

Ready-made files for the cabinets at 192.168.1.127 and 192.168.1.189 are
`docs/link/initial-d-arcade-stage-8-cab1.yaml` / `-cab2.yaml`: copy the machine's file to
`userprofiles/ringedge/initial-d-arcade-stage-8.yaml`, or pass it with `--profile <file>`.

## What each cabinet needs

| | Cabinet 1 (192.168.1.127) | Cabinet 2 (192.168.1.189) |
|---|---|---|
| its own network | on — the profile skips it by default (`WAL_RINGEDGE_OFFLINE: "0"`) | the same |
| the other cabinet | `WAL_RINGEDGE_PAIR: 192.168.1.189` | `WAL_RINGEDGE_PAIR: 192.168.1.127` |
| seat | `WAL_RINGEDGE_SEAT: A1` | `WAL_RINGEDGE_SEAT: A2` |

- Same dump, same region and version, same LAN, static addresses (no DHCP, no VPN or Hamachi
  between the two).
- Allow the game through the firewall on both machines, UDP both ways.
- Start both cabinets at nearly the same time: the game's network negotiation is
  timing-sensitive, and one that starts much later finds nobody and stays single.
- Let the boot's network error (the other cabinet not there yet) pass with the view change
  button.

A launch prints the written settings:

```
ringedge: cabinet link 192.168.1.189 (Network/PAIR_CABINET_ADDR=192.168.1.189, Assignments/USE_SERVER_BOX=0, Assignments/SEAT_NUMBER=A1): .../initial-d-arcade-stage-8/initialD.ini
```

## Mixed setup: TeknoParrot (or TeknoRaven) on Windows + this launcher on Linux

The pair is the game's own mode, so a cabinet of another loader links the same way — its
per-game network settings are the same two addresses and the same seats:

| | Windows cabinet (TeknoParrot) | Linux cabinet (this launcher) |
|---|---|---|
| peer | *Network - Cab1IP* = 192.168.1.127, *Cab2IP* = 192.168.1.189 | `WAL_RINGEDGE_PAIR` = 192.168.1.189 |
| its own address | *Network - IP* = 192.168.1.127, *Mask* 255.255.255.0, *Gateway*/*DNS* the router's, *BroadcastIP* 192.168.1.255 | automatic (the real adapter) |
| seat | test menu, `SEAT_NUMBER` = A1 | `WAL_RINGEDGE_SEAT` = A2 |
| mode | test menu: `Operation mode` = Special (in-shop vs), serverbox off, Join D.Net off | written by the launcher (`USE_SERVER_BOX = 0`) |
| network at boot | — | `WAL_RINGEDGE_OFFLINE: "0"` |

Notes for that pairing:

- Set TeknoParrot's *Network - IP* to the Windows machine's **real** NIC address: its plugin
  reports those settings as the cabinet's adapter, and an address the Linux cabinet cannot reach
  is a pair that never answers.
- TeknoParrot's ID8 is documented as LAN-supported. TeknoRaven lists ID8 Infinity as
  *experimental* and does not document an equivalent network tab — if it doesn't expose
  Cab1IP/Cab2IP, use TeknoParrot for the Windows cabinet.
- Both cabinets must be the same region/version of the dump, and start together as above.

## When they don't find each other

With a linked cabinet set, the payload logs the game's network beside the game's log, in the run
directory's `wal-ringedge.log`:

```
netlog: the cabinet link's datagrams (peer 192.168.1.189)
netlog: hooked bind, connect, recv, recvfrom, send, sendto, socket
netlog: sendto 192.168.1.189:40100 48 bytes (48 sent) 00 01 02 00 "...."
netlog: first peer 192.168.1.189:40100 (out)
netlog: recvfrom 192.168.1.189:40100 48 bytes 00 02 03 00 "...."
```

| The two logs | Meaning |
|---|---|
| each cabinet `sendto` the other, and `recvfrom` it | they found each other |
| one cabinet sends, the other receives nothing | announced, unanswered: the other's address, firewall or seat |
| `sendto … failed` / `connect … failed` | the network refused it: addresses, subnet mask or firewall |
| only the three header lines | the game has not opened the link's socket yet (it starts its LAN search late: get into versus, or let the attract run) |

`WAL_RINGEDGE_NETLOG=1` forces the log, `=0` turns it off (default: on with a linked cabinet, off
for a cabinet alone). Reading the two logs side by side is the quickest way to tell "the pair is
misconfigured" from "the two machines cannot see each other at all".

## See also

- `docs/link/README.md`: the cabinet configurations in depth, and the same for Initial D THE
  ARCADE Season 5 (a store network's seats and LAN server, by DIP switch).
- `docs/IMPLEMENTATION.md`: the RingEdge payload and the game's own notes.
