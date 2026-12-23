// Pages: artist, album/playlist, search, explore, history and recap, settings, Now Playing.

function el(tag, className, html = "") {
  const node = document.createElement(tag);
  node.className = className;
  node.innerHTML = html;
  return node;
}

function sectionTitle(host, title) {
  host.appendChild(el("div", "section-head", `<h3 style="font-size:17px;">${esc(title)}</h3>`));
}

function actionBar(host, actions) {
  const bar = el("div", "hero-actions");
  actions.filter(Boolean).forEach(([label, run, className]) => {
    const b = el("button", `pill-mini ${className || ""}`);
    b.type = "button";
    b.innerHTML = label;
    b.addEventListener("click", (e) => run(e, b));
    bar.appendChild(b);
  });
  host.appendChild(bar);
  return bar;
}

// One card per song, album, artist or playlist, in a row that scrolls sideways.
function cardRow(host, items) {
  const row = el("div", "h-scroll");
  items.forEach((item) => {
    const title = item.title || item.name || "";
    const sub = item.artist || item.subtitle || "";
    const card = el("div", `album-card ${item.kind === "artist" ? "artist-card" : ""}`,
      `<div class="album-art">${makeThumbHtml(item)}</div><div class="album-title">${esc(title)}</div><div class="album-sub">${esc(sub)}</div>`);
    card.addEventListener("click", () => {
      if (item.kind === "song") playFromList([item], 0);
      else openBrowseDetail(item.browseId, title);
    });
    if (item.kind === "song") {
      card.addEventListener("contextmenu", (e) => { e.preventDefault(); songMenu(e.clientX, e.clientY, item); });
    }
    row.appendChild(card);
  });
  host.appendChild(row);
}

function renderSections(host, sections) {
  sections.forEach((sec) => {
    const songs = sec.items.filter((i) => i.kind === "song");
    sectionTitle(host, sec.title || "Pilihan");
    // A list of songs reads better as rows; everything else as cards.
    if (songs.length === sec.items.length && !sec.items[0]?.videoType?.endsWith("OMV") && songs.length <= 8) {
      const box = el("div", "");
      host.appendChild(box);
      renderTrackListInto(box, songs, "");
    } else {
      cardRow(host, sec.items);
    }
  });
}

// ---------- artist, album, playlist ----------
async function openBrowseDetail(browseId, fallbackTitle) {
  if (!invoke || !browseId || browseId.startsWith("VL_demo")) return;
  const request = ++state.detailRequest;
  const epoch = state.accountEpoch;
  setStatus(`Memuat ${fallbackTitle}...`);
  try {
    const artist = browseId.startsWith("UC");
    const page = await ytm(artist ? "ytm_artist" : "ytm_detail", { browseId });
    if (request !== state.detailRequest || epoch !== state.accountEpoch) return; // a newer page wins
    state.detailPage = artist ? { ...page, type: "artist" } : page;
    setStatus("");
    state.stageMode = "detail";
    renderStage();
    $("stage-scroll").scrollTop = 0;
  } catch { /* already reported */ }
}

function renderArtist(host, page) {
  const songs = page.sections.flatMap((s) => s.items).filter((i) => i.kind === "song" && !/OMV|UGC/.test(i.videoType || ""));
  const hero = el("div", "hero hero-artist", `
    <div class="hero-bg">${makeThumbHtml(page, 544, true)}</div>
    <div class="hero-text"><span class="hero-kind">Artis</span><h2>${esc(page.name)}</h2>
    <p>${esc(page.description.slice(0, 220))}${page.description.length > 220 ? "…" : ""}</p></div>`);
  host.appendChild(hero);
  actionBar(host, [
    songs.length && [`${Icon("play", 16, "filled")}<span>Putar</span>`, () => playCollection(songs), "primary"],
    songs.length && ["Shuffle", () => playCollection(shuffled(songs))],
    songs.length && ["Mulai radio", () => playFromList([songs[0]], 0)],
    [page.subscribed ? "Mengikuti" : "Ikuti", async (_, button) => {
      if (needLogin()) return;
      await ytm("ytm_follow", { channelId: page.channelId, follow: !page.subscribed });
      page.subscribed = !page.subscribed;
      button.textContent = page.subscribed ? "Mengikuti" : "Ikuti";
      reloadLibrary();
    }],
  ]);
  const rename = { "Top songs": "Lagu populer", Albums: "Album", "Singles & EPs": "Single & EP", Videos: "Video", "Fans might also like": "Artis serupa" };
  renderSections(host, page.sections.map((s) => ({ ...s, title: rename[s.title] || s.title })));
}

