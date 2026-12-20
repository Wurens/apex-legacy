import { copy } from "./content.mjs";
const paths = {
  windows:
    '<path fill="currentColor" stroke="none" d="M1 3.8 10 2.6v8.5H1zm10.6-1.4L23 1v10.1H11.6zM1 12.7h9v8.5L1 20zm10.6 0H23V23l-11.4-1.6z"/>',
  download: '<path d="M12 3v12m-5-5 5 5 5-5M4 16v4h16v-4"/>',
  play: '<path fill="currentColor" stroke="none" d="M6 3.5v17l14-8.5z"/>',
  arrow: '<path d="M4 12h16m-7-7 7 7-7 7"/>',
  plus: '<path d="M4 12h16M12 4v16"/>',
  close: '<path d="M5 5l14 14m0-14L5 19"/>',
  menu: '<path d="M3 7h18M3 17h18"/>',
  tick: '<path d="m4 12 5 5 11-11"/>',
  search: '<circle cx="10" cy="10" r="7"/><path d="m15 15 6 6"/>',
};
const icon = (k) =>
  `<svg class="icon ${k}" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.8" viewBox="0 0 24 24">${paths[k]}</svg>`;
const num = (n) => String(n).padStart(2, "0");
const esc = (s) =>
  s
    .replaceAll("&", "&amp;")
    .replaceAll('"', "&quot;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;");
