import init, {
  Network, Monitor, blank_hard_disk_10mb, blank_floppy_640k,
  disk_volumes, disk_view, disk_read, disk_put, disk_mkdir, disk_remove, disk_count, disk_copy, qnx_name, normalize_hard_disk,
  text_open, text_save, watcom_unfixed, fix_watcom, adventure_unfixed, fix_adventure, nvram_decode, nvram_set,
  printout_pdf, printout_preview, printout_pages, printout_progress,
} from "./pkg/icon_web.js";

const FS = 0;
const $ = (id) => document.getElementById(id);
// Per-viewer conveniences; storage can be unavailable (private windows).
const local = {
  get(k) { try { return localStorage.getItem(k); } catch { return null; } },
  set(k, v) { try { localStorage.setItem(k, v); } catch {} },
  del(k) { try { localStorage.removeItem(k); } catch {} },
};

let net = null;
let focus = FS;
let floppy = null;   // { name, data }
let hardDisk = null; // { name, data }, kept across power cycles

// ---- Machine kinds. Each kind has its own boot ROM (unless one ROM is shared).
// `node: true` kinds can be added as workstations; `bundled: true` kinds boot a
// ROM built into the emulator (the ICON2's MIT replacement ROM), so they have
// no ROM row. An ICON2 needs a release 5.00 fileserver.
const KINDS = {
  lexicon: { label: "LEXICON", title: "LEXICON fileserver" },
  icon: { label: "ICON", title: "ICON workstation", node: true },
  icon2: { label: "ICON2", title: "ICON2 workstation", node: true, bundled: true },
};
const ROM_KINDS = Object.keys(KINDS).filter((k) => !KINDS[k].bundled);

// ---- Machines: slot 0 is the fileserver, built into the page; workstations
// are cloned from a template. Each entry holds that machine's elements.
const machines = [{
  kind: "lexicon", root: $("m0"), canvas: $("screen0"), status: $("status0"), pwr: $("pwr0"),
  trouble: $("trouble0"), power: $("power0"), nv: $("nv0"),
}];
function addMachine(slot, kind) {
  const root = $("ws-template").content.firstElementChild.cloneNode(true);
  root.dataset.slot = slot;
  root.querySelector(".ws-title").textContent = `${KINDS[kind].title} ${slot} · node ${15 + slot}`;
  $("workstations").append(root);
  machines[slot] = {
    kind, root, canvas: root.querySelector("canvas"), status: root.querySelector(".status"),
    pwr: root.querySelector(".pwr"), trouble: root.querySelector(".trouble"), power: root.querySelector(".power"),
    tap: root.querySelector(".tap"), drop: root.querySelector(".drop"), nv: root.querySelector(".nv-open"),
    title: root.querySelector(".ws-title"),
  };
  setupMachine(slot);
}
function setupMachine(slot) {
  const m = machines[slot];
  m.ctx = m.canvas.getContext("2d");
  m.ctx.fillRect(0, 0, 640, 240);
  m.image = m.ctx.createImageData(640, 240);
  m.locks = {};
  m.activity = 0;
  m.root.addEventListener("mousedown", () => setFocus(slot));
  m.power.addEventListener("click", (e) => { e.stopPropagation(); power(slot); });
  m.nv.addEventListener("click", (e) => { e.stopPropagation(); nvOpen(slot); });
  // Capture notices sit over the screen.
  m.notice = document.createElement("div");
  m.notice.className = "notice";
  m.notice.hidden = true;
  m.canvas.parentElement.append(m.notice);
  m.canvas.addEventListener("click", () => capture(slot));
  const strip = keyStrip(slot);
  m.canvas.parentElement.after(strip);
  strip.after(mediaStrip(slot));
}

// ---- Key strip: the ICON keys a PC keyboard lacks (or the browser takes),
// each with the PC key to press; clicking one sends it. Hold ACTION down as
// long as the button is held. CUR LOCK toggles like the real key.
function keyStrip(slot) {
  const firefoxish = !KEYBOARD_LOCK;
  const keys = [
    ["ACTION ◀", 0x45, firefoxish ? "End · Ctrl+F12" : "End · F11", "Left ACTION key: End or Ctrl+F12 (F11 in exclusive mode); also the left mouse button while captured"],
    ["ACTION ▶", 0x52, firefoxish ? "PgDn" : "PgDn · F12", "Right ACTION key (also the right mouse button while captured)"],
    ["HELP", 0x3d, "Ins", "HELP key"],
    ["RUBOUT", 0x42, "Del", "RUBOUT: deletes the character under the cursor"],
    ["CLR", 0x53, "Home", "CLR key"],
    ["PAUSE", 0x3e, "Pause", "PAUSE: holds scrolling (the <hold> sign); press again to carry on"],
    ["ESC", 0x01, firefoxish ? "Ctrl+[" : "Esc", firefoxish ? "Esc. In this browser Esc releases the mouse; Ctrl+[ types Esc on the ICON" : "Esc"],
    ["CUR LOCK", 0x2f, "ScrLk", "CURSOR LOCK: makes the keypad and arrow keys move the cursor", true],
  ];
  const strip = document.createElement("div");
  strip.className = "keystrip";
  strip.title = "ICON keys: click to press. The small text is the key to use on this keyboard.";
  for (const [name, code, pc, help, lock] of keys) {
    const b = document.createElement("button");
    b.type = "button";
    b.title = help;
    b.innerHTML = `<b>${name}</b><span>${pc}</span>`;
    if (lock) {
      b.setAttribute("aria-pressed", "false");
      b.addEventListener("click", (e) => {
        e.stopPropagation();
        setFocus(slot);
        const locks = machines[slot].locks;
        locks[code] = !locks[code];
        send(slot, locks[code] ? code : code | 0x80);
        b.setAttribute("aria-pressed", String(!!locks[code]));
      });
    } else {
      let down = false;
      const up = () => { if (down) { down = false; send(slot, code | 0x80); } };
      b.addEventListener("pointerdown", (e) => { e.stopPropagation(); setFocus(slot); down = true; send(slot, code); });
      b.addEventListener("pointerup", up);
      b.addEventListener("pointerleave", up);
      b.addEventListener("click", (e) => e.stopPropagation());
    }
    strip.append(b);
  }
  return strip;
}
function slotOf(el) { return machines.findIndex((m) => m && m.canvas === el); }

// ---- Focus: the clicked machine gets the keyboard
function setFocus(slot) {
  focus = slot;
  machines.forEach((m, i) => m.root.classList.toggle("focus", i === slot));
}

// ---- Keyboard: KeyboardEvent.code -> ICON key number (manual Table D-1)
const KEYS = {
  Escape: 0x01, Digit1: 0x02, Digit2: 0x03, Digit3: 0x04, Digit4: 0x05, Digit5: 0x06,
  Digit6: 0x07, Digit7: 0x08, Digit8: 0x09, Digit9: 0x0a, Digit0: 0x0b, Minus: 0x0c,
  Equal: 0x0d, Backquote: 0x0e, Backspace: 0x0f, Tab: 0x11,
  KeyQ: 0x12, KeyW: 0x13, KeyE: 0x14, KeyR: 0x15, KeyT: 0x16, KeyY: 0x17, KeyU: 0x18,
  KeyI: 0x19, KeyO: 0x1a, KeyP: 0x1b, BracketLeft: 0x1f, BracketRight: 0x20,
  ControlLeft: 0x21, ControlRight: 0x21,
  KeyA: 0x22, KeyS: 0x23, KeyD: 0x24, KeyF: 0x25, KeyG: 0x26, KeyH: 0x27, KeyJ: 0x28,
  KeyK: 0x29, KeyL: 0x2a, Semicolon: 0x2b, Quote: 0x2c, Enter: 0x2d,
  ShiftLeft: 0x30, KeyZ: 0x31, KeyX: 0x32, KeyC: 0x33, KeyV: 0x34, KeyB: 0x35,
  KeyN: 0x36, KeyM: 0x37, Comma: 0x38, Period: 0x39, Slash: 0x3a, ShiftRight: 0x3b,
  Insert: 0x3d /* HELP */, Pause: 0x3e, Space: 0x40, AltLeft: 0x41, AltRight: 0x41,
  Delete: 0x42 /* RUBOUT */, Backslash: 0x43,
  F11: 0x45 /* ACTION (left) */, F12: 0x52 /* ACTION (right) */,
  // Browsers keep F11 for themselves outside exclusive mode, so ACTION is on these too.
  End: 0x45 /* ACTION (left) */, PageDown: 0x52 /* ACTION (right) */,
  F1: 0x47, F2: 0x48, F3: 0x49, F4: 0x4a, F5: 0x4b, F6: 0x4c, F7: 0x4d, F8: 0x4e,
  F9: 0x4f, F10: 0x50, Home: 0x53 /* CLR */,
  NumpadDivide: 0x54, NumpadMultiply: 0x55, NumpadAdd: 0x56, Numpad7: 0x57, Numpad8: 0x58,
  Numpad9: 0x59, NumpadSubtract: 0x5a, Numpad4: 0x5b, Numpad5: 0x5c, Numpad6: 0x5d,
  NumpadComma: 0x5e, Numpad1: 0x5f, Numpad2: 0x60, Numpad3: 0x61, NumpadEnter: 0x62,
  Numpad0: 0x63, NumpadDecimal: 0x65,
};
const ARROWS = { ArrowUp: 0x5c, ArrowLeft: 0x5f, ArrowDown: 0x60, ArrowRight: 0x61 };
const LOCKS = { CapsLock: 0x3f, ScrollLock: 0x2f /* CURSOR LOCK */ };
const held = new Map(); // key -> slot it was pressed on

// Shortcuts for ICON keys the browser keeps (Firefox takes F11): the PC key
// with Ctrl, sent to the ICON without the Ctrl.
const CTRL_ALIASES = { F12: 0x45 /* Ctrl+F12 = ACTION (left), F11's key */ };
const ICON_CTRL = 0x21;
const aliasDown = new Map(); // PC key code -> { slot, key, ctrlWasDown }

function send(slot, code) { if (net && net.is_on(slot)) net.key(slot, code); }

function releaseAll() { for (const [k, s] of held) send(s, k | 0x80); held.clear(); }

function keyEvent(e, down) {
  if (!net || e.metaKey || e.target.tagName === "INPUT" || e.target.closest?.("dialog")) return;
  // Ctrl+Alt releases a captured keyboard and mouse.
  if (down && (document.pointerLockElement || document.fullscreenElement) && e.ctrlKey && e.altKey) {
    e.preventDefault();
    release();
    return;
  }
  const slot = focus;
  // Ctrl+F12 and friends: release the ICON's Ctrl while the aliased key is down.
  if (down && e.ctrlKey && !e.altKey && e.code in CTRL_ALIASES) {
    e.preventDefault();
    if (e.repeat || aliasDown.has(e.code)) return;
    const key = CTRL_ALIASES[e.code];
    const ctrlWasDown = held.has(ICON_CTRL);
    if (ctrlWasDown) send(held.get(ICON_CTRL), ICON_CTRL | 0x80);
    send(slot, key);
    aliasDown.set(e.code, { slot, key, ctrlWasDown });
    return;
  }
  if (!down && aliasDown.has(e.code)) {
    e.preventDefault();
    const a = aliasDown.get(e.code);
    aliasDown.delete(e.code);
    send(a.slot, a.key | 0x80);
    if (a.ctrlWasDown && e.ctrlKey && held.has(ICON_CTRL)) send(held.get(ICON_CTRL), ICON_CTRL);
    return;
  }
  if (e.code in LOCKS) {
    e.preventDefault();
    if (down && !e.repeat) {
      const k = LOCKS[e.code];
      const locks = machines[slot].locks;
      locks[k] = !locks[k];
      send(slot, locks[k] ? k : k | 0x80);
      const lb = machines[slot].root.querySelector(`.keystrip button[aria-pressed]`);
      if (lb && k === 0x2f) lb.setAttribute("aria-pressed", String(!!locks[k]));
    }
    return;
  }
  if (e.code in ARROWS) {
    e.preventDefault();
    if (e.repeat) return;
    const k = ARROWS[e.code];
    if (down) { send(slot, 0x30); send(slot, k); held.set(k, slot); }
    else { send(held.get(k) ?? slot, k | 0x80); send(held.get(k) ?? slot, 0xb0); held.delete(k); }
    return;
  }
  const k = KEYS[e.code];
  if (k === undefined) return;
  e.preventDefault();
  if (e.repeat) return; // the ICON keyboard makes its own repeat ticks
  if (down) { send(slot, k); held.set(k, slot); }
  else { send(held.get(k) ?? slot, k | 0x80); held.delete(k); }
}
window.addEventListener("keydown", (e) => keyEvent(e, true));
window.addEventListener("keyup", (e) => keyEvent(e, false));
window.addEventListener("blur", releaseAll);
setInterval(() => { for (const s of new Set(held.values())) send(s, 0x7f); }, 50); // repeat ticks