function totalLength(tracks) {
  if (!tracks.length || tracks.some((t) => !t.durationSec)) return "";
  const sec = tracks.reduce((a, t) => a + t.durationSec, 0);
  const h = Math.floor(sec / 3600);
  return `${h ? `${h} jam ` : ""}${Math.round((sec % 3600) / 60)} menit`;
}

function renderDetailStage(host) {
  const page = state.detailPage;
  if (!page) {
    setStageMode("home");
    return;
  }
  host.innerHTML = "";
  if (page.type === "artist") {
    renderArtist(host, page);
    return;
  }
  const tracks = page.tracks || [];
  const length = totalLength(tracks);
  const info = [page.subtitle, length ? `${tracks.length} lagu • ${length}` : page.secondSubtitle || `${tracks.length} lagu`];
  host.appendChild(el("div", "hero", `
    <div class="hero-cover">${makeThumbHtml(page, 544, true)}</div>
    <div class="hero-text"><h2>${esc(page.title)}</h2><p>${esc(info.filter(Boolean).join(" · "))}</p></div>`));
  const remote = Boolean(page.playlistId) && state.loggedIn;
  actionBar(host, [
    [`${Icon("play", 16, "filled")}<span>Putar</span>`, () => playCollection(tracks), "primary"],
    ["Shuffle", () => playCollection(shuffled(tracks))],
    remote && !page.editable && ["Simpan ke Library", async (_, button) => {
      await ytm("ytm_save_list", { id: page.playlistId, save: true });
      button.textContent = "Tersimpan";
      reloadLibrary();
    }],
    [Icon("ellipsis", 16), (e) => showMenu(e.clientX, e.clientY, [
      ["Putar berikutnya", () => { [...tracks].reverse().forEach(playNext); }],
      ["Tambah ke antrean", () => tracks.forEach(addToQueue)],
      page.artistId && ["Buka artis", () => openBrowseDetail(page.artistId, "Artis")],
      page.editable && ["Ganti nama", () => renamePlaylist(page)],
      page.editable && ["Hapus playlist", () => deletePlaylist(page)],
      remote && !page.editable && ["Hapus dari Library", async () => {
        await ytm("ytm_save_list", { id: page.playlistId, save: false });
        reloadLibrary();
      }],
    ])],
  ]);
  const box = el("div", "");
  host.appendChild(box);
  renderTrackListInto(box, tracks, "Daftar lagu kosong.", {
    play: (i) => playCollection(tracks, i),
    menu: page.editable ? (song) => [["Hapus dari playlist", () => removeFromPlaylist(page, song)]] : null,
    move: page.editable ? (from, to) => movePlaylistTrack(page, from, to) : null,
  });
}

// ---------- search ----------
async function runSearch(query) {
  const q = query.trim();
  $("search-suggestions").classList.add("hidden");
  const request = ++state.searchRequest;
  state.suggestRequest += 1;
  clearTimeout(state.suggestTimer);
  const epoch = state.accountEpoch;
  if (!q) {
    setStageMode("home");
    return;
  }
  $("global-search").value = q;
  $("global-search").blur();
  state.searchQuery = q;
  searchHistory = [q, ...searchHistory.filter((s) => s !== q)].slice(0, 10);
  saveStore("search_history", searchHistory);
  setStatus(`Mencari "${q}"...`);
  try {
    const results = await ytm("ytm_search_page", { query: q });
    if (request !== state.searchRequest || epoch !== state.accountEpoch) return; // a newer search wins
    state.searchResults = results;
    setStatus("");
  } catch {
    if (request !== state.searchRequest || epoch !== state.accountEpoch) return;
    state.searchResults = { top: null, songs: [], albums: [], artists: [], playlists: [] };
  }
  state.stageMode = "search";
  renderStage();
}

