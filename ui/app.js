const invoke = window.__TAURI__?.core?.invoke;
window.addEventListener("error", (e) => invoke?.("js_log", { message: `EARLY ${e.message} @${e.filename}:${e.lineno}` }));

// Shown in the player bar while there is no song.
const NOTHING = { id: "", title: "Belum ada lagu", artist: "", album: "", durationSec: 0, thumbnail: "" };

const state = {
  loggedIn: false,
  offline: false,
  account: null, // { name, handle, email, avatar } from YouTube Music, once known
  homeSections: [],
  playlists: [],
  liked: [],
  likedIds: new Set(),
  artists: [],
  history: [],
  queue: [],
  demo: false, // started with --demo
  screenshot: false,
  currentIndex: 0,
  playing: false,
  progressSec: 0,
  volume: 76,
  muted: false,
  shuffle: false, // only shuffles "Antrean kamu"
  manual: [], // songs the listener queued: always played first
  autoplay: localStorage.getItem("autoplay") !== "off",
  seed: null, // song the radio started from
  token: 0, // one per load; late player events carry an old one
  handledToken: -1, // the load that already moved on
  countedToken: -1, // the load already recorded in the history
  playerDuration: 0,
  filling: false,
  restored: false,
  sessionReady: false,
  scrobbled: false,
  startedAt: 0,
  overlayReturn: "",
  radioSeed: null, // seed the radio part of the queue was built from
  repeat: 0, // 0 = off, 1 = all, 2 = one
  libFilter: "all",
  libQuery: "",
  stageMode: "home", // home | explore | radio | library | search | detail | lyrics
  searchQuery: "",
  searchFilter: "all", // all | songs | albums | artists | playlists
  searchResults: { songs: [], albums: [], artists: [], playlists: [] },
  detailPage: null,
  showQueue: true,
  embedPort: 0,
  embedLoaded: false,
  failedInRow: 0,
  artKey: "",
  dataSignature: "",
  lyrics: null,
  lyricsLoading: false,
  lyricsRequest: 0,
  activeLyricIdx: -1,
  lyricsToken: -1, // the load whose lyrics have been asked for
  tap: null, // "Sinkronkan sendiri": { id, texts, times }
  userScrollUntil: 0,
  timeAt: 0, // when progressSec was last reported
  suggestTimer: null,
  accountEpoch: 0, // bumped on sign in/out; answers from before are dropped
  searchRequest: 0,
  detailRequest: 0,
  suggestRequest: 0,
  syncing: false,
  syncEpoch: -1,
  syncAgain: false,
  scrubbing: false, // dragging a seek slider: player time must not fight it
};

const $ = (id) => document.getElementById(id);