const mark = `<svg viewBox="0 0 30 28" aria-hidden="true" fill="currentColor"><path d="M0 0h10v28H0zM15 0h15v9H15zM15 14h15v14z"/></svg>`;
const brand = `<a href="#top" class="brand">${mark}<span>APEX <b>LEGACY</b></span></a>`;
export function render(lang, catalog, releases, version) {
  const t = copy[lang],
    other = lang === "ru" ? "en" : "ru";
  const all = catalog.flatMap((row) =>
    row.variants.map((v) => ({
      season: row.season,
      title: row.name + (v.file.endsWith("pb.bik") ? " · Panic Button" : ""),
      video: v.video,
    })),
  );
  const featured = [7, 12, 15, 22].map((n) => all.find((v) => v.season === n));
  const options = [...all].reverse();
  options.push({ season: 0, title: t.compilation, video: "Cz6viv1f9VA" });
  const play = (entry, idx) => {
    const season = entry.season ? `${t.season} ${num(entry.season)}` : "00–17";
    const title = esc(entry.title);
    const label = `${season} · ${title}`;
    return `<button type="button" class="${idx === undefined ? "video-row" : "poster p" + idx}" data-season="${entry.season}" data-video="${entry.video}" data-title="${label}" aria-label="${t.play} · ${label}">
     <span class="code">${season}</span><strong>${title}</strong><span class="disc">${icon("play")}</span></button>`;
  };
  const button = `<a class="btn red" data-download href="#download">${icon("windows")}${t.win}</a>`;
  const close = `<button class="close" aria-label="${t.close}">${icon("close")}</button>`;
  return `<!doctype html>
<html lang="${lang}">
<head>
<meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>${t.title}</title><meta name="description" content="${t.desc}">
<meta name="theme-color" content="#101012"><meta name="referrer" content="strict-origin-when-cross-origin">
<meta property="og:title" content="${t.title}"><meta property="og:description" content="${t.desc}"><meta property="og:type" content="website">
<link rel="alternate" hreflang="${other}" href="${other === "ru" ? "index.html" : "en.html"}">
<link rel="icon" href="logo.svg"><link rel="preload" href="assets/horizon.webp" as="image">
<link rel="stylesheet" href="style.css"><script defer src="client.js"></script>
</head>
<body id="top">
<a class="skip" href="#main">${t.skip}</a>
<header><div class="wrap bar">${brand}
<nav id="links"><a href="#seasons">${t.gallery}</a><a href="#guide">${t.guide}</a><a href="#faq">${t.faq}</a></nav>
<div class="tools">
<div class="languages" role="group" aria-label="${t.language}">
${["ru", "en"].map((code) => `<a lang="${code}" href="${code === "ru" ? "index.html" : "en.html"}" ${code === lang ? 'aria-current="page"' : ""}>${code.toUpperCase()}</a>`).join("<i>/</i>")}
</div>
<a class="btn compact" data-download href="#download">${icon("download")}${t.download}</a>
<button id="menu" aria-label="${t.menu}" aria-expanded="false" aria-controls="links">${icon("menu")}</button>
</div></div></header>
<main id="main">
<section class="hero"><div class="wrap">
<p class="eyebrow">${t.label}</p>
<h1>${t.hero[0]}<br><em>${t.hero[1]}</em></h1>
<p class="lead">${t.lead}</p>
<div class="actions">${button}<a class="watch" href="#seasons"><span class="disc">${icon("play")}</span>${t.watch}</a></div>
<p class="spec">v${version} <i></i> Windows 11 x64 <i></i> ${t.free}</p>
</div></section>
<section class="wrap section" id="seasons"><div class="section-title"><h2>${t.galleryTitle}</h2>
<button id="expand" class="text-btn" aria-controls="catalog" aria-expanded="false" data-less="${t.hide}"><span>${t.all} (${all.length})</span>${icon("arrow")}</button></div>
<div class="posters">${featured.map(play).join("")}</div>
<div id="catalog" hidden><label class="search">${icon("search")}<input type="search" placeholder="${t.find}" aria-label="${t.find}" autocomplete="off"></label>
<div class="videos">${options.map((v) => play(v)).join("")}</div><p id="none" role="status" hidden>${t.none}</p></div>
</section>
<section class="wrap section" id="guide"><h2>${t.guideTitle}</h2>
<div class="guide">
<div class="steps">${t.steps.map(([title, desc], i) => `<button class="step" data-step="${i}" aria-pressed="${i === 1}"><b>${num(i + 1)}</b><span><strong>${title}</strong><span>${desc}</span></span></button>`).join("")}</div>
<div class="walk" role="group" aria-label="${t.guideLabel}">
<div class="app"><div class="titlebar">${mark} Apex Legacy <small>${t.sample}</small></div>
<div class="app-body"><div class="rail">${t.screen.map((name, i) => `<span class="${i === 1 ? "active" : ""}">${name}</span>`).join("")}</div>
<div class="stage" aria-live="polite">
<div hidden><strong>Apex Legends</strong><span class="ok">${icon("tick")}${t.game}</span><p>${t.closed}</p></div>
<div><div class="mini-art">22</div><strong>Shockwave</strong><span class="tag">${t.choose}</span></div>
<div hidden><strong>${t.saved}</strong><p>respawn.bik</p><span class="ok">${icon("tick")}${t.verified}</span></div>
</div></div></div>
</div></div></section>
<section class="wrap section" id="faq"><h2>${t.faqTitle}</h2><div>
${t.questions.map(([q, a]) => `<details><summary>${q}${icon("plus")}</summary><p>${a}</p></details>`).join("")}</div></section>
<section class="section wrap get" id="download"><div><h2>${t.bottom}</h2><p>${t.risk}</p></div>${button}</section>
</main>
<footer><div class="wrap">${brand}<div><p>${t.disclaimer}</p><p>${t.privacy}</p></div><a href="#top">${t.top} ↑</a></div></footer>
<dialog id="player" aria-labelledby="video-title"><div class="head"><h3 id="video-title"></h3>${close}</div><div id="frame"></div>
<a id="source" class="text-btn" target="_blank" rel="noopener noreferrer">${t.source} ↗</a></dialog>
<dialog id="release" aria-labelledby="release-title"><div class="head"><h3 id="release-title">${t.before}</h3>${close}</div>
<strong>Apex Legacy · v${version}</strong><p>${t.requirements}</p>
<p class="risk">${t.risk}</p>
${releases.map(({ filename, size }, i) => `<a class="btn ${i === 0 ? "red" : ""}" download href="./${filename}">${icon("download")}${i ? t.portable : t.installer}<small>${size.toLocaleString(lang, { maximumFractionDigits: 2 })} MiB</small></a>`).join("")}
<p>${t.warning}</p><a class="text-btn" href="./SHA256SUMS.txt" target="_blank" rel="noopener">${t.checks} ↗</a>
</dialog>
</body></html>`;
}