function renderSearchStage(host) {
  const r = state.searchResults;
  host.innerHTML = "";
  const filters = [["all", "Semua"], ["songs", "Lagu"], ["artists", "Artis"], ["albums", "Album"], ["playlists", "Playlist"]];
  const bar = el("div", "genre-row");
  filters.forEach(([key, label]) => {
    const b = el("button", `chip ${state.searchFilter === key ? "active" : ""}`);
    b.type = "button";
    b.textContent = label;
    b.addEventListener("click", () => { state.searchFilter = key; renderStage(); });
    bar.appendChild(b);
  });
  host.appendChild(bar);
  const all = state.searchFilter === "all";
  const want = (key) => all || state.searchFilter === key;

  if (want("songs") && r.songs?.length) {
    const columns = el("div", all && r.top ? "search-columns" : "");
    host.appendChild(columns);
    if (all && r.top) {
      const left = el("div", "");
      sectionTitle(left, "Hasil teratas");
      const card = el("div", "top-result", `<div class="top-art">${makeThumbHtml(r.top, 226, true)}</div><h2>${esc(r.top.title)}</h2><p>${esc(r.top.subtitle)}</p>`);
      card.addEventListener("click", () => {
        if (r.top.browseId) openBrowseDetail(r.top.browseId, r.top.title);
        else playFromList([r.songs.find((s) => s.id === r.top.videoId) || { id: r.top.videoId, title: r.top.title, artist: r.top.subtitle, thumbnail: r.top.thumbnail }], 0);
      });
      left.appendChild(card);
      columns.appendChild(left);
    }
    const right = el("div", "");
    sectionTitle(right, "Lagu");
    const box = el("div", "");
    right.appendChild(box);
    columns.appendChild(right);
    const songs = all ? r.songs.slice(0, 5) : r.songs;
    renderTrackListInto(box, songs, "", { play: (i) => playFromList([songs[i]], 0) });
  }
  [["artists", "Artis", "artist"], ["albums", "Album", "album"], ["playlists", "Playlist", "playlist"]].forEach(([key, title, kind]) => {
    if (!want(key) || !r[key]?.length) return;
    sectionTitle(host, title);
    cardRow(host, r[key].map((x) => ({ kind, ...x })));
  });
  if (host.children.length === 1) host.appendChild(el("div", "empty-state", "Tidak ditemukan hasil yang cocok di YouTube Music."));
}

function showSearchHistory() {
  const box = $("search-suggestions");
  if ($("global-search").value.trim() || !searchHistory.length) return;
  box.innerHTML = "";
  const head = el("div", "history-head", `<span>Riwayat pencarian</span><button class="history-clear" type="button">Hapus semua</button>`);
  head.querySelector(".history-clear").addEventListener("click", (e) => {
    e.stopPropagation();
    searchHistory = [];
    saveStore("search_history", searchHistory);
    box.innerHTML = "";
    box.classList.add("hidden");
  });
  box.appendChild(head);
  searchHistory.forEach((q) => {
    const row = el("div", "history-row", `<button class="suggestion-item" type="button">${esc(q)}</button><button class="icon-mini" type="button" title="Hapus">${Icon("x", 16)}</button>`);
    const [pick, remove] = row.querySelectorAll("button");
    pick.addEventListener("click", () => runSearch(q));
    remove.addEventListener("click", (e) => {
      e.stopPropagation();
      searchHistory = searchHistory.filter((s) => s !== q);
      saveStore("search_history", searchHistory);
      row.remove();
      if (!searchHistory.length) box.classList.add("hidden");
    });
    box.appendChild(row);
  });
  box.classList.remove("hidden");
}