// ---- Capture: clicking a running machine's screen captures the mouse (as its
// trackball) and gives it the keyboard. The first time, a notice explains this
// before anything is captured; afterwards a short reminder shows instead.
// Ctrl+Alt releases; browsers also always release pointer lock on Esc.
// Exclusive mode: in browsers with the Keyboard Lock API (Chrome, Edge) the
// screen goes full-screen with the keyboard locked, so Esc and F11 reach the
// ICON and only Ctrl+Alt leaves (holding Esc for 2 s is the browser's own
// emergency exit). Elsewhere it is mouse capture only, and Esc always releases.
const KEYBOARD_LOCK = !!(navigator.keyboard && navigator.keyboard.lock) && !!document.documentElement.requestFullscreen;
const RELEASE_HINT = KEYBOARD_LOCK
  ? "Press <b>Ctrl+Alt</b> to leave. Esc and F11 go to the ICON."
  : "Press <b>Ctrl+Alt</b> to release. This browser also releases the mouse on Esc (pages can't stop that), but your keys keep going to the ICON. For Esc on the ICON press <b>Ctrl+[</b>; for ACTION, End / Page Down.";
let releasing = false;
function release() {
  releasing = true;
  releaseAll();
  if (KEYBOARD_LOCK) navigator.keyboard.unlock();
  if (document.pointerLockElement) document.exitPointerLock();
  if (document.fullscreenElement) document.exitFullscreen().catch(() => {});
  setTimeout(() => { releasing = false; });
}
// Called from a click: full screen and pointer lock are both requested within
// that click; the keyboard lock follows once full screen is on. The screen's
// CRT frame goes full-screen (not the canvas, whose 640x240 pixels would be
// letterboxed at 8:3); CSS keeps the picture at 4:3 inside it.
function enterExclusive(m) {
  if (KEYBOARD_LOCK) {
    m.canvas.parentElement.requestFullscreen({ navigationUI: "hide" })
      .then(() => navigator.keyboard.lock())
      .catch((e) => console.warn("exclusive mode: full screen / keyboard lock refused", e));
  }
  m.canvas.requestPointerLock();
}
document.addEventListener("fullscreenchange", () => {
  const fs = document.fullscreenElement;
  // Leaving full screen (the browser's long-press Esc) leaves exclusive mode too.
  if (!fs && document.pointerLockElement && !releasing) release();
  // If the mouse capture didn't take during the switch, ask again now (allowed in full screen).
  const canvas = fs && fs.querySelector("canvas");
  if (canvas && !document.pointerLockElement) canvas.requestPointerLock();
});
function showNotice(m, html, buttons = [], ms = 0) {
  clearTimeout(m.noticeTimer);
  m.notice.innerHTML = html;
  m.notice.classList.toggle("toast", buttons.length === 0);
  for (const [label, action, secondary] of buttons) {
    const b = document.createElement("button");
    b.textContent = label;
    if (secondary) b.className = "secondary";
    b.addEventListener("click", (e) => { e.stopPropagation(); action(); });
    m.notice.append(b);
  }
  m.notice.hidden = false;
  if (ms) m.noticeTimer = setTimeout(() => { m.notice.hidden = true; }, ms);
}
function capture(slot) {
  const m = machines[slot];
  if (!net || !net.is_on(slot) || document.pointerLockElement === m.canvas) return;
  setFocus(slot);
  if (local.get("icon-emu.capture-explained")) { enterExclusive(m); return; }
  showNotice(m,
    `<div><b>Capture keyboard and mouse?</b></div>
     <div>Your keystrokes go to this machine, the mouse moves its trackball, and the mouse buttons are its two ACTION keys.</div>
     <div>${RELEASE_HINT}</div>`,
    [["Capture", () => {
      local.set("icon-emu.capture-explained", "1");
      m.notice.hidden = true;
      enterExclusive(m);
    }], ["Not now", () => { m.notice.hidden = true; }, true]]);
}
document.addEventListener("pointerlockchange", () => {
  const locked = document.pointerLockElement;
  machines.forEach((m) => {
    const on = m.canvas === locked;
    m.root.classList.toggle("captured", on);
    if (on) showNotice(m, `Keyboard and mouse captured. ${RELEASE_HINT}`, [], 3000);
    else if (m.notice.classList.contains("toast")) m.notice.hidden = true;
  });
  if (!locked) {
    releaseAll();
    // The browser let go of the mouse (Esc, or switching windows): leave full screen too.
    if (document.fullscreenElement && !releasing) release();
    // Firefox and Safari release on Esc by themselves: say what still works.
    if (!releasing && !KEYBOARD_LOCK && machines[focus]) {
      showNotice(machines[focus], "Mouse released (this browser always does on Esc). Your keys still go to this ICON: <b>Ctrl+[</b> types Esc. Click the screen to capture the mouse again.", [], 5000);
    }
  }
});

// ---- Trackball (while captured)
let tbAcc = [0, 0];
document.addEventListener("mousemove", (e) => {
  const locked = document.pointerLockElement;
  if (!net || !locked) return;
  const slot = slotOf(locked);
  if (slot < 0) return;
  tbAcc[0] += e.movementX; tbAcc[1] += e.movementY;
  const dx = Math.trunc(tbAcc[0]), dy = Math.trunc(tbAcc[1]);
  if (dx || dy) { net.trackball(slot, dx, dy); tbAcc = [tbAcc[0] - dx, tbAcc[1] - dy]; }
});
// While captured, the mouse buttons are the two ACTION keys.
document.addEventListener("mousedown", (e) => {
  const locked = document.pointerLockElement;
  if (!net || !locked) return;
  const slot = slotOf(locked);
  if (slot < 0) return;
  send(slot, e.button === 2 ? 0x52 : 0x45);
});
document.addEventListener("mouseup", (e) => {
  const locked = document.pointerLockElement;
  if (!net || !locked) return;
  const slot = slotOf(locked);
  if (slot < 0) return;
  send(slot, (e.button === 2 ? 0x52 : 0x45) | 0x80);
});
document.addEventListener("contextmenu", (e) => { if (document.pointerLockElement) e.preventDefault(); });

// ---- Sound
const RATE = 48000;
let audio = null, audioTime = 0;
function startAudio() {
  if (audio || !$("sound").checked) return;
  audio = new AudioContext({ sampleRate: RATE });
  audioTime = audio.currentTime + 0.05;
}
function pushAudio(samples) {
  if (!audio || !$("sound").checked || samples.length === 0) return;
  const buf = audio.createBuffer(1, samples.length, RATE);
  buf.copyToChannel(samples, 0);
  const src = audio.createBufferSource();
  src.buffer = buf;
  src.connect(audio.destination);
  const now = audio.currentTime;
  if (audioTime < now || audioTime > now + 0.3) audioTime = now + 0.05;
  src.start(audioTime);
  audioTime += buf.duration;
}
$("sound").addEventListener("change", () => { if ($("sound").checked) startAudio(); });

// ---- MIDI keyboards (Web MIDI: Chrome, Edge and Firefox; the browser asks
// first). Every one connected plays into the machine that has the keys.
let midi = null, midiSlot = 0;
function midiRelease() {
  // All notes off, on every channel: the keys' release won't reach it.
  for (let ch = 0; ch < 16; ch++) net?.midi_in(midiSlot, new Uint8Array([0xb0 | ch, 123, 0]));
}
function midiPlayed(e) {
  if (!net || !$("midi").checked) return;
  if (focus !== midiSlot) { midiRelease(); midiSlot = focus; }
  net.midi_in(focus, e.data);
}
function listenToMidi() { for (const i of midi.inputs.values()) i.onmidimessage = midiPlayed; }
async function setMidi(on) {
  if (!on) { midiRelease(); return; }
  try {
    midi ??= await navigator.requestMIDIAccess();
    midi.onstatechange = (e) => { if (e.port.state === "disconnected") midiRelease(); listenToMidi(); };
    listenToMidi();
  } catch {
    $("midi").checked = false; // refused
  }
}
$("midi-label").hidden = !navigator.requestMIDIAccess;
$("midi").addEventListener("change", () => setMidi($("midi").checked));

// ---- Screenshots and recording: each machine's picture at its 4:3 shape,
// 1280 x 960 so every ICON pixel stays sharp. They work as in the desktop
// apps; here a file goes to the browser's downloads, and the browser's own
// recorder makes the video (MP4 where it can, else WebM).
const SHOT_W = 1280, SHOT_H = 960, BAR_H = 48;
let recording = null; // { slot, recorder, canvas, ctx, dest, time, since }
$("shot-stamp").checked = local.get("icon-emu.shot-stamp") !== "0";
$("shot-stamp").addEventListener("change", () => local.set("icon-emu.shot-stamp", $("shot-stamp").checked ? "1" : "0"));

