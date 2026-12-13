# ARCNET over IP: one ICON network across several computers

A real ICON network is one cable: the fileserver and every workstation share an ICONET segment. With ARCNET over IP, the machines can run in different `icon-cli` processes, on one computer or several, and still share one segment. Each machine runs where it is; only the network's packets go over TCP.

- One process is the **hub**. It usually runs the fileserver.
- Every other process is a **remote**. It usually runs one workstation, and joins the hub.

A remote workstation netboots from the hub's fileserver, logs in and reads and writes its files as if it were on the same cable.

## In the app

**Share a network.** Open the fileserver's **Properties > Sharing** and turn on **Share this network**. Choose who can join: **only this computer**, or **computers on the local network**, where it is announced so others find it by name. The port is 7400 unless you change it. A **password** is optional; if you set one, it is asked of every computer that joins. Links are always encrypted. The Status line says who has joined, and with which node numbers. The fileserver and this computer's own workstations run here as before.

**Join one.** **New Network…** (the + under the sidebar), then **Join a shared network**. Shared networks on the local network are listed by name, with their host, kind (ICON or ICON2) and whether they want a password. For one elsewhere, choose **Type an address…** and give the computer's name or IP address, and `:port` if it isn't 7400. Choose how many workstations to run here, and Create.

A joined network has no fileserver of its own: in its place the sidebar shows **Shared fileserver** with the other network's name, and its **Properties > Shared Network** has the address, the password, a **Connect Again** button and the link's status. Its workstations power on once the other computer has let them in, and get node numbers from it, so two computers' workstations never share one. If the link drops, the app tries again every few seconds. The joined network is saved like any other, and connects when you open it.