// ---------- explore ----------
let exploreData = null;

async function renderExploreStage(host) {
  host.innerHTML = "";
  if (!exploreData) {
    host.appendChild(el("div", "empty-state", "Memuat Jelajah..."));
    if (!invoke) return;
    try {
      exploreData = await ytm("ytm_explore");
    } catch {
      host.innerHTML = `<div class="empty-state">Jelajah belum bisa dimuat.</div>`;
      return;
    }
    if (state.stageMode === "explore") renderStage();
    return;
  }
  const names = { "New albums & singles": "Rilis baru", Trending: "Sedang tren", "New music videos": "Video musik baru" };
  renderSections(host, exploreData.sections.map((s) => ({ ...s, title: names[s.title] || s.title })));
  sectionTitle(host, "Mood & genre");
  const chips = el("div", "mood-grid");
  const result = el("div", "");
  exploreData.moods.forEach((mood) => {
    const b = el("button", "chip");
    b.type = "button";
    b.textContent = mood.title;
    b.addEventListener("click", async () => {
      result.innerHTML = `<div class="empty-state">Memuat ${esc(mood.title)}...</div>`;
      try {
        const sections = await ytm("ytm_mood", { browseId: mood.browseId, params: mood.params });
        result.innerHTML = "";
        renderSections(result, sections);
        result.scrollIntoView({ behavior: "smooth" });
      } catch {
        result.innerHTML = "";
      }
    });
    chips.appendChild(b);
  });
  host.appendChild(chips);
  host.appendChild(result);
}

// ---------- history and recap ----------
let recapDays = 7;

function mostPlayed(entries, key) {
  const count = new Map();
  entries.forEach((e) => {
    const k = key(e);
    const row = count.get(k) || { entry: e, n: 0 };
    row.n += 1;
    count.set(k, row);
  });
  return [...count.values()].sort((a, b) => b.n - a.n).slice(0, 10);
}

function renderHistoryStage(host) {
  host.innerHTML = "";
  const since = Date.now() - recapDays * 86400000;
  const recent = localHistory.filter((h) => h.at >= since);
  sectionTitle(host, "Recap");
  actionBar(host, [[7, "Minggu ini"], [30, "Bulan ini"]].map(([days, label]) => [label, () => { recapDays = days; renderStage(); }, recapDays === days ? "primary" : ""]));
  if (!recent.length) {
    host.appendChild(el("div", "empty-state", "Belum ada lagu yang tercatat di komputer ini."));
  } else {
    const columns = el("div", "search-columns");
    [["Lagu paling sering", (e) => e.id, (e) => `${e.title} — ${e.artist}`], ["Artis paling sering", (e) => e.artist, (e) => e.artist]].forEach(([title, key, label]) => {
      const column = el("div", "");
      sectionTitle(column, title);
      mostPlayed(recent, key).forEach((row, i) => {
        column.appendChild(el("div", "recap-row", `<span>${i + 1}. ${esc(label(row.entry))}</span><b>${row.n}×</b>`));
      });
      columns.appendChild(column);
    });
    host.appendChild(columns);
  }
  // This computer's plays first, then what the account remembers.
  const songs = dedupSongs([...localHistory.slice(0, 100), ...state.history]);
  sectionTitle(host, "Riwayat");
  const box = el("div", "");
  host.appendChild(box);
  renderTrackListInto(box, songs, "Riwayat masih kosong.", { play: (i) => playFromList([songs[i]], 0) });
}

// ---------- profile ----------
// Profile: header with avatar and stats, top artists and
// tracks, public playlists, recently played, then account entries. Every
// number comes from the synced library and this computer's history;
// YouTube Music has no follower counts to show.
function profileStats() {
  return [
    [state.playlists.length, "Playlist publik"],
    [state.liked.length, "Lagu disukai"],
    [state.artists.length, "Artis diikuti"],
    [localHistory.length, "Diputar di sini"],
  ];
}

