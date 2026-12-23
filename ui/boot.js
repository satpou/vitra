// Last script: English strings, the new buttons, then start.

// Indonesian → English for fixed labels. Song data and dynamic messages stay as they are.
const EN = {
  Beranda: "Home", Jelajah: "Explore", Koleksi: "Collection", Lirik: "Lyrics", Riwayat: "History", "Mau putar apa?": "What do you want to play?",
  "Cari di Library...": "Search your library...", Semua: "All", Artis: "Artists", Lagu: "Songs", Antrean: "Queue", "Antrean kamu": "Your queue",
  "Selanjutnya dari radio": "Next from radio", "Now playing": "Now playing", Bersihkan: "Clear", "Sinkronisasi": "Sync", "Pengaturan": "Settings",
  "Riwayat & Recap": "History & Recap", "Sinkronkan YouTube Music": "Sync YouTube Music", "Keluar & Hapus Sesi": "Sign out & delete session",
  Profil: "Profile", Keluar: "Sign out", "Edit profil": "Edit profile", "Lihat profil": "View profile",
  "Artis teratas": "Top artists", "Lagu teratas": "Top tracks", "Playlist publik": "Public playlists",
  "Baru diputar": "Recently played", "Lagu disukai": "Liked songs", "Artis diikuti": "Artists followed",
  "Putar lagu disukai": "Play liked songs", "Masuk dengan Google": "Sign in with Google",
  "Putar berikutnya": "Play next", "Tambah ke antrean": "Add to queue", "Mulai radio": "Start radio", "Tambahkan ke playlist": "Add to playlist",
  Suka: "Like", "Hapus suka": "Remove like", "Buka artis": "Go to artist", "Buka album": "Go to album", "Salin link": "Copy link",
  Putar: "Play", Ikuti: "Follow", Mengikuti: "Following", "Simpan ke Library": "Save to library", "Ganti nama": "Rename",
  "Hapus playlist": "Delete playlist", "Hapus dari playlist": "Remove from playlist", "Hasil teratas": "Top result", "Lagu populer": "Popular",
  "Artis serupa": "Fans also like", "Rilis baru": "New releases", "Sedang tren": "Trending", "Mood & genre": "Moods & genres",
  "Minggu ini": "This week", "Bulan ini": "This month", "Lagu paling sering": "Top songs", "Artis paling sering": "Top artists",
  "Tema aksen": "Accent", Bahasa: "Language", "Saat aplikasi dibuka": "When the app opens", "Kualitas gambar": "Image quality",
  "Hapus cache": "Clear cache", Akun: "Account", Batal: "Cancel", Simpan: "Save", "Sinkronkan": "Sync by hand", "Sinkron perkiraan": "Estimated sync",
  "Mencari lirik...": "Looking for lyrics...", "Belum ada item pada kategori ini.": "Nothing here yet.", "Daftar lagu kosong.": "No songs.",
  "Kecepatan putar": "Playback speed", "Ulang bagian": "Loop section", "Timer tidur": "Sleep timer",
  "Hapus semua": "Clear all", "Riwayat pencarian": "Search history",
  "Pintasan keyboard": "Keyboard shortcuts", "Lihat pintasan": "View shortcuts", Tutup: "Close", Spasi: "Space",
  "Putar / jeda": "Play / pause", Cari: "Search", "Lagu berikutnya": "Next track", "Lagu sebelumnya": "Previous track",
  "Maju 10 detik": "Forward 10 seconds", "Mundur 10 detik": "Back 10 seconds",
  "Volume naik": "Volume up", "Volume turun": "Volume down", "Suka / batal suka": "Like / unlike",
  Acak: "Shuffle", "Ulangi: mati / semua / satu": "Repeat: off / all / one", "Ulangi": "Repeat",
  "Bisukan / bunyikan": "Mute / unmute", "Layar penuh": "Full screen",
  "Tutup dialog / keluar layar penuh": "Close dialog / exit full screen", "Bantuan pintasan": "Shortcut help",
};

function translate(root) {
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  for (let node = walker.currentNode; node; node = walker.nextNode()) {
    const text = node.nodeType === Node.TEXT_NODE && node.nodeValue.trim();
    if (text && EN[text]) node.nodeValue = node.nodeValue.replace(text, EN[text]);
  }
  root.querySelectorAll?.("[placeholder]").forEach((i) => { if (EN[i.placeholder]) i.placeholder = EN[i.placeholder]; });
}

function startTranslating() {
  if (settings.lang !== "en") return;
  translate(document.body);
  new MutationObserver((changes) => changes.forEach((c) => c.addedNodes.forEach((n) => {
    if (n.nodeType === Node.ELEMENT_NODE) translate(n);
    else if (EN[n.nodeValue?.trim()]) n.nodeValue = EN[n.nodeValue.trim()];
  }))).observe(document.body, { childList: true, subtree: true });
}

function wire() {
  document.querySelector(".stage-filter-bar").insertBefore(
    Object.assign(document.createElement("button"), { className: "chip", type: "button", textContent: "Riwayat", onclick: () => setStageMode("history") }),
    $("stage-status"),
  ).dataset.stageTab = "history";
  const menu = $("account-dropdown");
  [["Pengaturan", "settings"], ["Riwayat & Recap", "history"]].forEach(([label, mode]) => {
    const b = Object.assign(document.createElement("button"), { className: "dropdown-item", type: "button", textContent: label });
    b.addEventListener("click", () => { menu.classList.add("hidden"); setStageMode(mode); });
    menu.insertBefore(b, $("btn-logout"));
  });

  $("btn-lib-sync").title = "Playlist baru";
  $("btn-lib-sync").addEventListener("click", () => createPlaylist());
  $("btn-sleep").addEventListener("click", (e) => { e.stopPropagation(); sleepMenu(e.clientX - 90, e.clientY - 240); });
  $("btn-rate").addEventListener("click", (e) => { e.stopPropagation(); rateMenu(e.clientX - 90, e.clientY - 260); });
  $("btn-ab").addEventListener("click", toggleAbLoop);
  renderRateButton();
  renderAbButton();
  updateSleepButton();
  $("btn-mini").addEventListener("click", () => ytm("toggle_mini").catch(() => {}));
  $("btn-fullscreen").addEventListener("click", openOverlay);
  $("btn-close-overlay").addEventListener("click", closeOverlay);
  $("overlay-play").addEventListener("click", togglePlay);
  $("overlay-next").addEventListener("click", () => nextTrack("user"));
  $("overlay-prev").addEventListener("click", prevTrack);
  $("overlay-like").addEventListener("click", () => toggleLike(currentTrack()));
  wireScrub($("overlay-seek"));
  $("global-search").addEventListener("focus", showSearchHistory);
  $("global-search").addEventListener("input", showSearchHistory);
  document.addEventListener("click", (e) => !e.target.closest(".search-wrap") && $("search-suggestions").classList.add("hidden"));
  // The player bar's song has the same menu as any other.
  document.querySelector(".player-left").addEventListener("contextmenu", (e) => { e.preventDefault(); songMenu(e.clientX, e.clientY, currentTrack()); });
  document.addEventListener("contextmenu", (e) => e.preventDefault());
  document.addEventListener("input", (e) => e.target.type === "range" && paintSlider(e.target));
  paintSliders();
}

async function start() {
  wire();
  if (invoke) await loadSettings();
  startTranslating();
  await initBoot();
}

start();