On a Mac, the first share or search asks to find devices on the local network (macOS's Local Network permission). Windows asks about its firewall the first time a network is shared.

**Windows Firewall.** Sharing with **only this computer** listens on 127.0.0.1, which the firewall leaves alone. Sharing with **computers on the local network**, and looking for shared networks, listens on every interface (TCP 7400 and UDP 5353, mDNS), and the first time Windows Defender Firewall asks whether to allow the ICON Emulator. Allow it on private networks. If the dialog is closed or ignored, Windows adds a rule that **blocks** the app, and other computers can't join or find it until that rule is removed or changed (Windows Security > Firewall & network protection > Allow an app through firewall, or `Remove-NetFirewallRule -DisplayName "ICON Emulator"` in an administrator PowerShell, then share again to be asked again). The installer adds the rules itself when you **install for all users**: an option under "Sharing ICON networks" lets this program in on TCP 7400 and UDP 5353 on private and domain networks, never public ones, and uninstalling removes them. A per-user install (the default) can't add firewall rules, so Windows asks instead. If Windows calls your network **Public** (Settings > Network & internet > your connection > Network profile type), the installer's rules don't apply on it: make it Private if it is your home or school network. A port other than 7400 needs Windows' own question, or a rule of your own. Joining needs no inbound rule: the link is a connection out from the joining computer.

**mDNS on Windows.** Windows 10 and 11 run their own mDNS responder (in the DNS Client service), and Bonjour, browsers and other programs often listen on UDP 5353 too. They share the port: the app finds and announces shared networks beside them. If Windows' responder already uses the computer's name on the local network, the app's announcement may show the host as *NAME-2*; it is only a label, as joining uses the address.

## From the command line

Two processes on one computer, with the hard disk from [the rebuild guide](REBUILD.md):

```
icon-cli serve --socket /tmp/hub.sock --hd lexicon.img --workstations 0 --hub 0.0.0.0:7400 [--identity hub.key]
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

Encrypted links (2026-12-12): over `icon-cli`, a remote ICON netbooted 4.10.01 in the same 40 s and logged in; a remote **ICON2** netbooted release 5.00 from a hub's LEXICON (courseware disk, 1 MB) to the ICONIX login, logged in and listed `/boot`. The controller's tests cover a network shared with no password, the hub's identity remembered and a changed one refused until trusted, ICON2 workstations getting their node numbers, and the core's tests that nothing readable crosses the wire.

From the command line:

On one Mac, with release 4.10.01 on a 64 MB LEXICON disk and the original 5053 ROM: the hub's fileserver reached `Login:` after 26 s, and a remote workstation netbooted to `Login:` after another 40 s. It logged in and listed the fileserver's root. Two remotes at once (nodes 16 and 17) both logged in, and a file one wrote, the other found. With release 4.10.05, ICON-LOOK and the Rel 2.11 ROM, a remote netbooted to ICON-LOOK's login.

Windows (2026-12-12, Windows 11 Pro, x64 build; x86 and arm64 build too): the tests above pass, the mDNS one too, beside Windows' own mDNS responder, Bonjour and others on UDP 5353. In the Win32 app, with a blank ROM and no disk (so no machine booted): a network joined an `icon-cli` hub by typed address and showed the hub's identity as `icon-cli` printed it; with the hub restarted under a new identity, it refused it with both fingerprints and offered Trust the New Identity, which connected. A Win32 app shared on the local network (0.0.0.0) with a password; a second copy found it by name, joined with the password and got nodes 17 and 18 (the hub's own workstation is 16), and both showed the same identity; an `icon-cli` remote was refused for the password. `icon-cli serve --hub` and `--join` link and answer `icon-ci` on their control sockets (AF_UNIX on Windows). With release 4.10.01 on a 64 MB LEXICON disk and the original 5053 ROM: over `icon-cli` on Windows, the hub's fileserver reached `Login:` after 26 s, and a remote workstation netbooted to `Login:` after another 55 s, logged in and listed the fileserver's root; a network in the Win32 app joined that hub and its ICON netbooted to 4.10.01's login as node 16. Across computers (same day, local network): the Mac app joined a Win32 app's network (`Windows Lab`, with a password) and its ICON netbooted from the Windows fileserver, first with 4.10.01, then with release 5.00 on the hub's disk. Not yet checked on Windows: Linux joining, and Windows joining a Mac or Linux hub.

## How it works

`icon_core::iplink` holds the protocol, and `Lan` (`crates/icon-core/src/lan.rs`) uses it:

- **The hub decides every delivery**, as it does for its own machines. Each remote reports its stations' receivers whenever they change (present, listening, listening for broadcasts). The hub keeps a copy, delivers to a remote receiver only while the copy says it is listening, and marks it full after one packet, as the chip does.
- **A remote station's transmit goes to the hub**, and its chip stays busy until the hub answers: delivered (TMA), or no such node. A busy receiver is retried at the hub, as on a real segment the sender waits for a free buffer.
- **Time runs with the clock while a link is open.** Each frame's emulation is spread over three quarters of the frame's real time, and the links are read every 200 µs in between, so a packet waits about a millisecond for the other computer rather than for its next frame. Run in one burst a frame, a remote's netboot of 4.10.01 took 41 s, against 32 s on one computer; spread out, it takes 33 s.
- **Two workstations on one node** would each get the other's packets. A joined network asks its hub for node numbers again whenever a workstation is added or removed (a hub from before 2026-12-12 doesn't answer that: **Connect Again** gets every workstation a new one), gives an added workstation a node none of the others here has meanwhile, and won't power on one whose node another has.
- **Broadcasts** (DID 0) go to every station listening for them, local or remote.
- **Reconfiguration:** a station coming out of reset makes every station on the segment reconfigure, wherever it is.

**Every link is encrypted**, as MiSTerKVMS encrypts its viewers: a Noise `NX_25519_ChaChaPoly_BLAKE2s` handshake (the `snow` crate), one round trip, then every message inside Noise transport messages, with fresh keys for each link (forward secrecy). The joining side opens with `ICNX` and a version byte; then each frame is a 16-bit length and a Noise message (`crates/icon-core/src/iplink_secure.rs`, behind the core's `secure` feature, so the web page doesn't carry it). The hub proves a long-term **identity**, an X25519 key pair: the app keeps one per computer (`network-identity.key` in its data folder), and `icon-cli serve --hub` makes a new one each run unless given `--identity FILE`. A joined network remembers its hub's identity from the first link and refuses a hub that can't prove it ("its identity changed"), so another computer at the same address can't pass itself off as the hub; **Trust the New Identity** in its Properties accepts a new one. Both sides show the identity as eight groups of four hex digits, for people to compare. An unencrypted (older) client is refused.

The **password** is optional. With one, the hub sends a challenge inside the encrypted link and the joining side answers with SHA-256 of it and the password, so the password itself never crosses the network.

Inside the encryption, frames are a 16-bit length, a type byte and a payload: Hello, Ready (node, flags), Tx (512-byte page), TxDone (acked), Rx (512-byte page), Recon, and the handshake: Join (stations wanted, ICON2, the computer's name), Challenge and Proof (the password), Welcome (the network's name and the node numbers to use) or Refuse. Until Welcome, a link carries no packets. The table is at the top of `iplink.rs`. The app runs the handshake in `crates/icon-gui-core/src/controller/app_link.rs`, with mDNS through the `mdns-sd` crate (service `_icon-net._tcp`). `icon-cli`'s side is a non-blocking TCP socket (`crates/icon-cli/src/tcpwire.rs`). The core has no sockets of its own, so a WebSocket can carry the same frames later.

## Limits

- **The web page** can't share or join yet: browsers have no raw TCP or mDNS, so it needs a WebSocket on the hub.
- **The password** is saved unencrypted in the network's file. It is optional: without one, anyone who can reach the port may join.
- **Node numbers:** the app's hub gives them out; an `icon-cli` hub doesn't, so set each `icon-cli` remote's yourself (above).
- **Latency is the network's.** On one computer or a LAN it doesn't matter. The ICON's boot and file protocols retry, but over slow links they haven't been tested.
- **Don't expose a hub to the internet**, encrypted or not: the disks hold Unisys system software. Share on the local network, or over a VPN or SSH tunnel.
- **A dropped link** completes that remote's pending transmits as undelivered. The machines on it carry on alone; restart the remote to join again.