async function editProfile() {
  const edited = await dialog(
    `<h3>Edit profil</h3>
     <label class="modal-label">Nama tampilan<input class="modal-input" data-name type="text" maxlength="60" value="${esc(profile.displayName)}" placeholder="${esc(state.account?.name || "Nama kamu")}" /></label>
     <label class="modal-label">Bio<textarea class="modal-input" data-bio rows="3" maxlength="240" placeholder="Ceritakan selera musikmu">${esc(profile.bio)}</textarea></label>
     <p class="modal-note">Hanya tersimpan di komputer ini. Nama dan foto akun Google tidak berubah.</p>
     <div class="modal-actions"><button class="pill-mini" data-x type="button">Batal</button><button class="pill-mini primary" data-ok type="button">Simpan</button></div>`,
    (wrap, done) => {
      const name = wrap.querySelector("[data-name]");
      name.focus();
      name.select();
      wrap.querySelector("[data-ok]").addEventListener("click", () => done({
        displayName: name.value.trim(),
        bio: wrap.querySelector("[data-bio]").value.trim(),
      }));
      wrap.querySelector("[data-x]").addEventListener("click", () => done(null));
    },
  );
  if (!edited) return;
  const previous = profile;
  profile = edited;
  const saved = await saveProfile();
  if (!saved) {
    profile = previous;
    renderProfile();
    renderStage();
    setStatus("Gagal menyimpan profil. Perubahan tidak disimpan.");
    return;
  }
  renderProfile();
  renderStage();
  setStatus("Profil disimpan.");
}

