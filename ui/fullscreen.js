// Full-screen Now Playing. Loaded after pages.js.

const overlayOpen = () => !$("now-overlay").classList.contains("hidden");
const lyricsVisible = () => overlayOpen() ? !fs.lyricsOff : state.stageMode === "lyrics";
const fs = { lyricsOff: false, madeFullscreen: false, idleTimer: 0, artId: "", closing: false };

// Lyrics are drawn in one place only: the full screen when open, else the Lirik tab.
function refreshLyrics() {
  if (overlayOpen()) {
    renderLyricsStage($("overlay-lyrics"));
    updateOverlay();
  } else if (state.stageMode === "lyrics") renderStage();
}

function updateOverlay() {
  if (!overlayOpen()) return;
  const cur = currentTrack();
  const key = `${cur.id}|${cur.thumbnail}`;
  if (fs.artId !== key) {
    fs.artId = key;
    $("overlay-art").innerHTML = makeThumbHtml(cur, 1200, true);
    $("overlay-bg").innerHTML = makeThumbHtml(cur, 226, true);
    $("overlay-title").textContent = cur.title;
    $("overlay-artist").textContent = cur.artist;
    const album = cur.album && cur.album !== "YouTube Music" ? cur.album : "";
    $("overlay-album").textContent = album;
    $("overlay-dot").classList.toggle("hidden", !album);
  }
  const length = duration();
  const seek = $("overlay-seek");
  seek.value = length ? Math.round((state.progressSec / length) * 1000) : 0;
  paintSlider(seek);
  $("overlay-time").textContent = fmtTime(state.progressSec);
  $("overlay-length").textContent = length ? fmtTime(length) : "–:–";
  $("overlay-play").querySelector("v-icon").setAttribute("name", state.playing ? "pause" : "play");
  $("overlay-shuffle").classList.toggle("active", state.shuffle);
  $("overlay-repeat").classList.toggle("active", state.repeat > 0);
  $("overlay-repeat").querySelector("v-icon").setAttribute("name", state.repeat === 2 ? "repeat-1" : "repeat");
  $("overlay-like").classList.toggle("liked", state.likedIds.has(cur.id));
  const shown = state.muted ? 0 : state.volume;
  $("overlay-volume").value = shown;
  paintSlider($("overlay-volume"));
  $("overlay-mute").querySelector("v-icon").setAttribute("name", shown === 0 ? "volume-x" : shown < 50 ? "volume-1" : "volume-2");

  const none = !state.lyricsLoading && !state.tap && shownLyrics().kind === "none";
  $("now-overlay").classList.toggle("no-lyrics", fs.lyricsOff || none);
  $("overlay-lyrics-toggle").classList.toggle("active", !fs.lyricsOff);
}

// The queue drawer lists the same things as the side panel.
function renderFsQueue() {
  const drawer = $("overlay-queue");
  if (!overlayOpen() || drawer.classList.contains("hidden")) return;
  const list = $("overlay-queue-list");
  list.innerHTML = "";
  const part = (title, rows) => {
    if (!rows.length) return;
    list.appendChild(el("div", "queue-label", esc(title)));
    rows.forEach((row) => list.appendChild(row));
  };
  part("Antrean kamu", state.manual.map((song, i) => queueRow(song, state.manual, i, 0, () => {
    state.manual.splice(i, 1);
    playNext(song);
    nextTrack("user");
  })));
  const from = state.currentIndex + 1;
  part("Selanjutnya dari radio", state.queue.slice(from, from + 40).map((song, k) =>
    queueRow(song, state.queue, from + k, from, () => playFromList(state.queue, from + k, true))));
  if (!list.children.length) list.appendChild(el("div", "empty-state", "Antrean kosong."));
}

// Controls and the pointer fade after 3 seconds without movement.
function wake() {
  const overlay = $("now-overlay");
  overlay.classList.remove("idle");
  clearTimeout(fs.idleTimer);
  fs.idleTimer = setTimeout(() => {
    const busy = !$("overlay-queue").classList.contains("hidden") || $("overlay-right").classList.contains("menu-open") || state.tap;
    if (!busy) overlay.classList.add("idle");
  }, 3000);
}