function machineName(slot) { return slot === FS ? KINDS.lexicon.title : `${KINDS[machines[slot].kind].title} ${slot}`; }
function timeNow() {
  const d = new Date(), p = (n) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}:${p(d.getSeconds())}`;
}
function saveBlob(blob, name) {
  const a = document.createElement("a");
  a.href = URL.createObjectURL(blob);
  a.download = name;
  a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 60000);
}
function sharpCanvas(h) {
  const c = document.createElement("canvas");
  c.width = SHOT_W;
  c.height = h;
  const ctx = c.getContext("2d", { alpha: false });
  ctx.imageSmoothingEnabled = false;
  return [c, ctx];
}
function screenshotBlob(slot, at) {
  const stamp = $("shot-stamp").checked;
  const [c, ctx] = sharpCanvas(SHOT_H + (stamp ? BAR_H : 0));
  ctx.drawImage(machines[slot].canvas, 0, 0, SHOT_W, SHOT_H);
  if (stamp) {
    ctx.fillStyle = "#121214";
    ctx.fillRect(0, SHOT_H, SHOT_W, BAR_H);
    ctx.font = "24px ui-monospace, Menlo, Consolas, monospace";
    ctx.textBaseline = "middle";
    ctx.fillStyle = "#e8e8e8";
    ctx.fillText(machineName(slot), 12, SHOT_H + BAR_H / 2);
    ctx.fillStyle = "#9a9aa0";
    ctx.textAlign = "right";
    ctx.fillText(at, SHOT_W - 12, SHOT_H + BAR_H / 2);
  }
  return new Promise((ok, no) => c.toBlob((b) => (b ? ok(b) : no(new Error("no picture"))), "image/png"));
}
function mediaNote(slot, text) {
  const m = machines[slot];
  m.mediaNote.textContent = text;
  clearTimeout(m.mediaTimer);
  m.mediaTimer = setTimeout(() => { m.mediaNote.textContent = ""; }, 6000);
}
async function copyScreenshot(slot) {
  try {
    // The promise goes in as it is: Safari only allows a copy begun in the click.
    await navigator.clipboard.write([new ClipboardItem({ "image/png": screenshotBlob(slot, timeNow()) })]);
    mediaNote(slot, "Screenshot copied");
  } catch {
    mediaNote(slot, "This browser didn't allow the copy. Use Save screenshot.");
  }
}
async function saveScreenshot(slot) {
  const at = timeNow(), name = `${machineName(slot)} ${at.replaceAll(":", ".")}.png`;
  saveBlob(await screenshotBlob(slot, at), name);
  mediaNote(slot, `Saved ${name}`);
}
const VIDEO_TYPES = ["video/mp4;codecs=avc1.640028,mp4a.40.2", "video/mp4", "video/webm;codecs=vp9,opus", "video/webm"];
function startRecording(slot) {
  const type = window.MediaRecorder && VIDEO_TYPES.find((t) => MediaRecorder.isTypeSupported(t));
  if (!type) return mediaNote(slot, "This browser can't record video.");
  const [canvas, ctx] = sharpCanvas(SHOT_H);
  ctx.drawImage(machines[slot].canvas, 0, 0, SHOT_W, SHOT_H);
  // Its own sound only, recorded even with the page's sound off.
  const sound = new AudioContext({ sampleRate: RATE });
  const dest = sound.createMediaStreamDestination();
  const stream = new MediaStream([...canvas.captureStream(60).getVideoTracks(), ...dest.stream.getAudioTracks()]);
  const recorder = new MediaRecorder(stream, { mimeType: type, videoBitsPerSecond: 12_000_000, audioBitsPerSecond: 128_000 });
  const name = `${machineName(slot)} ${timeNow().replaceAll(":", ".")}.${type.startsWith("video/mp4") ? "mp4" : "webm"}`;
  const parts = [];
  recorder.ondataavailable = (e) => { if (e.data.size) parts.push(e.data); };
  recorder.onerror = (e) => mediaNote(slot, `Recording failed: ${e.error?.message || "unknown error"}`);
  recorder.onstop = () => {
    sound.close();
    if (parts.length) {
      saveBlob(new Blob(parts, { type: type.split(";")[0] }), name);
      mediaNote(slot, `Saved ${name}`);
    }
  };
  recorder.start(1000);
  recording = { slot, recorder, ctx, sound, dest, time: 0, since: performance.now() };
  showRecording();
}
function stopRecording() {
  const r = recording;
  if (!r) return;
  recording = null;
  r.recorder.stop();
  showRecording();
}
function recordFrame() {
  const { slot, ctx, sound, dest } = recording;
  ctx.drawImage(machines[slot].canvas, 0, 0, SHOT_W, SHOT_H);
  const samples = net.recorded_audio();
  if (samples.length) {
    const buf = sound.createBuffer(1, samples.length, RATE);
    buf.copyToChannel(samples, 0);
    const src = sound.createBufferSource();
    src.buffer = buf;
    src.connect(dest);
    const now = sound.currentTime;
    if (recording.time < now || recording.time > now + 0.3) recording.time = now + 0.05;
    src.start(recording.time);
    recording.time += buf.duration;
  }
  showRecording();
}
// The Record buttons: the recorded machine's counts and stops it.
function showRecording() {
  const s = recording ? Math.floor((performance.now() - recording.since) / 1000) : 0;
  machines.forEach((m, slot) => {
    const mine = recording?.slot === slot, on = !!net?.is_on(slot);
    const text = mine ? `■ Stop ${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}` : "● Record";
    if (m.recordBtn.textContent !== text) m.recordBtn.textContent = text;
    m.recordBtn.classList.toggle("recording", mine);
    m.recordBtn.disabled = !mine && (!on || !!recording);
    m.copyBtn.disabled = m.saveBtn.disabled = !on;
  });
}
function mediaStrip(slot) {
  const m = machines[slot], strip = document.createElement("div");
  strip.className = "media";
  const add = (text, title, act) => {
    const b = document.createElement("button");
    b.type = "button";
    b.textContent = text;
    b.title = title;
    b.disabled = true;
    b.addEventListener("click", (e) => { e.stopPropagation(); act(); b.blur(); });
    strip.append(b);
    return b;
  };
  m.copyBtn = add("Copy screenshot", "Copy a picture of this screen to the clipboard", () => copyScreenshot(slot));
  m.saveBtn = add("Save screenshot", "Save a picture of this screen as a PNG", () => saveScreenshot(slot));
  m.recordBtn = add("● Record", "Record this machine's screen and sound as a video; click again to stop", () => (recording ? stopRecording() : startRecording(slot)));
  m.mediaNote = document.createElement("span");
  strip.append(m.mediaNote);
  return strip;
}

// ---- Hard disk persistence (IndexedDB, this browser only)
function idb() {
  return new Promise((resolve, reject) => {
    const req = indexedDB.open("icon-emu", 1);
    req.onupgradeneeded = () => req.result.createObjectStore("disks");
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error);
  });
}
async function idbPut(key, value) {
  const db = await idb();
  await new Promise((res, rej) => {
    const tx = db.transaction("disks", "readwrite");
    tx.objectStore("disks").put(value, key);
    tx.oncomplete = res; tx.onerror = () => rej(tx.error);
  });
}
async function idbGet(key) {
  // Some browsers leave the open request pending (blocked storage), so give up after a while.
  const timeout = new Promise((_, rej) => setTimeout(() => rej(new Error("IndexedDB timed out")), 3000));
  const db = await Promise.race([idb(), timeout]);
  return new Promise((res, rej) => {
    const req = db.transaction("disks").objectStore("disks").get(key);
    req.onsuccess = () => res(req.result); req.onerror = () => rej(req.error);
  });
}
function showHd(note) {
  $("hd-name").textContent = hardDisk
    ? `${hardDisk.name} (${(hardDisk.data.length / 1048576).toFixed(1)} MB)${note ? " · " + note : ""}`
    : "no hard disk";
}
function syncHd() {
  if (net && net.is_on(FS) && hardDisk && net.take_hard_disk_dirty()) {
    hardDisk.data = net.hard_disk_image();
    return true;
  }
  return false;
}
async function saveHd() {
  if (syncHd()) {
    await idbPut("fileserver-hd", hardDisk);
    showHd("saved " + new Date().toLocaleTimeString());
  }
}
setInterval(() => { saveHd().catch(console.error); }, 5000);
document.addEventListener("visibilitychange", () => { if (document.hidden) saveHd(); });

$("hd-new").addEventListener("click", () => {
  if (hardDisk && !confirm("Replace the current hard disk with a blank 10 MB disk?")) return;
  hardDisk = { name: "lexicon-10mb.img", data: blank_hard_disk_10mb() };
  idbPut("fileserver-hd", hardDisk);
  showHd(net && net.is_on(FS) ? "attached at next power-on" : "");
  frefresh();
});
// A factory-formatted 64 MB drive: blocks written by hdformat/fdisk/dinit on
// the emulated LEXICON, stored sparsely ("ICONHD64", size, then u32 block +
// 512 bytes per non-zero block). Built by scripts/prep-64mb.txt.
$("hd-new64").addEventListener("click", async () => {
  if (hardDisk && !confirm("Replace the current hard disk with a blank 64 MB disk?")) return;
  const res = await fetch("rom/hd64-factory.bin");
  if (!res.ok) { alert("hd64-factory.bin is missing: run scripts/prep-64mb.txt (see docs/INSTALL.md)"); return; }
  const t = new Uint8Array(await res.arrayBuffer());
  const v = new DataView(t.buffer);
  const data = new Uint8Array(v.getUint32(8, true));
  for (let o = 12; o + 516 <= t.length; o += 516) data.set(t.subarray(o + 4, o + 516), v.getUint32(o, true) * 512);
  hardDisk = { name: "lexicon-64mb.img", data };
  idbPut("fileserver-hd", hardDisk);
  showHd(net && net.is_on(FS) ? "attached at next power-on" : "");
  frefresh();
});
$("hd-load").addEventListener("change", async (e) => {
  const file = e.target.files[0];
  if (!file) return;
  hardDisk = { name: file.name, data: new Uint8Array(await file.arrayBuffer()) };
  idbPut("fileserver-hd", hardDisk);
  showHd(net && net.is_on(FS) ? "attached at next power-on" : "");
  frefresh();
  e.target.value = "";
});
$("hd-download").addEventListener("click", () => {
  syncHd();
  if (!hardDisk) return;
  const url = URL.createObjectURL(new Blob([hardDisk.data], { type: "application/octet-stream" }));
  const a = document.createElement("a");
  a.href = url;
  a.download = hardDisk.name;
  a.click();
  URL.revokeObjectURL(url);
});

// ---- Floppy
$("floppy").addEventListener("change", async (e) => {
  const file = e.target.files[0];
  if (!file) return;
  syncFloppy();
  if (floppy) lastFloppy = floppy;
  insertFloppy({ name: file.name, data: new Uint8Array(await file.arrayBuffer()) });
  e.target.value = "";
});
// What QNX wrote to the diskette lives in the emulator; copy it back first.
function syncFloppy() {
  if (floppy && net && net.is_on(FS)) {
    const data = net.floppy_image();
    if (data.length) floppy.data = data;
  }
}
let lastFloppy = null; // the diskette most recently ejected, still downloadable
function insertFloppy(f) {
  floppy = f;
  $("floppy-name").textContent = f.name;
  $("slot0").classList.add("loaded");
  if (net && net.is_on(FS)) {
    try { net.insert_floppy(f.data); } catch (err) { alert(err); }
  }
  frefresh();
}
$("floppy-new").addEventListener("click", () => {
  syncFloppy();
  if (floppy) lastFloppy = floppy;
  insertFloppy({ name: "blank-640k.img", data: blank_floppy_640k() });
});
$("floppy-download").addEventListener("click", () => {
  syncFloppy();
  const f = floppy || lastFloppy;
  if (!f) { alert("No diskette to download."); return; }
  const url = URL.createObjectURL(new Blob([f.data], { type: "application/octet-stream" }));
  const a = document.createElement("a");
  a.href = url;
  a.download = f.name;
  a.click();
  URL.revokeObjectURL(url);
});
$("eject").addEventListener("click", () => {
  syncFloppy();
  if (floppy) lastFloppy = floppy;
  floppy = null;
  $("floppy-name").textContent = "no diskette";
  $("slot0").classList.remove("loaded");
  if (net && net.is_on(FS)) net.eject_floppy();
  frefresh();
});

// ---- Power
function localTime() { return Date.now() / 1000 - new Date().getTimezoneOffset() * 60; }
function power(slot) {
  if (!net) return;
  startAudio();
  const m = machines[slot];
  if (net.is_on(slot)) {
    if (recording?.slot === slot) stopRecording();
    if (slot === FS) syncFloppy();
    if (slot === FS && hardDisk) { syncHd(); idbPut("fileserver-hd", hardDisk); }
    net.power_off(slot);
    filesPowerChanged();
    if (slot === FS) { $("paper-out").classList.remove("show"); showPrinter(); }
    m.power.classList.remove("on");
    m.ctx.fillRect(0, 0, m.canvas.width, m.canvas.height);
    m.status.textContent = "off";
    showRecording();
    return;
  }
  try {
    net.power_on(slot, localTime());
  } catch {
    alert(`Load a boot ROM for the ${KINDS[m.kind].label} first (top of the page).`);
    return;
  }
  if (slot === FS) {
    if (floppy) net.insert_floppy(floppy.data);
    if (hardDisk) net.attach_hard_disk(hardDisk.data);
  }
  m.power.classList.add("on");
  m.power.blur();
  showRecording();
  filesPowerChanged();
  if (slot === FS) showPrinter();
  setFocus(slot);
}

// ---- Nodes: add workstations of any emulated kind, or remove the last one while it is off
function saveNodes() { local.set("icon-emu.nodes", JSON.stringify(machines.slice(1).map((m) => m.kind))); }
function addNode(kind) {
  if (!net) return;
  const slot = machines.length;
  if (net.slots() <= slot) net.add_node(kind);
  addMachine(slot, kind);
  nvMark(slot);
  saveNodes();
  layoutBus();
}
for (const [kind, k] of Object.entries(KINDS)) {
  if (!k.node) continue;
  const b = document.createElement("button");
  b.textContent = `Add ${k.label} node`;
  b.addEventListener("click", () => addNode(kind));
  $("node-remove").before(b);
}
$("node-remove").addEventListener("click", () => {
  const slot = machines.length - 1;
  if (!net || slot <= 1) return;
  if (net.is_on(slot)) { alert(`Power off node ${15 + slot} first.`); return; }
  net.remove_last_node();
  machines.pop().root.remove();
  local.del(NV_KEY(slot));
  if (focus === slot) setFocus(FS);
  saveNodes();
  layoutBus();
});

// The bus trunk runs down to the last row of workstations.
function layoutBus() {
  const last = machines[machines.length - 1].root;
  $("bus").style.setProperty("--trunk", `${Math.max(6, last.offsetTop - 16)}px`);
}
window.addEventListener("resize", layoutBus);

// ---- Boot ROMs: chosen by the viewer and kept in this browser (IndexedDB), so
// they never have to be published with the page. One ROM can serve every
// machine kind ("Use the same ROM for all devices"), or each kind gets its own.
// The 32 KB image is the two 16 KB EPROMs interleaved: 5053-1 holds the even
// bytes, 5053-2 the odd.
// Known dumps, by SHA-1 of the 32 KB interleaved image.
const KNOWN_ROMS = {
  "5d7f7b173f599edf1f0e8655852c3adafa61fd89": "stock 5053 ISS 2",
  "3750cf6f203fe1a167b853e36d30114701b039eb": "Rel 2.11 (200-503/504-000) · workstations need system software 4.10.05",
};
const roms = { shared: null }; // { name, data, builtin? } per kind, plus "shared"
let sameRom = local.get("icon-emu.same-rom") !== "0";
const romRows = { shared: $("rom-shared") };
for (const [kind, k] of Object.entries(KINDS)) {
  if (k.bundled) continue;
  const row = $("rom-row-template").content.firstElementChild.cloneNode(true);
  row.querySelector(".label").textContent = `${k.label} ROM`;
  row.hidden = sameRom;
  $("rom-bar").append(row);
  romRows[kind] = row;
}
$("rom-bar").append($("ram-row"));
async function sha1(data) {
  const h = new Uint8Array(await crypto.subtle.digest("SHA-1", data));
  return Array.from(h, (b) => b.toString(16).padStart(2, "0")).join("");
}
function effectiveRom(kind) { return sameRom ? roms.shared : roms[kind] || roms.shared; }
async function describe(r) {
  let tag = "";
  try { tag = " · " + (KNOWN_ROMS[await sha1(r.data)] || "custom"); } catch {}
  return r.name + tag;
}
async function showRoms(note) {
  $("rom-same").checked = sameRom;
  $("rom-note").textContent = note || "";
  const missing = ROM_KINDS.some((k) => !effectiveRom(k));
  $("rom-bar").classList.toggle("missing", missing);
  for (const [key, row] of Object.entries(romRows)) {
    row.hidden = (key === "shared") !== sameRom;
    const r = roms[key];
    row.querySelector(".forget").hidden = !r || r.builtin;
    row.querySelector(".name").textContent = r ? await describe(r)
      : key === "shared" ? (sameRom ? "none loaded. Choose the ICON boot ROM to start." : "none")
      : roms.shared ? `none of its own: using ${roms.shared.name}` : "none loaded";
  }
  showRam();
}

// ---- Memory: 512 KB, or the CEMCORP 1 MB upgrade card, which only the
// Rel 2.11 ROM drives (it programs the card's port and the chip selects).
const REL_2_11 = "3750cf6f203fe1a167b853e36d30114701b039eb";
let ramKb = local.get("icon-emu.ram-kb") === "1024" ? 1024 : 512;
async function showRam() {
  $("ram").value = String(ramKb);
  const note = $("ram-note");
  let other = [];
  if (ramKb === 1024) {
    for (const kind of ROM_KINDS) {
      const r = effectiveRom(kind);
      if (r && (await sha1(r.data)) !== REL_2_11) other.push(KINDS[kind].label);
    }
  }
  note.classList.toggle("warn", other.length > 0);
  note.textContent = other.length
    ? `1 MB needs the Rel 2.11 boot ROM: the ${other.join(" and ")} ROM can't use the card and won't boot.`
    : "1 MB needs the Rel 2.11 boot ROM; the 5053 ISS 2 ROM can't use the card.";
  if (ramKb === 1024 && !other.length) note.textContent += " Takes effect at each machine's next power-on.";
}
$("ram").addEventListener("change", (e) => {
  ramKb = e.target.value === "1024" ? 1024 : 512;
  local.set("icon-emu.ram-kb", String(ramKb));
  if (net) net.set_ram_kb(ramKb);
  showRam();
});
// Hand the current ROMs to the emulator; running machines keep theirs until power-off.
function applyRoms() {
  let running = false;
  for (const kind of ROM_KINDS) {
    const r = effectiveRom(kind);
    if (r) net.set_rom(kind, r.data);
    running ||= machines.some((m, i) => m.kind === kind && net.is_on(i));
  }
  return running ? "takes effect at each machine's next power-on" : "";
}
async function readRomFiles(fileList) {
  const files = [...fileList].sort((a, b) => a.name.localeCompare(b.name));
  if (files.length === 0) return null;
  const parts = await Promise.all(files.map(async (f) => new Uint8Array(await f.arrayBuffer())));
  if (parts.length === 1 && parts[0].length === 0x8000) return { name: files[0].name, data: parts[0] };
  if (parts.length === 2 && parts.every((p) => p.length === 0x4000)) {
    // Sorted by name, so "...-1" / "part1" (even bytes) comes first.
    const data = new Uint8Array(0x8000);
    for (let i = 0; i < 0x4000; i++) { data[2 * i] = parts[0][i]; data[2 * i + 1] = parts[1][i]; }
    return { name: `${files[0].name} + ${files[1].name}`, data };
  }
  alert("Expected one 32 KB ROM image, or the two 16 KB EPROM dumps (select both at once).");
  return null;
}
for (const [key, row] of Object.entries(romRows)) {
  row.querySelector(".load").addEventListener("change", async (e) => {
    const r = await readRomFiles(e.target.files);
    e.target.value = "";
    if (!r) return;
    roms[key] = r;
    try { await idbPut("rom:" + key, r); } catch {}
    showRoms(applyRoms());
  });
  row.querySelector(".forget").addEventListener("click", async () => {
    roms[key] = null;
    try { await idbPut("rom:" + key, null); } catch {}
    showRoms("forgotten: it will be asked for again next time");
  });
}
// The Rel 2.11 ROM, donated by vintagecomputer.ca and kept in the project's
// rom-rel2.11 release; the site carries a copy (release files can't be fetched
// cross-origin). It becomes the shared ROM, as if loaded by hand.
$("rom-download").addEventListener("click", async () => {
  const b = $("rom-download");
  b.disabled = true;
  b.textContent = "Downloading…";
  try {
    const res = await fetch("rom/icon1_rom_rel2.11_combined.bin", { cache: "no-cache" });
    if (!res.ok) throw new Error(`HTTP ${res.status}`);
    const data = new Uint8Array(await res.arrayBuffer());
    if (data.length !== 0x8000 || (await sha1(data)) !== REL_2_11) throw new Error("the file is not the Rel 2.11 ROM");
    roms.shared = { name: "donated by vintagecomputer.ca", data };
    try { await idbPut("rom:shared", roms.shared); } catch {}
    if (!sameRom) {
      sameRom = true;
      local.set("icon-emu.same-rom", "1");
    }
    showRoms(applyRoms() || "downloaded; kept in this browser");
  } catch (e) {
    alert(`Couldn't download the ROM: ${e.message}. You can get it from the rom-rel2.11 release and use Load ROM….`);
  } finally {
    b.disabled = false;
    b.textContent = "Download ROM";
  }
});
$("rom-same").addEventListener("change", (e) => {
  sameRom = e.target.checked;
  local.set("icon-emu.same-rom", sameRom ? "1" : "0");
  showRoms(applyRoms());
});

