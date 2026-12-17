// The small always-on-top window: shows what the main window reports, sends button presses back.
const { listen, emit } = window.__TAURI__.event;
const byId = (id) => document.getElementById(id);

listen("mini-state", ({ payload: s }) => {
  byId("mini-title").textContent = s.title;
  byId("mini-artist").textContent = s.artist;
  if (s.cover && byId("mini-art").src !== s.cover) byId("mini-art").src = s.cover;
  byId("mini-play").querySelector("v-icon").setAttribute("name", s.playing ? "pause" : "play");
  byId("mini-fill").style.width = `${Math.min(100, (s.position / (s.duration || 1)) * 100)}%`;
});

document.querySelectorAll("[data-action]").forEach((b) => {
  b.addEventListener("click", () => emit("media", b.dataset.action));
});
