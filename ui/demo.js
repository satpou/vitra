// Sample data for development only. Used when the app is started with --demo; never otherwise.
const DEMO_TRACKS = [
  ["demo0000001", "Contoh Satu", "Artis A", 214, "#4C8BF5"],
  ["demo0000002", "Contoh Dua", "Artis B", 198, "#4C8BF5"],
  ["demo0000003", "Contoh Tiga", "Artis C", 245, "#4C8BF5"],
  ["demo0000004", "Contoh Empat", "Artis D", 187, "#4C8BF5"],
  ["demo0000005", "Contoh Lima", "Artis E", 231, "#4C8BF5"],
  ["demo0000006", "Contoh Enam", "Artis F", 206, "#4C8BF5"],
].map(([id, title, artist, durationSec, color]) => ({ id, title, artist, album: "Album contoh", durationSec, color, thumbnail: "", playlistId: "", demo: true }));

const DEMO_PLAYLISTS = ["Playlist contoh 1", "Playlist contoh 2", "Playlist contoh 3"].map((title, i) => ({
  browseId: `VL_demo_${i}`, title, subtitle: "Playlist", thumbnail: "", color: "#4C8BF5",
}));

function enterDemoView() {
  state.demo = true;
  state.offline = true;
  state.account = { name: "Pengguna Contoh", handle: "@contoh", email: "", avatar: "" };
  state.artists = ["Artis A", "Artis B", "Artis C"].map((name, i) => ({
    browseId: `UC_demo_${i}`, name, subtitle: "Artis", thumbnail: "", color: "#4C8BF5",
  }));
  state.playlists = [...DEMO_PLAYLISTS];
  state.liked = DEMO_TRACKS.slice(0, 4);
  state.likedIds = new Set(state.liked.map((s) => s.id));
  state.history = DEMO_TRACKS.slice(4);
  state.homeSections = [
    { title: "Contoh lagu", items: DEMO_TRACKS.slice(0, 4).map((s) => ({ kind: "song", ...s })) },
    { title: "Contoh playlist", items: DEMO_PLAYLISTS.map((p) => ({ kind: "playlist", ...p })) },
  ];
  state.queue = [...DEMO_TRACKS];
  state.currentIndex = 0;
  showAppShell();
}
