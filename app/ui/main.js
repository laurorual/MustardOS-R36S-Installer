// SPDX-License-Identifier: GPL-2.0-or-later
// One screen at a time; each function draws one.
const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;
const screen_ = document.getElementById('screen');
const phone = navigator.userAgent.includes('Android');
const windows = navigator.userAgent.includes('Windows');
const other = document.getElementById('language');
const check = document.getElementById('check');
const note = document.getElementById('note');

const S = { cards: [], chosen: null, release: null, offline: false, file: null, previous: null, installed: null, looked: '', written: null, app: null, at: '', shown: '', task: null, clone: false, redraw: null };
const say = (text, v) => text.replace('{v}', v);
const size = (b) => `${Math.round(b / 1e9)} GB`;
// the system's own volume names mean nothing to the user
const cardName = (c) => [size(c.size), c.labels.filter((l) => !['MUOSDIAG', 'ROOTFS', 'MUOSDATA'].includes(l)).join(', ') || c.name].filter(Boolean).join(' · ');

// The system's language, until the user chooses the other one.
let lang, T;
function speak(l) {
  lang = l;
  T = { ...TEXTS[l] };
  if (windows) T.password = ''; // asked once, when the app opened
  if (phone) Object.assign(T, { insertHint: T.insertPhone, keep: T.keepPhone, password: '', appHint: T.appHintPhone });
  document.documentElement.lang = l === 'pt' ? 'pt-BR' : 'en';
  document.querySelectorAll('[data-t]').forEach((e) => { e.textContent = T[e.dataset.t]; });
  const next = l === 'pt' ? 'en' : 'pt';
  check.title = T.appCheck; check.setAttribute('aria-label', T.appCheck); note.textContent = '';
  other.textContent = TEXTS[next].language;
  other.lang = next === 'pt' ? 'pt-BR' : 'en';
  other.onclick = () => { localStorage.setItem('language', next); speak(next); S.redraw(); };
}
speak(localStorage.getItem('language') || (navigator.language.toLowerCase().startsWith('pt') ? 'pt' : 'en'));

function el(tag, cls, text, click) {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text) e.textContent = text;
  if (click) e.addEventListener('click', click);
  return e;
}
// `redraw` shows the same screen again, in another language; without it the
// button is hidden.
function draw(at, redraw, ...parts) {
  S.at = at; S.redraw = redraw;
  other.hidden = !redraw; check.hidden = at !== 'home';
  if (at !== 'home') note.textContent = '';
  else if (S.app) parts.unshift(el('button', 'plain app', say(T.appUpdate, S.app), () => start({ kind: 'app' })));
  screen_.className = at === 'models' ? 'tall' : '';
  screen_.replaceChildren(...parts.filter(Boolean));
}
function links(...items) {
  const box = el('div', 'links');
  box.append(...items.filter(Boolean).map(([text, click]) => el('button', 'link', text, click)));
  return box;
}
function item(title, note, click, pressed) {
  const b = el('button', 'item', '', click);
  b.append(el('b', '', title));
  if (note) b.append(el('small', '', note));
  if (pressed !== undefined) b.setAttribute('aria-pressed', pressed);
  return b;
}
const version = () => (S.file ? S.file.version : S.release && S.release.version);

