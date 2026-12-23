// Player-side features: settings, session, sliders and volume, shortcuts, menus, playlists,
// media keys, sleep timer. Loaded after app.js; shares its globals.

// ---------- small dialogs ----------
function dialog(html, onReady) {
  const wrap = document.createElement("div");
  wrap.className = "modal-back";
  wrap.innerHTML = `<div class="glass-card modal">${html}</div>`;
  document.body.appendChild(wrap);
  return new Promise((resolve) => {
    const done = (value) => { wrap.remove(); resolve(value); };
    wrap.addEventListener("click", (e) => e.target === wrap && done(null));
    wrap.addEventListener("keydown", (e) => e.key === "Escape" && done(null));
    onReady(wrap, done);
  });
}

function askText(title, value = "") {
  return dialog(
    `<h3>${esc(title)}</h3><input class="modal-input" type="text" maxlength="120" value="${esc(value)}" />
     <div class="modal-actions"><button class="pill-mini" data-x type="button">Batal</button><button class="pill-mini primary" data-ok type="button">Simpan</button></div>`,
    (wrap, done) => {
      const input = wrap.querySelector("input");
      const ok = () => done(input.value.trim() || null);
      input.focus();
      input.select();
      input.addEventListener("keydown", (e) => e.key === "Enter" && ok());
      wrap.querySelector("[data-ok]").addEventListener("click", ok);
      wrap.querySelector("[data-x]").addEventListener("click", () => done(null));
    },
  );
}

function confirmBox(text, action = "Hapus") {
  return dialog(
    `<h3>${esc(text)}</h3><div class="modal-actions"><button class="pill-mini" data-x type="button">Batal</button><button class="pill-mini danger" data-ok type="button">${esc(action)}</button></div>`,
    (wrap, done) => {
      wrap.querySelector("[data-ok]").addEventListener("click", () => done(true));
      wrap.querySelector("[data-x]").addEventListener("click", () => done(false));
    },
  );
}

// Errors from YouTube Music as one short line.
function shortError(err) {
  const text = String(err?.message || err);
  if (/login|Autentik|authenticat|401/i.test(text)) return "Perlu masuk dengan Google dulu.";
  if (/network|request|timed? ?out|dns|connect/i.test(text)) return "Tidak bisa terhubung. Cek internet.";
  return text.length > 90 ? `${text.slice(0, 90)}…` : text;
}

async function ytm(command, args) {
  if (!invoke) throw new Error("Hanya di aplikasi");
  try {
    return await invoke(command, args);
  } catch (err) {
    invoke("js_log", { message: `${command}: ${err}` });
    setStatus(shortError(err));
    throw err;
  }
}

function needLogin() {
  if (state.loggedIn) return false;
  setStatus("Masuk dengan Google untuk memakai fitur ini.");
  return true;
}

// ---------- stores on disk ----------
async function loadStore(name, fallback) {
  try {
    const text = await invoke("kv_get", { name });
    return text ? JSON.parse(text) : fallback;
  } catch {
    return fallback;
  }
}

async function saveStore(name, value) {
  if (!invoke || state.demo) return false;
  try {
    await invoke("kv_set", { name, value: JSON.stringify(value) });
    return true;
  } catch (err) {
    invoke("js_log", { message: `kv_set ${name}: ${err}` }).catch(() => {});
    return false;
  }
}

const settings = {
  accent: "blue", lang: "id", onOpen: "pause", thumbs: "normal", volume: 76, muted: false, playbackRate: 1,
  lastfm: { on: false, key: "", secret: "", session: "" },
  discord: { on: false, clientId: "" },
};
let searchHistory = [];
let localHistory = [];
// Local profile edits (display name and bio), kept on this computer and
// restored after signing back in. The account itself stays Google's.
let profile = { displayName: "", bio: "" };
const saveProfile = () => saveStore("profile", profile);

const ACCENTS = {
  blue: ["#4C8BF5", "#4C8BF5"],
  teal: ["#2DB6A8", "#2DB6A8"],
  amber: ["#E9A23B", "#E9A23B"],
};