// ---- Files: copy files between this computer and the ICON's disks (the
// qnx2fs crate, inside the emulator). The diskette can be changed at any time:
// take it out, edit it, put it back, as when swapping diskettes. The hard disk
// only while every machine is off: the fileserver caches it, and a running
// workstation may be mid-way through using it.
const fl = { src: null, path: "/", edit: false, open: null, sel: null, entries: null }; // open: the file in the editor; sel: the selected entry
// Standalone: disk images opened from this computer, worked on without any
// machine. Each is { id, name, data, dirty }. They live only in this page.
const images = [];
let nextImageId = 1;
const skey = (s) => `${s.kind}:${s.id || 0}:${s.offset}`;
const fstatus = (msg, err = false) => { $("files-status").textContent = msg; $("files-status").classList.toggle("err", err); };
const enote = (msg, err = false) => { $("ed-note").textContent = msg; $("ed-note").classList.toggle("err", err); };
const anyOn = () => !!net && machines.some((m, i) => net.is_on(i));
function hdImage() {
  syncHd();
  if (!hardDisk.normalized) { hardDisk.data = normalize_hard_disk(hardDisk.data); hardDisk.normalized = true; }
  return hardDisk.data;
}
const imageOf = (src) => images.find((i) => i.id === src.id);
function fimage(src) {
  if (src.kind === "fd") { syncFloppy(); return floppy.data; }
  if (src.kind === "img") return imageOf(src).data;
  return hdImage();
}
function fsources() {
  const out = [];
  if (floppy) for (const v of JSON.parse(disk_volumes(floppy.data))) out.push({ kind: "fd", offset: v.offset, label: "Diskette" });
  if (hardDisk) for (const v of JSON.parse(disk_volumes(hdImage()))) out.push({ kind: "hd", offset: v.offset, label: `Hard disk, ${v.label}` });
  for (const img of images) {
    const vols = JSON.parse(disk_volumes(img.data));
    for (const v of vols) {
      const label = `${img.name}${v.label === "whole disk" ? "" : ", " + v.label}${img.dirty ? " (changed)" : ""}`;
      out.push({ kind: "img", id: img.id, offset: v.offset, label });
    }
    // Keep an image with no QNX files in the menu, so it can be closed.
    if (!vols.length) out.push({ kind: "img", id: img.id, offset: -1, label: `${img.name} (no ICON files)` });
  }
  return out;
}
// Why the selected disk can't be changed right now, or "" if it can.
function readOnlyReason(src = fl.src) {
  if (src && src.kind === "hd" && anyOn()) return "The hard disk can only be changed while every machine is off.";
  return "";
}
// Apply a change to the selected disk: `edit(image) -> new image`.
function fedit(edit) { fedit_on(fl.src, edit); }
// The same for any disk in the menu.
function fedit_on(src, edit) {
  const why = readOnlyReason(src);
  if (why) throw new Error(why);
  const data = edit(fimage(src));
  if (src.kind === "img") {
    const img = imageOf(src);
    img.data = data;
    img.dirty = true;
  } else if (src.kind === "fd") {
    floppy.data = data;
    if (net && net.is_on(FS)) net.insert_floppy(data);
  } else {
    hardDisk.data = data;
    idbPut("fileserver-hd", hardDisk);
    showHd("changed in Files");
  }
}
const fjoin = (dir, name) => (dir === "/" ? "/" : dir + "/") + name;
function fbutton(label, onclick) {
  const b = document.createElement("button");
  b.textContent = label;
  b.addEventListener("click", onclick);
  return b;
}
// Icons for the file manager (inline SVG, so they need no files).
const ICONS = {
  folder: '<svg class="fm-ico" viewBox="0 0 20 20"><path d="M2 5.5A1.5 1.5 0 0 1 3.5 4h4l1.6 1.8h7.4A1.5 1.5 0 0 1 18 7.3v7.7a1.5 1.5 0 0 1-1.5 1.5h-13A1.5 1.5 0 0 1 2 15z" fill="#e8b84a" stroke="#b8862a"/><path d="M2 8h16" stroke="#c99a35"/></svg>',
  folderOpen: '<svg class="fm-ico" viewBox="0 0 20 20"><path d="M2 5.5A1.5 1.5 0 0 1 3.5 4h4l1.6 1.8h7A1.5 1.5 0 0 1 17.6 7.3V9H5.2L2 16z" fill="#d9a63c" stroke="#b8862a"/><path d="M5 9h14l-3 7.5H2z" fill="#f2c95f" stroke="#b8862a" stroke-linejoin="round"/></svg>',
  text: '<svg class="fm-ico" viewBox="0 0 20 20"><path d="M4.5 2h7.5l4 4v11.5a.5.5 0 0 1-.5.5h-11a.5.5 0 0 1-.5-.5v-15a.5.5 0 0 1 .5-.5z" fill="#fff" stroke="#7d8a9c"/><path d="M12 2v4h4" fill="#e6eaf0" stroke="#7d8a9c"/><path d="M6.5 9h7M6.5 11.5h7M6.5 14h5" stroke="#4f7fd1" stroke-width="1.2"/></svg>',
  file: '<svg class="fm-ico" viewBox="0 0 20 20"><path d="M4.5 2h7.5l4 4v11.5a.5.5 0 0 1-.5.5h-11a.5.5 0 0 1-.5-.5v-15a.5.5 0 0 1 .5-.5z" fill="#eef1f5" stroke="#7d8a9c"/><path d="M12 2v4h4" fill="#dfe4eb" stroke="#7d8a9c"/><rect x="6.5" y="9" width="7" height="5.5" rx="1" fill="#9aa6b6"/></svg>',
  floppy: '<svg class="fm-ico" viewBox="0 0 20 20"><rect x="2.5" y="2.5" width="15" height="15" rx="1.5" fill="#3d4f6b" stroke="#24324a"/><rect x="5.5" y="2.5" width="9" height="5.5" fill="#cfd6e0"/><rect x="11.5" y="3.5" width="2" height="3.5" fill="#3d4f6b"/><rect x="5" y="11" width="10" height="6.5" fill="#f4f6f9"/></svg>',
  hd: '<svg class="fm-ico" viewBox="0 0 20 20"><rect x="2" y="5" width="16" height="10" rx="2" fill="#aeb8c6" stroke="#5d6878"/><circle cx="14.5" cy="12" r="1.2" fill="#3fbf4f"/><path d="M4.5 12h6" stroke="#5d6878" stroke-width="1.2"/></svg>',
};
const fl_expanded = new Set();  // folders opened in the tree
const fl_collapsed = new Set(); // folders closed in the tree, even on the way to the open folder
function icon(kind) {
  const span = document.createElement("span");
  span.className = "fm-item";
  span.innerHTML = ICONS[kind];
  return span;
}
function fselect(name) {
  fl.sel = name;
  for (const tr of $("files-table").rows) tr.classList.toggle("sel", tr.dataset.name === name);
  const e = fl.entries && fl.entries.find((x) => x.name === name);
  $("files-download").disabled = !e || e.dir;
  $("files-copy").disabled = !e;
}
function fgo(path) {
  // Show the folder you go to: open it and every folder above it.
  for (let p = path; p !== "/" && p; p = p.replace(/\/[^/]*$/, "") || "/") fl_collapsed.delete(p);
  fl.path = path;
  fl.sel = null;
  frefresh();
}
function frefresh() {
  if (!$("files-panel").open) return;
  const srcs = fsources();
  const sel = $("files-src");
  const key = skey;
  const keep = fl.src && srcs.find((s) => key(s) === key(fl.src));
  if (!keep) { fl.path = "/"; fl_expanded.clear(); fl_collapsed.clear(); }
  fl.src = keep || srcs[0] || null;
  sel.replaceChildren(...srcs.map((s) => new Option(s.label, key(s), false, fl.src && key(s) === key(fl.src))));
  sel.hidden = srcs.length === 0;
  $("files-edit").setAttribute("aria-pressed", String(fl.edit));
  $("files-edit").textContent = fl.edit ? "Done editing" : "Edit";
  const table = $("files-table");
  const tree = $("files-tree");
  table.replaceChildren();
  tree.replaceChildren();
  $("files-path").replaceChildren();
  $("files-empty").hidden = true;
  $("files-download").disabled = true;
  $("files-copy").disabled = true;
  $("files-up").disabled = !fl.src || fl.path === "/";
  $("files-save-img").disabled = $("files-close-img").disabled = !fl.src || fl.src.kind !== "img";
  if (fl.src && fl.src.offset < 0) {
    fl.entries = null;
    fstatus("This image has no ICON (QNX 2) filesystem: it may be blank, or another computer's disk.", true);
    return;
  }
  if (!fl.src) {
    fl.entries = null;
    fstatus(floppy || hardDisk
      ? "No ICON (QNX) files found. A diskette must be formatted for the ICON: New blank gives you one."
      : "Insert a diskette (New blank gives an empty one), add a hard disk, or use Open image… to work on a disk image from your computer.");
    return;
  }
  let view;
  try { view = JSON.parse(disk_view(fimage(fl.src), fl.src.offset, fl.path, JSON.stringify([...fl_expanded]))); }
  catch (e) { fl.path = "/"; fl.entries = null; fstatus(e.message, true); return; }
  fl.entries = view.entries;

  // Breadcrumbs: disk / folder / folder, each a link.
  const crumbs = $("files-path");
  const parts = fl.path.split("/").filter(Boolean);
  const link = (label, path) => {
    const a = document.createElement("a");
    a.textContent = label;
    a.addEventListener("click", () => fgo(path));
    return a;
  };
  crumbs.append(link(fl.src.kind === "fd" ? "diskette" : fl.src.kind === "img" ? imageOf(fl.src).name : "hard disk", "/"));
  parts.forEach((p, i) => {
    const sep = document.createElement("span");
    sep.className = "sep";
    sep.textContent = "/";
    crumbs.append(sep, link(p, "/" + parts.slice(0, i + 1).join("/")));
  });

  // Folder tree: the disk at the top, folders below, ▸ / ▾ to open and close.
  const addNode = (path, name, depth, deeper = true) => {
    const row = document.createElement("div");
    row.className = "fm-node" + (path === fl.path ? " current" : "");
    row.style.paddingLeft = `${4 + depth * 14}px`;
    const subs = view.tree[path];
    const open = path === "/" || (!fl_collapsed.has(path) && (fl_expanded.has(path) || fl.path === path || fl.path.startsWith(path + "/")));
    // A folder with no folders inside gets no ▸.
    const leaf = path !== "/" && (subs ? subs.length === 0 : !deeper);
    const twisty = document.createElement("span");
    twisty.className = "fm-twisty";
    twisty.textContent = leaf ? "" : open ? "▾" : "▸";
    twisty.title = leaf ? "" : open ? "Collapse" : "Expand";
    twisty.addEventListener("click", (ev) => {
      ev.stopPropagation();
      if (leaf) { fgo(path); return; }
      if (open && path !== "/") {
        fl_expanded.delete(path);
        fl_collapsed.add(path);
        if (fl.path.startsWith(path + "/")) fl.path = path; // don't hide the open folder
      } else {
        fl_collapsed.delete(path);
        fl_expanded.add(path);
      }
      frefresh();
    });
    const diskIcon = fl.src.kind === "fd" || (fl.src.kind === "img" && imageOf(fl.src).data.length <= 819200) ? "floppy" : "hd";
    const label = icon(path === "/" ? diskIcon : open ? "folderOpen" : "folder");
    label.append(name);
    row.append(twisty, label);
    row.addEventListener("click", () => fgo(path));
    tree.append(row);
    if (open && subs) for (const [n, d] of subs) addNode(path === "/" ? "/" + n : path + "/" + n, n, depth + 1, d);
  };
  addNode("/", fl.src.label, 0);

  // The list.
  const kb = (n) => `${Math.round(n / 1024)} KB`;
  const why = readOnlyReason();
  fstatus(`${view.entries.length} item${view.entries.length === 1 ? "" : "s"} · ${kb(view.free)} free of ${kb(view.total)}` + (why ? ` · read-only: ${why}` : ""));
  $("files-empty").hidden = view.entries.length > 0;
  for (const e of view.entries) {
    const tr = table.insertRow();
    tr.dataset.name = e.name;
    const name = tr.insertCell();
    const item = icon(e.dir ? "folder" : e.text ? "text" : "file");
    item.append(e.name);
    name.append(item);
    name.title = e.attrs;
    const size = tr.insertCell();
    size.className = "num";
    size.textContent = e.dir ? "" : e.size.toLocaleString();
    const date = tr.insertCell();
    date.className = "fm-date";
    date.textContent = e.date;
    const act = tr.insertCell();
    act.className = "fm-act";
    // The root bitmap is QNX's free-space map: never offered for editing or deleting.
    const system = e.name === "bitmap" && fl.path === "/";
    if (fl.edit && !system) {
      if (!e.dir && e.text) act.append(fbutton("Edit", () => fopen(e.name)));
      act.append(" ", fbutton("Delete", () => fdelete(e)));
    }
    tr.addEventListener("click", () => fselect(e.name));
    tr.addEventListener("dblclick", () => {
      if (e.dir) { fl_expanded.add(fl.path); fgo(fjoin(fl.path, e.name)); }
      else fdownload(e.name);
    });
  }
  if (fl.sel) fselect(fl.sel);
  // Watcom Pascal 3.00 (1987) blanks the screen on system 4.10: offer the one-byte fix.
  const broken = fl.path === "/util" ? JSON.parse(watcom_unfixed(fimage(fl.src), fl.src.offset)) : [];
  // Adventure Ontario (1991) divides by zero, which hangs it on an ICON2.
  const adventure = fl.path === "/oess" && adventure_unfixed(fimage(fl.src), fl.src.offset);
  $("files-notice").hidden = broken.length === 0 && !adventure;
  if (adventure) {
    $("fn-text").textContent = "ao.exe (Adventure Ontario, 1991) stops at an empty box on an ICON2 when you answer a question: it divides by zero, which only the original ICON's system lets pass. Fix changes 9 bytes, keeping permissions and dates.";
  }
  if (broken.length) {
    $("fn-text").textContent = `${broken.map((p) => p.split("/").pop()).join(" and ")} (Watcom Pascal 3.00, 1987) ${broken.length === 1 ? "shows" : "show"} a blank blue screen on ICON system 4.10, whose kernel stores the screen colours differently. Fix changes one byte, keeping permissions and dates.`;
  }
}
$("fn-fix").addEventListener("click", () => {
  try {
    if (fl.path === "/oess") {
      fedit((img) => fix_adventure(img, fl.src.offset));
      frefresh();
      fstatus("Fixed /oess/ao.exe: Adventure Ontario works on an ICON2 too.");
      return;
    }
    const before = JSON.parse(watcom_unfixed(fimage(fl.src), fl.src.offset));
    fedit((img) => fix_watcom(img, fl.src.offset));
    frefresh();
    fstatus(`Fixed ${before.join(", ")}: the screen will show again.`);
  } catch (e) { fstatus(e.message, true); }
});
function fdownload(name) {
  try {
    const data = disk_read(fimage(fl.src), fl.src.offset, fjoin(fl.path, name), $("files-text").checked);
    const url = URL.createObjectURL(new Blob([data], { type: "application/octet-stream" }));
    const a = document.createElement("a");
    a.href = url;
    a.download = name;
    a.click();
    URL.revokeObjectURL(url);
  } catch (e) { fstatus(e.message, true); }
}
function fdelete(e) {
  const path = fjoin(fl.path, e.name);
  let what = path;
  if (e.dir) {
    try {
      const n = JSON.parse(disk_count(fimage(fl.src), fl.src.offset, path));
      const parts = [];
      if (n.files) parts.push(`${n.files} file${n.files === 1 ? "" : "s"}`);
      if (n.folders) parts.push(`${n.folders} folder${n.folders === 1 ? "" : "s"}`);
      what = `the folder ${path}` + (parts.length ? ` and the ${parts.join(" and ")} in it` : " (empty)");
    } catch (err) { fstatus(err.message, true); return; }
  }
  if (!confirm(`Delete ${what}? This can't be undone.`)) return;
  try {
    fedit((img) => disk_remove(img, fl.src.offset, path, localTime()));
    if (fl.open && (fl.open.path === path || fl.open.path.startsWith(path + "/"))) fclose(true);
    frefresh();
  } catch (err) { fstatus(err.message, true); }
}

