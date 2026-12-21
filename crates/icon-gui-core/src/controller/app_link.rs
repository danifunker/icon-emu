//! ARCNET over IP on [`AppController`]: publishing the open network for
//! other computers to join, joining another computer's network, and finding
//! shared networks on the local network (mDNS). The packets themselves are
//! `icon_core::lan`'s business; this is the sockets, the handshake (node
//! numbers, the password) and what the user sees. See docs/NETWORK.md.

use std::collections::HashMap;
use std::io::{ErrorKind, Read, Write};
use std::net::{TcpListener, TcpStream, ToSocketAddrs};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use icon_core::config::{Hub, Share, DEFAULT_PORT};
use icon_core::iplink::{proof, Msg, Peer, Wire};
use icon_core::iplink_secure::{fingerprint, hex, unhex, Identity, LinkInfo, SecureWire};
use std::sync::{Arc, Mutex};

use super::AppController;

/// The mDNS service type shared networks are announced as.
pub const SERVICE: &str = "_icon-net._tcp.local.";
/// Seconds between tries to reach a hub that isn't answering.
const RETRY: Duration = Duration::from_secs(5);
/// Node numbers handed to computers that join (the fileserver is 1).
const FIRST_NODE: u8 = 16;
const LAST_NODE: u8 = 250;

/// A non-blocking TCP socket as an `iplink::Wire`.
pub(super) struct TcpWire {
    s: TcpStream,
    out: Vec<u8>,
    open: bool,
}

impl TcpWire {
    pub(super) fn new(s: TcpStream) -> std::io::Result<TcpWire> {
        s.set_nodelay(true)?;
        s.set_nonblocking(true)?;
        Ok(TcpWire { s, out: Vec::new(), open: true })
    }

    fn flush(&mut self) {
        while self.open && !self.out.is_empty() {
            match self.s.write(&self.out) {
                Ok(0) => self.open = false,
                Ok(n) => {
                    self.out.drain(..n);
                }
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(_) => self.open = false,
            }
        }
    }
}

impl Wire for TcpWire {
    fn write(&mut self, bytes: &[u8]) {
        self.out.extend_from_slice(bytes);
        self.flush();
    }

    fn read(&mut self, into: &mut Vec<u8>) -> bool {
        self.flush();
        let mut buf = [0u8; 4096];
        while self.open {
            match self.s.read(&mut buf) {
                Ok(0) => self.open = false,
                Ok(n) => into.extend_from_slice(&buf[..n]),
                Err(e) if e.kind() == ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(_) => self.open = false,
            }
        }
        self.open
    }
}

/// A shared network found on the local network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// What its owner called it.
    pub name: String,
    /// Its mDNS full name, to find it again.
    pub fullname: String,
    /// `ip:port`.
    pub address: String,
    /// The computer it runs on.
    pub host: String,
    pub icon2: bool,
    pub password: bool,
}

impl Found {
    pub fn label(&self) -> String {
        let host = self.host.trim_end_matches('.').trim_end_matches(".local");
        format!("{} on {host} ({}{})", self.name, if self.icon2 { "ICON2, release 5.00" } else { "ICON" }, if self.password { ", password" } else { "" })
    }
}

/// What the hub knows about one computer that connected.
struct Joiner {
    nonce: Option<[u8; 16]>,
    proved: bool,
    /// Its Join: stations wanted, ICON2, its name.
    join: Option<(u8, bool, String)>,
    nodes: Vec<u8>,
}

/// The open network's links, as the user sees them.
#[derive(Default)]
pub(super) struct LinkState {
    // Publishing.
    listener: Option<TcpListener>,
    /// What the listener was started with, to restart it on a change.
    serving: Option<Share>,
    joiners: HashMap<String, Joiner>,
    // Joining.
    connecting: Option<mpsc::Receiver<Result<TcpStream, String>>>,
    retry_at: Option<Instant>,
    refused: Option<String>,
    /// Sharing: the last computer refused, and why, for the Sharing status.
    last_refused: Option<String>,
    /// The hub's answer: its network's name.
    welcomed: Option<String>,
    // mDNS.
    mdns: Option<mdns_sd::ServiceDaemon>,
    announced: Option<String>,
    browsing: Option<mdns_sd::Receiver<mdns_sd::ServiceEvent>>,
    pub(super) found: Vec<Found>,
    /// One line for the user.
    pub(super) status: String,
    /// This computer's identity as a hub (`network-identity.key` in the data folder).
    identity: Option<Identity>,
    /// What the hub's link learnt (its identity, or that it changed).
    up_info: Option<Arc<Mutex<LinkInfo>>>,
    /// The hub proved another identity than the one remembered.
    pub(super) changed: Option<[u8; 32]>,
}

