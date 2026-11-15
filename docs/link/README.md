# Two linked Initial D cabinets

Configurations for a pair of cabinets, one file per machine: cabinet 1 is 192.168.1.127, cabinet
2 is 192.168.1.189. Each file is copied to the machine's `userprofiles/<system>/<game>.yaml`,
which the launcher merges at every launch, or passed to a launch with `--profile <file>`.

| Game | Cabinet 1 (192.168.1.127) | Cabinet 2 (192.168.1.189) |
|---|---|---|
| Initial D Arcade Stage 8 Infinity (`ringedge`) | `initial-d-arcade-stage-8-cab1.yaml` | `initial-d-arcade-stage-8-cab2.yaml` |
| Initial D THE ARCADE Season 5 (`alls`) | `initial-d-the-arcade-season-5-cab1.yaml` | `initial-d-the-arcade-season-5-cab2.yaml` |

## Initial D Arcade Stage 8 Infinity

The game's own in-shop versus, its offline pair mode: the two cabinets race each other when each
has the other's address. The layer sets three things and the launcher writes them into the run
directory's `initialD.ini` at every launch:

| `initialD.ini` | Cabinet 1 | Cabinet 2 |
|---|---|---|
| `[ Network ] PAIR_CABINET_ADDR` | 192.168.1.189 | 192.168.1.127 |
| `[ Assignments ] USE_SERVER_BOX` | 0 | 0 |
| `[ Assignments ] SEAT_NUMBER` | A1 | A2 |

The layer also turns the cabinet's network on (`WAL_RINGEDGE_OFFLINE: "0"`): the profile skips the
game's network check, ALL.Net and the in-shop network by default, and a cabinet cannot link with
them skipped. On a launch the launcher prints

    ringedge: cabinet link 192.168.1.189 (Network/PAIR_CABINET_ADDR=..., Assignments/USE_SERVER_BOX=0, Assignments/SEAT_NUMBER=A1): .../initial-d-arcade-stage-8/initialD.ini

and the payload log (`wal-ringedge.log` in the same run directory) shows the game's network init
answering with this machine's adapter (`query_ip_address ... ip_address=192.168.1.127`).

Install on each machine:

    cp docs/link/initial-d-arcade-stage-8-cab1.yaml userprofiles/ringedge/initial-d-arcade-stage-8.yaml   # cabinet 1

Both cabinets need the same dump (region and version), the same LAN, and a launch at nearly the
same time: the game's network negotiation is timing-sensitive. Start both, and let the boot's
network error (the other cabinet not there yet) pass with the view change button.

A cabinet of another loader (TeknoParrot on Windows, for instance) links the same way: the pair
is the game's own mode, and its per-game network settings are the same two addresses and seats.

### Reading the link's log

With a linked cabinet set, the payload logs the game's network in the same run directory's
`wal-ringedge.log` (`WAL_RINGEDGE_NETLOG=1` forces it, `=0` turns it off):

    netlog: the cabinet link's datagrams (peer 192.168.1.189)
    netlog: hooked bind, connect, recv, recvfrom, send, sendto, socket
    netlog: bind port 40100 -> 0
    netlog: sendto 192.168.1.189:40100 48 bytes (48 sent) 00 01 02 00 "...."
    netlog: first peer 192.168.1.189:40100 (out)
    netlog: recvfrom 192.168.1.189:40100 48 bytes 00 02 03 00 "...."
    netlog: first peer 192.168.1.189:40100 (in)

What the two logs read together mean:

| Log | Meaning |
|---|---|
| `sendto <the other cabinet>` on both, `recvfrom <the other cabinet>` on both | the cabinets found each other |
| `sendto` on one only, nothing `recvfrom` | announced, nobody answered: the other cabinet's address or its network, firewall or seat |
| `connect ... failed` / `sendto ... failed` | the game tried and the network refused it: addresses, subnet or firewall |
| no `netlog:` lines past the first three | the game never opened the link's socket before the log was read (it starts its LAN search late: get into versus, or let the attract run) |

A line's timestamp is the payload's clock; the first bytes of each datagram come with it, so an
answer that belongs to another request is recognisable.

## Initial D THE ARCADE Season 5

The cabinet's seat and its part in the store network are its system DIP switches; amdaemon picks
its network settings from them (the dump's `config_seat_1..4` / `config_seat_single` and
`config_laninstall_server` / `config_laninstall_client` files):

| DIP | Value | Meaning |
|---|---|---|
| 1 | 1 | this cabinet is the store network's LAN server (the main cabinet) |
| 2 | 2 | the SWDC cabinet's Aime reader (837-15396) |
| 3 | 4 | single seat (one cabinet alone, at .5) |
| 4-6 | mask 28 | the seat of a store network: 0 seat 1, 8 seat 2, 16 seat 3, 24 seat 4 |

So cabinet 1 is `WAL_ALLS_DIPSW: "03"` (LAN server, Aime reader, seat 1) and cabinet 2 is `"0A"`
(Aime reader, seat 2). The layers also give the game and amdaemon this machine's real address
(`WAL_ALLS_SUBNET`, `WAL_ALLS_HOST`, `WAL_ALLS_ROUTER`), which the payload answers as the
cabinet's adapter: the packets the two cabinets exchange then come from and go to where they
believe they are.

The Season 5 dump needs its `<game id>.windowsloader` file at its root, as every dump does:

    echo 'App/DAC/WindowsNoEditor/GameProject.exe' > 'initial-d-the-arcade-season-5.windowsloader'

**Status:** these are the settings of a two-cabinet store network as the cabinet's own
configuration files describe it, and the launch applies them (check `show`); a two-cabinet race
has not been run yet — what the loader has been verified with is one cabinet, one seat, its
single-player modes. The store network's versus mode is the thing to test first: if cabinet 2 is
not seen from cabinet 1, its seat and LAN server switches are the settings to check (the test
menu's network display, and `WAL_ALLS_DIPSW` on both).

## See also

`docs/IMPLEMENTATION.md` (Initial D THE ARCADE Season 3 and Season 5 sections, the game and its
server) and the profiles themselves (`systemprofiles/ringedge/initial-d-arcade-stage-8.yaml`,
`systemprofiles/alls/initial-d-the-arcade-season-5.yaml`), whose Network options are the same
values as these layers.