// The text editor: the file is decoded in memory (ICON line ends, Telidon
// accents, code page 437, underline codes) and saved back in the same style.
const NEWLINE_NAMES = { rs: "ICON line ends (RS)", lf: "LF line ends", crlf: "CR LF line ends" };
const ACCENT_NAMES = { telidon: "ICON accents (Telidon)", cp437: "IBM PC accents (code page 437)" };
function fopen(name) {
  if (fl.open && fl.open.dirty && !confirm(`Discard your changes to ${fl.open.path}?`)) return;
  const path = fjoin(fl.path, name);
  let t;
  try { t = JSON.parse(text_open(fimage(fl.src), fl.src.offset, path)); }
  catch (e) { fstatus(e.message, true); return; }
  if (t.binary) { fstatus(`${name} isn't a text file (${t.size.toLocaleString()} bytes); use Download instead.`, true); return; }
  fl.open = { src: fl.src, path, dirty: false };
  $("ed-name").textContent = path;
  $("ed-text").value = t.text;
  $("ed-newline").value = t.newline;
  $("ed-accents").value = t.accents;
  $("files-editor").hidden = false;
  const why = readOnlyReason(fl.src);
  $("ed-text").readOnly = !!why;
  $("ed-save").disabled = !!why;
  let note = `${t.size.toLocaleString()} bytes · ${NEWLINE_NAMES[t.newline]} · ${ACCENT_NAMES[t.accents]}.`;
  if (!t.exact) note += " Careful: this file mixes conventions (for example two kinds of line end), so saving it will change bytes you didn't edit.";
  if (why) note += " Read-only: " + why;
  enote(note, !t.exact);
  $("ed-text").focus();
}
// A machine went on or off: the hard disk may have become read-only, or writable.
function filesPowerChanged() {
  frefresh();
  if (!fl.open) return;
  const why = readOnlyReason(fl.open.src);
  $("ed-text").readOnly = !!why;
  $("ed-save").disabled = !!why;
  if (why) enote("Read-only now: " + why + " Your changes stay here until you close the editor.", true);
}
function fclose(force = false) {
  if (!force && fl.open && fl.open.dirty && !confirm(`Discard your changes to ${fl.open.path}?`)) return;
  fl.open = null;
  $("files-editor").hidden = true;
}
$("ed-text").addEventListener("input", () => { if (fl.open) fl.open.dirty = true; });
$("ed-close").addEventListener("click", () => fclose());
$("ed-underline").addEventListener("click", () => {
  const ta = $("ed-text");
  if (ta.readOnly) return;
  const [a, b] = [ta.selectionStart, ta.selectionEnd];
  ta.setRangeText("⟦" + ta.value.slice(a, b) + "⟧", a, b, "end");
  if (fl.open) fl.open.dirty = true;
  ta.focus();
});
$("ed-save").addEventListener("click", () => {
  const o = fl.open;
  if (!o) return;
  const prev = fl.src;
  try {
    fl.src = o.src;
    fedit((img) => text_save(img, o.src.offset, o.path, $("ed-text").value, $("ed-newline").value, $("ed-accents").value, localTime()));
    o.dirty = false;
    enote(`Saved ${o.path} at ${new Date().toLocaleTimeString()}.`);
  } catch (e) {
    enote(e.message, true);
  } finally {
    fl.src = prev;
  }
  frefresh();
});
window.addEventListener("beforeunload", (e) => { if ((fl.open && fl.open.dirty) || images.some((i) => i.dirty)) e.preventDefault(); });