// The cover travels between the player bar and its large place.
function flyCover(back) {
  const small = $("player-cover").getBoundingClientRect();
  const art = $("overlay-art");
  const big = art.getBoundingClientRect();
  if (!big.width || !art.animate) return Promise.resolve();
  const at = `translate(${small.x - big.x}px, ${small.y - big.y}px) scale(${small.width / big.width}, ${small.height / big.height})`;
  const frames = [{ transform: at, transformOrigin: "top left" }, { transform: "none", transformOrigin: "top left" }];
  art.animate(back ? frames.reverse() : frames, { duration: 300, easing: "cubic-bezier(0.2, 0.7, 0.2, 1)" });
  const fade = [{ opacity: 0 }, { opacity: 1 }];
  $("now-overlay").animate(back ? fade.reverse() : fade, { duration: 300, fill: back ? "forwards" : "none" });
  return new Promise((done) => setTimeout(done, 290));
}

const appWindow = () => window.__TAURI__?.window?.getCurrentWindow();

async function openOverlay() {
  if (overlayOpen() || !currentTrack().id) {
    if (!currentTrack().id) setStatus("Putar lagu dulu.");
    return;
  }
  if (state.stageMode === "lyrics") {
    fs.returnToLyrics = true;
    setStageMode("home");
  }
  $("now-overlay").classList.remove("hidden");
  fs.artId = "";
  updateOverlay();
  refreshLyrics();
  wake();
  flyCover(false);
  try {
    // The screenshot check must not take over the screen.
    if (!state.screenshot && !(await appWindow().isFullscreen())) {
      fs.madeFullscreen = true;
      await appWindow().setFullscreen(true);
    }
  } catch (err) {
    invoke?.("js_log", { message: `fullscreen: ${err}` });
  }
}

async function closeOverlay() {
  if (!overlayOpen() || fs.closing) return;
  fs.closing = true;
  if (fs.madeFullscreen) {
    fs.madeFullscreen = false;
    appWindow()?.setFullscreen(false).catch(() => {}); // macOS puts the old size back
  }
  await flyCover(true);
  const overlay = $("now-overlay");
  overlay.getAnimations().forEach((a) => a.cancel());
  overlay.classList.add("hidden");
  overlay.classList.remove("idle");
  $("overlay-lyrics").innerHTML = "";
  $("overlay-queue").classList.add("hidden");
  $("overlay-right").classList.remove("menu-open");
  state.tap = null;
  fs.closing = false;
  if (fs.returnToLyrics) setStageMode("lyrics");
  fs.returnToLyrics = false;
}

// ---------- controls ----------
$("overlay-shuffle").addEventListener("click", () => { $("btn-shuffle").click(); updateOverlay(); });
$("overlay-repeat").addEventListener("click", () => { $("btn-repeat").click(); updateOverlay(); });
$("overlay-mute").addEventListener("click", () => { toggleMute(); updateOverlay(); });
$("overlay-volume").addEventListener("input", (e) => { setVolume(Number(e.target.value)); updateOverlay(); });
$("overlay-lyrics-toggle").addEventListener("click", () => {
  fs.lyricsOff = !fs.lyricsOff;
  updateOverlay();
  if (!fs.lyricsOff) refreshLyrics();
});
$("overlay-queue-toggle").addEventListener("click", () => {
  $("overlay-queue").classList.toggle("hidden");
  renderFsQueue();
});
$("overlay-lyrics-menu").addEventListener("click", () => $("overlay-right").classList.toggle("menu-open"));
function leaveFor(open) {
  closeOverlay();
  open();
}
$("overlay-artist").addEventListener("click", () => {
  const cur = currentTrack();
  leaveFor(() => (cur.artistId ? openBrowseDetail(cur.artistId, cur.artist) : runSearch(cur.artist)));
});
$("overlay-album").addEventListener("click", () => {
  const cur = currentTrack();
  leaveFor(() => (cur.albumId ? openBrowseDetail(cur.albumId, cur.album) : runSearch(`${cur.album} ${cur.artist}`)));
});
["mousemove", "mousedown", "wheel"].forEach((type) => $("now-overlay").addEventListener(type, wake, { passive: true }));
document.addEventListener("keydown", (e) => {
  const typing = /INPUT|TEXTAREA/.test(document.activeElement?.tagName) && document.activeElement.type !== "range";
  if (typing || e.metaKey || e.ctrlKey) return;
  if (e.key === "Escape" && overlayOpen()) closeOverlay();
  else if (e.key.toLowerCase() === "f" && !e.repeat && !$("app-shell").classList.contains("hidden")) {
    if (overlayOpen()) closeOverlay();
    else openOverlay();
  }
});