/// This computer's name, as it introduces itself.
pub fn computer_name() -> String {
    let run = |cmd: &str, args: &[&str]| std::process::Command::new(cmd).args(args).output().ok().filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());
    let name = if cfg!(target_os = "macos") { run("scutil", &["--get", "ComputerName"]) } else { None };
    name.or_else(|| std::env::var("COMPUTERNAME").ok()).or_else(|| run("hostname", &[])).filter(|n| !n.is_empty()).unwrap_or_else(|| "ICON emulator".into())
}

/// `host`, `host:port` or `ip:port` with the default port filled in.
pub fn with_port(address: &str) -> String {
    let a = address.trim();
    let has_port = a.rsplit_once(':').is_some_and(|(h, p)| !h.is_empty() && !h.ends_with(':') && p.parse::<u16>().is_ok());
    if has_port { a.to_string() } else { format!("{a}:{DEFAULT_PORT}") }
}

fn nonce() -> [u8; 16] {
    use std::hash::{BuildHasher, Hasher};
    let mut out = [0u8; 16];
    for half in out.chunks_mut(8) {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos());
        half.copy_from_slice(&h.finish().to_le_bytes());
    }
    out
}

impl AppController {
    /// This network's fileserver is another computer's.
    pub fn joined(&self) -> Option<&Hub> {
        self.config.network.hub.as_ref()
    }

    /// Others may join this network.
    pub fn shared(&self) -> Option<&Share> {
        self.config.network.share.as_ref().filter(|s| s.enabled && self.joined().is_none() && !self.settings.solo)
    }

    /// A joined network's link is up and the hub has said welcome.
    pub fn connected(&self) -> bool {
        self.link.welcomed.is_some()
    }