// Standalone images: open, download, close.
$("files-open").addEventListener("change", async (e) => {
  const file = e.target.files[0];
  e.target.value = "";
  if (!file) return;
  const img = { id: nextImageId++, name: file.name, data: normalize_hard_disk(new Uint8Array(await file.arrayBuffer())), dirty: false };
  images.push(img);
  const first = fsources().find((s) => s.kind === "img" && s.id === img.id);
  fl.src = first;
  fl.path = "/";
  $("files-panel").open = true;
  frefresh();
  if (first && first.offset >= 0) fstatus(`Opened ${img.name}. Changes stay in this page until you use Download image.`);
});
$("files-save-img").addEventListener("click", () => {
  const img = fl.src && fl.src.kind === "img" && imageOf(fl.src);
  if (!img) return;
  const url = URL.createObjectURL(new Blob([img.data], { type: "application/octet-stream" }));
  const a = document.createElement("a");
  a.href = url;
  a.download = img.name;
  a.click();
  URL.revokeObjectURL(url);
  img.dirty = false;
  frefresh();
});
$("files-close-img").addEventListener("click", () => {
  const img = fl.src && fl.src.kind === "img" && imageOf(fl.src);
  if (!img) return;
  if (img.dirty && !confirm(`${img.name} has changes you haven't downloaded. Close it anyway?`)) return;
  if (fl.open && fl.open.src.kind === "img" && fl.open.src.id === img.id) fclose(true);
  images.splice(images.indexOf(img), 1);
  fl.src = null;
  frefresh();
});

$("files-panel").addEventListener("toggle", frefresh);
$("files-refresh").addEventListener("click", frefresh);
$("files-edit").addEventListener("click", () => { fl.edit = !fl.edit; frefresh(); });
$("files-src").addEventListener("change", (e) => {
  fl.src = fsources().find((s) => skey(s) === e.target.value) || null;
  fl.path = "/";
  frefresh();
});
$("files-up").addEventListener("click", () => fgo(fl.path.replace(/\/[^/]*$/, "") || "/"));
$("files-download").addEventListener("click", () => { if (fl.sel) fdownload(fl.sel); });

// Copy to…: the selected entry into a folder on any disk in the menu,
// keeping permissions, owners and dates (the qnx2fs crate does the copy).
let copying = null; // { src, path, name, dir }
$("files-copy").addEventListener("click", () => {
  const e = fl.entries && fl.entries.find((x) => x.name === fl.sel);
  if (!e) return;
  copying = { src: fl.src, path: fjoin(fl.path, e.name), name: e.name, dir: e.dir };
  $("cp-name").textContent = copying.path + (e.dir ? "/" : "");
  const targets = fsources().filter((s) => s.offset >= 0);
  $("cp-disk").replaceChildren(...targets.map((s) => new Option(s.label, skey(s), false, skey(s) === skey(fl.src))));
  $("cp-dir").value = fl.path;
  $("cp-replace").checked = false;
  $("files-copybar").hidden = false;
  $("cp-dir").focus();
});
$("cp-disk").addEventListener("change", () => {
  if (copying) $("cp-dir").value = $("cp-disk").value === skey(copying.src) ? fl.path : "/";
});
$("cp-cancel").addEventListener("click", () => { copying = null; $("files-copybar").hidden = true; });
$("cp-go").addEventListener("click", () => {
  if (!copying) return;
  const dst = fsources().find((s) => skey(s) === $("cp-disk").value);
  if (!dst) { fstatus("That disk isn't there any more.", true); return; }
  const dir = "/" + $("cp-dir").value.split("/").filter(Boolean).join("/");
  try {
    const srcImage = fimage(copying.src);
    let what = copying.name;
    if (copying.dir) {
      const n = JSON.parse(disk_count(srcImage, copying.src.offset, copying.path));
      what = `${copying.name} (${n.files} file${n.files === 1 ? "" : "s"}, ${n.folders} folder${n.folders === 1 ? "" : "s"} inside)`;
    }
    fedit_on(dst, (img) => disk_copy(srcImage, copying.src.offset, copying.path, img, dst.offset, dir, $("cp-replace").checked, localTime()));
    $("files-copybar").hidden = true;
    copying = null;
    frefresh();
    fstatus(`Copied ${what} to ${dst.label}: ${dir}, with its permissions and dates.`);
  } catch (err) {
    fstatus(err.message.startsWith("already exists") ? `${err.message}. Tick "replace files that exist" to overwrite.` : err.message, true);
  }
});
$("files-mkdir").addEventListener("click", () => {
  if (!fl.src) return;
  const why = readOnlyReason();
  if (why) { fstatus(why, true); return; }
  const asked = prompt("Name of the new folder:");
  if (!asked) return;
  const name = qnx_name(asked);
  try {
    fedit((img) => disk_mkdir(img, fl.src.offset, fjoin(fl.path, name), localTime()));
    frefresh();
    if (name !== asked) fstatus(`Created ${name} (names must fit QNX).`);
  } catch (e) { fstatus(e.message, true); }
});
$("files-upload").addEventListener("change", async (e) => {
  const list = [...e.target.files];
  e.target.value = "";
  if (!fl.src || !list.length) return;
  const why = readOnlyReason();
  if (why) { fstatus(why, true); return; }
  const text = $("files-text").checked;
  const done = [], renamed = [];
  try {
    for (const f of list) {
      const name = qnx_name(f.name);
      const path = fjoin(fl.path, name);
      const data = new Uint8Array(await f.arrayBuffer());
      try {
        fedit((img) => disk_put(img, fl.src.offset, path, data, text, false, localTime()));
      } catch (err) {
        if (!err.message.startsWith("already exists") || !confirm(`${path} already exists. Replace it?`)) throw err;
        fedit((img) => disk_put(img, fl.src.offset, path, data, text, true, localTime()));
      }
      done.push(name);
      if (name !== f.name) renamed.push(`${f.name} → ${name}`);
    }
    frefresh();
    fstatus(`Copied ${done.length} file${done.length === 1 ? "" : "s"}.` + (renamed.length ? ` Renamed to fit QNX: ${renamed.join(", ")}.` : ""));
  } catch (err) {
    frefresh();
    fstatus((done.length ? `Copied ${done.join(", ")}; then: ` : "") + err.message, true);
  }
});