function renderProfileStage(host) {
  host.innerHTML = "";
  const name = profileName();
  const handle = state.account?.handle || "";
  const plan = state.demo ? "Mode contoh" : state.loggedIn ? "YouTube Music" : "Mode Offline";
  const avatarSrc = state.account?.avatar ? proxyThumbUrl(state.account.avatar, 272) : "";
  const avatar = avatarSrc
    ? `<img class="profile-avatar-img" src="${esc(avatarSrc)}" alt="" />`
    : `<span class="profile-avatar-initial">${esc((name.trim()[0] || "V").toUpperCase())}</span>`;
  const sub = [handle, state.account?.email].filter(Boolean).join(" · ");
  host.appendChild(el("div", "hero profile-hero", `
    <div class="profile-avatar">${avatar}</div>
    <div class="hero-text">
      <span class="hero-kind">Profil</span>
      <h2>${esc(name)}</h2>
      ${sub ? `<p class="profile-sub">${esc(sub)}</p>` : ""}
      ${profile.bio ? `<p class="profile-bio">${esc(profile.bio)}</p>` : ""}
      <div class="profile-meta">
        <span class="profile-badge">${esc(plan)}</span>
        <span class="profile-stats">${profileStats().map(([n, label]) => `<span><b>${n}</b> ${esc(label)}</span>`).join("")}</span>
      </div>
    </div>`));

  actionBar(host, [
    [`${Icon("pencil", 15)}<span>Edit profil</span>`, editProfile],
    state.liked.length && [`${Icon("play", 16, "filled")}<span>Putar lagu disukai</span>`, () => playCollection(state.liked), "primary"],
    state.liked.length && ["Shuffle", () => playCollection(shuffled(state.liked))],
    !state.loggedIn && !state.demo && ["Masuk dengan Google", () => showLoginScreen(), "primary"],
  ]);

  // Top artists: most played here, pictured from the followed-artists list;
  // before any local plays, the followed artists themselves.
  const playedArtists = mostPlayed(localHistory, (e) => e.artist).slice(0, 8).map((row) => {
    const known = state.artists.find((a) => a.name === row.entry.artist);
    return {
      kind: "artist",
      name: row.entry.artist,
      subtitle: `${row.n}× diputar`,
      thumbnail: known?.thumbnail || row.entry.thumbnail || "",
      browseId: known?.browseId || row.entry.artistId || "",
    };
  });
  const topArtists = playedArtists.length
    ? playedArtists
    : state.artists.slice(0, 8).map((a) => ({ kind: "artist", ...a }));
  if (topArtists.length) {
    sectionTitle(host, "Artis teratas");
    cardRow(host, topArtists);
  }

  const topTracks = mostPlayed(localHistory, (e) => e.id).slice(0, 5).map((row) => row.entry);
  const shownTracks = topTracks.length ? topTracks : state.liked.slice(0, 5);
  if (shownTracks.length) {
    sectionTitle(host, topTracks.length ? "Lagu teratas" : "Lagu disukai");
    const box = el("div", "");
    host.appendChild(box);
    renderTrackListInto(box, shownTracks, "", { play: (i) => playCollection(shownTracks, i) });
  }

  if (state.playlists.length) {
    sectionTitle(host, "Playlist publik");
    cardRow(host, state.playlists.map((pl) => ({ kind: "playlist", ...pl })));
  }

  const recent = dedupSongs([...localHistory.slice(0, 50), ...state.history]).slice(0, 5);
  if (recent.length) {
    sectionTitle(host, "Baru diputar");
    const box = el("div", "");
    host.appendChild(box);
    renderTrackListInto(box, recent, "", { play: (i) => playFromList([recent[i]], 0) });
  }

  if (!topArtists.length && !shownTracks.length && !state.playlists.length) {
    host.appendChild(el("div", "empty-card",
      `<h4>Profilmu masih kosong</h4><p>${state.loggedIn
        ? "Putar lagu dan ikuti artis, lalu artis teratas, lagu teratas, dan playlist publikmu muncul di sini."
        : "Masuk dengan Google untuk melihat playlist, lagu disukai, dan artis yang kamu ikuti di sini."}</p>`));
  }

  sectionTitle(host, "Akun");
  const rows = el("div", "settings");
  const accountRow = (label, run, danger = false) => {
    const row = el("button", `setting-row account-row ${danger ? "danger" : ""}`,
      `<span>${esc(label)}</span>${Icon("chevron-right", 16)}`);
    row.type = "button";
    row.addEventListener("click", run);
    rows.appendChild(row);
  };
  accountRow("Pengaturan", () => setStageMode("settings"));
  accountRow("Riwayat & Recap", () => setStageMode("history"));
  if (state.loggedIn) accountRow("Sinkronkan YouTube Music", () => syncYouTubeMusic(true));
  if (state.loggedIn || state.demo) accountRow("Keluar", logout, true);
  else accountRow("Masuk dengan Google", () => showLoginScreen());
  host.appendChild(rows);
}

// ---------- settings ----------
function settingRow(host, label, control) {
  const row = el("div", "setting-row", `<span>${esc(label)}</span>`);
  row.appendChild(control);
  host.appendChild(row);
}

// Custom dropdown instead of a native <select>: the stock macOS menu and its
// harsh focus ring clash with the dark glass UI. Same contract as before —
// options are [value, label] pairs and onChange fires only on a real change.
let openChoiceMenu = null;