function applyAccent() {
  const [a, b] = ACCENTS[settings.accent] || ACCENTS.blue;
  document.documentElement.style.setProperty("--accent", a);
  document.documentElement.style.setProperty("--accent-2", b);
}

async function loadSettings() {
  Object.assign(settings, await loadStore("settings", {}));
  searchHistory = await loadStore("search_history", []);
  localHistory = await loadStore("local_history", []);
  profile = { displayName: "", bio: "", ...(await loadStore("profile", {})) };
  if (!RATES.includes(settings.playbackRate)) settings.playbackRate = 1;
  state.volume = settings.volume;
  state.muted = settings.muted;
  applyAccent();
  showVolume();
  renderRateButton();
}

const saveSettings = () => saveStore("settings", settings);

// ---------- sliders and volume ----------
function paintSlider(el) {
  const min = Number(el.min || 0);
  const max = Number(el.max || 100);
  el.style.setProperty("--fill", `${((Number(el.value) - min) / (max - min || 1)) * 100}%`);
}

function paintSliders() {
  document.querySelectorAll('input[type="range"]').forEach(paintSlider);
}

function showVolume() {
  const shown = state.muted ? 0 : state.volume;
  $("vol-slider").value = shown;
  paintSlider($("vol-slider"));
  const name = shown === 0 ? "volume-x" : shown < 50 ? "volume-1" : "volume-2";
  $("btn-mute").querySelector("v-icon").setAttribute("name", name);
}

let volumeSave = 0;
function setVolume(value, muted = false) {
  state.volume = Math.max(0, Math.min(100, Math.round(value)));
  state.muted = muted;
  postYtCmd({ cmd: "vol", val: muted ? 0 : state.volume });
  showVolume();
  settings.volume = state.volume;
  settings.muted = muted;
  clearTimeout(volumeSave);
  volumeSave = setTimeout(saveSettings, 400);
}

const toggleMute = () => setVolume(state.volume, !state.muted);

function seekTo(sec) {
  state.scrubbing = false;
  state.progressSec = Math.max(0, Math.min(sec, duration() || sec));
  postYtCmd({ cmd: "seek", sec: state.progressSec });
  renderPlayer();
  updateActiveLyricHighlight();
}

// ---------- playing a collection, queueing ----------
// An album or playlist plays in its own order; radio is only added when it runs out.
function playCollection(list, idx = 0) {
  if (!list.length) return;
  leaveCurrent("user");
  state.queue = [...list];
  state.currentIndex = Math.max(0, Math.min(idx, list.length - 1));
  state.seed = list[state.currentIndex];
  state.radioSeed = state.seed.id;
  startCurrent();
}

function shuffled(list) {
  const out = [...list];
  for (let i = out.length - 1; i > 0; i -= 1) {
    const k = Math.floor(Math.random() * (i + 1));
    [out[i], out[k]] = [out[k], out[i]];
  }
  return out;
}

function playNext(song) {
  if (!song?.id) return;
  state.manual = state.manual.filter((s) => s.id !== song.id);
  state.queue = state.queue.filter((s, i) => i <= state.currentIndex || s.id !== song.id);
  state.manual.unshift(song);
  setStatus(`Diputar berikutnya: ${song.title}`);
  renderQueue();
}

// Drag rows to reorder. `move(from, to)` gets list positions.
function draggableRow(row, group, index, move) {
  row.draggable = true;
  row.addEventListener("dragstart", (e) => {
    e.dataTransfer.setData("text/plain", `${group}:${index}`);
    e.dataTransfer.effectAllowed = "move";
  });
  row.addEventListener("dragover", (e) => { e.preventDefault(); row.classList.add("drop-target"); });
  row.addEventListener("dragleave", () => row.classList.remove("drop-target"));
  row.addEventListener("drop", (e) => {
    e.preventDefault();
    row.classList.remove("drop-target");
    const [from, at] = e.dataTransfer.getData("text/plain").split(":");
    if (from === group && Number(at) !== index) move(Number(at), index);
  });
}

