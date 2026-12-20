const $ = (selector) => document.querySelector(selector);
const menu = $("#menu");
function setMenu(open) {
  menu.setAttribute("aria-expanded", String(open));
  $("#links").classList.toggle("open", open);
}
menu.onclick = () => setMenu(menu.getAttribute("aria-expanded") !== "true");
document.addEventListener("click", (e) => {
  if (!menu.contains(e.target)) setMenu(false);
});
document.addEventListener("keydown", (e) => {
  if (e.key === "Escape") setMenu(false);
});

const expand = $("#expand"),
  catalog = $("#catalog"),
  search = $("input[type=search]");
const more = expand.querySelector("span").textContent;
expand.onclick = () => {
  catalog.hidden = !catalog.hidden;
  expand.setAttribute("aria-expanded", String(!catalog.hidden));
  expand.querySelector("span").textContent = catalog.hidden
    ? more
    : expand.dataset.less;
  if (!catalog.hidden) search.focus();
};
const rows = Array.from(document.querySelectorAll(".video-row"));
search.oninput = () => {
  const text = search.value
    .trim()
    .toLowerCase()
    .replace(/^[s#](?=\d)/, "");
  let visible = 0;
  for (const row of rows) {
    const value = row.dataset.title.toLowerCase();
    const number = Number(row.dataset.season);
    const match =
      number === 0
        ? [0, 1, 2, 4, 5, 6].includes(Number(text))
        : number === Number(text);
    row.hidden = /^\d+$/.test(text) ? !match : !value.includes(text);
    if (!row.hidden) visible++;
  }
  $("#none").hidden = visible !== 0;
};
document.querySelectorAll(".step").forEach((button) => {
  button.onclick = () => {
    const index = Number(button.dataset.step);
    document
      .querySelectorAll(".step")
      .forEach((el, i) => el.setAttribute("aria-pressed", String(i === index)));
    document
      .querySelectorAll(".rail span")
      .forEach((el, i) => el.classList.toggle("active", i === index));
    document
      .querySelectorAll(".stage>div")
      .forEach((el, i) => (el.hidden = i !== index));
  };
});
document.querySelectorAll("dialog").forEach((dialog) => {
  dialog.querySelector(".close").onclick = () => dialog.close();
  dialog.onclick = (e) => {
    if (e.target !== dialog) return;
    const rect = dialog.getBoundingClientRect();
    if (
      e.clientX < rect.left ||
      e.clientX > rect.right ||
      e.clientY < rect.top ||
      e.clientY > rect.bottom
    )
      dialog.close();
  };
});
document.querySelectorAll("[data-download]").forEach(
  (a) =>
    (a.onclick = (e) => {
      e.preventDefault();
      $("#release").showModal();
    }),
);
const player = $("#player");
player.onclose = () => $("#frame").replaceChildren();
document.querySelectorAll("[data-video]").forEach((el) => {
  el.onclick = () => {
    const { video, title } = el.dataset;
    if (!/^[a-zA-Z0-9_-]{11}$/.test(video)) return;
    $("#source").href = "https://www.youtube.com/watch?v=" + video;
    if (location.protocol === "file:") {
      $("#source").click();
      return;
    }
    const frame = document.createElement("iframe");
    frame.title = title;
    frame.allow = "autoplay; fullscreen; encrypted-media; picture-in-picture";
    frame.referrerPolicy = "strict-origin-when-cross-origin";
    frame.setAttribute(
      "sandbox",
      "allow-scripts allow-same-origin allow-presentation",
    );
    frame.src =
      "https://www.youtube-nocookie.com/embed/" +
      video +
      "?playsinline=1&rel=0&autoplay=1";
    $("#video-title").textContent = title;
    $("#frame").replaceChildren(frame);
    player.showModal();
  };
});
