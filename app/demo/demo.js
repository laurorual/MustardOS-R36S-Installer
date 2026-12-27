// SPDX-License-Identifier: GPL-2.0-or-later
// Pictures of every screen without a card (scripts/pictures.sh): a fake
// backend, and a new scene every two seconds.
(() => {
  const on = {}; let cards = [], file = null, done = false;
  const mk = (id, ours, size, labels) => ({ id, name: 'Generic STORAGE DEVICE', size, labels, ours, shape: '', read_only: false });
  localStorage.clear();
  const list = [['HL-R36H-V20 2024-05-18', 'works', 'Um R36H roda o sistema. Sem botão Menu.'], ['R36S-V12 2023-08-18 Panel 4', 'works', 'v1.3.0, kernels 4.4 e 5.10.'],
    ['R36S-V21 2024-12-18 2503', 'untested', ''], ['R36S-V30 2025-18-11 2603', 'partial', 'Tela e controles funcionam.'],
    ['R36S-V12 2023-08-18 Variant 1 Panel 3 A (clone)', 'tested', 'Nosso clone, kernel 4.4.'], ['G80C-MB V1.1-20250319 Panel 8 (clone)', 'untested', '']]
    .map(([name, status, n]) => ({ id: name, name, status, note_pt: n, note_en: n, clone: name.endsWith('(clone)') }));
  const api = { cards: () => cards, app_update: () => (done ? 'v0.2.0' : null), app_version: () => 'v0.1.2', latest: () => ({ version: window.STILL || 'v1.3.3' }), previous: () => (window.STILL ? 'v1.3.3' : 'v1.3.2.1'), installed: () => (done ? 'v1.3.3' : null), models: () => list, start: () => true, stop: () => 0 };
  window.__TAURI__ = { core: { invoke: async (c) => api[c]() }, event: { listen: (n, f) => { on[n] = f; } }, dialog: { open: async () => file } };
  const click = (t) => [...document.querySelectorAll('button')].find((b) => b.textContent.includes(t)).click();
  const scenes = [
    () => {},
    () => { cards = [mk('/dev/sdb', false, 64e9, ['ROMS'])]; },
    () => { cards = [mk('/dev/sdb', true, 64e9, ['MUOSDATA', 'MUOSDIAG', 'ROOTFS'])]; },
    () => { cards = [mk('/dev/sdb', true, 64e9, ['MUOSDIAG', 'ROOTFS']), mk('/dev/sdc', false, 32e9, [])]; },
    () => { cards = [cards[0]]; setTimeout(() => click(T.reinstall), 1700); },
    () => click(T.other),
    () => click('Variant 1'),
    () => { click(T.eraseYes); setTimeout(() => on.progress({ payload: { stage: 'write', done: 50, total: 100 } }), 300); },
    () => on.done({}),
    () => { document.getElementById('language').click(); },
    () => { done = true; click(T.again); document.getElementById('check').click(); },
    () => on.failed({ payload: { code: 'verify-failed', detail: 'read back 1f…, wrote 7a…', log: 'Downloads/MustardOS-R36S-Installer-log.txt' } }),
  ];
  // the README's picture (scripts/readme-picture.sh), in both languages
  if (window.STILL) scenes.splice(0, 99, () => { cards = [mk('/dev/sdb', true, 64e9, ['MUOSDIAG', 'ROOTFS'])]; if (lang !== 'en') document.getElementById('language').click(); },
    () => {}, () => document.getElementById('language').click());
  scenes.forEach((s, i) => setTimeout(s, 1000 + i * 3000));
})();