function moveWithin(list, from, to) {
  const [item] = list.splice(from, 1);
  list.splice(to, 0, item);
}

// ---------- context menu ----------
function closeMenu() {
  document.querySelectorAll(".ctx-menu").forEach((m) => m.remove());
}

function showMenu(x, y, entries) {
  closeMenu();
  const menu = document.createElement("div");
  menu.className = "glass-card ctx-menu";
  entries.filter(Boolean).forEach(([label, run, keepOpen]) => {
    const b = document.createElement("button");
    b.type = "button";
    b.className = "dropdown-item";
    b.textContent = label;
    b.addEventListener("click", (e) => {
      e.stopPropagation();
      if (!keepOpen) closeMenu();
      run();
    });
    menu.appendChild(b);
  });
  document.body.appendChild(menu);
  menu.style.left = `${Math.min(x, innerWidth - menu.offsetWidth - 8)}px`;
  menu.style.top = `${Math.max(8, Math.min(y, innerHeight - menu.offsetHeight - 8))}px`;
}
document.addEventListener("click", (e) => !e.target.closest(".ctx-menu") && closeMenu());

function playlistMenu(x, y, song) {
  const own = state.playlists.filter((p) => !/^VL(LM|SE)$/i.test(p.browseId));
  showMenu(x, y, [
    ["Playlist baru…", () => createPlaylist(song)],
    ...own.slice(0, 14).map((p) => [p.title, async () => {
      await ytm("ytm_edit_playlist", { id: p.browseId, edit: { type: "add", videoId: song.id } });
      setStatus(`Ditambahkan ke ${p.title}`);
    }]),
  ]);
}

function songMenu(x, y, song, extra = []) {
  if (!song?.id) return;
  const liked = state.likedIds.has(song.id);
  showMenu(x, y, [
    ["Putar berikutnya", () => playNext(song)],
    ["Tambah ke antrean", () => addToQueue(song)],
    ["Mulai radio", () => playFromList([song], 0)],
    ["Tambahkan ke playlist", () => !needLogin() && playlistMenu(x, y, song), true],
    [liked ? "Hapus suka" : "Suka", () => toggleLike(song)],
    ["Buka artis", () => (song.artistId ? openBrowseDetail(song.artistId, song.artist) : runSearch(song.artist))],
    song.albumId && ["Buka album", () => openBrowseDetail(song.albumId, song.album)],
    ["Salin link", async () => {
      try {
        await navigator.clipboard.writeText(`https://music.youtube.com/watch?v=${song.id}`);
        setStatus("Link disalin.");
      } catch {
        setStatus("Gagal menyalin link.");
      }
    }],
    ...extra,
  ]);
}

async function toggleLike(song) {
  if (!song?.id) return;
  const next = !state.likedIds.has(song.id);
  const set = (on) => {
    if (on) {
      state.likedIds.add(song.id);
      if (!state.liked.some((s) => s.id === song.id)) state.liked.unshift(song);
    } else {
      state.likedIds.delete(song.id);
      state.liked = state.liked.filter((s) => s.id !== song.id);
    }
    renderPlayer();
    renderLibrary();
  };
  set(next);
  if (next) feedback(song, "like");
  if (!state.loggedIn) return;
  try {
    await ytm("ytm_set_like", { videoId: song.id, liked: next });
    setStatus(next ? `Disukai: ${song.title}` : `Batal suka: ${song.title}`);
  } catch {
    set(!next);
  }
}

// ---------- playlists ----------
async function reloadLibrary() {
  try {
    applyData(null, await ytm("ytm_library", { force: true }));
  } catch { /* already reported */ }
}

async function createPlaylist(song) {
  if (needLogin()) return;
  const title = await askText("Nama playlist baru");
  if (!title) return;
  await ytm("ytm_create_playlist", { title, videoId: song?.id ?? null });
  setStatus(`Playlist "${title}" dibuat.`);
  await reloadLibrary();
}