// ---- Type text: one line at a time into the focused machine, each followed
// by Enter, waiting until the previous line has been typed and has had a
// moment to run (a long paste would otherwise overrun QNX's type-ahead).
let typing = null; // { slot, lines, next, waitUntil }
$("type-go").addEventListener("click", () => {
  const lines = $("type-text").value.replace(/\r/g, "").split("\n").filter((l) => l.trim() !== "");
  if (!net || !net.is_on(focus)) { alert("Power on and click the machine to type into first."); return; }
  if (lines.length) typing = { slot: focus, lines, next: 0, waitUntil: 0 };
});
$("type-stop").addEventListener("click", () => { typing = null; $("type-status").textContent = "stopped"; });
function pumpTyping() {
  if (!typing) return;
  const t = typing;
  if (!net.is_on(t.slot)) { typing = null; $("type-status").textContent = "machine is off"; return; }
  if (net.keys_pending(t.slot) > 0 || performance.now() < t.waitUntil) return;
  if (t.next >= t.lines.length) { typing = null; $("type-status").textContent = `typed ${t.lines.length} line(s)`; return; }
  net.type_text(t.slot, t.lines[t.next++] + "\r");
  t.waitUntil = performance.now() + 400;
  $("type-status").textContent = `typing line ${t.next} of ${t.lines.length}…`;
}

// ---- Main loop
// ---- NVRAM: each machine's 16-word settings chip (boot order, node number,
// memory, monitor...). A slot uses the built-in settings until it is given its
// own NVRAM, or the ICON writes something different to its chip; its own NVRAM
// is kept in this browser with whatever the ICON writes to it, as the real
// EEPROM keeps it. Files are 32 bytes, each word low byte first,
// as a chip programmer reads the NMC9306.
const NV_KEY = (slot) => `icon-emu.nvram.${slot}`;
const toHex = (b) => Array.from(b, (x) => x.toString(16).padStart(2, "0")).join("");
const fromHex = (s) => new Uint8Array(s.match(/../g).map((x) => parseInt(x, 16)));
const YES_NO = { kind: "check" };
const NV_FIELDS = {
  loaders: { label: "Boot from", kind: "loaders" },
  board: { label: "Board", kind: "select", options: [["fileserver", "Fileserver (floppy through the WD1002-05)"], ["workstation", "Workstation (floppy through the 1797)"]] },
  ram: { label: "Memory", kind: "select", options: [["128", "128 KB"], ["256", "256 KB"], ["384", "384 KB"], ["512", "512 KB"], ["1024", "1 MB (CEMCORP card)"]] },
  "local-floppy": { label: "Local floppy", ...YES_NO },
  "serial-ports": { label: "Serial ports", ...YES_NO },
  rtc: { label: "Real-time clock", ...YES_NO },
  keyboard: { label: "Keyboard", ...YES_NO },
  speech: { label: "Speech chip", ...YES_NO },
  node: { label: "Node number", kind: "number", max: 255 },
  server: { label: "Boot server", kind: "number", max: 255 },
  "boot-file": { label: "Boot file type", kind: "number", max: 15 },
  monitor: { label: "Monitor", kind: "select", options: [["rgb", "Colour RGB"], ["icon-colour", "ICON Colour"], ["roland-colour", "Roland Colour CC-141"], ["icon-mono", "ICON Monochrome"], ["roland-mono", "Roland Monochrome MB-121A"]] },
  "hw-serial": { label: "Hardware serial", kind: "text" },
  "sw-serial": { label: "Software serial", kind: "text" },
  palette: { label: "Palette", kind: "text" },
  crtc: { label: "CRTC R0–R9", kind: "text" },
};
// An ICON2's settings (icon_core::icon2nv, as release 5.00's nv_config reads them).
const NV2_FIELDS = {
  loaders: { label: "Boot from", kind: "loaders" },
  card: { label: "Expansion card", kind: "select", options: [["io", "I/O card (SCSI, MIDI, serial, parallel)"], ["video", "Video card"], ["disk", "Disk card (floppy and hard disk ports, two serial)"]] },
  board: { label: "Board", kind: "select", options: [["workstation", "Workstation"], ["fileserver", "Fileserver"]] },
  ram: { label: "Memory", kind: "select", options: [["512", "512 KB"], ["1024", "1 MB"]] },
  keyboard: { label: "Keyboard", ...YES_NO },
  fpu: { label: "Numeric co-processor", ...YES_NO },
  rtc: { label: "Real-time clock", ...YES_NO },
  scsi: { label: "SCSI port", ...YES_NO },
  serial1: { label: "Serial port (1)", ...YES_NO },
  serial2: { label: "Serial port 2", ...YES_NO },
  parallel: { label: "Parallel port", ...YES_NO },
  "floppy-port": { label: "Floppy drive port", ...YES_NO },
  "hd-port": { label: "Hard disk port", ...YES_NO },
  "hard-disk": { label: "Hard disk", ...YES_NO },
  node: { label: "Node number", kind: "number", max: 255 },
  server: { label: "Boot server", kind: "number", max: 255 },
  "boot-file": { label: "Boot file type", kind: "number", max: 31 },
  monitor: { label: "Monitor", kind: "select", options: [["composite", "Composite"], ["analog", "Standard Analog"]] },
  background: { label: "Console background", kind: "text" },
  text: { label: "Console text", kind: "text" },
  serial: { label: "Serial number", kind: "text" },
};
const LOADER_NAMES = [["floppy", "floppy"], ["network", "network"], ["hd", "hard disk"], ["rom", "ROM slot"]];
let nvSlot = null;
function nvDecode(slot) { return JSON.parse(nvram_decode(net.nvram(slot))); }
function nvSave(slot) {
  if (net.has_own_nvram(slot)) local.set(NV_KEY(slot), toHex(net.nvram(slot)));
  else local.del(NV_KEY(slot));
  nvMark(slot);
}
// A machine with its own NVRAM shows it on its button; workstations show their node.
function nvMark(slot) {
  const m = machines[slot];
  if (!m || !net) return;
  m.nv.classList.toggle("own", net.has_own_nvram(slot));
  if (m.title) {
    const node = nvDecode(slot).fields.find((f) => f.name === "node").value;
    m.title.textContent = `${KINDS[m.kind].title} ${slot} · node ${node}`;
  }
}
function nvOpen(slot) {
  if (!net) return;
  nvSlot = slot;
  nvRender();
  if (!$("nv").open) $("nv").showModal();
}
function nvChange(name, value) {
  try {
    net.set_nvram(nvSlot, nvram_set(net.nvram(nvSlot), name, value));
    nvSave(nvSlot);
    nvRender();
  } catch (e) {
    nvRender();
    nvNote(String(e.message || e), true);
  }
}
function nvNote(text, warn) {
  $("nv-note").textContent = text;
  $("nv-note").classList.toggle("warn", !!warn);
}
function nvRender() {
  const slot = nvSlot;
  const d = nvDecode(slot);
  const m = machines[slot];
  const v = Object.fromEntries(d.fields.map((f) => [f.name, f]));
  $("nv-title").textContent = `NVRAM · ${slot === FS ? KINDS[m.kind].title : `${KINDS[m.kind].title} ${slot}`}`;
  const own = net.has_own_nvram(slot);
  let note = own ? "This machine has its own NVRAM, kept in this browser." : "Built-in settings for this slot. Changing anything gives the machine its own NVRAM.";
  if (d.icon2) note += " Its expansion card is the one the Expansion card setting names.";
  if (net.is_on(slot)) note += " It is on: the ROM reads the NVRAM at the next power-on.";
  const ram = v.ram.value;
  const warn = !d.icon2 && own && ram !== String(ramKb);
  if (warn) note += ` The Memory setting at the top fits ${ramKb === 1024 ? "1 MB" : "512 KB"}, but this NVRAM has the ROM test ${ram === "1024" ? "1 MB" : ram + " KB"}: expect a memory error at power-on.`;
  nvNote(note, warn);
  const body = $("nv-fields");
  body.replaceChildren();
  for (const [name, spec] of Object.entries(d.icon2 ? NV2_FIELDS : NV_FIELDS)) {
    const f = v[name];
    if (!f) continue;
    const tr = document.createElement("tr");
    const [th, td, tm] = [0, 1, 2].map(() => document.createElement("td"));
    th.textContent = spec.label;
    tm.className = "m";
    tm.textContent = f.meaning;
    if (spec.kind === "loaders") {
      const on = new Set(f.value.split(","));
      for (const [key, label] of LOADER_NAMES) {
        const l = document.createElement("label");
        const c = document.createElement("input");
        c.type = "checkbox";
        c.checked = on.has(key);
        c.addEventListener("change", () => {
          const picked = LOADER_NAMES.map(([k]) => k).filter((k) => k === key ? c.checked : on.has(k));
          nvChange("loaders", picked.join(",") || "none");
        });
        l.append(c, " ", label);
        td.append(l);
      }
    } else if (spec.kind === "check") {
      const c = document.createElement("input");
      c.type = "checkbox";
      c.checked = f.value === "yes";
      c.addEventListener("change", () => nvChange(name, c.checked ? "yes" : "no"));
      td.append(c);
    } else if (spec.kind === "select") {
      const s = document.createElement("select");
      const opts = spec.options.some(([k]) => k === f.value) ? spec.options : [[f.value, `unknown (${f.value})`], ...spec.options];
      for (const [k, label] of opts) s.add(new Option(label, k, false, k === f.value));
      s.addEventListener("change", () => nvChange(name, s.value));
      td.append(s);
    } else {
      const i = document.createElement("input");
      i.type = spec.kind === "number" ? "number" : "text";
      if (spec.max !== undefined) { i.min = 0; i.max = spec.max; }
      i.className = "hex";
      i.value = f.value;
      i.size = Math.max(6, f.value.length + 2);
      i.addEventListener("change", () => nvChange(name, i.value));
      td.append(i);
    }
    tr.append(th, td, tm);
    body.append(tr);
  }
  const words = $("nv-words");
  words.replaceChildren();
  d.words.forEach((w, i) => {
    const l = document.createElement("label");
    const inp = document.createElement("input");
    inp.className = "hex";
    inp.value = w.toString(16).toUpperCase().padStart(4, "0");
    inp.maxLength = 4;
    inp.addEventListener("change", () => nvChange(`w${i}`, inp.value));
    l.append(`w${i}`, inp);
    words.append(l);
  });
  const other = d.other.map(([i, mask, val]) => `w${i}&${mask.toString(16).toUpperCase().padStart(4, "0")}=${val.toString(16).toUpperCase().padStart(4, "0")}`);
  $("nv-other").textContent = other.length ? `Bits with no known meaning yet: ${other.join(", ")}. Edit them in the words above.` : "";
  $("nv-report").textContent = d.report;
}
$("nv-close").addEventListener("click", () => $("nv").close());
$("nv").addEventListener("close", () => { nvSlot = null; });
$("nv-default").addEventListener("click", () => {
  net.set_nvram(nvSlot, new Uint8Array());
  nvSave(nvSlot);
  nvRender();
});
$("nv-load").addEventListener("change", async (e) => {
  const file = e.target.files[0];
  e.target.value = "";
  if (!file) return;
  try {
    net.set_nvram(nvSlot, new Uint8Array(await file.arrayBuffer()));
    nvSave(nvSlot);
    nvRender();
    $("nv-note").prepend(`Loaded ${file.name}. `);
  } catch (err) {
    nvNote(`${file.name}: ${err.message || err}`, true);
  }
});
$("nv-download").addEventListener("click", () => {
  const node = nvDecode(nvSlot).fields.find((f) => f.name === "node").value;
  const url = URL.createObjectURL(new Blob([net.nvram(nvSlot)], { type: "application/octet-stream" }));
  const a = document.createElement("a");
  a.href = url;
  a.download = `icon-nvram-node${node}.bin`;
  a.click();
  URL.revokeObjectURL(url);
});

