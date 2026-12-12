# ARCNET over IP: one ICON network across several computers

A real ICON network is one cable: the fileserver and every workstation share an ICONET segment. With ARCNET over IP, the machines can run in different `icon-cli` processes, on one computer or several, and still share one segment. Each machine runs where it is; only the network's packets go over TCP.

- One process is the **hub**. It usually runs the fileserver.
- Every other process is a **remote**. It usually runs one workstation, and joins the hub.

A remote workstation netboots from the hub's fileserver, logs in and reads and writes its files as if it were on the same cable.

## Try it

Two processes on one computer, with the hard disk from [the rebuild guide](REBUILD.md):

```
icon-cli serve --socket /tmp/hub.sock --hd lexicon.img --workstations 0 --hub 0.0.0.0:7400
icon-cli serve --socket /tmp/ws.sock --workstations 1 --join 127.0.0.1:7400
```

Then, with [`icon-ci`](HEADLESS.md):

```
icon-ci --socket /tmp/hub.sock power 0      # the fileserver
icon-ci --socket /tmp/ws.sock power 1       # netboots from the hub
icon-ci --socket /tmp/ws.sock login 1
icon-ci --socket /tmp/ws.sock run --slot 1 'files [1]1:/'
```

On another computer, give `--join` the hub's address. Each remote is a separate `icon-cli serve`, with its own control socket.

**Node numbers must differ.** A workstation in slot *n* is node 15 + *n*, so two remotes with one workstation each would both be node 16. Give each other remote its own node before powering it on:

```
icon-ci --socket /tmp/ws2.sock nvram 1 set node=17
```

**Time runs with the clock.** With `--hub` or `--join`, the machines run at their real speed, between commands and during them. `idle 60` takes a minute, and a boot takes as long as on a real ICON. Without these options, headless mode stays as before: time only moves while a command runs, so scripts give the same result every time.

## Checked

On one Mac, with release 4.10.01 on a 64 MB LEXICON disk and the original 5053 ROM: the hub's fileserver reached `Login:` after 26 s, and a remote workstation netbooted to `Login:` after another 40 s. It logged in and listed the fileserver's root. Two remotes at once (nodes 16 and 17) both logged in, and a file one wrote, the other found. With release 4.10.05, ICON-LOOK and the Rel 2.11 ROM, a remote netbooted to ICON-LOOK's login.

## How it works

`icon_core::iplink` holds the protocol, and `Lan` (`crates/icon-core/src/lan.rs`) uses it:

- **The hub decides every delivery**, as it does for its own machines. Each remote reports its stations' receivers whenever they change (present, listening, listening for broadcasts). The hub keeps a copy, delivers to a remote receiver only while the copy says it is listening, and marks it full after one packet, as the chip does.
- **A remote station's transmit goes to the hub**, and its chip stays busy until the hub answers: delivered (TMA), or no such node. A busy receiver is retried at the hub, as on a real segment the sender waits for a free buffer.
- **Broadcasts** (DID 0) go to every station listening for them, local or remote.
- **Reconfiguration:** a station coming out of reset makes every station on the segment reconfigure, wherever it is.

Frames on the wire are a 16-bit length, a type byte and a payload: Hello, Ready (node, flags), Tx (512-byte page), TxDone (acked), Rx (512-byte page) and Recon. The table is at the top of `iplink.rs`. `icon-cli`'s side is a non-blocking TCP socket (`crates/icon-cli/src/tcpwire.rs`). The core has no sockets of its own, so a WebSocket can carry the same frames later.

## Limits

- **Headless only, for now.** The desktop apps and the web page don't join or host a hub yet.
- **No security.** Anyone who can reach the hub's port can put a station on the network. Bind it to `127.0.0.1` or a private network, or tunnel it through SSH. The disks hold Unisys system software, so don't expose a hub to the internet.
- **Latency is the network's.** On one computer or a LAN it doesn't matter. The ICON's boot and file protocols retry, but over slow links they haven't been tested.
- **ICON2 stations** use the same network code, but haven't been tried across a link.
- **A dropped link** completes that remote's pending transmits as undelivered. The machines on it carry on alone; restart the remote to join again.
