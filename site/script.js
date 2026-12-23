// The page works without this. It adds the film's button, the moving clips, the theme and colour, and the right download.
const root = document.documentElement, $ = (s, at = document) => at.querySelector(s), $$ = (s) => [...document.querySelectorAll(s)];
const night = matchMedia("(prefers-color-scheme: dark)"), still = matchMedia("(prefers-reduced-motion: reduce)");
const theme = () => root.dataset.theme || (night.matches ? "dark" : "light"), accent = () => root.dataset.accent || "apricot";
const keep = (name, value) => { try { localStorage[name] = value; } catch { /* private window */ } };

const film = $("#film"), play = $("#play");
if (film) {
  film.controls = false; play.hidden = false;
  play.onclick = () => { film.controls = true; play.hidden = true; film.play(); film.focus(); };
}

// Clips play while they are in view, unless they were paused or the system asks for less motion.
const PLAY = '<svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true"><path d="M8 5v14l11-7z" fill="currentColor"/></svg>';
const PAUSE = '<svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true"><path d="M7 5h3.5v14H7zM13.5 5H17v14h-3.5z" fill="currentColor"/></svg>';
const clips = $$("[data-clip]").map((video) => {
  const clip = { video, button: $("button", video.parentNode), seen: false, on: !still.matches };
  clip.source = () => {
    const src = `media/${video.dataset.clip}-${theme()}.mp4`;
    if (video.getAttribute("src") !== src) { video.classList.remove("ready"); video.src = src; }
  };
  clip.show = () => {
    clip.button.innerHTML = clip.on ? PAUSE : PLAY;
    clip.button.setAttribute("aria-label", clip.on ? "Pause this clip" : "Play this clip");
    if (clip.on && clip.seen) { clip.source(); video.play().catch(() => {}); } else video.pause();
  };
  video.onplaying = () => video.classList.add("ready");
  clip.button.hidden = false;
  clip.button.onclick = () => { clip.on = !clip.on; clip.show(); };
  new IntersectionObserver(([e]) => { clip.seen = e.isIntersecting; clip.show(); }, { threshold: .35 }).observe(video);
  return clip;
});

function dress() {
  for (const box of $$("[data-pic]")) {
    const name = box.dataset.pic, src = `media/${name}-${theme()}${name === "look" ? "-" + accent() : ""}.webp`;
    for (const s of box.querySelectorAll("source")) s.remove();
    const img = $("img", box); if (img.getAttribute("src") !== src) img.src = src;
  }
  for (const clip of clips) if (clip.video.src) { clip.source(); clip.show(); }
  const form = $("#look"); if (form) { form.hidden = false; form.theme.value = theme(); form.accent.value = accent(); }
}
$("#look")?.addEventListener("change", (e) => { root.dataset[e.target.name] = e.target.value; keep(e.target.name, e.target.value); dress(); });
night.addEventListener("change", dress);
dress();

// Phones and unknown systems keep the link to all downloads.
const get = $("#get"), agent = navigator.userAgent;
const system = /Android|iPhone|iPad|CrOS/.test(agent) || (/Mac/.test(agent) && navigator.maxTouchPoints > 1) ? "" : /Windows/.test(agent) ? "windows" : /Mac/.test(agent) ? "macos" : /Linux/.test(agent) ? "linux" : "";
if (get && system) {
  const [name, note] = { linux: ["Linux", "a .deb for Ubuntu 24.04 or newer"], windows: ["Windows", "not signed yet"], macos: ["macOS", "not signed yet"] }[system];
  get.href = get.dataset[system]; get.textContent = `Download for ${name}`;
  const small = $("#get-note"), link = (href, text) => Object.assign(document.createElement("a"), { href, textContent: text });
  small.replaceChildren(`${small.textContent.match(/Version \S+/)[0]}, ${note}. `, link(system === "linux" ? "#download" : "#" + system, system === "linux" ? "Other downloads" : "How to open it"));
}