// 1. The card. Drawn again only when something changed.
async function watch() {
  if (S.at === 'home') {
    try { S.cards = await invoke('cards'); } catch { S.cards = []; }
    if (!S.cards.some((c) => c.id === S.chosen)) S.chosen = S.cards.length === 1 ? S.cards[0].id : null;
    const c = S.cards.find((x) => x.id === S.chosen);
    S.previous = c && c.ours ? await invoke('previous', { card: c }) : null;
    const card = c && c.ours ? `${c.id} ${c.shape}` : '';
    if (card !== S.looked) {
      // Linux can't look without a password: this app's own last write tells
      if (S.written && S.written.id !== (c && c.id)) S.written = null;
      S.installed = card ? await invoke('installed', { card: c }) || (S.written && S.written.version) : null;
      S.looked = card;
    }
    if (S.at === 'home') home();
  }
  setTimeout(watch, 1500);
}
async function look() {
  try { S.release = await invoke('latest'); S.offline = false; } catch { S.offline = true; setTimeout(look, 10000); }
  if (S.at === 'home') home();
}
function home(force) {
  const now = JSON.stringify([S.cards, S.chosen, version(), S.offline, S.previous, S.installed, S.app]);
  if (S.at === 'home' && !force && now === S.shown) return;
  S.shown = now;
  const again = () => home(true);
  const file = S.file ? [T.dropFile, () => { S.file = null; home(); }] : [T.useFile, pick];
  if (!S.cards.length) {
    return draw('home', again, el('div', 'card-art empty'), el('h2', '', T.insert), el('p', 'soft', T.insertHint), links(file));
  }
  const c = S.cards.find((x) => x.id === S.chosen);
  const list = S.cards.map((x) => item(cardName(x), x.ours ? T.ours : x.labels.length ? x.name : '',
    () => { S.chosen = x.id; S.previous = null; S.installed = null; home(); }, x.id === S.chosen));
  const top = S.cards.length > 1 ? [el('h2', '', T.which)] : [el('div', 'card-art')];
  if (!c) return draw('home', again, ...top, ...list);
  if (c.read_only) return draw('home', again, ...top, ...list, el('p', 'bad', T.locked));
  const v = version();
  if (!v) {
    return draw('home', again, ...top, ...list, el('p', S.offline ? 'bad' : 'soft', S.offline ? T.offline : T.looking), links(file));
  }
  const install = () => models({ kind: 'install', card: c });
  if (!c.ours) {
    return draw('home', again, ...top, ...list, el('button', 'main', say(T.install, v), install), el('p', 'soft', T.installHint), links(file));
  }
  const newest = el('button', 'main', T.newest);
  newest.disabled = true;
  const update = S.installed === v ? [newest, el('p', 'soft', say(T.newestHint, v))]
    : [el('button', 'main', say(T.update, v), () => start({ kind: 'update', card: c })), el('p', 'soft', T.updateHint)];
  draw('home', again, ...top, ...list, ...update,
    links([T.changeModel, () => models({ kind: 'model', card: c })],
      S.previous !== null && [S.previous ? say(T.previousV, S.previous) : T.previous, () => start({ kind: 'restore', card: c })],
      [T.reinstall, install], file));
}
async function pick() {
  const path = await window.__TAURI__.dialog.open(phone ? {} : { filters: [{ name: T.fileKind, extensions: ['xz'] }] });
  if (!path) return;
  try { S.file = await invoke('local', { path }); home(); } catch (e) { failed(e, () => home(true)); }
}

// 2. The console model.
function models(task) {
  const choose = (m) => { S.clone = m.clone; task.model = m.id; if (task.kind === 'install') erase(task); else start(task); };
  draw('model', () => models(task), el('h2', '', T.model), item(T.original, T.originalHint, () => choose({ id: 'default', clone: false })),
    item(T.other, '', () => others(task, choose)), links([T.back, () => home(true)]));
}
async function others(task, choose, all) {
  if (!all) draw('models', null, el('h2', '', T.other), el('p', 'soft', task.kind === 'model' && T.password || T.loading));
  try {
    const v = S.release && S.release.version;
    all ||= await invoke('models', task.kind === 'model' ? { card: task.card, version: v } : S.file ? { file: S.file.path } : { version: v });
  } catch (e) { return failed(e, () => models(task)); }
  const box = el('div', 'list');
  const search = el('input');
  search.type = 'search'; search.placeholder = T.search; search.setAttribute('aria-label', T.search);
  const fill = () => {
    const words = search.value.toLowerCase().split(/\s+/);
    const hits = all.filter((m) => words.every((w) => m.name.toLowerCase().includes(w)));
    box.replaceChildren(...hits.map((m) => item(m.name, [T[m.status], m[`note_${lang}`]].filter(Boolean).join('. '), () => choose(m))));
    if (!hits.length) box.append(el('p', 'soft', T.none));
  };
  search.addEventListener('input', fill);
  fill();
  draw('models', () => others(task, choose, all), el('h2', '', T.other), search, box, links([T.back, () => models(task)]));
}