function choice(options, value, onChange) {
  let current = options.some(([v]) => v === value) ? value : options[0]?.[0];
  const labelOf = (v) => options.find(([ov]) => ov === v)?.[1] ?? "";
  const wrap = el("div", "v-select");
  const trigger = el("button", "v-select-trigger",
    `<span class="v-select-label">${esc(labelOf(current))}</span>${Icon("chevron-down", 15, "v-select-chevron")}`);
  trigger.type = "button";
  trigger.setAttribute("aria-haspopup", "listbox");
  trigger.setAttribute("aria-expanded", "false");
  wrap.appendChild(trigger);

  let menu = null;
  const close = (refocus = false) => {
    if (!menu) return;
    menu.remove();
    menu = null;
    if (openChoiceMenu === close) openChoiceMenu = null;
    trigger.setAttribute("aria-expanded", "false");
    wrap.classList.remove("open");
    document.removeEventListener("pointerdown", onOutside, true);
    document.removeEventListener("keydown", onKey, true);
    removeEventListener("resize", onScrollResize, true);
    removeEventListener("scroll", onScrollResize, true);
    if (refocus) trigger.focus();
  };
  const onOutside = (e) => { if (!menu?.contains(e.target) && !wrap.contains(e.target)) close(); };
  const onScrollResize = () => close();
  const pick = (v) => {
    const changed = v !== current;
    current = v;
    trigger.querySelector(".v-select-label").textContent = labelOf(v);
    close(true);
    if (changed) onChange(v);
  };
  const focusOption = (i) => {
    const items = [...menu.querySelectorAll(".v-select-option")];
    const item = items[(i + items.length) % items.length];
    items.forEach((b) => b.classList.toggle("active", b === item));
    item.focus();
  };
  const onKey = (e) => {
    if (!menu) return;
    const items = [...menu.querySelectorAll(".v-select-option")];
    const at = items.indexOf(document.activeElement);
    if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); close(true); }
    else if (e.key === "ArrowDown") { e.preventDefault(); focusOption(at + 1); }
    else if (e.key === "ArrowUp") { e.preventDefault(); focusOption(at - 1); }
    else if (e.key === "Home") { e.preventDefault(); focusOption(0); }
    else if (e.key === "End") { e.preventDefault(); focusOption(items.length - 1); }
    else if (e.key === "Tab") close();
  };
  const open = () => {
    if (menu) return close();
    openChoiceMenu?.();
    menu = el("div", "v-select-menu");
    menu.setAttribute("role", "listbox");
    options.forEach(([v, l]) => {
      const item = el("button", `v-select-option${v === current ? " selected" : ""}`,
        `<span>${esc(l)}</span>${v === current ? Icon("check", 15, "v-select-check") : ""}`);
      item.type = "button";
      item.setAttribute("role", "option");
      item.setAttribute("aria-selected", String(v === current));
      item.addEventListener("click", () => pick(v));
      item.addEventListener("pointerenter", () => {
        menu.querySelectorAll(".v-select-option").forEach((b) => b.classList.toggle("active", b === item));
      });
      menu.appendChild(item);
    });
    document.body.appendChild(menu);
    const r = trigger.getBoundingClientRect();
    menu.style.minWidth = `${r.width}px`;
    const below = innerHeight - r.bottom;
    const flip = below < menu.offsetHeight + 12 && r.top > below;
    menu.style.left = `${Math.max(8, Math.min(r.left, innerWidth - menu.offsetWidth - 8))}px`;
    menu.style.top = flip ? `${r.top - menu.offsetHeight - 6}px` : `${r.bottom + 6}px`;
    menu.classList.toggle("flip", flip);
    requestAnimationFrame(() => menu?.classList.add("show"));
    trigger.setAttribute("aria-expanded", "true");
    wrap.classList.add("open");
    openChoiceMenu = close;
    document.addEventListener("pointerdown", onOutside, true);
    document.addEventListener("keydown", onKey, true);
    addEventListener("resize", onScrollResize, true);
    addEventListener("scroll", onScrollResize, true);
    focusOption(Math.max(0, options.findIndex(([v]) => v === current)));
  };
  trigger.addEventListener("click", open);
  trigger.addEventListener("keydown", (e) => {
    if (["ArrowDown", "ArrowUp", "Enter", " "].includes(e.key) && !menu) {
      e.preventDefault();
      open();
    }
  });
  return wrap;
}

function field(value, placeholder, onChange, secret = false) {
  const input = el("input", "modal-input");
  input.type = secret ? "password" : "text";
  input.value = value;
  input.placeholder = placeholder;
  input.addEventListener("change", () => onChange(input.value.trim()));
  return input;
}

function toggle(on, onChange) {
  const box = el("input", "");
  box.type = "checkbox";
  box.checked = on;
  box.addEventListener("change", () => onChange(box.checked));
  return box;
}

