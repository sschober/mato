'use strict';
const $ = id => document.getElementById(id);
const main = document.querySelector('main');
let state = { v: 0, pages: [] };
let zoom = 1;

/* a page is fetched when it comes near the window, and given back when it
   is far away: a book has a million glyphs */
const near = new IntersectionObserver(all => {
  for (const e of all) {
    e.target.near = e.isIntersecting;
    if (e.isIntersecting) fill(e.target); else empty(e.target);
  }
}, { rootMargin: '150% 0px' });

async function fill(sheet) {
  const name = sheet.name;
  if (sheet.shown === name) return;
  try {
    const r = await fetch('page/' + name);
    if (!r.ok || sheet.name !== name) return;
    const svg = await r.text();
    if (sheet.name !== name || !sheet.near) return;
    sheet.innerHTML = svg;
    sheet.shown = name;
  } catch { /* the next state brings it */ }
}

function empty(sheet) {
  sheet.textContent = '';
  sheet.shown = '';
}

function show(next) {
  const first = !state.v;
  const changed = [];
  $('name').textContent = next.title || next.file;
  document.title = (next.title || next.file) + ' – mato';
  if (next.pages.length) {
    main.style.setProperty('--shape', next.w + ' / ' + next.h);
    while (main.children.length > next.pages.length) {
      near.unobserve(main.lastChild);
      main.lastChild.remove();
    }
    next.pages.forEach((name, i) => {
      let sheet = main.children[i];
      const added = !sheet;
      if (added) {
        sheet = document.createElement('section');
        sheet.setAttribute('aria-label', 'Page ' + (i + 1));
      }
      sheet.style.aspectRatio = next.w + ' / ' + next.h;
      if (sheet.name !== name) {
        if (!first) changed.push(i);
        sheet.name = name;
        if (sheet.near) fill(sheet);
      }
      if (added) {
        main.append(sheet);
        near.observe(sheet);
      }
    });
  }
  /* a change out of sight has a button that leads there */
  const seen = changed.some(i => {
    const r = main.children[i].getBoundingClientRect();
    return r.bottom > 60 && r.top < innerHeight;
  });
  if (changed.length) {
    $('changed').hidden = seen;
    $('changed').textContent = 'Changed: page ' + (changed[0] + 1);
    $('changed').onclick = () => { go(changed[0]); $('changed').hidden = true; };
  }
  const n = next.notes.length;
  $('notes').hidden = !n;
  $('notes').textContent = next.failed ? 'Not set' : n + (n === 1 ? ' warning' : ' warnings');
  $('list').replaceChildren(...next.notes.map(t => Object.assign(document.createElement('li'), { textContent: t })));
  if (!n || (next.failed && !state.failed)) open(!!n);
  state = next;
  count();
  if (first && location.hash) jump();
}

function open(on) {
  $('list').hidden = !on;
  $('notes').setAttribute('aria-expanded', on);
}

function go(i, y = 0) {
  const sheet = main.children[i];
  if (!sheet) return;
  const r = sheet.getBoundingClientRect();
  const above = document.querySelector('header').offsetHeight + 8;
  scrollTo({ top: scrollY + r.top + r.height * Math.max(0, y - 20) / state.h - above });
}

/* #PAGE-HEIGHT, in points: where a link in the document leads */
function jump() {
  const m = /^#(\d+)-(\d+)$/.exec(location.hash);
  if (m) go(m[1] - 1, +m[2]);
}

let counting = false;
function count() {
  if (counting) return;
  counting = true;
  requestAnimationFrame(() => {
    counting = false;
    const all = main.children;
    let i = 0;
    while (i + 1 < all.length && all[i].getBoundingClientRect().bottom < innerHeight / 2) i++;
    $('page').textContent = all.length ? i + 1 + ' / ' + all.length : '';
  });
}

function size(by) {
  /* what is in the middle of the window stays there */
  const before = document.documentElement.scrollHeight;
  zoom = Math.min(4, Math.max(.3, zoom * by));
  main.style.setProperty('--zoom', zoom);
  scrollTo({ top: scrollY * document.documentElement.scrollHeight / before });
  try { localStorage.setItem('zoom', zoom); } catch { /* private window */ }
}

function status(text) {
  $('status').hidden = !text;
  $('status').textContent = text;
}

/* the server answers when there is something new, or after a while */
async function follow() {
  for (;;) {
    try {
      const r = await fetch('state?v=' + state.v, { cache: 'no-store' });
      if (!r.ok) throw new Error(r.status);
      const next = await r.json();
      status('');
      if (next.v !== state.v) show(next);
    } catch {
      status('No connection to mato serve. Is it still running?');
      await new Promise(done => setTimeout(done, 2000));
    }
  }
}

try { zoom = +localStorage.getItem('zoom') || 1; } catch { /* private window */ }
main.style.setProperty('--zoom', zoom);
$('smaller').onclick = () => size(1 / 1.2);
$('larger').onclick = () => size(1.2);
$('notes').onclick = () => open($('list').hidden);
addEventListener('scroll', count, { passive: true });
addEventListener('resize', count);
addEventListener('hashchange', jump);
document.addEventListener('click', e => {
  const a = e.target.closest('svg a');
  if (a && a.getAttribute('href') === location.hash) jump();
});
follow();