async function renamePlaylist(page) {
  const name = await askText("Ganti nama playlist", page.title);
  if (!name || name === page.title) return;
  await ytm("ytm_edit_playlist", { id: page.browseId, edit: { type: "rename", name } });
  page.title = name;
  renderStage();
  await reloadLibrary();
}

async function deletePlaylist(page) {
  if (!(await confirmBox(`Hapus playlist "${page.title}" dari akunmu?`))) return;
  await ytm("ytm_delete_playlist", { id: page.browseId });
  setStageMode("home");
  await reloadLibrary();
}

async function removeFromPlaylist(page, song) {
  await ytm("ytm_edit_playlist", { id: page.browseId, edit: { type: "remove", videoId: song.id, setVideoId: song.setVideoId } });
  page.tracks = page.tracks.filter((t) => t.setVideoId !== song.setVideoId);
  renderStage();
}

async function movePlaylistTrack(page, from, to) {
  const before = [...page.tracks];
  moveWithin(page.tracks, from, to);
  renderStage();
  const moved = page.tracks[to];
  try {
    await ytm("ytm_edit_playlist", {
      id: page.browseId,
      edit: { type: "move", setVideoId: moved.setVideoId, successor: page.tracks[to + 1]?.setVideoId || "" },
    });
  } catch {
    page.tracks = before;
    renderStage();
  }
}

// ---------- sleep timer ----------
const sleep = { until: 0, endOfSong: false };

// The moon button carries the minutes left, so the timer is visible at a glance.
function updateSleepButton() {
  const btn = $("btn-sleep");
  if (!btn) return;
  const badge = $("sleep-badge");
  let label = "";
  let title = "Timer tidur";
  if (sleep.until) {
    const mins = Math.max(1, Math.ceil((sleep.until - Date.now()) / 60000));
    label = `${mins}m`;
    title = `Timer tidur: ${mins} menit lagi`;
  } else if (sleep.endOfSong) {
    label = "♪";
    title = "Timer tidur: berhenti di akhir lagu ini";
  }
  if (btn.dataset.sleepLabel === label) return;
  btn.dataset.sleepLabel = label;
  btn.classList.toggle("active", Boolean(label));
  btn.title = title;
  badge.textContent = label;
  badge.classList.toggle("hidden", !label);
}

function resetSleepTimer() {
  sleep.until = 0;
  sleep.endOfSong = false;
  updateSleepButton();
}

function sleepMenu(x, y) {
  const set = (minutes, endOfSong = false) => {
    sleep.until = minutes ? Date.now() + minutes * 60000 : 0;
    sleep.endOfSong = endOfSong;
    postYtCmd({ cmd: "vol", val: state.muted ? 0 : state.volume });
    updateSleepButton();
    setStatus(minutes ? `Berhenti dalam ${minutes} menit.` : endOfSong ? "Berhenti di akhir lagu ini." : "Timer tidur mati.");
  };
  showMenu(x, y, [
    ...[15, 30, 45, 60].map((m) => [`${m} menit`, () => set(m)]),
    ["Akhir lagu ini", () => set(0, true)],
    (sleep.until || sleep.endOfSong) && ["Matikan timer", () => set(0)],
  ]);
}

function stopForSleep() {
  resetSleepTimer();
  state.playing = false;
  postYtCmd({ cmd: "pause" });
  renderPlayer();
  setTimeout(() => postYtCmd({ cmd: "vol", val: state.muted ? 0 : state.volume }), 600);
}

// Fade over the last 10 seconds.
setInterval(() => {
  if (!sleep.until && !sleep.endOfSong) return;
  updateSleepButton();
  const left = sleep.until ? (sleep.until - Date.now()) / 1000 : duration() - state.progressSec;
  if (sleep.until && left <= 0) stopForSleep();
  // Demo/offline has no player to report the end of the song.
  else if (sleep.endOfSong && left <= 0 && (currentTrack().demo || !state.embedPort)) stopForSleep();
  else if (state.playing && left < 10 && left >= 0 && !state.muted) {
    postYtCmd({ cmd: "vol", val: Math.round((state.volume * left) / 10) });
  }
}, 250);