function esc(str) {
  return String(str ?? "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

function fmtTime(sec) {
  const s = Math.max(0, Math.floor(sec || 0));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
}

function sizeYtThumb(rawUrl, targetPx) {
  const u = (rawUrl || "").trim();
  if (!u) return "";
  if (u.includes("googleusercontent.com") || u.includes("yt3.ggpht.com")) {
    const idx = Math.max(u.lastIndexOf("=w"), u.lastIndexOf("=s"));
    if (idx > 0) return `${u.slice(0, idx)}=w${targetPx}-h${targetPx}-l90-rj`;
  }
  return u;
}

function proxyThumbUrl(rawUrl, targetPx) {
  const scale = { low: 0.6, high: 1.6 }[settings.thumbs] || 1;
  const sized = sizeYtThumb(rawUrl, Math.round(targetPx * scale));
  if (!sized) return "";
  if (invoke && sized.startsWith("https://")) {
    // vitra-img://localhost/img on macOS, http://vitra-img.localhost/img on Windows
    return `${window.__TAURI__.core.convertFileSrc("img", "vitra-img")}?u=${encodeURIComponent(sized)}`;
  }
  return sized;
}

function makeThumbHtml(item, sizePx = 226, eager = false) {
  const c = "#2B4A7F"; // placeholder art stays in the theme, whatever the data says
  const labelSource = item?.title || item?.name || "Vitra";
  const h = labelSource.split("").reduce((a, ch) => a + ch.charCodeAt(0), 0);
  const c2 = ["#4C8BF5", "#528BFF", "#6BA1F7", "#3A6FD0"][h % 4];
  const cx = 32 + (h % 36);
  const cy = 28 + ((h * 3) % 38);
  const uid = `${h}_${c.replace(/[^a-zA-Z0-9]/g, "")}`;
  const fallbackSvg = `
    <svg viewBox="0 0 100 100" style="position:absolute;inset:0;width:100%;height:100%;display:block;" aria-hidden="true">
      <defs>
        <linearGradient id="g_${uid}" x1="0%" y1="0%" x2="100%" y2="100%">
          <stop offset="0%" stop-color="${c}" />
          <stop offset="100%" stop-color="#152136" />
        </linearGradient>
        <radialGradient id="r_${uid}" cx="${cx}%" cy="${cy}%" r="58%">
          <stop offset="0%" stop-color="${c2}" stop-opacity="0.88" />
          <stop offset="100%" stop-color="${c}" stop-opacity="0" />
        </radialGradient>
      </defs>
      <rect width="100" height="100" fill="url(#g_${uid})" />
      <rect width="100" height="100" fill="url(#r_${uid})" />
      <circle cx="50" cy="50" r="28" fill="none" stroke="rgba(255,255,255,0.22)" stroke-width="1.4" />
      <circle cx="50" cy="50" r="14" fill="rgba(255,255,255,0.12)" stroke="rgba(255,255,255,0.34)" stroke-width="1.2" />
    </svg>
  `;

  let rawUrl = item?.thumbnail || "";
  if (!rawUrl && item?.id && !item?.browseId && !item.demo) {
    rawUrl = `https://i.ytimg.com/vi/${item.id}/hqdefault.jpg`;
  }
  const src = proxyThumbUrl(rawUrl, sizePx);
  if (!src) return `<div class="thumb-wrap">${fallbackSvg}</div>`;

  const loadingAttr = eager ? "eager" : "lazy";
  const prioAttr = eager ? "high" : "auto";
  // No inline onload/onerror: the app's security policy blocks them. See watchThumbs().
  const direct = sizeYtThumb(rawUrl, sizePx);
  return `<div class="thumb-wrap">${fallbackSvg}<div class="thumb-shimmer"></div><img class="vitra-thumb" src="${esc(src)}" data-direct="${esc(direct !== src ? direct : "")}" alt="" loading="${loadingAttr}" decoding="async" fetchpriority="${prioAttr}" /></div>`;
}

const NOTE_ICON = `<div class="thumb-note">${iconSvg("music", "45%")}</div>`;

function thumbFailed(img) {
  if (!img.isConnected) return;
  const direct = img.dataset.direct;
  if (direct) {
    invoke?.("js_log", { message: `image fallback to direct URL: ${direct}` });
    img.dataset.direct = "";
    img.src = direct;
    startThumbTimer(img);
  } else {
    img.parentElement.innerHTML = NOTE_ICON;
  }
}

function startThumbTimer(img) {
  clearTimeout(img.thumbTimer);
  img.thumbTimer = setTimeout(() => {
    if (!img.classList.contains("loaded")) thumbFailed(img);
  }, 4000);
}

function thumbLoaded(img) {
  clearTimeout(img.thumbTimer);
  img.classList.add("loaded");
  [...img.parentElement.children].forEach((el) => el !== img && el.remove());
}

// The 4 s clock starts when a picture scrolls into view (lazy pictures wait until then).
function watchThumbs() {
  const seen = new IntersectionObserver((entries) => {
    entries.forEach((e) => {
      if (!e.isIntersecting) return;
      seen.unobserve(e.target);
      if (!e.target.classList.contains("loaded")) startThumbTimer(e.target);
    });
  });
  const isThumb = (el) => el.classList?.contains("vitra-thumb");
  document.addEventListener("load", (e) => isThumb(e.target) && thumbLoaded(e.target), true);
  document.addEventListener("error", (e) => isThumb(e.target) && thumbFailed(e.target), true);
  new MutationObserver((changes) => {
    changes.forEach((c) => c.addedNodes.forEach((n) => {
      n.querySelectorAll?.("img.vitra-thumb").forEach((img) => seen.observe(img));
    }));
  }).observe(document.body, { childList: true, subtree: true });
}

function currentTrack() {
  return state.queue[state.currentIndex] || NOTHING;
}

function setStatus(msg) {
  const el = $("stage-status");
  if (el) el.textContent = msg || "";
}

function setStageMode(mode) {
  state.stageMode = mode;
  $("btn-lyrics").classList.toggle("active", mode === "lyrics");
  document.querySelectorAll("[data-stage-tab]").forEach((b) => {
    b.classList.toggle("active", b.dataset.stageTab === mode);
  });
  renderStage();
}

function showLoginScreen() {
  $("login-screen").classList.remove("hidden");
  $("app-shell").classList.add("hidden");
}

function showAppShell() {
  $("login-screen").classList.add("hidden");
  $("app-shell").classList.remove("hidden");
  document.querySelectorAll("[data-stage-tab]").forEach((b) => {
    b.classList.toggle("active", b.dataset.stageTab === state.stageMode);
  });
  $("btn-lyrics").classList.toggle("active", state.stageMode === "lyrics");
  renderAll();
}

async function initBoot() {
  if (!invoke) {
    showLoginScreen();
    return;
  }
  try {
    const flags = await invoke("get_boot_flags");
    state.embedPort = flags.embedPort || 0;
    state.screenshot = flags.screenshotMode;
    if (flags.demo) {
      enterDemoView();
      return;
    }
    // A screenshot run must never ask for the Keychain password.
    if (flags.screenshotMode) {
      showLoginScreen();
      return;
    }
    const status = await invoke("auth_restore");
    if (status.loggedIn) {
      await openSignedIn();
    } else {
      showLoginScreen();
    }
  } catch (err) {
    showLoginScreen();
    invoke("js_log", { message: `session: ${err}` });
    $("login-error").textContent = "Sesi tidak bisa dibuka, silakan masuk lagi.";
    $("login-error").classList.remove("hidden");
  }
}

async function handleGoogleLogin() {
  const btn = $("btn-google-login");
  const label = $("login-btn-label");
  const cancelBtn = $("btn-login-cancel");
  const errBox = $("login-error");

  errBox.classList.add("hidden");
  btn.disabled = true;
  label.textContent = "Menunggu login di browser...";
  cancelBtn.classList.remove("hidden");

  try {
    const status = await invoke("auth_login");
    if (status.loggedIn) await openSignedIn();
  } catch (err) {
    errBox.textContent = String(err);
    errBox.classList.remove("hidden");
  } finally {
    btn.disabled = false;
    label.textContent = "Masuk dengan Google";
    cancelBtn.classList.add("hidden");
  }
}

function enterOfflineView() {
  if (invoke) {
    invoke("auth_offline").catch(() => {});
  }
  state.loggedIn = false;
  state.offline = true;
  showAppShell();
  setStageMode("explore"); // public pages work without an account
}

function applyData(home, lib) {
  const next = {
    homeSections: home?.sections ?? state.homeSections,
    playlists: lib?.playlists ?? state.playlists,
    liked: lib?.liked ?? state.liked,
    artists: lib?.artists ?? state.artists,
    history: lib?.history ?? state.history,
  };
  const signature = JSON.stringify(next);
  if (signature === state.dataSignature) return; // nothing new: no redraw, no flicker
  state.dataSignature = signature;
  Object.assign(state, next);
  state.likedIds = new Set(state.liked.map((s) => s.id));

  const pool = state.liked.length ? state.liked : collectHomeSongs();
  if (pool.length && !state.playing && !state.restored && state.progressSec === 0) {
    state.queue = dedupSongs(pool);
    state.currentIndex = 0;
  }
  const scroll = $("stage-scroll").scrollTop;
  renderAll();
  $("stage-scroll").scrollTop = scroll;
  if (state.sessionReady) mountPlayer();
  if (state.embedLoaded && !state.playing && !state.restored && state.progressSec === 0) {
    postYtCmd({ cmd: "cue", vid: currentTrack().id });
  }
}

// Signed in: draw the last saved copy at once, then refresh quietly.
async function openSignedIn() {
  state.loggedIn = true;
  state.offline = false;
  state.demo = false;
  state.accountEpoch += 1;
  state.searchRequest += 1;
  state.detailRequest += 1;
  state.suggestRequest += 1;
  clearTimeout(state.suggestTimer);
  // Nothing from a previous account (or offline browsing) may show through.
  state.account = null;
  state.homeSections = [];
  state.playlists = [];
  state.liked = [];
  state.likedIds = new Set();
  state.artists = [];
  state.history = [];
  state.queue = [];
  state.manual = [];
  state.seed = null;
  state.radioSeed = null;
  state.currentIndex = 0;
  state.progressSec = 0;
  state.playerDuration = 0;
  state.playing = false;
  state.detailPage = null;
  state.searchQuery = "";
  state.searchResults = { songs: [], albums: [], artists: [], playlists: [] };
  state.lyrics = null;
  state.lyricsLoading = false;
  state.lyricsRequest += 1;
  state.activeLyricIdx = -1;
  state.tap = null;
  state.stageMode = "home";
  exploreData = null;
  clearAbLoop();
  state.dataSignature = "";
  const cached = await invoke("ytm_cached").catch(() => null);
  showAppShell();
  if (cached) applyData(cached.home, cached.library);
  fetchAccount();
  await restoreSession();
  syncYouTubeMusic(true);
}

async function syncYouTubeMusic(force = false) {
  if (!invoke || !state.loggedIn) return;
  if (state.syncing) {
    // One sync at a time; a sign-in during an old sync queues its own.
    if (state.syncEpoch !== state.accountEpoch) state.syncAgain = true;
    return;
  }
  state.syncing = true;
  const epoch = state.accountEpoch;
  state.syncEpoch = epoch;
  const t0 = performance.now();
  setStatus("Menyinkronkan YouTube Music...");
  $("btn-sync-pill").classList.add("syncing");
  try {
    // Home and Library draw as each one arrives.
    const load = (command, apply) =>
      invoke(command, { force }).then((res) => { if (state.loggedIn && epoch === state.accountEpoch) apply(res); });
    const results = await Promise.allSettled([
      load("ytm_home", (home) => applyData(home, null)),
      load("ytm_library", (lib) => applyData(null, lib)),
    ]);
    if (epoch !== state.accountEpoch) return;
    const failed = results.find((r) => r.status === "rejected");
    setStatus(failed ? String(failed.reason) : "Tersinkron dengan YouTube Music · baru saja");
    invoke("js_log", { message: `sync took ${Math.round(performance.now() - t0)} ms` });
  } finally {
    state.syncing = false;
    $("btn-sync-pill").classList.remove("syncing");
    if (state.syncAgain) {
      state.syncAgain = false;
      if (state.loggedIn) syncYouTubeMusic(true);
    }
  }
}

function dedupSongs(list) {
  const seen = new Set();
  const out = [];
  for (const s of list || []) {
    if (!s?.id || seen.has(s.id)) continue;
    seen.add(s.id);
    out.push(s);
  }
  return out;
}

function collectHomeSongs() {
  const out = [];
  for (const sec of state.homeSections) {
    for (const it of sec.items) {
      if (it.kind === "song") out.push(it);
    }
  }
  return out;
}

function renderAll() {
  renderProfile();
  renderLibrary();
  renderStage();
  renderQueue();
  renderPlayer();
}

// The name the profile shows: a local edit wins over the Google account name.
function profileName() {
  if (profile.displayName) return profile.displayName;
  if (state.account?.name) return state.account.name;
  return state.loggedIn ? "Akun YouTube Music" : "Pengguna Vitra";
}

function renderProfile() {
  const name = profileName();
  $("menu-user-name").textContent = state.loggedIn || state.demo ? name : "Mode Offline";
  $("menu-user-mode").textContent = state.account?.handle
    || (state.loggedIn ? "Tersinkron dengan YouTube Music" : "Pratinjau Offline");
  $("btn-sync-pill").innerHTML = state.loggedIn ? `${Icon("refresh-cw", 16)}<span>Sinkronisasi</span>` : "<span>Mode Offline</span>";
  $("avatar-initial").textContent = (name.trim()[0] || "V").toUpperCase();
  const img = $("avatar-img");
  const src = state.account?.avatar ? proxyThumbUrl(state.account.avatar, 96) : "";
  if (src) {
    if (img.dataset.src !== src) {
      img.dataset.src = src;
      img.src = src;
    }
    img.classList.remove("hidden");
    $("avatar-initial").classList.add("hidden");
  } else {
    img.classList.add("hidden");
    $("avatar-initial").classList.remove("hidden");
  }
}

// Name, handle and photo of the signed-in account. Quiet on failure: the
// profile falls back to a generic name and the initial avatar.
async function fetchAccount() {
  if (!invoke || !state.loggedIn) return;
  const epoch = state.accountEpoch;
  try {
    const account = await invoke("ytm_account");
    if (!state.loggedIn || epoch !== state.accountEpoch) return; // signed out while it loaded
    if (account?.name || account?.avatar) state.account = account;
    renderProfile();
    if (state.stageMode === "profile") renderStage();
  } catch { /* generic profile still works */ }
}

function renderLibrary() {
  const list = $("library-list");
  const q = state.libQuery.trim().toLowerCase();
  const rows = [];

  if (state.libFilter === "all" || state.libFilter === "playlist") {
    rows.push({
      title: "Liked Music",
      sub: `Playlist • ${state.liked.length} lagu`,
      html: `<div class="lib-thumb" style="background:#4C8BF5;color:#fff;">${Icon("heart", 18, "filled")}</div>`,
      onClick: () => openLocalDetail("Liked Music (LM)", "Lagu yang kamu sukai di YouTube Music", state.liked),
    });
    for (const pl of state.playlists) {
      rows.push({
        title: pl.title,
        sub: pl.subtitle || "Playlist",
        html: `<div class="lib-thumb">${makeThumbHtml(pl)}</div>`,
        onClick: () => openBrowseDetail(pl.browseId, pl.title),
      });
    }
  }

  if (state.libFilter === "all" || state.libFilter === "artist") {
    for (const art of state.artists) {
      rows.push({
        title: art.name,
        sub: art.subtitle || "Artis",
        html: `<div class="lib-thumb round">${makeThumbHtml(art)}</div>`,
        onClick: () => openBrowseDetail(art.browseId, art.name),
      });
    }
  }

  if (state.libFilter === "album") {
    const seen = new Set();
    for (const sec of state.homeSections) {
      for (const it of sec.items) {
        if (it.kind === "album" && !seen.has(it.browseId)) {
          seen.add(it.browseId);
          rows.push({
            title: it.title,
            sub: `Album • ${it.artist}`,
            html: `<div class="lib-thumb">${makeThumbHtml(it)}</div>`,
            onClick: () => openBrowseDetail(it.browseId, it.title),
          });
        }
      }
    }
  }

  const filtered = rows.filter((r) => !q || r.title.toLowerCase().includes(q) || r.sub.toLowerCase().includes(q));
  list.innerHTML = "";
  if (!filtered.length) {
    list.innerHTML = `<div class="empty-state">${state.loggedIn ? "Belum ada item pada kategori ini." : "Masuk dengan Google untuk menyinkronkan Library YouTube Music."}</div>`;
    return;
  }

  for (const r of filtered) {
    const el = document.createElement("div");
    el.className = "lib-item";
    el.innerHTML = `${r.html}<div class="lib-meta"><div class="title">${esc(r.title)}</div><div class="sub">${esc(r.sub)}</div></div>`;
    el.addEventListener("click", r.onClick);
    list.appendChild(el);
  }
}

function renderStage() {
  const host = $("stage-scroll");
  if (state.stageMode === "search") {
    renderSearchStage(host);
    return;
  }
  if (state.stageMode === "detail") {
    renderDetailStage(host);
    return;
  }
  if (state.stageMode === "explore") {
    renderExploreStage(host);
    return;
  }
  if (state.stageMode === "radio") {
    renderRadioStage(host);
    return;
  }
  if (state.stageMode === "library") {
    renderLibraryStage(host);
    return;
  }
  if (state.stageMode === "lyrics") {
    renderLyricsStage(host);
    return;
  }
  if (state.stageMode === "history") {
    renderHistoryStage(host);
    return;
  }
  if (state.stageMode === "settings") {
    renderSettingsStage(host);
    return;
  }
  if (state.stageMode === "profile") {
    renderProfileStage(host);
    return;
  }
  renderHomeStage(host);
}

function renderHomeStage(host) {
  const homeSongs = collectHomeSongs();
  const candidates = [
    { kind: "liked", key: "liked_lm", title: "Liked Music", thumbnail: state.liked[0]?.thumbnail || "", color: "#4C8BF5", act: () => openLocalDetail("Liked Music (LM)", `${state.liked.length} lagu`, state.liked) },
    ...state.playlists.slice(0, 3).map((pl) => ({ kind: "playlist", key: `pl:${pl.browseId}`, ...pl })),
    ...homeSongs.slice(0, 8).map((s) => ({ kind: "song", key: `s:${s.id}`, ...s })),
  ];
  const seenQuick = new Set();
  const quickItems = [];
  for (const item of candidates) {
    const k = item.key || item.title;
    if (seenQuick.has(k)) continue;
    seenQuick.add(k);
    quickItems.push(item);
    if (quickItems.length >= 8) break;
  }

  host.innerHTML = `<div class="shortcut-grid" id="shortcut-grid"></div><div id="home-sections-host"></div>`;

  const sg = $("shortcut-grid");
  quickItems.forEach((sc) => {
    const card = document.createElement("div");
    card.className = "shortcut-card";
    card.innerHTML = `<div class="shortcut-thumb">${makeThumbHtml(sc, 120, true)}</div><div class="shortcut-title">${esc(sc.title)}</div>`;
    card.addEventListener("click", () => {
      if (sc.act) sc.act();
      else if (sc.kind === "playlist") openBrowseDetail(sc.browseId, sc.title);
      else if (sc.kind === "song") {
        const list = homeSongs;
        const idx = list.findIndex((x) => x.id === sc.id);
        playFromList(list, idx >= 0 ? idx : 0);
      }
    });
    sg.appendChild(card);
  });

  const secHost = $("home-sections-host");
  if (!state.homeSections.length) {
    secHost.innerHTML = `<div class="empty-card"><h4>Beranda YouTube Music kosong</h4><p>Klik Sinkronisasi untuk memuat Quick Picks, Mix, dan rekomendasi YouTube Music.</p></div>`;
    return;
  }

  state.homeSections.forEach((sec, idx) => {
    const rowId = `home-row-${idx}`;
    const head = document.createElement("div");
    head.className = "section-head";
    head.innerHTML = `<h3>${esc(sec.title)}</h3><button class="show-all" type="button">Show all</button>`;
    head.querySelector(".show-all").addEventListener("click", () => {
      const songs = sec.items.filter((x) => x.kind === "song");
      if (songs.length) openLocalDetail(sec.title, "YouTube Music", songs);
      else if (sec.items[0]?.browseId) openBrowseDetail(sec.items[0].browseId, sec.title);
    });
    secHost.appendChild(head);

    const row = document.createElement("div");
    row.className = "card-row";
    row.id = rowId;
    secHost.appendChild(row);
    fillHomeItemRow(row, sec.items.slice(0, 4), idx < 2);
  });
}

function fillHomeItemRow(row, items, eager = false) {
  items.forEach((item) => {
    const card = document.createElement("div");
    card.className = "album-card";
    const title = item.title || item.name || "Vitra";
    const sub = item.artist || item.subtitle || "YouTube Music";
    card.innerHTML = `
      <div class="album-art">
        ${makeThumbHtml(item, 226, eager)}
        <div class="hover-play">
          ${Icon("play", 16)}
        </div>
      </div>
      <div class="album-title">${esc(title)}</div>
      <div class="album-sub">${esc(sub)}</div>
    `;
    card.addEventListener("click", () => {
      if (item.kind === "song") {
        const songs = items.filter((x) => x.kind === "song");
        const pos = songs.findIndex((s) => s.id === item.id);
        playFromList(songs, pos >= 0 ? pos : 0);
      } else if (item.browseId) {
        openBrowseDetail(item.browseId, title);
      }
    });
    row.appendChild(card);
  });
}

function renderRadioStage(host) {
  const cur = currentTrack();
  const upcoming = state.queue.slice(state.currentIndex + 1);
  host.innerHTML = `
    <div class="section-head">
      <h3>Radio dari "${esc(cur.title)}"</h3>
      <button id="btn-refresh-radio" class="show-all" type="button">Muat Radio Baru</button>
    </div>
    <div id="radio-tracks"></div>
  `;
  $("btn-refresh-radio").addEventListener("click", () => loadUpNextRadio(cur));
  renderTrackListInto(
    $("radio-tracks"),
    upcoming.length ? upcoming : state.queue,
    "Putar lagu apa saja untuk memuat radio otomatis dari YouTube Music."
  );
}

function renderLibraryStage(host) {
  host.innerHTML = `
    <div class="section-head"><h3>Koleksi</h3></div>
    <div class="info-banner">${state.loggedIn ? "Tersinkron dengan YouTube Music (Liked Music, Playlist, Artis, & Riwayat)." : "Mode Offline — masuk dengan Google untuk melihat koleksi YouTube Music."}</div>
    <div class="section-head"><h3 style="font-size:16px;">Playlist Kamu</h3></div>
    <div class="card-row" id="lib-stage-pls"></div>
    <div class="section-head"><h3 style="font-size:16px;">Liked Music (LM)</h3></div>
    <div id="lib-stage-liked"></div>
    <div class="section-head" style="margin-top:16px;"><h3 style="font-size:16px;">Riwayat YouTube Music</h3></div>
    <div id="lib-stage-hist"></div>
  `;
  const plRow = $("lib-stage-pls");
  if (!state.playlists.length) {
    plRow.innerHTML = `<div class="empty-state" style="grid-column:1/-1;">Belum ada playlist tersinkron.</div>`;
  } else {
    state.playlists.slice(0, 8).forEach((pl) => {
      const card = document.createElement("div");
      card.className = "album-card";
      card.innerHTML = `<div class="album-art">${makeThumbHtml(pl)}</div><div class="album-title">${esc(pl.title)}</div><div class="album-sub">${esc(pl.subtitle || "Playlist")}</div>`;
      card.addEventListener("click", () => openBrowseDetail(pl.browseId, pl.title));
      plRow.appendChild(card);
    });
  }
  renderTrackListInto($("lib-stage-liked"), state.liked, "Belum ada lagu di Liked Music.");
  renderTrackListInto($("lib-stage-hist"), state.history, "Riwayat YouTube Music kosong.");
}

async function loadLyricsForCurrent() {
  const cur = currentTrack();
  if (!invoke || !cur?.id || cur.demo) {
    state.lyrics = { found: false, synced: false, lines: [], plainLines: [], source: "", offsetMs: 0 };
    state.lyricsLoading = false;
    refreshLyrics();
    return;
  }
  state.lyricsLoading = true;
  state.activeLyricIdx = -1;
  refreshLyrics();
  // A slow answer for a skipped song must not replace the current song's lyrics.
  const request = ++state.lyricsRequest;
  state.lyrics = null;
  let result;
  try {
    result = await invoke("fetch_lyrics", {
      videoId: cur.id,
      title: cur.title,
      artist: cur.artist,
      channelTitle: "",
      album: cur.album || "",
      durationSec: Math.round(state.playerDuration || cur.durationSec || 0),
    });
  } catch {
    result = { found: false, synced: false, lines: [], plainLines: [], source: "", offsetMs: 0 };
  }
  if (request !== state.lyricsRequest) return;
  state.lyrics = result;
  state.lyricsLoading = false;
  state.activeLyricIdx = -1;
  refreshLyrics();
  const next = state.queue[state.currentIndex + 1];
  if (next) {
    invoke("prefetch_lyrics", {
      videoId: next.id,
      title: next.title,
      artist: next.artist,
      channelTitle: "",
      album: next.album || "",
      durationSec: next.durationSec || 0,
    }).catch(() => {});
  }
}

// Rough syllable count: vowel groups for Latin words, one per kana, two per kanji.
function syllables(line) {
  const latin = (line.toLowerCase().match(/[aeiouyàáâäéèêëíìîïóòôöúùûü]+/g) || []).length;
  const kana = (line.match(/[\u3040-\u30ff\uac00-\ud7a3]/g) || []).length;
  const kanji = (line.match(/[\u4e00-\u9fff]/g) || []).length;
  return latin + kana + kanji * 2;
}

// Guessed timing for plain lyrics: lines share the song by syllables; blank lines are a short pause.
// Cached by the lyrics array itself plus the length: this runs on every player tick.
let estimateCache = { plain: null, durationSec: 0, lines: [] };
function estimateLines(plain, durationSec) {
  if (estimateCache.plain === plain && estimateCache.durationSec === durationSec) return estimateCache.lines;
  const lines = guessLines(plain, durationSec);
  estimateCache = { plain, durationSec, lines };
  return lines;
}

function guessLines(plain, durationSec) {
  if (!durationSec || !plain.some((t) => t.trim())) return [];
  const counts = plain.map((t) => (t.trim() ? Math.max(1, syllables(t)) : 0));
  const sung = counts.filter(Boolean);
  const pause = (sung.reduce((a, b) => a + b, 0) / sung.length) * 0.6;
  const weights = counts.map((c) => c || pause);
  const total = weights.reduce((a, b) => a + b, 0);
  const start = durationSec * 0.08; // intro
  const span = durationSec * 0.89; // a little is left for the outro
  let before = 0;
  return plain.map((text, i) => {
    const timeMs = Math.round((start + (span * before) / total) * 1000);
    before += weights[i];
    return { timeMs, text };
  });
}

// What the panel shows: real timestamps, or guessed ones for plain lyrics.
function shownLyrics() {
  const lyr = state.lyrics;
  if (!lyr?.found) return { lines: [], kind: "none" };
  if (lyr.synced) return { lines: lyr.lines, kind: lyr.kind };
  const length = state.playerDuration || currentTrack()?.durationSec || 0;
  const lines = estimateLines(lyr.plainLines, length);
  return lines.length ? { lines, kind: "estimate" } : { lines: [], kind: "static" };
}

function computeActiveLyricIdx() {
  const { lines } = shownLyrics();
  const posMs = state.progressSec * 1000 + (state.lyrics?.offsetMs || 0);
  let idx = -1;
  for (let i = 0; i < lines.length; i += 1) {
    if (lines[i].timeMs <= posMs) idx = i;
    else break;
  }
  return idx;
}

// Keeps the active line a third of the way down, unless the listener is scrolling.
function scrollToActiveLine(behavior = "smooth") {
  const box = $("lyrics-scroll");
  const line = box?.querySelector(".lyric-line.active");
  if (!line || state.tap || performance.now() < state.userScrollUntil) return;
  box.scrollTo({ top: line.offsetTop - box.clientHeight / 3, behavior });
}

function updateActiveLyricHighlight() {
  if (!lyricsVisible() || state.tap) return;
  const idx = computeActiveLyricIdx();
  if (idx !== state.activeLyricIdx) {
    // Only the line that stops and the line that starts change class.
    const host = overlayOpen() ? $("overlay-lyrics") : $("stage-scroll");
    const lines = host?.querySelectorAll("#lyrics-scroll .lyric-line");
    lines?.[state.activeLyricIdx]?.classList.remove("active");
    lines?.[idx]?.classList.add("active");
    state.activeLyricIdx = idx;
    scrollToActiveLine();
  } else if (state.userScrollUntil && performance.now() >= state.userScrollUntil) {
    state.userScrollUntil = 0;
    scrollToActiveLine();
  }
}

async function nudgeLyricsOffset(deltaMs) {
  const cur = currentTrack();
  if (!cur || !state.lyrics) return;
  const nextOffset = (state.lyrics.offsetMs || 0) + deltaMs;
  state.lyrics.offsetMs = nextOffset;
  if (invoke) {
    try {
      state.lyrics.offsetMs = await invoke("set_lyrics_offset", { videoId: cur.id, offsetMs: nextOffset });
    } catch {}
  }
  const badge = $("lyrics-offset-val");
  if (badge) badge.textContent = `${(state.lyrics.offsetMs / 1000).toFixed(1)}s`;
  updateActiveLyricHighlight();
}

function lyricsSourceText(lyr, kind) {
  if (kind === "manual") return "Tersinkron (manual)";
  const from = `Lirik dari ${String(lyr.source || "LRCLIB").replace(/^Source:\s*/i, "")}`;
  if (kind === "estimate") return `${from} · sinkron perkiraan`;
  return `${from} · ${kind === "static" ? "tidak tersinkron" : "tersinkron"}`;
}

// ---- "Sinkronkan sendiri": tap as each line starts
function startTapSync() {
  const lyr = state.lyrics;
  const texts = (lyr.synced ? lyr.lines.map((l) => l.text) : lyr.plainLines).filter((t) => t.trim() && t !== "♪");
  state.tap = { id: currentTrack().id, texts, times: [], source: lyr.source };
  state.progressSec = 0;
  state.timeAt = performance.now();
  state.playing = true;
  postYtCmd({ cmd: "seek", sec: 0 });
  postYtCmd({ cmd: "play" });
  document.activeElement?.blur();
  renderPlayer();
  refreshLyrics();
}

function tapLine() {
  const tap = state.tap;
  if (!tap || tap.times.length >= tap.texts.length) return;
  // The player reports five times a second; fill in the time since the last report.
  const since = state.playing ? Math.min(0.25, (performance.now() - state.timeAt) / 1000) : 0;
  tap.times.push(Math.round((state.progressSec + since) * 1000));
  refreshLyrics();
}

function renderTapStage(host) {
  const { texts, times } = state.tap;
  const done = times.length >= texts.length;
  host.innerHTML = `
    <div class="section-head"><h3>Sinkronkan sendiri</h3></div>
    <div class="lyrics-stage-box">
      <div class="lyrics-offset-bar">
        <button id="btn-tap" class="pill-mini" type="button" ${done ? "disabled" : ""}>Baris berikutnya (Spasi)</button>
        <button id="btn-tap-undo" class="pill-mini" type="button" ${times.length ? "" : "disabled"}>Undo</button>
        <button id="btn-tap-save" class="pill-mini" type="button" ${times.length ? "" : "disabled"}>Simpan</button>
        <button id="btn-tap-cancel" class="pill-mini" type="button">Batal</button>
        <span class="lyrics-badge">${times.length} / ${texts.length}</span>
      </div>
      <div id="lyrics-scroll" class="lyrics-scroll">
        ${texts.map((t, i) => `<div class="lyric-line ${i === times.length - 1 ? "active" : ""} ${i === times.length ? "upcoming" : ""}">${esc(t)}</div>`).join("")}
      </div>
    </div>
  `;
  const box = $("lyrics-scroll");
  const next = box.children[Math.min(times.length, texts.length - 1)];
  box.scrollTop = next.offsetTop - box.clientHeight / 3;
  $("btn-tap").addEventListener("click", tapLine);
  $("btn-tap-undo").addEventListener("click", () => { state.tap.times.pop(); refreshLyrics(); });
  $("btn-tap-cancel").addEventListener("click", () => { state.tap = null; refreshLyrics(); });
  $("btn-tap-save").addEventListener("click", saveTapSync);
}

async function saveTapSync() {
  const { id, texts, times, source } = state.tap;
  const lines = times.map((timeMs, i) => ({ timeMs, text: texts[i] }));
  if (times.length < texts.length) {
    setStatus(`Belum selesai: ${texts.length - times.length} baris lagi. Selesaikan dulu atau Batal.`);
    return;
  }
  try {
    await invoke("save_manual_lyrics", { videoId: id, lines });
  } catch (err) {
    setStatus(String(err));
    return;
  }
  // Text from a licensed provider may be kept here, but not published.
  const licensed = /lyricfind|musixmatch/i.test(source);
  state.tap = null;
  state.lyrics = { found: true, synced: true, lines, plainLines: [], source: "kamu", offsetMs: 0, kind: "manual", shareable: !licensed };
  state.activeLyricIdx = -1;
  setStatus("Sinkron manual disimpan.");
  refreshLyrics();
}

// Two clicks: what is sent becomes public.
async function shareToLrclib(button) {
  const cur = currentTrack();
  if (!cur.album || cur.album === "YouTube Music") {
    setStatus("LRCLIB butuh nama album, dan lagu ini tidak punya.");
    return;
  }
  if (!button.dataset.armed) {
    button.dataset.armed = "1";
    button.textContent = "Klik lagi untuk kirim (jadi publik)";
    return;
  }
  button.disabled = true;
  button.textContent = "Mengirim...";
  try {
    await invoke("publish_lyrics", {
      title: cur.title, artist: cur.artist, album: cur.album,
      durationSec: Math.round(state.playerDuration || cur.durationSec),
      lines: state.lyrics.lines,
    });
    button.textContent = "Terkirim";
  } catch (err) {
    setStatus(String(err));
    button.textContent = "Gagal dikirim";
  }
}

function renderLyricsStage(host) {
  if (state.tap) {
    renderTapStage(host);
    return;
  }
  const cur = currentTrack();
  const lyr = state.lyrics;
  const { lines, kind } = shownLyrics();

  let bodyHtml = "";
  if (state.lyricsLoading) {
    bodyHtml = `<div class="empty-state">Mencari lirik...</div>`;
  } else if (kind === "none") {
    bodyHtml = `
      <div class="empty-card">
        <h4>Lirik belum tersedia untuk lagu ini</h4>
        <p>Tidak ditemukan lirik di YouTube Music maupun LRCLIB untuk lagu ini.</p>
      </div>
    `;
  } else {
    const active = computeActiveLyricIdx();
    state.activeLyricIdx = active;
    const rows = kind === "static" ? lyr.plainLines.map((text) => ({ text })) : lines;
    bodyHtml = `
      ${kind === "estimate" ? `<div><span class="lyrics-badge">Sinkron perkiraan</span></div>` : ""}
      <div id="lyrics-scroll" class="lyrics-scroll">
        ${rows.map((ln, i) => `<div class="lyric-line ${kind === "static" ? "plain" : ""} ${i === active ? "active" : ""}" ${ln.timeMs === undefined ? "" : `data-ms="${ln.timeMs}"`}>${esc(ln.text || (ln.timeMs === undefined ? " " : "♪"))}</div>`).join("")}
      </div>
    `;
  }

  const found = !state.lyricsLoading && kind !== "none";
  const controls = found
    ? `<div class="lyrics-offset-bar">
         ${kind === "static" ? "" : `<button id="btn-off-minus" class="pill-mini" type="button">-0.5 dtk</button>
         <span id="lyrics-offset-val" class="lyrics-badge">${((lyr.offsetMs || 0) / 1000).toFixed(1)}s</span>
         <button id="btn-off-plus" class="pill-mini" type="button">+0.5 dtk</button>`}
         <button id="btn-tap-start" class="pill-mini" type="button">Sinkronkan</button>
         ${kind === "manual" && lyr.shareable ? `<button id="btn-share" class="pill-mini" type="button">Bagikan ke LRCLIB</button>` : ""}
       </div>`
    : "";

  host.innerHTML = `
    <div class="section-head"><h3>Lirik</h3></div>
    <div class="lyrics-stage-box">
      <div class="lyrics-header">
        <div class="lyrics-track-info">
          <div class="lyrics-stage-art">${makeThumbHtml(cur)}</div>
          <div>
            <strong style="font-size:17px;">${esc(cur.title)}</strong>
            <div style="color:var(--text-muted);font-size:12.5px;margin-top:3px;">${esc(cur.artist)} • ${esc(cur.album)}</div>
          </div>
        </div>
        ${controls}
      </div>
      ${bodyHtml}
      ${found ? `<div class="lyrics-source">${esc(lyricsSourceText(lyr, kind))}</div>` : ""}
    </div>
  `;
  if (!found) return;

  $("btn-off-minus")?.addEventListener("click", () => nudgeLyricsOffset(-500));
  $("btn-off-plus")?.addEventListener("click", () => nudgeLyricsOffset(500));
  $("btn-tap-start").addEventListener("click", startTapSync);
  $("btn-share")?.addEventListener("click", (e) => shareToLrclib(e.currentTarget));
  const box = $("lyrics-scroll");
  const hold = () => { state.userScrollUntil = performance.now() + 4000; };
  ["wheel", "touchmove", "pointerdown"].forEach((type) => box.addEventListener(type, hold, { passive: true }));
  box.querySelectorAll(".lyric-line[data-ms]").forEach((el) => {
    el.addEventListener("click", () => {
      const sec = Math.max(0, (Number(el.dataset.ms) - (lyr.offsetMs || 0)) / 1000);
      state.progressSec = sec;
      state.userScrollUntil = 0;
      postYtCmd({ cmd: "seek", sec });
      renderPlayer();
      updateActiveLyricHighlight();
    });
  });
  scrollToActiveLine("auto");
}

// options: play(index), menu(song) → extra entries, move(from, to) for drag to reorder.
function renderTrackListInto(container, tracks, emptyText, options = {}) {
  container.innerHTML = "";
  if (!tracks.length) {
    container.innerHTML = `<div class="empty-state">${esc(emptyText)}</div>`;
    return;
  }
  const cur = currentTrack();
  tracks.forEach((tr, i) => {
    const row = document.createElement("div");
    row.className = `track-row ${cur?.id === tr.id ? "active" : ""}`;
    row.innerHTML = `
      <div class="tr-num">${i + 1}</div>
      <div class="tr-art">${makeThumbHtml(tr)}</div>
      <div class="tr-meta"><div class="tr-title">${esc(tr.title)}</div><div class="tr-sub">${esc(tr.artist)}</div></div>
      <button class="tr-more" type="button" title="Menu">${Icon("ellipsis", 16)}</button>
      <div class="tr-dur">${tr.durationSec ? fmtTime(tr.durationSec) : ""}</div>
    `;
    const menu = (e) => {
      e.preventDefault();
      e.stopPropagation();
      songMenu(e.clientX, e.clientY, tr, options.menu?.(tr) || []);
    };
    row.querySelector(".tr-more").addEventListener("click", menu);
    row.addEventListener("contextmenu", menu);
    row.addEventListener("click", () => (options.play ? options.play(i) : playFromList(tracks, i)));
    if (options.move) draggableRow(row, "list", i, options.move);
    container.appendChild(row);
  });
}

function addToQueue(track) {
  if (!track?.id) return;
  if (state.manual.some((s) => s.id === track.id)) {
    setStatus(`Sudah ada di antrean: ${track.title}`);
    return;
  }
  // It moves out of the radio part if it was there.
  state.queue = state.queue.filter((s, i) => i <= state.currentIndex || s.id !== track.id);
  state.manual.push(track);
  setStatus(`Ditambahkan ke antrean: ${track.title}`);
  renderQueue();
}

function clearQueue() {
  state.manual = [];
  state.queue = state.queue.slice(0, state.currentIndex + 1);
  renderQueue();
}

function queueRow(tr, list, idx, from, onClick) {
  const item = document.createElement("div");
  item.className = "q-item";
  item.innerHTML = `
    <div class="q-art">${makeThumbHtml(tr)}</div>
    <div class="q-meta"><div class="q-title">${esc(tr.title)}</div><div class="q-artist">${esc(tr.artist)}</div></div>
    <div class="q-actions"><button class="q-act-btn del" type="button" title="Hapus">${Icon("x", 16)}</button></div>
  `;
  item.querySelector(".del").addEventListener("click", (ev) => {
    ev.stopPropagation();
    list.splice(idx, 1);
    renderQueue();
  });
  item.addEventListener("click", onClick);
  item.addEventListener("contextmenu", (e) => { e.preventDefault(); songMenu(e.clientX, e.clientY, tr); });
  draggableRow(item, list === state.manual ? "mine" : "radio", idx, (a, b) => {
    if (a >= from && b >= from) moveWithin(list, a, b);
    renderQueue();
  });
  return item;
}

function renderQueue() {
  renderFsQueue();
  const cur = currentTrack();
  const nowHost = $("queue-now");
  const nextHost = $("queue-next");
  nowHost.innerHTML = "";
  if (cur.id) {
    nowHost.innerHTML = `
      <div class="q-item playing">
        <div class="q-art">${makeThumbHtml(cur)}</div>
        <div class="q-meta"><div class="q-title">${esc(cur.title)}</div><div class="q-artist">${esc(cur.artist)}</div></div>
      </div>
    `;
  }
  const mine = $("queue-mine");
  mine.innerHTML = "";
  $("queue-mine-section").classList.toggle("hidden", !state.manual.length);
  state.manual.forEach((tr, i) => {
    mine.appendChild(queueRow(tr, state.manual, i, 0, () => {
      state.manual.splice(i, 1);
      leaveCurrent("user");
      state.queue.splice(state.currentIndex + 1, 0, tr);
      state.currentIndex += 1;
      startCurrent();
    }));
  });
  nextHost.innerHTML = "";
  const from = state.currentIndex + 1;
  if (state.queue.length <= from) {
    nextHost.innerHTML = `<div class="empty-state">${state.autoplay ? "Antrean berikutnya kosong." : "Autoplay mati."}</div>`;
    return;
  }
  state.queue.slice(from).forEach((tr, offset) => {
    nextHost.appendChild(queueRow(tr, state.queue, from + offset, from, () => playFromList(state.queue, from + offset, true)));
  });
}

function duration() {
  return state.playerDuration || currentTrack()?.durationSec || 0;
}

// Dragging a seek slider: the bar follows the finger, seeks go out throttled
// and once more on release, and player time updates wait until then.
let seekPostAt = 0;
function scrubTo(fraction, final = false) {
  const dur = duration();
  if (!dur) {
    state.scrubbing = false;
    return;
  }
  state.scrubbing = true;
  state.progressSec = Math.max(0, Math.min(fraction * dur, dur));
  const now = performance.now();
  if (final || now - seekPostAt >= 250) {
    seekPostAt = now;
    postYtCmd({ cmd: "seek", sec: state.progressSec });
  }
  if (final) {
    state.scrubbing = false;
    renderPlayer();
    updateActiveLyricHighlight();
  } else {
    $("time-cur").textContent = fmtTime(state.progressSec);
    $("overlay-time").textContent = fmtTime(state.progressSec);
  }
}

function wireScrub(el) {
  const at = (e) => Number(e.target.value) / 1000;
  el.addEventListener("pointerdown", () => { state.scrubbing = true; });
  el.addEventListener("input", (e) => scrubTo(at(e)));
  el.addEventListener("change", (e) => scrubTo(at(e), true));
  el.addEventListener("pointercancel", (e) => scrubTo(at(e), true));
  el.addEventListener("blur", (e) => { if (state.scrubbing) scrubTo(at(e), true); });
}

function renderPlayer() {
  const cur = currentTrack();
  if (!cur) return;
  // Only rebuild the pictures when the song changes; this runs several times a second.
  const artKey = `${cur.id}|${cur.thumbnail}`;
  if (state.artKey !== artKey) {
    state.artKey = artKey;
    $("player-cover").innerHTML = makeThumbHtml(cur, 226, true);
  }
  $("player-title").textContent = cur.title;
  $("player-artist").textContent = cur.artist;
  $("btn-like-current").classList.toggle("liked", state.likedIds.has(cur.id));

  $("ic-play").classList.toggle("hidden", state.playing);
  $("ic-repeat").setAttribute("name", state.repeat === 2 ? "repeat-1" : "repeat");
  $("overlay-like").classList.toggle("liked", state.likedIds.has(cur.id));
  $("ic-pause").classList.toggle("hidden", !state.playing);

  const dur = duration();
  $("time-cur").textContent = fmtTime(state.progressSec);
  $("time-tot").textContent = dur ? fmtTime(dur) : "–:–";
  $("seek-slider").value = dur ? Math.round((state.progressSec / dur) * 1000) : 0;
  paintSlider($("seek-slider"));
  $("btn-shuffle").classList.toggle("active", state.shuffle);
  $("btn-repeat").classList.toggle("active", state.repeat > 0);
  updateOverlay();
  publishNowPlaying();
}

function openLocalDetail(title, subtitle, tracks) {
  state.detailPage = { browseId: "", title, subtitle, thumbnail: "", tracks: tracks || [] };
  state.stageMode = "detail";
  renderStage();
}

// "Muat Radio Baru": start over from this song.
function loadUpNextRadio(track) {
  state.seed = track;
  state.radioSeed = null;
  refillRadio();
}

function postYtCmd(msg) {
  const frame = $("yt-embed-frame");
  if (frame?.contentWindow) {
    frame.contentWindow.postMessage(msg, "*");
  }
}

function mountPlayer() {
  const cur = currentTrack();
  if (state.embedLoaded || !state.embedPort || !cur?.id || cur.demo) return;
  $("yt-embed-box").classList.remove("hidden");
  $("yt-embed-frame").src = `http://localhost:${state.embedPort}/embed?v=${encodeURIComponent(cur.id)}&t=${state.token}`;
  state.embedLoaded = true;
}

// `keepQueue`: move inside the current queue. Otherwise a new radio starts from this song.
function playFromList(list, idx, keepQueue = false, reason = "user") {
  if (!list.length) return;
  leaveCurrent(reason);
  if (!keepQueue) {
    state.queue = [...list];
    state.seed = null;
  }
  state.currentIndex = Math.max(0, Math.min(idx, state.queue.length - 1));
  startCurrent();
}

// Logs why the song is being left and tells the autoplay what the listener thought of it.
function leaveCurrent(reason) {
  const cur = currentTrack();
  if (!cur || state.countedToken !== state.token) return;
  invoke?.("js_log", { message: `next: reason=${reason} position=${state.progressSec.toFixed(1)}s duration=${state.playerDuration.toFixed(1)}s "${cur.title}"` });
  if (reason === "ended") feedback(cur, "finished");
  if (reason === "user") feedback(cur, "skip");
}

function feedback(song, event) {
  if (invoke && state.loggedIn && !song.demo) {
    invoke("queue_feedback", { song, event, position: state.progressSec }).catch(() => {});
  }
}

async function startCurrent() {
  const token = ++state.token;
  clearAbLoop(); // a new song starts without an A–B loop
  state.scrubbing = false;
  state.progressSec = 0;
  state.playerDuration = 0;
  state.playing = true;
  state.seed ??= currentTrack();
  postYtCmd({ cmd: "pause" }); // the previous song stops while the next one is prepared
  renderQueue();
  renderPlayer();

  // A video clip was picked: play the audio upload instead, without intro or outro.
  let cur = currentTrack();
  if (invoke && state.loggedIn && /OMV|UGC/.test(cur.videoType || "")) {
    const audio = await invoke("ytm_audio_version", { song: cur }).catch(() => null);
    if (token !== state.token) return;
    if (audio) {
      state.queue[state.currentIndex] = audio;
      cur = audio;
      renderQueue();
      renderPlayer();
    }
  }
  if (state.embedPort > 0 && cur?.id && !cur.demo) {
    // Before the player is ready these are dropped; "yt-ready" sends them again.
    mountPlayer();
    postYtCmd({ cmd: "load", vid: cur.id, token });
    postYtCmd({ cmd: "vol", val: state.muted ? 0 : state.volume });
    applyRate();
  }
  // Lyrics are matched by length, so they are asked for once the player knows it.
  state.tap = null;
  state.lyrics = null;
  state.lyricsRequest += 1;
  state.lyricsLoading = true;
  refreshLyrics();
  if (!state.embedPort || !cur?.id || cur.demo) loadLyricsForCurrent();
  refillRadio();
}

// Keeps more than five radio songs waiting.
async function refillRadio() {
  if (!invoke || !state.loggedIn || !state.autoplay || state.filling) return;
  const seed = state.seed;
  const cur = currentTrack();
  if (!seed || !cur?.id || seed.demo) return;
  // A new radio replaces whatever list the song was picked from.
  const fresh = state.radioSeed !== seed.id;
  const waiting = state.queue.length - state.currentIndex - 1;
  if (!fresh && waiting > 5) return;

  state.filling = true;
  try {
    const keep = state.queue.slice(0, state.currentIndex + 1);
    const before = [...(fresh ? keep : state.queue), ...state.manual].slice(-60);
    const picks = await invoke("queue_fill", { seed: seed.id, current: cur.id, before, count: fresh ? 20 : 15 });
    if (state.seed === seed && state.autoplay && picks.length) {
      const base = fresh ? state.queue.slice(0, state.currentIndex + 1) : state.queue;
      const have = new Set([...base, ...state.manual].map((s) => s.id));
      state.queue = [...base, ...picks.filter((s) => !have.has(s.id))];
      state.radioSeed = seed.id;
      renderQueue();
      if (state.stageMode === "radio") renderStage();
    }
  } catch (err) {
    invoke("js_log", { message: `radio failed: ${err}` });
  } finally {
    state.filling = false;
  }
  if (state.seed !== seed) refillRadio();
}

function togglePlay() {
  const cur = currentTrack();
  if (!cur.id) return;
  state.playing = !state.playing;
  if (cur.demo) {
    renderPlayer(); // contoh: bar bergerak sendiri, embed tidak dimuat
    return;
  }
  if (state.playing && !state.embedLoaded && state.embedPort > 0) {
    playFromList(state.queue, state.currentIndex, true);
    return;
  }
  if (state.playing && state.countedToken !== state.token) {
    // Only prepared so far (restored or cued): the player ignores "play" then, so load from here.
    postYtCmd({ cmd: "load", vid: cur.id, token: state.token, start: state.progressSec });
    postYtCmd({ cmd: "vol", val: state.muted ? 0 : state.volume });
    applyRate();
  } else {
    postYtCmd({ cmd: state.playing ? "play" : "pause" });
  }
  renderPlayer();
}

function nextTrack(reason = "user") {
  if (!state.manual.length && !currentTrack().id) return;
  if (state.manual.length) {
    const i = state.shuffle ? Math.floor(Math.random() * state.manual.length) : 0;
    const [mine] = state.manual.splice(i, 1);
    leaveCurrent(reason);
    state.queue.splice(state.currentIndex + 1, 0, mine);
    state.currentIndex += 1;
  } else if (state.currentIndex + 1 < state.queue.length) {
    leaveCurrent(reason);
    state.currentIndex += 1;
  } else if (state.repeat === 1) {
    leaveCurrent(reason);
    state.currentIndex = 0;
  } else {
    state.playing = false;
    postYtCmd({ cmd: "pause" });
    renderPlayer();
    return;
  }
  startCurrent();
}

function prevTrack() {
  if (state.progressSec > 10) {
    state.progressSec = 0;
    postYtCmd({ cmd: "seek", sec: 0 });
    renderPlayer();
    return;
  }
  if (!state.queue.length) return;
  state.currentIndex = (state.currentIndex - 1 + state.queue.length) % state.queue.length;
  playFromList(state.queue, state.currentIndex, true);
}

window.addEventListener("message", (ev) => {
  if (ev.source !== $("yt-embed-frame").contentWindow) return;
  const msg = ev.data;
  const cur = currentTrack();
  if (msg?.type === "yt-ready") {
    postYtCmd({ cmd: "vol", val: state.muted ? 0 : state.volume });
    if (cur.id !== msg.vid || state.progressSec > 0) {
      postYtCmd({ cmd: state.playing ? "load" : "cue", vid: cur.id, token: state.token, start: state.progressSec });
    }
    else if (state.playing) postYtCmd({ cmd: "play", token: state.token });
    applyRate();
    return;
  }
  // Late news about an earlier song is ignored.
  if (msg?.token !== state.token || (msg.vid && msg.vid !== cur.id)) return;
  if (msg.durationSec > 0) {
    state.playerDuration = msg.durationSec;
    if (state.lyricsToken !== msg.token) {
      state.lyricsToken = msg.token;
      loadLyricsForCurrent();
    }
  }
  if (msg.type === "yt-time") {
    if (msg.state === 1 && !state.scrubbing) {
      state.progressSec = msg.timeSec;
      state.timeAt = performance.now();
      if (!checkAbLoop()) {
        renderPlayer();
        updateActiveLyricHighlight();
        maybeScrobble();
      }
    }
    return;
  }
  if (msg.type === "yt-error") {
    // 2 bad id, 5 player error, 100 removed, 101/150 not allowed outside YouTube.
    if (![2, 5, 100, 101, 150].includes(msg.data) || state.handledToken === msg.token) return;
    state.handledToken = msg.token;
    state.lyricsLoading = false;
    invoke("js_log", { message: `player error ${msg.data} for ${cur.id}` });
    state.failedInRow += 1;
    setStatus(`"${cur.title}" tidak bisa diputar di luar YouTube (kode ${msg.data}).`);
    state.countedToken = state.token; // so the skip is logged
    if (state.failedInRow <= 3) nextTrack("error");
    else { state.playing = false; renderPlayer(); }
  } else if (msg.data === 1 || msg.data === 2) {
    state.playing = msg.data === 1;
    if (state.playing) {
      state.failedInRow = 0;
      if (state.countedToken !== msg.token) {
        state.countedToken = msg.token;
        feedback(cur, "start");
        onSongStart(cur);
      }
      // Started with the play button on a waiting song: begin its radio too.
      if (!state.seed) {
        state.seed = cur;
        refillRadio();
      }
    }
    renderPlayer();
  } else if (msg.data === 0 && state.handledToken !== msg.token) { // YT.PlayerState.ENDED
    state.handledToken = msg.token;
    state.progressSec = msg.timeSec;
    if (state.tap) return; // stay on this song while it is being timed
    if (sleep.endOfSong) {
      stopForSleep();
      return;
    }
    if (state.repeat === 2) {
      leaveCurrent("ended");
      startCurrent();
    } else {
      nextTrack("ended");
    }
  }
});

// Offline and demo preview only (no player): move the bar. It never changes songs.
setInterval(() => {
  if (!state.playing || state.scrubbing || (state.embedPort > 0 && !currentTrack().demo)) return;
  state.progressSec = Math.min(state.progressSec + 0.5 * (settings.playbackRate || 1), duration() || Infinity);
  if (checkAbLoop()) return;
  renderPlayer();
  updateActiveLyricHighlight();
}, 500);

// Event bindings
$("btn-google-login").addEventListener("click", handleGoogleLogin);
$("btn-login-cancel").addEventListener("click", () => invoke && invoke("auth_cancel"));
$("btn-offline-link").addEventListener("click", enterOfflineView);
$("btn-home").addEventListener("click", () => setStageMode("home"));
$("btn-brand").addEventListener("click", () => setStageMode("home"));
$("btn-browse").addEventListener("click", () => setStageMode("explore"));
$("btn-sync-pill").addEventListener("click", () => state.loggedIn ? syncYouTubeMusic(true) : showLoginScreen());
$("btn-resync").addEventListener("click", () => { $("account-dropdown").classList.add("hidden"); syncYouTubeMusic(true); });
$("btn-notif").addEventListener("click", () => setStatus("Tersinkron dengan YouTube Music · EQ tidak tersedia pada IFrame Player."));

$("btn-avatar").addEventListener("click", () => $("account-dropdown").classList.toggle("hidden"));
$("btn-profile").addEventListener("click", () => {
  $("account-dropdown").classList.add("hidden");
  setStageMode("profile");
  if (state.loggedIn && !state.account) fetchAccount();
});
document.addEventListener("click", (e) => {
  if (!e.target.closest(".avatar-wrap")) $("account-dropdown").classList.add("hidden");
});

// Sign out: confirm, stop playback, drop the Google session from this
// computer, and land on the welcome/login screen. Local profile edits and
// settings stay, so signing back in restores them.
async function logout() {
  $("account-dropdown").classList.add("hidden");
  const sure = await confirmBox(
    "Keluar dari Vitra? Sesi Google di perangkat ini akan dihapus dan kamu perlu masuk lagi untuk menyinkronkan musikmu.",
    "Keluar",
  );
  if (!sure) return;
  if (invoke) {
    try { await invoke("auth_logout"); } catch {}
  }
  postYtCmd({ cmd: "pause" });
  closeMenu();
  if (overlayOpen()) await closeOverlay();
  // Answers still in flight belong to the old account; drop them.
  state.accountEpoch += 1;
  state.searchRequest += 1;
  state.detailRequest += 1;
  state.suggestRequest += 1;
  clearTimeout(state.suggestTimer);
  state.token += 1;
  resetSleepTimer();
  clearAbLoop();
  state.playing = false;
  state.loggedIn = false;
  state.offline = false;
  state.demo = false;
  state.account = null;
  state.sessionReady = false;
  state.restored = false;
  state.queue = [];
  state.manual = [];
  state.seed = null;
  state.radioSeed = null;
  state.currentIndex = 0;
  state.progressSec = 0;
  state.playerDuration = 0;
  state.scrubbing = false;
  state.shuffle = false;
  state.repeat = 0;
  state.failedInRow = 0;
  state.artKey = "";
  state.scrobbled = false;
  state.startedAt = 0;
  state.detailPage = null;
  state.stageMode = "home";
  state.searchQuery = "";
  state.searchFilter = "all";
  state.searchResults = { songs: [], albums: [], artists: [], playlists: [] };
  state.libQuery = "";
  state.lyrics = null;
  state.lyricsLoading = false;
  state.lyricsRequest += 1;
  state.lyricsToken = -1;
  state.activeLyricIdx = -1;
  state.tap = null;
  state.userScrollUntil = 0;
  searchHistory = [];
  localHistory = [];
  exploreData = null;
  state.homeSections = [];
  state.playlists = [];
  state.liked = [];
  state.likedIds.clear();
  state.artists = [];
  state.history = [];
  state.dataSignature = "";
  $("global-search").value = "";
  $("btn-search-clear").classList.add("hidden");
  $("search-suggestions").innerHTML = "";
  $("search-suggestions").classList.add("hidden");
  $("lib-filter-input").value = "";
  await Promise.all([
    saveStore("search_history", []),
    saveStore("local_history", []),
    saveStore("session", null),
  ]);
  renderAll();
  publishNowPlaying(true); // cleared Now Playing, throttle or not
  $("login-error").classList.add("hidden");
  showLoginScreen();
}
$("btn-logout").addEventListener("click", logout);

$("global-search").addEventListener("input", (e) => {
  const val = e.target.value;
  $("btn-search-clear").classList.toggle("hidden", !val);
  clearTimeout(state.suggestTimer);
  const request = ++state.suggestRequest;
  const epoch = state.accountEpoch;
  if (!val.trim() || !invoke || !state.loggedIn) {
    $("search-suggestions").classList.add("hidden");
    return;
  }
  state.suggestTimer = setTimeout(async () => {
    try {
      const list = await invoke("ytm_suggestions", { input: val });
      // A newer keystroke, or a different account, wins.
      if (request !== state.suggestRequest || epoch !== state.accountEpoch || $("global-search").value !== val) return;
      const box = $("search-suggestions");
      if (!list?.length) {
        box.classList.add("hidden");
        return;
      }
      box.innerHTML = "";
      list.slice(0, 6).forEach((s) => {
        const b = document.createElement("button");
        b.className = "suggestion-item";
        b.type = "button";
        b.textContent = s;
        b.addEventListener("click", () => {
          $("global-search").value = s;
          runSearch(s);
        });
        box.appendChild(b);
      });
      box.classList.remove("hidden");
    } catch {}
  }, 220);
});
$("global-search").addEventListener("keydown", (e) => {
  if (e.key === "Enter") runSearch(e.target.value);
});
$("btn-search-clear").addEventListener("click", () => {
  state.suggestRequest += 1;
  clearTimeout(state.suggestTimer);
  $("global-search").value = "";
  $("btn-search-clear").classList.add("hidden");
  $("search-suggestions").classList.add("hidden");
  setStageMode("home");
});

document.querySelectorAll("[data-lib-filter]").forEach((btn) => {
  btn.addEventListener("click", () => {
    document.querySelectorAll("[data-lib-filter]").forEach((b) => b.classList.remove("active"));
    btn.classList.add("active");
    state.libFilter = btn.dataset.libFilter;
    renderLibrary();
  });
});

$("lib-filter-input").addEventListener("input", (e) => {
  state.libQuery = e.target.value;
  renderLibrary();
});

document.querySelectorAll("[data-stage-tab]").forEach((btn) => {
  btn.addEventListener("click", () => setStageMode(btn.dataset.stageTab));
});

$("btn-like-current").addEventListener("click", () => toggleLike(currentTrack()));
$("btn-clear-queue").addEventListener("click", clearQueue);
$("btn-play").addEventListener("click", togglePlay);
$("btn-next").addEventListener("click", () => nextTrack("user"));
$("toggle-autoplay").checked = state.autoplay;
$("toggle-autoplay").addEventListener("change", (e) => {
  state.autoplay = e.target.checked;
  localStorage.setItem("autoplay", state.autoplay ? "on" : "off");
  if (state.autoplay) {
    refillRadio();
  } else {
    state.queue = state.queue.slice(0, state.currentIndex + 1);
    state.radioSeed = null;
  }
  renderQueue();
});
$("btn-prev").addEventListener("click", prevTrack);
$("btn-shuffle").addEventListener("click", () => { state.shuffle = !state.shuffle; renderPlayer(); });
$("btn-repeat").addEventListener("click", () => { state.repeat = (state.repeat + 1) % 3; renderPlayer(); });
wireScrub($("seek-slider"));

$("vol-slider").addEventListener("input", (e) => setVolume(Number(e.target.value)));
$("btn-mute").addEventListener("click", () => toggleMute());

$("btn-toggle-queue").addEventListener("click", () => {
  state.showQueue = !state.showQueue;
  $("queue-panel").classList.toggle("hidden", !state.showQueue);
  document.querySelector(".workspace").classList.toggle("no-queue", !state.showQueue);
  $("btn-toggle-queue").classList.toggle("active", state.showQueue);
});
$("btn-close-queue").addEventListener("click", () => $("btn-toggle-queue").click());

$("btn-lyrics").addEventListener("click", () => setStageMode("lyrics"));

const reported = new Set();
document.addEventListener("securitypolicyviolation", (e) => {
  const key = `${e.violatedDirective} ${e.blockedURI}`;
  if (reported.has(key)) return;
  reported.add(key);
  invoke?.("js_log", { message: `CSP blocked: ${key}` });
});

watchThumbs();
// While timing lyrics, Space marks the next line (and nothing else).
["keydown", "keyup"].forEach((type) => document.addEventListener(type, (e) => {
  if (!state.tap || e.code !== "Space") return;
  e.preventDefault();
  if (type === "keydown" && !e.repeat) tapLine();
}));