// 3. The one question.
function erase(task) {
  draw('erase', () => erase(task), el('div', 'card-art'), el('h2', '', T.erase), el('p', 'soft', cardName(task.card)),
    el('button', 'main', T.eraseYes, () => start(task)), links([T.back, () => models(task)]));
}

// 4. The bar: each stage has its part of it.
const PARTS = {
  install: { download: [0, 45], check: [45, 50], write: [50, 82], verify: [82, 100] },
  update: { download: [0, 40], check: [40, 48], backup: [48, 62], write: [62, 84], verify: [84, 100] },
  model: { write: [0, 50], verify: [50, 100] },
  restore: { check: [0, 15], write: [15, 65], verify: [65, 100] },
  app: { download: [0, 95], check: [95, 100] },
};
let bar, percent, stage, hint, cancel;
async function start(task) {
  S.task = task; S.looked = ''; S.installed = null; S.written = null;
  if (S.file) task.file = S.file.path;
  bar = el('i'); percent = el('p', 'percent', '0%'); stage = el('h2', '', T.prepare); hint = el('p', 'soft', task.kind === 'app' ? T.appHint : T.password);
  const box = el('div', 'bar'); box.append(bar);
  cancel = links([T.cancel, () => { invoke('stop'); stage.textContent = T.stopping; cancel.style.visibility = 'hidden'; }]);
  draw('work', null, stage, percent, box, hint, cancel);
  if (!await invoke('start', { task, zone: -new Date().getTimezoneOffset() })) home(true);
}
listen('progress', ({ payload: p }) => {
  if (S.at !== 'work' || stage.textContent === T.stopping) return;
  const [a, b] = PARTS[S.task.kind][p.stage] || [0, 100];
  const n = Math.max(parseInt(percent.textContent, 10), Math.floor(a + (b - a) * (p.done / Math.max(p.total, 1))));
  bar.style.width = `${n}%`; percent.textContent = `${n}%`; stage.textContent = T[p.stage];
  if (S.task.kind !== 'app') hint.textContent = T.keep;
  // once the card is being changed, stopping half way helps nobody
  if (p.stage === 'write' || p.stage === 'verify') cancel.style.visibility = 'hidden';
});
listen('busy', () => { if (S.at === 'work') hint.textContent = T.busy; });

// 5. The end.
listen('done', () => {
  if (['install', 'update'].includes(S.task.kind)) S.written = { id: S.task.card.id, version: version() };
  finished();
});
function finished() {
  const text = { install: T.doneInstall, update: T.doneUpdate, model: T.doneModel, restore: T.doneRestore, app: T.doneApp }[S.task.kind];
  const clone = S.clone && ['install', 'model'].includes(S.task.kind);
  draw('done', finished, el('h2', '', S.task.kind === 'app' ? T.appDownloaded : T.done), el('p', 'soft', text), clone && el('p', 'soft', T.clone),
    windows && el('p', 'soft', T.windows), el('button', 'main', S.task.kind === 'app' ? T.back : T.again, () => home(true)));
}
listen('failed', ({ payload: e }) => { if (e.code === 'cancelled') home(true); else failed(e, () => home(true)); });
function failed(e, next) {
  const more = el('details'); more.append(el('summary', '', T.details), el('code', '', `${e.code}: ${e.detail}`));
  draw('failed', () => failed(e, next), el('h2', '', T.failed), el('p', 'bad', T.e[e.code] || String(e.detail || e)), el('button', 'main', T.retry, next),
    e.log && el('p', 'soft', say(T.log, e.log)), more);
}

// 6. The app itself: looked for when it opens, and with the round arrow.
async function newer(asked) {
  let text = '';
  check.classList.add('busy');
  try {
    S.app = await invoke('app_update');
    if (!S.app) text = say(T.appNewest, await invoke('app_version'));
  } catch { text = T.appOffline; }
  check.classList.remove('busy');
  if (S.at === 'home') home();
  if (!asked || S.at !== 'home') return;
  note.textContent = text;
  setTimeout(() => { if (note.textContent === text) note.textContent = ''; }, 6000);
}
check.addEventListener('click', () => newer(true));

home(true);
newer(false);
look();
watch();