// ---------- playback speed ----------
const RATES = [0.5, 0.75, 1, 1.25, 1.5, 2];
const rateLabel = (rate) => `${rate}×`;

function applyRate() {
  postYtCmd({ cmd: "rate", val: settings.playbackRate || 1 });
}

function renderRateButton() {
  const btn = $("btn-rate");
  if (!btn) return;
  const rate = settings.playbackRate || 1;
  btn.textContent = rateLabel(rate);
  btn.classList.toggle("active", rate !== 1);
}

function setRate(rate) {
  settings.playbackRate = rate;
  saveSettings();
  renderRateButton();
  applyRate();
  setStatus(`Kecepatan putar ${rateLabel(rate)}`);
}

function rateMenu(x, y) {
  showMenu(x, y, RATES.map((rate) => [
    `${rate === settings.playbackRate ? "✓ " : ""}${rateLabel(rate)}`,
    () => setRate(rate),
  ]));
}

// ---------- A–B loop ("Ulang bagian") ----------
const abLoop = { a: null, b: null };

function renderAbButton() {
  const btn = $("btn-ab");
  if (!btn) return;
  btn.textContent = abLoop.a === null || abLoop.b !== null ? "A–B" : "A";
  btn.classList.toggle("active", abLoop.a !== null);
}

function clearAbLoop() {
  abLoop.a = null;
  abLoop.b = null;
  renderAbButton();
}

// First click marks the start, second the end, third switches it off.
function toggleAbLoop() {
  if (!currentTrack().id) return;
  if (abLoop.a === null) {
    abLoop.a = state.progressSec;
    setStatus(`Ulang bagian: mulai di ${fmtTime(abLoop.a)}. Klik lagi untuk titik akhir.`);
  } else if (abLoop.b === null) {
    if (state.progressSec <= abLoop.a + 0.5) {
      setStatus("Titik akhir harus setelah titik mulai.");
      return;
    }
    abLoop.b = state.progressSec;
    setStatus(`Ulang bagian ${fmtTime(abLoop.a)}–${fmtTime(abLoop.b)}.`);
  } else {
    clearAbLoop();
    setStatus("Ulang bagian mati.");
    return;
  }
  renderAbButton();
}

// Called on every player tick; true when it jumped back to A.
function checkAbLoop() {
  if (abLoop.b === null || state.progressSec < abLoop.b) return false;
  state.progressSec = abLoop.a;
  postYtCmd({ cmd: "seek", sec: abLoop.a });
  renderPlayer();
  updateActiveLyricHighlight();
  return true;
}

// ---------- shortcuts help ----------
function showShortcuts() {
  if (document.querySelector(".modal-back")) return; // one dialog at a time
  const rows = [
    ["Spasi", "Putar / jeda"],
    ["⌘F", "Cari"],
    ["⌘→", "Lagu berikutnya"],
    ["⌘←", "Lagu sebelumnya"],
    ["Shift+→", "Maju 10 detik"],
    ["Shift+←", "Mundur 10 detik"],
    ["⌘↑", "Volume naik"],
    ["⌘↓", "Volume turun"],
    ["⌘L", "Suka / batal suka"],
    ["M", "Bisukan / bunyikan"],
    ["S", "Acak"],
    ["R", "Ulangi: mati / semua / satu"],
    ["F", "Layar penuh"],
    ["Esc", "Tutup dialog / keluar layar penuh"],
    ["?", "Bantuan pintasan"],
  ];
  dialog(
    `<h3>Pintasan keyboard</h3>
     <div class="shortcut-list">${rows.map(([key, label]) => `<div class="shortcut-row"><kbd>${esc(key)}</kbd><span>${esc(label)}</span></div>`).join("")}</div>
     <div class="modal-actions"><button class="pill-mini primary" data-ok type="button">Tutup</button></div>`,
    (wrap, done) => {
      const ok = wrap.querySelector("[data-ok]");
      ok.addEventListener("click", () => done(null));
      ok.focus();
    },
  );
}