function button(label, run) {
  const b = el("button", "pill-mini");
  b.type = "button";
  b.textContent = label;
  b.addEventListener("click", run);
  return b;
}

async function connectLastfm() {
  const f = settings.lastfm;
  if (!f.key || !f.secret) {
    setStatus("Isi API key dan secret Last.fm dulu.");
    return;
  }
  try {
    const { token } = await ytm("lastfm", { method: "auth.getToken", secret: f.secret, params: { api_key: f.key } });
    const url = `https://www.last.fm/api/auth/?api_key=${encodeURIComponent(f.key)}&token=${encodeURIComponent(token)}`;
    await navigator.clipboard.writeText(url).catch(() => {});
    if (!(await confirmBox("Link izin Last.fm sudah disalin. Buka di browser, setujui, lalu tekan Selesai.", "Selesai"))) return;
    const res = await ytm("lastfm", { method: "auth.getSession", secret: f.secret, params: { api_key: f.key, token } });
    f.session = res.session.key;
    saveSettings();
    setStatus("Last.fm tersambung.");
    renderStage();
  } catch { /* already reported */ }
}

function renderSettingsStage(host) {
  host.innerHTML = "";
  sectionTitle(host, "Pengaturan");
  const box = el("div", "settings");
  const change = (key) => (value) => { settings[key] = value; saveSettings(); };
  settingRow(box, "Tema aksen", choice([["blue", "Biru"], ["teal", "Toska"], ["amber", "Jingga"]], settings.accent, (v) => { change("accent")(v); applyAccent(); }));
  settingRow(box, "Bahasa", choice([["id", "Indonesia"], ["en", "English"]], settings.lang, async (v) => {
    settings.lang = v;
    await saveSettings();
    await saveSession();
    location.reload();
  }));
  settingRow(box, "Saat aplikasi dibuka", choice([["pause", "Lanjutkan dalam keadaan pause"], ["play", "Langsung putar"], ["none", "Jangan pulihkan"]], settings.onOpen, change("onOpen")));
  settingRow(box, "Kualitas gambar", choice([["low", "Hemat"], ["normal", "Normal"], ["high", "Tinggi"]], settings.thumbs, (v) => { change("thumbs")(v); state.artKey = ""; renderAll(); }));
  settingRow(box, "Cache gambar dan data", button("Hapus cache", async () => {
    await ytm("clear_cache");
    exploreData = null;
    setStatus("Cache dihapus.");
  }));
  settingRow(box, "Profil", button("Lihat profil", () => setStageMode("profile")));
  settingRow(box, "Pintasan keyboard", button("Lihat pintasan", showShortcuts));
  settingRow(box, "Akun", button("Keluar", logout));

  const f = settings.lastfm;
  settingRow(box, "Scrobble ke Last.fm (opsional)", toggle(f.on, (v) => { f.on = v; saveSettings(); }));
  settingRow(box, "Last.fm API key", field(f.key, "buat di last.fm/api", (v) => { f.key = v; f.session = ""; saveSettings(); }));
  settingRow(box, "Last.fm shared secret", field(f.secret, "shared secret", (v) => { f.secret = v; saveSettings(); }, true));
  settingRow(box, f.session ? "Last.fm: tersambung" : "Last.fm: belum tersambung", button("Hubungkan", connectLastfm));
  const d = settings.discord;
  settingRow(box, "Status di Discord (opsional)", toggle(d.on, (v) => {
    d.on = v;
    saveSettings();
    if (!v && d.clientId) invoke("discord_status", { clientId: d.clientId, title: "", artist: "" }).catch(() => {});
  }));
  settingRow(box, "Discord Application ID", field(d.clientId, "dari discord.com/developers", (v) => { d.clientId = v; saveSettings(); }));
  host.appendChild(box);
  host.appendChild(el("div", "info-banner", "Crossfade, equalizer, dan normalisasi volume tidak tersedia: pemutaran memakai player resmi YouTube yang tidak membuka audio mentahnya."));
}