// ---- Printer: a Panasonic KX-P1091 (Epson FX-80 compatible) 9-pin dot
// matrix on the fileserver's parallel port. The emulator hands over each job (the bytes the ICON sent) once the
// printer has been idle for 3 seconds; the tray keeps them in this browser.
// Like paper, each printout keeps the look (style, paper, ribbon) the printer
// had when it came out; changing the settings only affects the next ones.
const prn = {
  settings: { style: "authentic", paper: "torn", ribbon: "new" },
  online: local.get("icon-emu.printer-online") !== "0",
  outs: [], // { id, time, data, look } oldest first; look is a copy of settings
  liveAt: 0,
  liveLen: -1,
};
try { Object.assign(prn.settings, JSON.parse(local.get("icon-emu.printer") || "{}")); } catch {}
// [style, green bar, worn ribbon, sprocket strips kept on] for a look, as
// printout_pdf / printout_preview take them.
const prnOpts = (look = prn.settings) => {
  const p = look.paper;
  return [look.style, p.endsWith("greenbar"), look.ribbon === "worn", !p.startsWith("torn")];
};
function prnSaveOuts() { idbPut("printouts", prn.outs).catch(() => {}); }
function drawPage(canvas, data, page, width, look) {
  const px = printout_preview(data, page, ...prnOpts(look), width);
  const h = px.length / 4 / width;
  canvas.width = width;
  canvas.height = h;
  canvas.getContext("2d").putImageData(new ImageData(new Uint8ClampedArray(px.buffer, px.byteOffset, px.length), width, h), 0, 0);
}
const outTime = (out) => new Date(out.time).toLocaleTimeString([], { hour: "numeric", minute: "2-digit" });
function openPdf(out, download) {
  // Its own title and file name, with the look, so each printout and each
  // version of it can be told apart in tabs and downloads.
  const { style, paper, ribbon } = out.look;
  const look = style === "clean" ? ["clean"] : [paper, `${ribbon} ribbon`];
  const title = `ICON printout #${out.id}, ${outTime(out)} (${look.join(", ")})`;
  const blob = new Blob([printout_pdf(out.data, title, ...prnOpts(out.look))], { type: "application/pdf" });
  const url = URL.createObjectURL(blob);
  if (download) {
    const a = document.createElement("a");
    a.href = url;
    a.download = `icon-printout-${out.id}-${look.join("-").replace(/ ribbon$/, "").replace(/\s+/g, "-")}.pdf`;
    a.click();
  } else {
    window.open(url, "_blank");
  }
  setTimeout(() => URL.revokeObjectURL(url), 60000);
}
function showTray() {
  const tray = $("tray");
  tray.replaceChildren();
  for (const out of [...prn.outs].reverse()) {
    const card = document.createElement("div");
    card.className = "tray-card";
    const c = document.createElement("canvas");
    c.title = "Open the PDF";
    drawPage(c, out.data, 0, 256, out.look);
    c.addEventListener("click", () => openPdf(out, false));
    const pages = printout_pages(out.data);
    const cap = document.createElement("div");
    cap.className = "cap";
    cap.textContent = `#${out.id} · ${pages} page${pages === 1 ? "" : "s"} · ${outTime(out)}`;
    const open = document.createElement("button");
    open.textContent = "Open PDF";
    open.addEventListener("click", () => openPdf(out, false));
    const dl = document.createElement("button");
    dl.textContent = "Download";
    dl.addEventListener("click", () => openPdf(out, true));
    const del = document.createElement("button");
    del.textContent = "✕";
    del.title = "Throw this printout away";
    del.addEventListener("click", () => { prn.outs = prn.outs.filter((o) => o !== out); prnSaveOuts(); showTray(); });
    card.append(c, cap, open, " ", dl, " ", del);
    tray.append(card);
  }
  $("tray-empty").hidden = prn.outs.length > 0;
  $("tray-clear").hidden = prn.outs.length === 0;
}
function showPrinter() {
  const on = net && net.is_on(FS);
  $("prn-power").classList.toggle("on", !!on);
  $("prn-online").classList.toggle("on", !!on && prn.online);
  $("prn-ready").classList.toggle("on", !!on && prn.online);
  $("prn-online-btn").setAttribute("aria-pressed", String(prn.online));
  for (const [k, v] of Object.entries(prn.settings)) $(`prn-${k}`).value = v;
  $("prn-paper").disabled = $("prn-ribbon").disabled = prn.settings.style === "clean";
}
// The page being printed, feeding out of the top of the printer.
function printerFrame() {
  const busy = net.printer_busy(FS);
  $("prn-ready").classList.toggle("busy", busy);
  const out = net.take_printout(FS);
  if (out.length) {
    const id = (prn.outs.at(-1)?.id || 0) + 1;
    prn.outs.push({ id, time: Date.now(), data: out, look: { ...prn.settings } });
    if (prn.outs.length > 50) prn.outs.shift();
    prnSaveOuts();
    showTray();
    prn.liveLen = -1;
    $("paper-out").classList.remove("show");
  }
  const now = performance.now();
  if (now - prn.liveAt < 400) return;
  prn.liveAt = now;
  const job = net.printer_job(FS);
  if (!job.length || job.length === prn.liveLen) return;
  prn.liveLen = job.length;
  const [page, frac] = JSON.parse(printout_progress(job));
  const c = $("paper-live");
  drawPage(c, job, page, 320);
  $("paper-out").classList.add("show");
  // Keep the line being printed at the print head (the bottom of the window).
  const shown = c.getBoundingClientRect().width / c.width;
  c.style.top = `${150 - frac * c.height * shown}px`;
}
for (const k of ["style", "paper", "ribbon"]) {
  $(`prn-${k}`).addEventListener("change", (e) => {
    prn.settings[k] = e.target.value;
    local.set("icon-emu.printer", JSON.stringify(prn.settings));
    showPrinter();
    prn.liveLen = -1;
  });
}
$("prn-online-btn").addEventListener("click", () => {
  prn.online = !prn.online;
  local.set("icon-emu.printer-online", prn.online ? "1" : "0");
  if (net) net.set_printer(FS, prn.online);
  showPrinter();
});
$("tray-clear").addEventListener("click", () => {
  if (!confirm("Throw away every printout in the tray?")) return;
  prn.outs = [];
  prnSaveOuts();
  showTray();
});

// The screen as sharp dots, or as the ICON's monitor shows it (icon_core::monitor).
$("real-monitor").checked = local.get("icon-emu.real-monitor") === "1";
$("real-monitor").addEventListener("change", () => local.set("icon-emu.real-monitor", $("real-monitor").checked ? "1" : "0"));
function drawScreen(m, rgba) {
  const real = $("real-monitor").checked;
  const [w, h] = real ? [1280, 960] : [640, 240];
  if (m.canvas.width !== w) {
    m.canvas.width = w;
    m.canvas.height = h;
    m.canvas.classList.toggle("real", real);
    m.image = m.ctx.createImageData(w, h);
  }
  if (real) m.monitor ??= new Monitor();
  m.image.data.set(real ? m.monitor.draw(rgba) : rgba);
  m.ctx.putImageData(m.image, 0, 0);
}

function frame() {
  requestAnimationFrame(frame);
  if (!net) return;
  net.run_frame();
  pumpTyping();
  pushAudio(recording ? net.audio_recording(RATE, recording.slot) : net.audio(RATE));
  machines.forEach((m, slot) => {
    const on = net.is_on(slot);
    m.pwr.classList.toggle("on", on);
    // Coax activity: this node sent or received a packet since the last frame.
    const a = net.activity(slot);
    const busy = a !== m.activity;
    m.activity = a;
    if (m.tap) { m.tap.classList.toggle("busy", busy); m.drop.classList.toggle("busy", busy); }
    else $("cable").classList.toggle("busy", busy);
    if (!on) return;
    // The ICON wrote its NVRAM (configure, node_info, set_boot_type): keep it.
    if (net.take_nvram_dirty(slot)) {
      nvSave(slot);
      if (nvSlot === slot) nvRender();
    }
    drawScreen(m, net.screen(slot));
    const l = net.lights(slot);
    m.trouble.classList.toggle("on", (l & 0x11) !== 0);
    if (slot === FS) {
      $("hd0").classList.toggle("on", (l & 2) !== 0);
      $("fd0").classList.toggle("on", (l & 4) !== 0);
    }
    m.status.textContent = net.status(slot);
  });
  $("packets").textContent = `${net.packets()} packets`;
  if (recording) recordFrame();
  if (net.is_on(FS)) printerFrame();
}

setupMachine(FS);
// Nodes from last time (per browser); the old workstation count still works.
let kinds = null;
try { kinds = JSON.parse(local.get("icon-emu.nodes")); } catch {}
if (!Array.isArray(kinds)) kinds = Array(parseInt(local.get("icon-emu.workstations") || "1", 10) || 1).fill("icon");
kinds = kinds.filter((k) => KINDS[k]?.node).slice(0, 8);
if (kinds.length === 0) kinds = ["icon"];
kinds.forEach((kind, i) => addMachine(i + 1, kind));
setFocus(FS);
layoutBus();

// Build stamp: the last commit's date and hash, written by scripts/web-version.sh.
fetch("version.json", { cache: "no-store" })
  .then((r) => (r.ok ? r.json() : null))
  .then((v) => {
    if (!v?.commit) return;
    const a = document.createElement("a");
    a.href = `https://github.com/danifunker/icon-emu/commit/${v.commit}`;
    a.textContent = v.commit;
    $("build").append(`build ${v.date} · `, a, v.dirty ? " + local changes" : "");
  })
  .catch(() => {});

await init();
net = new Network();
$("corrected-colours").checked = local.get("icon-emu.corrected-colours") !== "0";
net.set_recolour($("corrected-colours").checked);
$("corrected-colours").addEventListener("change", () => {
  local.set("icon-emu.corrected-colours", $("corrected-colours").checked ? "1" : "0");
  net.set_recolour($("corrected-colours").checked);
});
while (net.slots() < machines.length) net.add_node(machines[net.slots()].kind);
// ROMs come from browser storage; a shared one can also come from a local
// build's rom/ folder (`make web` copies it there; it is never published).
for (const key of ["shared", ...Object.keys(KINDS)]) {
  try { roms[key] = (await idbGet("rom:" + key)) || null; } catch (e) { console.warn("IndexedDB unavailable", e); break; }
}
if (!roms.shared) {
  try { const old = await idbGet("rom"); if (old?.data) { roms.shared = old; idbPut("rom:shared", old); } } catch {}
}
let note = roms.shared ? "restored from browser storage" : "";
if (!roms.shared) {
  try {
    const res = await fetch("rom/icon1_rom_combined.bin");
    if (res.ok) {
      const data = new Uint8Array(await res.arrayBuffer());
      if (data.length === 0x8000) { roms.shared = { name: "rom/icon1_rom_combined.bin", data, builtin: true }; note = "from this build's rom/ folder"; }
    }
  } catch {}
}
net.set_ram_kb(ramKb);
net.set_printer(FS, prn.online);
showPrinter();
try { prn.outs = (await idbGet("printouts")) || []; } catch {}
// Printouts saved before each kept its own look take the current settings.
for (const o of prn.outs) o.look ||= { ...prn.settings };
showTray();
machines.forEach((m, slot) => {
  const saved = local.get(NV_KEY(slot));
  if (saved && saved.length === 64) {
    try { net.set_nvram(slot, fromHex(saved)); } catch {}
  }
  nvMark(slot);
});
applyRoms();
showRoms(note);
try {
  const savedHd = await idbGet("fileserver-hd");
  if (savedHd) { hardDisk = savedHd; showHd("restored from browser storage"); }
} catch (e) { console.warn("IndexedDB unavailable", e); }
requestAnimationFrame(frame);