// ---------- media keys, tray, mini player ----------
function mediaAction(action) {
  if (action === "next") nextTrack("user");
  else if (action === "prev") prevTrack();
  else if (action === "toggle") togglePlay();
  else if (action === "play" && !state.playing) togglePlay();
  else if (action === "pause" && state.playing) togglePlay();
  else if (action === "like") toggleLike(currentTrack());
}

let nowKey = "";
let nowAt = 0;
// Tells macOS Now Playing and the mini player what is on; called from renderPlayer.
function publishNowPlaying(force = false) {
  const cur = currentTrack();
  if (!invoke || cur.demo) return;
  // No song (signed out, nothing loaded) publishes a cleared Now Playing.
  const key = cur.id ? `${cur.id}|${state.playing}|${Math.round(state.playerDuration)}` : "none";
  const now = performance.now();
  const changed = key !== nowKey;
  if (!changed && !force && now - nowAt < 1000) return;
  window.__TAURI__.event?.emit("mini-state", {
    title: cur.id ? cur.title : "", artist: cur.id ? cur.artist : "",
    cover: cur.id ? sizeYtThumb(cur.thumbnail, 226) : "",
    playing: Boolean(cur.id && state.playing),
    position: cur.id ? state.progressSec : 0, duration: cur.id ? duration() : 0,
  });
  if (force || changed || now - nowAt > 5000) {
    invoke("now_playing", {
      now: {
        title: cur.id ? cur.title : "", artist: cur.id ? cur.artist : "",
        album: cur.id ? cur.album || "" : "", cover: cur.id ? sizeYtThumb(cur.thumbnail, 544) : "",
        duration: cur.id ? state.playerDuration || cur.durationSec || 0 : 0,
        position: cur.id ? state.progressSec : 0, playing: Boolean(cur.id && state.playing),
      },
    }).catch(() => {});
    nowAt = now;
  }
  nowKey = key;
}
window.__TAURI__?.event?.listen("media", (e) => mediaAction(e.payload));

// ---------- history on this computer, Last.fm, Discord ----------
function onSongStart(song) {
  if (song.demo || !state.loggedIn) return;
  localHistory.unshift({ id: song.id, title: song.title, artist: song.artist, thumbnail: song.thumbnail, album: song.album, artistId: song.artistId || "", durationSec: song.durationSec, at: Date.now() });
  localHistory.length = Math.min(localHistory.length, 3000);
  saveStore("local_history", localHistory);
  if (settings.discord.on && settings.discord.clientId) {
    invoke("discord_status", { clientId: settings.discord.clientId, title: song.title, artist: song.artist })
      .catch((err) => setStatus(shortError(err)));
  }
  state.scrobbled = false;
  state.startedAt = Math.floor(Date.now() / 1000);
}

// Last.fm counts a song after half of it, or four minutes.
function maybeScrobble() {
  const f = settings.lastfm;
  const length = state.playerDuration;
  if (state.scrobbled || !f.on || !f.session || length < 30 || state.progressSec < Math.min(length / 2, 240)) return;
  state.scrobbled = true;
  const cur = currentTrack();
  invoke("lastfm", {
    method: "track.scrobble", secret: f.secret,
    params: { api_key: f.key, sk: f.session, artist: cur.artist, track: cur.title, timestamp: String(state.startedAt) },
  }).catch((err) => setStatus(shortError(err)));
}

// ---------- session: what was playing ----------
function sessionSnapshot() {
  return {
    queue: state.queue.slice(Math.max(0, state.currentIndex - 20), state.currentIndex + 60),
    currentIndex: Math.min(state.currentIndex, 20),
    manual: state.manual, seed: state.seed, radioSeed: state.radioSeed,
    progressSec: state.progressSec, playerDuration: state.playerDuration,
    shuffle: state.shuffle, repeat: state.repeat, autoplay: state.autoplay,
    tab: ["home", "explore", "radio", "library", "lyrics", "history"].includes(state.stageMode) ? state.stageMode : "home",
  };
}