    /// A joined network's link in a few words, for the main window (the
    /// sidebar, the status bar); `None` for a network that joined none.
    pub fn link_short(&self) -> Option<&'static str> {
        self.joined()?;
        Some(if self.connected() {
            "connected"
        } else if self.link.refused.is_some() {
            "refused: see its Properties"
        } else if self.link.connecting.is_some() {
            "connecting…"
        } else {
            "not connected"
        })
    }

    /// One line on the links: who joined, or how the hub is.
    pub fn link_status(&self) -> String {
        self.link.status.clone()
    }

    /// Shared networks found on the local network (while the New Network
    /// wizard looks for them).
    pub fn found_networks(&self) -> &[Found] {
        &self.link.found
    }

    pub(super) fn set_share(&mut self, share: Share) {
        self.config.network.share = Some(share);
        self.save_settings();
    }

    pub(super) fn set_hub(&mut self, hub: Hub) {
        let moved = self.config.network.hub.as_ref().map(|h| (&h.address, &h.password)) != Some((&hub.address, &hub.password));
        self.config.network.hub = Some(hub);
        self.save_settings();
        if moved {
            self.reconnect();
        }
    }

    /// This computer's identity as a hub: kept in the data folder, made the first time.
    fn identity(&mut self) -> Option<Identity> {
        if self.link.identity.is_none() {
            let file = self.data_dir().join("network-identity.key");
            let id = std::fs::read_to_string(&file).ok().and_then(|t| Identity::from_hex(&t)).or_else(|| {
                let id = Identity::generate().ok()?;
                let _ = std::fs::create_dir_all(self.data_dir());
                std::fs::write(&file, id.to_hex()).map_err(|e| eprintln!("{}: {e}", file.display())).ok()?;
                Some(id)
            });
            self.link.identity = id;
        }
        self.link.identity.clone()
    }

    /// This computer's identity as people compare it, if it has one yet.
    pub fn identity_fingerprint(&mut self) -> Option<String> {
        self.identity().map(|i| fingerprint(&i.public))
    }

    /// The hub of a joined network proved another identity: trust it from now on.
    pub(super) fn trust_hub(&mut self) {
        if let Some(h) = &mut self.config.network.hub {
            h.key = None;
        }
        self.link.changed = None;
        self.save_settings();
        self.reconnect();
    }

    /// Drop the hub's link and try again now.
    fn join_msg(&self) -> Msg {
        Msg::Join { want: (self.slots() - 1).max(1) as u8, icon2: self.settings.icon2, name: computer_name() }
    }

    /// The workstations changed: ask the network's fileserver for their node
    /// numbers again (a workstation added here has none of its own).
    pub(super) fn rejoin(&mut self) {
        let m = self.join_msg();
        if let Some(up) = self.net.uplink_mut().as_mut().filter(|u| u.admitted) {
            up.send(&m);
        }
    }

    pub(super) fn reconnect(&mut self) {
        *self.net.uplink_mut() = None;
        self.link.connecting = None;
        self.link.welcomed = None;
        self.link.refused = None;
        self.link.retry_at = None;
    }

    /// Properties > Sharing and Shared Network controls (`value_action`).
    pub(super) fn link_value(&self, id: &str, v: &crate::controller::ControlValue) -> Option<super::AppAction> {
        use super::AppAction;
        use crate::controller::{ids, ControlValue};
        let mut share = self.config.network.share.clone().unwrap_or_default();
        let mut hub = self.config.network.hub.clone().unwrap_or_default();
        let text = |t: &str| Some(t.trim().to_string()).filter(|t| !t.is_empty());
        match (id, v) {
            (ids::SHARE_ON, ControlValue::Bool(b)) => share.enabled = *b,
            (ids::SHARE_WHERE, ControlValue::Index(i)) => share.local_network = *i == 1,
            (ids::SHARE_PORT, ControlValue::Text(t)) => share.port = t.trim().parse().ok().filter(|p| *p > 0)?,
            (ids::SHARE_PASSWORD, ControlValue::Text(t)) => share.password = text(t),
            (ids::HUB_ADDRESS, ControlValue::Text(t)) => hub.address = text(t)?,
            (ids::HUB_PASSWORD, ControlValue::Text(t)) => hub.password = text(t),
            _ => return None,
        }
        Some(if id.starts_with("share.") { AppAction::SetShare(share) } else { AppAction::SetHub(hub) })
    }

    /// Every UI tick: sockets, handshakes, mDNS.
    pub(super) fn link_tick(&mut self) {
        self.publish_tick();
        self.join_tick();
        self.browse_tick();
        self.net.keep_pace(true);
        // Nothing here is on, so the machines' frames don't run the network:
        // answer the links anyway.
        if (0..self.slots()).all(|s| !self.is_on(s)) && (!self.net.peers_mut().is_empty() || self.net.uplink_mut().is_some()) {
            self.net.poll_links();
        }
    }

    fn publish_tick(&mut self) {
        let want = self.shared().cloned();
        if want != self.link.serving {
            self.stop_publishing();
            if let Some(s) = &want {
                let ip = if s.local_network { "0.0.0.0" } else { "127.0.0.1" };
                match TcpListener::bind((ip, s.port)).and_then(|l| l.set_nonblocking(true).map(|()| l)) {
                    Ok(l) => {
                        self.link.listener = Some(l);
                        if s.local_network {
                            self.announce(s);
                        }
                    }
                    Err(e) => self.link.status = format!("Can't share on port {}: {e}", s.port),
                }
            }
            self.link.serving = want.clone();
        }
        let Some(share) = want else { return };
        let id = if self.link.listener.is_some() { self.identity() } else { None };
        if let (Some(l), Some(id)) = (&self.link.listener, id) {
            while let Ok((s, addr)) = l.accept() {
                let Ok(w) = TcpWire::new(s).map_err(|e| e.to_string()).and_then(|t| SecureWire::responder(t, &id).map(|(w, _)| w)) else { continue };
                let name = addr.to_string();
                let mut p = Peer::new(Box::new(w), &name);
                let nonce = share.password.as_ref().filter(|p| !p.is_empty()).map(|_| nonce());
                if let Some(n) = nonce {
                    p.send(&Msg::Challenge(n));
                }
                self.link.joiners.insert(name, Joiner { nonce, proved: nonce.is_none(), join: None, nodes: Vec::new() });
                self.net.peers_mut().push(p);
            }
        }
        // The handshake: check the password, then give out node numbers.
        let local: Vec<u8> = (0..self.slots()).map(|s| self.node(s) as u8).collect();
        let name = self.network_name();
        let icon2 = self.settings.icon2;
        let password = share.password.clone().unwrap_or_default();
        let joiners = &mut self.link.joiners;
        let peers = self.net.peers_mut();
        peers.retain(|p| p.alive);
        joiners.retain(|k, _| peers.iter().any(|p| &p.name == k));
        let mut taken: Vec<u8> = local.clone();
        taken.extend(joiners.values().flat_map(|j| j.nodes.iter().copied()));
        let mut refused = None;
        for p in peers.iter_mut() {
            p.pump();
            let Some(j) = joiners.get_mut(&p.name) else { continue };
            // A computer that joined may ask again, when its workstations
            // change: it keeps its node numbers and gets more, or fewer.
            let mut again = false;
            while let Some(m) = p.control.pop_front() {
                match m {
                    Msg::Proof(got) => match j.nonce {
                        Some(n) if proof(&n, &password) == got => j.proved = true,
                        _ => {
                            p.send(&Msg::Refuse("Wrong password".into()));
                            p.alive = false;
                            refused = Some(format!("{} (wrong password)", p.name));
                        }
                    },
                    Msg::Join { want, icon2, name } => {
                        again = p.admitted;
                        j.join = Some((want.max(1), icon2, name));
                    }
                    _ => {}
                }
            }
            if p.alive && (!p.admitted || again) && j.proved {
                if let Some((want, _, _)) = &j.join {
                    let want = *want as usize;
                    taken.retain(|n| !j.nodes.contains(n));
                    let mut nodes: Vec<u8> = j.nodes.iter().copied().take(want).collect();
                    nodes.extend((FIRST_NODE..=LAST_NODE).filter(|n| !taken.contains(n) && !nodes.contains(n)).take(want - nodes.len()).collect::<Vec<_>>());
                    if nodes.len() < want {
                        p.send(&Msg::Refuse("No node numbers left on this network".into()));
                        p.alive = false;
                        refused = Some(format!("{} (no node numbers left)", p.name));
                        continue;
                    }
                    taken.extend(&nodes);
                    j.nodes = nodes.clone();
                    p.send(&Msg::Welcome { icon2, name: name.clone(), nodes });
                    p.admitted = true;
                }
            }
        }
        let who: Vec<String> = joiners
            .values()
            .filter(|j| !j.nodes.is_empty())
            .map(|j| {
                let nodes: Vec<String> = j.nodes.iter().map(u8::to_string).collect();
                format!("{} (node{} {})", j.join.as_ref().map(|x| x.2.as_str()).unwrap_or("?"), if nodes.len() == 1 { "" } else { "s" }, nodes.join(", "))
            })
            .collect();
        if let Some(r) = refused {
            eprintln!("ARCNET link from {r}: refused");
            self.link.last_refused = Some(r);
        }
        if self.link.listener.is_some() {
            let host = computer_name();
            let lock = if password.is_empty() { "" } else { ", with a password" };
            let reach = if share.local_network { format!("on the local network as \"{name}\" ({host}, port {}{lock})", share.port) } else { format!("on this computer only, port {}{lock}", share.port) };
            let id = self.link.identity.as_ref().map(|i| format!(" Identity: {}.", fingerprint(&i.public))).unwrap_or_default();
            let last = self.link.last_refused.as_ref().map(|r| format!(" Last refused: {r}.")).unwrap_or_default();
            self.link.status = if who.is_empty() { format!("Shared {reach}, encrypted. Nobody has joined yet.{id}{last}") } else { format!("Shared {reach}, encrypted. Joined: {}.{id}{last}", who.join("; ")) };
        }
    }

    fn stop_publishing(&mut self) {
        self.link.listener = None;
        self.link.joiners.clear();
        self.net.peers_mut().clear();
        if let (Some(d), Some(name)) = (&self.link.mdns, self.link.announced.take()) {
            let _ = d.unregister(&name);
        }
        self.link.status.clear();
    }

    fn mdns(&mut self) -> Option<&mdns_sd::ServiceDaemon> {
        if self.link.mdns.is_none() {
            match mdns_sd::ServiceDaemon::new() {
                Ok(d) => self.link.mdns = Some(d),
                Err(e) => eprintln!("mDNS: {e}"),
            }
        }
        self.link.mdns.as_ref()
    }

    /// Announce the shared network on the local network.
    fn announce(&mut self, s: &Share) {
        let name = self.network_name();
        let host = format!("{}.local.", computer_name().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect::<String>());
        let props = [("v", "2"), ("kind", if self.settings.icon2 { "icon2" } else { "icon" }), ("auth", if s.password.as_deref().is_some_and(|p| !p.is_empty()) { "1" } else { "0" })];
        let port = s.port;
        let Some(d) = self.mdns() else { return };
        match mdns_sd::ServiceInfo::new(SERVICE, &name, &host, "", port, &props[..]) {
            Ok(info) => {
                let info = info.enable_addr_auto();
                let full = info.get_fullname().to_string();
                if let Err(e) = d.register(info) {
                    eprintln!("mDNS announce: {e}");
                } else {
                    self.link.announced = Some(full);
                }
            }
            Err(e) => eprintln!("mDNS announce: {e}"),
        }
    }

    fn join_tick(&mut self) {
        let Some(hub) = self.joined().cloned() else { return };
        // The link: start it, or notice it went.
        if self.net.uplink_mut().as_ref().is_some_and(|u| !u.alive) {
            *self.net.uplink_mut() = None;
            self.link.welcomed = None;
            self.link.retry_at = Some(Instant::now() + RETRY);
            let info = self.link.up_info.take().map(|i| i.lock().unwrap().clone()).unwrap_or_default();
            if info.mismatch {
                // Not the computer this network joined: don't try again on our own.
                let was = hub.key.as_deref().and_then(unhex::<32>).map(|k| fingerprint(&k)).unwrap_or_default();
                let now = info.remote.map(|k| fingerprint(&k)).unwrap_or_default();
                self.link.changed = info.remote;
                self.link.refused = Some("identity changed".into());
                self.link.status = format!(
                    "{} isn't the computer this network joined: its identity changed (was {was}, now {now}). If its owner made a new one, choose Trust the New Identity.",
                    hub.address
                );
            } else if self.link.refused.is_none() {
                let why = info.error.map(|e| format!(" ({e})")).unwrap_or_default();
                self.link.status = format!("Lost the link to {}{why}; trying again", hub.address);
            }
        }
        if self.net.uplink_mut().is_none() && self.link.connecting.is_none() && self.link.refused.is_none() && self.link.retry_at.is_none_or(|t| Instant::now() >= t) {
            let address = with_port(&hub.address);
            let (tx, rx) = mpsc::channel();
            std::thread::spawn(move || {
                let r = address
                    .to_socket_addrs()
                    .map_err(|e| e.to_string())
                    .and_then(|mut a| a.next().ok_or_else(|| "no address".to_string()))
                    .and_then(|a| TcpStream::connect_timeout(&a, Duration::from_secs(4)).map_err(|e| e.to_string()));
                let _ = tx.send(r);
            });
            self.link.connecting = Some(rx);
            self.link.status = format!("Connecting to {}…", hub.address);
        }
        if let Some(rx) = &self.link.connecting {
            match rx.try_recv() {
                Ok(Ok(s)) => {
                    self.link.connecting = None;
                    let expect = hub.key.as_deref().and_then(unhex::<32>);
                    match TcpWire::new(s).map_err(|e| e.to_string()).and_then(|t| SecureWire::initiator(t, expect)) {
                        Ok((w, info)) => {
                            self.link.up_info = Some(info);
                            let mut p = Peer::new(Box::new(w), &hub.address);
                            p.send(&self.join_msg());
                            *self.net.uplink_mut() = Some(p);
                            self.link.status = format!("Connected to {}; waiting for its answer", hub.address);
                        }
                        Err(e) => self.link.status = format!("Can't use the link to {}: {e}", hub.address),
                    }
                }
                Ok(Err(e)) => {
                    self.link.connecting = None;
                    self.link.retry_at = Some(Instant::now() + RETRY);
                    self.link.status = format!("Can't reach {}: {e}. Trying again.", hub.address);
                }
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => self.link.connecting = None,
            }
        }
        // The handshake.
        let mut welcome = None;
        if let Some(up) = self.net.uplink_mut().as_mut() {
            up.pump();
            while let Some(m) = up.control.pop_front() {
                match m {
                    Msg::Challenge(n) => up.send(&Msg::Proof(proof(&n, hub.password.as_deref().unwrap_or("")))),
                    Msg::Welcome { name, nodes, icon2 } => {
                        up.admitted = true;
                        welcome = Some((name, nodes, icon2));
                    }
                    Msg::Refuse(why) => {
                        up.alive = false;
                        self.link.refused = Some(why.clone());
                        self.link.status = format!("{} refused: {why}", hub.address);
                    }
                    _ => {}
                }
            }
        }
        if let Some((name, nodes, icon2)) = welcome {
            // Its fileserver has release 5.00: ICON2s can join it too.
            if icon2 && !self.settings.icon2 {
                self.settings.icon2 = true;
                self.save_settings();
            }
            // The hub's node numbers, so no two computers' stations share one.
            for (i, node) in nodes.iter().enumerate() {
                let slot = i + 1;
                if slot < self.slots() && self.node(slot) != *node as usize {
                    self.set_node(slot, *node);
                }
            }
            let shown = if name.is_empty() { hub.address.clone() } else { name.clone() };
            // Remember the hub's identity the first time; later links must prove it.
            let remote = self.link.up_info.as_ref().and_then(|i| i.lock().unwrap().remote);
            let key = remote.map(|k| hex(&k));
            let id = remote.map(|k| format!(" Its identity: {}.", fingerprint(&k))).unwrap_or_default();
            self.link.status = format!("Joined \"{shown}\" at {}, encrypted.{id}", hub.address);
            // Still called after its hub (the address typed, or the name it
            // had before): called what its owner calls it now.
            let mine = self.network_name();
            let after_hub = mine == hub.address || with_port(&mine) == with_port(&hub.address) || hub.network.as_deref() == Some(mine.as_str());
            if !name.is_empty() && mine != name && after_hub {
                self.config.network.name = Some(name.clone());
                self.save_settings();
            }
            let first = hub.key.is_none() && key.is_some();
            if (!name.is_empty() && hub.network.as_deref() != Some(&name)) || first {
                if let Some(h) = &mut self.config.network.hub {
                    if !name.is_empty() {
                        h.network = Some(name.clone());
                    }
                    if first {
                        h.key = key;
                    }
                }
                self.save_settings();
            }
            self.link.welcomed = Some(name);
        }
    }

    /// Give a workstation another node number (its NVRAM), kept with the network.
    pub(super) fn set_node(&mut self, slot: usize, node: u8) {
        let image = self.net.nvram(slot);
        let v = node.to_string();
        let r = if image.len() == icon_core::icon2nv::FILE_LEN {
            icon_core::icon2nv::from_bin(&image).and_then(|mut w| {
                icon_core::icon2nv::set(&mut w, "node", &v)?;
                self.net.set_nvram(slot, &icon_core::icon2nv::to_bin(&w))
            })
        } else {
            icon_core::nvconfig::from_bin(&image).and_then(|mut w| {
                icon_core::nvconfig::set(&mut w, "node", &v)?;
                self.net.set_nvram(slot, &icon_core::nvconfig::to_bin(&w))
            })
        };
        match r {
            Ok(()) => self.persist_nvram(slot),
            Err(e) => eprintln!("node {node} for slot {slot}: {e}"),
        }
    }

    /// While the New Network wizard looks for shared networks: listen for
    /// their announcements.
    fn browse_tick(&mut self) {
        let want = self.new_network.as_ref().is_some_and(|w| w.joining());
        if !want {
            if self.link.browsing.take().is_some() {
                if let Some(d) = &self.link.mdns {
                    let _ = d.stop_browse(SERVICE);
                }
            }
            return;
        }
        if self.link.browsing.is_none() {
            self.link.found.clear();
            let rx = self.mdns().and_then(|d| d.browse(SERVICE).map_err(|e| eprintln!("mDNS browse: {e}")).ok());
            self.link.browsing = rx;
        }
        let Some(rx) = &self.link.browsing else { return };
        let mine = self.link.announced.clone();
        while let Ok(ev) = rx.try_recv() {
            match ev {
                mdns_sd::ServiceEvent::ServiceResolved(info) => {
                    if Some(&info.fullname) == mine.as_ref() {
                        continue; // this app's own
                    }
                    let Some(ip) = info.get_addresses_v4().into_iter().next() else { continue };
                    let name = info.fullname.strip_suffix(&format!(".{SERVICE}")).unwrap_or(&info.fullname).replace("\\.", ".").replace("\\\\", "\\");
                    let f = Found {
                        name,
                        fullname: info.fullname.clone(),
                        address: format!("{ip}:{}", info.port),
                        host: info.host.clone(),
                        icon2: info.get_property_val_str("kind") == Some("icon2"),
                        password: info.get_property_val_str("auth") == Some("1"),
                    };
                    self.link.found.retain(|x| x.fullname != f.fullname);
                    self.link.found.push(f);
                }
                mdns_sd::ServiceEvent::ServiceRemoved(_, full) => self.link.found.retain(|x| x.fullname != full),
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controller::ids::newnet;
    use crate::controller::app::AppAction;
    use crate::controller::{Controller, ControlValue};
    use crate::controller::properties::FieldKind;

    fn app(tag: &str) -> (AppController, std::path::PathBuf) {
        let dir = std::env::temp_dir().join(format!("icon-gui-link-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (mut a, _) = AppController::with_settings_file(dir.join("settings.json"));
        a.apply(AppAction::CancelNewNetwork);
        (a, dir)
    }

    fn set(a: &mut AppController, id: &str, v: ControlValue) {
        let act = a.value_action(id, v).unwrap_or_else(|| panic!("{id}: no action"));
        a.apply(act);
    }

    /// A network that joins another computer's: typed address and password.
    fn joiner(tag: &str, port: u16, password: &str, workstations: usize) -> (AppController, std::path::PathBuf) {
        let (mut a, dir) = app(tag);
        a.apply(AppAction::OpenNewNetwork);
        set(&mut a, newnet::KIND, ControlValue::Index(4));
        let typed = a.found_networks().len();
        set(&mut a, newnet::FOUND, ControlValue::Index(typed));
        set(&mut a, newnet::ADDRESS, ControlValue::Text(format!("127.0.0.1:{port}")));
        set(&mut a, newnet::PASSWORD, ControlValue::Text(password.into()));
        set(&mut a, newnet::WORKSTATIONS, ControlValue::Index(workstations - 1));
        a.apply(AppAction::CreateNetwork);
        (a, dir)
    }

    fn run(apps: &mut [&mut AppController], until: impl Fn(&[&mut AppController]) -> bool) {
        for _ in 0..400 {
            for a in apps.iter_mut() {
                a.tick();
            }
            if until(apps) {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// A name typed while joining is kept: the hub's doesn't replace it.
    #[test]
    fn a_joined_network_keeps_a_name_typed() {
        let port = 20_000 + (std::process::id() % 20_000) as u16 + 3;
        let (mut hub, d1) = app("hub-named");
        hub.apply(AppAction::SetShare(Share { enabled: true, port, local_network: false, password: None, unknown: Default::default() }));
        let (mut ws, d2) = app("ws-named");
        ws.apply(AppAction::OpenNewNetwork);
        set(&mut ws, newnet::KIND, ControlValue::Index(4));
        let typed = ws.found_networks().len();
        set(&mut ws, newnet::FOUND, ControlValue::Index(typed));
        set(&mut ws, newnet::ADDRESS, ControlValue::Text(format!("127.0.0.1:{port}")));
        let name = ws.new_network().unwrap().fields.iter().find(|f| f.id == newnet::NAME).map(|f| f.kind.clone());
        assert!(matches!(name, Some(FieldKind::Text { ref value, .. }) if *value == format!("127.0.0.1:{port}")), "{name:?}");
        // The same name sent back (a field losing the keyboard) is no name typed.
        assert!(ws.value_action(newnet::NAME, ControlValue::Text(format!("127.0.0.1:{port}"))).is_none());
        set(&mut ws, newnet::NAME, ControlValue::Text("Lab upstairs".into()));
        ws.apply(AppAction::CreateNetwork);
        assert_eq!(ws.network_name(), "Lab upstairs");
        run(&mut [&mut hub, &mut ws], |a| a[1].connected());
        assert!(ws.connected(), "{}", ws.link_status());
        assert_eq!(ws.network_name(), "Lab upstairs");
        for d in [d1, d2] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    /// One app shares its network with a password; another joins it with
    /// the password and gets node numbers nobody uses; a third with the wrong
    /// password is refused.
    #[test]
    fn a_network_is_shared_and_joined() {
        let port = 20_000 + (std::process::id() % 20_000) as u16;
        let (mut hub, d1) = app("hub");
        hub.apply(AppAction::SetShare(Share { enabled: true, port, local_network: false, password: Some("pw".into()), unknown: Default::default() }));
        let (mut ws, d2) = joiner("ws", port, "pw", 2);
        assert!(ws.joined().is_some());
        assert_eq!(ws.machine_label(0), format!("Shared fileserver: 127.0.0.1:{port}"));
        assert_eq!(ws.network_name(), format!("127.0.0.1:{port}"), "named after the address typed, until the hub says");
        assert!(!ws.enabled(&AppAction::Power(0)).is_yes(), "its fileserver is elsewhere");
        assert!(!ws.enabled(&AppAction::Power(1)).is_yes(), "not connected yet");
        assert!(ws.machines()[0].trouble && ws.machines()[0].subtitle.ends_with("not connected"), "{:?}", ws.machines()[0]);
        assert!(ws.status_bar().state.ends_with("shared network not connected"), "{}", ws.status_bar().state);
        run(&mut [&mut hub, &mut ws], |a| a[1].connected());
        assert_eq!(ws.machines()[0].subtitle, "node 1 · connected");
        assert!(!ws.machines()[0].trouble);
        assert!(ws.status_bar().state.ends_with("packets"), "{}", ws.status_bar().state);
        assert!(ws.connected(), "{}", ws.link_status());
        assert_eq!(ws.network_name(), hub.network_name(), "then called what the hub calls it");
        // The hub's own workstation is node 16: the joiner gets 17 and 18.
        assert_eq!((ws.node(1), ws.node(2)), (17, 18));
        assert!(ws.enabled(&AppAction::Power(1)).is_yes());
        assert!(hub.link_status().contains("node 17, 18") || hub.link_status().contains("nodes 17, 18"), "{}", hub.link_status());
        assert!(ws.machine_label(0).ends_with(&hub.network_name()), "{}", ws.machine_label(0));
        // A workstation added once joined gets its own number; the others keep theirs.
        ws.apply(AppAction::AddWorkstation);
        run(&mut [&mut hub, &mut ws], |a| a[1].node(3) == 19);
        assert_eq!((ws.node(1), ws.node(2), ws.node(3)), (17, 18, 19));
        let m = ws.network_menu(&ws.network_id.clone());
        assert!(m.sections[1].iter().any(|e| e.id == crate::controller::ids::cmd::ADD_ICON2_WORKSTATION), "a joined network offers ICON2s too");

        let (mut bad, d3) = joiner("bad", port, "nope", 1);
        run(&mut [&mut hub, &mut ws, &mut bad], |a| a[2].link_status().contains("refused"));
        assert!(bad.link_status().contains("Wrong password"), "{}", bad.link_status());
        run(&mut [&mut hub], |a| a[0].link_status().contains("Last refused"));
        assert!(hub.link_status().contains("(wrong password)"), "{}", hub.link_status());
        assert!(!bad.connected());
        for d in [d1, d2, d3] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    /// A joined network of ICON2s gets its node numbers like ICONs.
    #[test]
    fn icon2_workstations_join_too() {
        let port = 22_000 + (std::process::id() % 20_000) as u16;
        let (mut hub, d1) = app("i2-hub");
        hub.apply(AppAction::SetShare(Share { enabled: true, port, local_network: false, password: None, unknown: Default::default() }));
        let (mut ws, d2) = app("i2-ws");
        ws.apply(AppAction::OpenNewNetwork);
        set(&mut ws, newnet::KIND, ControlValue::Index(4));
        let typed = ws.found_networks().len();
        set(&mut ws, newnet::FOUND, ControlValue::Index(typed));
        set(&mut ws, newnet::ADDRESS, ControlValue::Text(format!("127.0.0.1:{port}")));
        set(&mut ws, newnet::JOIN_KIND, ControlValue::Index(1));
        set(&mut ws, newnet::WORKSTATIONS, ControlValue::Index(1));
        ws.apply(AppAction::CreateNetwork);
        assert!((1..3).all(|s| ws.net.kind(s) == icon_core::network::ICON2));
        run(&mut [&mut hub, &mut ws], |a| a[1].connected());
        assert!(ws.connected(), "{}", ws.link_status());
        assert_eq!((ws.node(1), ws.node(2)), (17, 18));
        for d in [d1, d2] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    /// With no password anyone may join; the joined network remembers the
    /// hub's identity, refuses a hub that proves another, and connects again
    /// once the user trusts the new one.
    #[test]
    fn a_joined_network_remembers_the_hubs_identity() {
        let port = 21_000 + (std::process::id() % 20_000) as u16;
        let share = Share { enabled: true, port, local_network: false, password: None, unknown: Default::default() };
        let (mut hub, d1) = app("id-hub");
        hub.apply(AppAction::SetShare(share.clone()));
        let (mut ws, d2) = joiner("id-ws", port, "", 1);
        run(&mut [&mut hub, &mut ws], |a| a[1].connected());
        assert!(ws.connected(), "{}", ws.link_status());
        let key = ws.joined().and_then(|h| h.key.clone()).expect("remembered");
        assert!(ws.link_status().contains("encrypted"), "{}", ws.link_status());
        assert!(hub.link_status().contains(&hub.identity_fingerprint().unwrap()), "{}", hub.link_status());

        // The hub's computer gets a new identity (another computer at its address).
        drop(hub);
        std::fs::remove_file(d1.join("network-identity.key")).unwrap();
        let (mut hub, _) = AppController::with_settings_file(d1.join("settings.json"));
        hub.apply(AppAction::SetShare(share));
        ws.apply(AppAction::Reconnect);
        run(&mut [&mut hub, &mut ws], |a| a[1].link_status().contains("identity changed"));
        assert!(!ws.connected());
        assert!(ws.link_status().contains("identity changed"), "{}", ws.link_status());
        assert!(ws.enabled(&AppAction::TrustHub).is_yes());
        ws.apply(AppAction::TrustHub);
        run(&mut [&mut hub, &mut ws], |a| a[1].connected());
        assert!(ws.connected(), "{}", ws.link_status());
        assert_ne!(ws.joined().and_then(|h| h.key.clone()), Some(key), "the new identity, remembered");
        for d in [d1, d2] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    /// A network shared on the local network is announced, and the New
    /// Network wizard finds it (mDNS; needs multicast on this computer).
    #[test]
    #[ignore = "needs mDNS on the local network"]
    fn a_shared_network_is_found_on_the_local_network() {
        let port = 30_000 + (std::process::id() % 20_000) as u16;
        let (mut hub, d1) = app("mdns-hub");
        hub.apply(AppAction::SetShare(Share { enabled: true, port, local_network: true, password: None, unknown: Default::default() }));
        let (mut ws, d2) = app("mdns-ws");
        ws.apply(AppAction::OpenNewNetwork);
        set(&mut ws, newnet::KIND, ControlValue::Index(4));
        let name = hub.network_name();
        run(&mut [&mut hub, &mut ws], |a| a[1].found_networks().iter().any(|f| f.address.ends_with(&format!(":{port}"))));
        let f = ws.found_networks().iter().find(|f| f.address.ends_with(&format!(":{port}"))).cloned();
        assert!(f.as_ref().is_some_and(|f| f.name == name && !f.password && !f.icon2), "{:?}", ws.found_networks());
        for d in [d1, d2] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    #[test]
    fn addresses_get_the_default_port() {
        assert_eq!(with_port("lab-pc.local"), "lab-pc.local:7400");
        assert_eq!(with_port(" 10.0.0.5:7500 "), "10.0.0.5:7500");
        assert_eq!(with_port("10.0.0.5"), "10.0.0.5:7400");
    }
}
