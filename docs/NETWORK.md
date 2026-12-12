# ARCNET over IP: one ICON network across several computers

A real ICON network is one cable: the fileserver and every workstation share an ICONET segment. With ARCNET over IP, the machines can run in different `icon-cli` processes, on one computer or several, and still share one segment. Each machine runs where it is; only the network's packets go over TCP.

- One process is the **hub**. It usually runs the fileserver.
- Every other process is a **remote**. It usually runs one workstation, and joins the hub.

A remote workstation netboots from the hub's fileserver, logs in and reads and writes its files as if it were on the same cable.

## In the app

**Share a network.** Open the fileserver's **Properties > Sharing** and turn on **Share this network**. Choose who can join: **only this computer**, or **computers on the local network**, where it is announced so others find it by name. The port is 7400 unless you change it. A **password**, if you set one, is asked of every computer that joins. The Status line says who has joined, and with which node numbers. The fileserver and this computer's own workstations run here as before.

**Join one.** **New Network…** (the + under the sidebar), then **Join a shared network**. Shared networks on the local network are listed by name, with their host, kind (ICON or ICON2) and whether they want a password. For one elsewhere, choose **Type an address…** and give the computer's name or IP address, and `:port` if it isn't 7400. Choose how many workstations to run here, and Create.

A joined network has no fileserver of its own: in its place the sidebar shows **Shared fileserver** with the other network's name, and its **Properties > Shared Network** has the address, the password, a **Connect Again** button and the link's status. Its workstations power on once the other computer has let them in, and get node numbers from it, so two computers' workstations never share one. If the link drops, the app tries again every few seconds. The joined network is saved like any other, and connects when you open it.

On a Mac, the first share or search asks to find devices on the local network (macOS's Local Network permission). Windows asks about its firewall the first time a network is shared.

## From the command line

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

The app (2026-12-12, Mac): a test copy joined a command-line hub (release 4.10.05, ICON-LOOK, Rel 2.11 ROM) by typed address, and its ICON workstation netbooted to ICON-LOOK's login as node 16. In the controller's tests, one app shares with a password and another joins with it and gets nodes 17 and 18 (the hub's own workstation is 16), a third with the wrong password is refused, and one app finds another's shared network by name over mDNS.

From the command line:

On one Mac, with release 4.10.01 on a 64 MB LEXICON disk and the original 5053 ROM: the hub's fileserver reached `Login:` after 26 s, and a remote workstation netbooted to `Login:` after another 40 s. It logged in and listed the fileserver's root. Two remotes at once (nodes 16 and 17) both logged in, and a file one wrote, the other found. With release 4.10.05, ICON-LOOK and the Rel 2.11 ROM, a remote netbooted to ICON-LOOK's login.

## How it works

`icon_core::iplink` holds the protocol, and `Lan` (`crates/icon-core/src/lan.rs`) uses it:

- **The hub decides every delivery**, as it does for its own machines. Each remote reports its stations' receivers whenever they change (present, listening, listening for broadcasts). The hub keeps a copy, delivers to a remote receiver only while the copy says it is listening, and marks it full after one packet, as the chip does.
- **A remote station's transmit goes to the hub**, and its chip stays busy until the hub answers: delivered (TMA), or no such node. A busy receiver is retried at the hub, as on a real segment the sender waits for a free buffer.
- **Broadcasts** (DID 0) go to every station listening for them, local or remote.
- **Reconfiguration:** a station coming out of reset makes every station on the segment reconfigure, wherever it is.

Frames on the wire are a 16-bit length, a type byte and a payload: Hello, Ready (node, flags), Tx (512-byte page), TxDone (acked), Rx (512-byte page), Recon, and the handshake: Join (stations wanted, ICON2, the computer's name), Challenge and Proof (the password), Welcome (the network's name and the node numbers to use) or Refuse. Until Welcome, a link carries no packets. The table is at the top of `iplink.rs`. The app runs the handshake in `crates/icon-gui-core/src/controller/app_link.rs`, with mDNS through the `mdns-sd` crate (service `_icon-net._tcp`). `icon-cli`'s side is a non-blocking TCP socket (`crates/icon-cli/src/tcpwire.rs`). The core has no sockets of its own, so a WebSocket can carry the same frames later.

## Limits

- **The web page** can't share or join yet: browsers have no raw TCP or mDNS, so it needs a WebSocket on the hub.
- **Security is light.** A password keeps out computers that don't know it (a challenge and SHA-256 answer; the password never crosses the network), but the packets themselves aren't encrypted, and the password is saved unencrypted in the network's file. `icon-cli` hubs take no password: bind them to `127.0.0.1` or a private network. Use a VPN or an SSH tunnel to share beyond the local network, and don't expose a hub to the internet: the disks hold Unisys system software.
- **Node numbers:** the app's hub gives them out; an `icon-cli` hub doesn't, so set each `icon-cli` remote's yourself (above).
- **Latency is the network's.** On one computer or a LAN it doesn't matter. The ICON's boot and file protocols retry, but over slow links they haven't been tested.
- **ICON2 stations** use the same network code, but haven't been tried across a link.
- **A dropped link** completes that remote's pending transmits as undelivered. The machines on it carry on alone; restart the remote to join again.