function saveSession() {
  // Nothing to save until something real is loaded.
  if (state.demo || !state.loggedIn || !state.sessionReady || !currentTrack() || currentTrack().demo) return Promise.resolve();
  return saveStore("session", sessionSnapshot());
}
setInterval(saveSession, 5000);
window.addEventListener("pagehide", saveSession);
window.addEventListener("blur", saveSession);

async function restoreSession() {
  const s = settings.onOpen === "none" ? null : await loadStore("session", null);
  state.sessionReady = true;
  if (!s?.queue?.length) return;
  // Only real songs from the account are brought back.
  s.queue = s.queue.filter((song) => song.id && !song.demo);
  if (!s.queue.length) return;
  Object.assign(state, {
    queue: s.queue, currentIndex: Math.min(s.currentIndex, s.queue.length - 1), manual: s.manual || [],
    seed: s.seed, radioSeed: s.radioSeed, progressSec: s.progressSec || 0, playerDuration: s.playerDuration || 0,
    shuffle: s.shuffle, repeat: s.repeat, autoplay: s.autoplay,
  });
  // Almost finished: get the next song ready instead.
  if (state.playerDuration && state.playerDuration - state.progressSec < 10) {
    if (state.manual.length) state.queue.splice(state.currentIndex + 1, 0, state.manual.shift());
    if (state.currentIndex + 1 < state.queue.length) state.currentIndex += 1;
    state.progressSec = 0;
    state.playerDuration = 0;
  }
  state.restored = true;
  state.playing = settings.onOpen === "play";
  $("toggle-autoplay").checked = state.autoplay;
  setStageMode(s.tab || "home");
  renderQueue();
  renderPlayer();
  mountPlayer();
}

// ---------- keyboard ----------
document.addEventListener("keydown", (e) => {
  const typing = (/INPUT|TEXTAREA|SELECT/.test(document.activeElement?.tagName) && document.activeElement.type !== "range")
    || document.activeElement?.isContentEditable;
  if (e.metaKey && e.key.toLowerCase() === "f") {
    e.preventDefault();
    $("global-search").focus();
    return;
  }
  if (typing || state.tap || $("app-shell").classList.contains("hidden")) return;
  const run = (action) => { e.preventDefault(); action(); };
  if (e.code === "Space") run(() => !e.repeat && togglePlay());
  else if (e.metaKey && e.key === "ArrowRight") run(() => nextTrack("user"));
  else if (e.metaKey && e.key === "ArrowLeft") run(prevTrack);
  else if (e.shiftKey && e.key === "ArrowRight") run(() => seekTo(state.progressSec + 10));
  else if (e.shiftKey && e.key === "ArrowLeft") run(() => seekTo(state.progressSec - 10));
  else if (e.metaKey && e.key === "ArrowUp") run(() => setVolume(state.volume + 8));
  else if (e.metaKey && e.key === "ArrowDown") run(() => setVolume(state.volume - 8));
  else if (e.metaKey && e.key.toLowerCase() === "l") run(() => toggleLike(currentTrack()));
  else if (e.key === "?" && !e.metaKey && !e.ctrlKey && !e.altKey) run(() => !e.repeat && showShortcuts());
  else if (!e.metaKey && !e.ctrlKey && !e.altKey && !e.shiftKey && e.key.toLowerCase() === "m") run(() => !e.repeat && toggleMute());
  else if (!e.metaKey && !e.ctrlKey && !e.altKey && !e.shiftKey && e.key.toLowerCase() === "s") {
    run(() => {
      if (e.repeat) return;
      $("btn-shuffle").click();
      setStatus(state.shuffle ? "Acak nyala." : "Acak mati.");
    });
  } else if (!e.metaKey && !e.ctrlKey && !e.altKey && !e.shiftKey && e.key.toLowerCase() === "r") {
    run(() => {
      if (e.repeat) return;
      $("btn-repeat").click();
      setStatus(["Ulangi mati.", "Ulangi semua.", "Ulangi satu lagu."][state.repeat]);
    });
  }
});
