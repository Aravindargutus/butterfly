// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj

/* butterfly viewer. Vanilla JS, no build step, works offline.
 * Reads /api/evidence (never modified) and /api/resolutions (sidecar). */
'use strict';

// The source pane's variable marks (#53) are optional, and which way a
// reader wants them is a property of the reader and not of the evidence --
// so the choice is kept per browser beside the theme (`sl-theme`), under
// the same `sl-` prefix.
//
// It is the one switch here that defaults *on*. The marks are the visible
// half of the Variables tab, and a feature that starts hidden is a feature
// nobody finds: only an explicit '0' turns them off, and a storage that
// cannot be read at all -- a private window, a browser refusing site data --
// leaves them on rather than quietly disabling the thing it could not ask
// about.
const VAR_MARKS_KEY = 'sl-varmarks';
function readVarMarks() {
  try { return localStorage.getItem(VAR_MARKS_KEY) !== '0'; } catch { return true; }
}
function setVarMarks(on) {
  S.varMarks = !!on;
  // The session still honours a choice it could not write down; a browser
  // that refuses storage is not a reason to refuse the click.
  try { localStorage.setItem(VAR_MARKS_KEY, S.varMarks ? '1' : '0'); } catch { /* private window */ }
}
/// Whether a hover should mark anything in the source pane.
///
/// The whole rule, pure and in one place: with the marks off nothing is
/// painted -- no row classes, no order badges -- rather than something
/// fainter. A reviewer who switched them off and forgot has to be able to
/// read "hovering does nothing" off the button's own pressed state, instead
/// of concluding the evidence is empty.
function varMarksWanted(on) { return !!on && S.varMarks; }

/// Which variable's marks belong on screen, given where the pointer is and
/// where the keyboard is.
///
/// The pointer wins while it is inside a row -- a reader moving the mouse is
/// pointing at something -- and a focused row keeps its marks when the
/// pointer leaves it, because that is still where the keyboard is. Pure, so
/// the rule is pinned without a DOM (ui/vars.test.cjs).
///
/// It exists because per-event answers were wrong: each access badge used to
/// clear the marks on its own mouseleave, including when the pointer moved
/// back into its own parent row, and the row's mouseenter does not fire
/// again for a move inside itself -- so the marks stayed off until the
/// pointer left the row and came back. A focused row lost them the same way
/// (review of #53).
function varMarkTarget(st) { return st.hover != null ? st.hover : st.focus; }

/// Paint the marks for whichever variable row the reader is on, and nothing
/// else. One repaint per event, computed from the whole state, rather than
/// each event asserting its own answer about what should be on screen.
function paintVarMarks() {
  const vi = varMarkTarget(S.varMark);
  hl('var', vi, vi != null);
}

const S = {
  ev: null,            // evidence
  res: new Map(),      // key -> resolution
  fnId: null,
  tab: 'flow',
  sort: 'file',
  filter: '',
  showInstr: false,
  selBlock: null,
  focusGap: null,
  zoom: 'fit',
  mode: localStorage.getItem('sl-mode') || 'plain',   // 'plain' (no coverage colouring, default) | 'projected' | 'measured' (needs a trace)
  variants: [],        // [{name, summary}] from /api/variants
  access: { readOnly: false, requiresToken: false },  // what this server permits (#3)
  variant: null,
  evCache: new Map(),  // variant name -> evidence (for Compare)
  fileId: null,        // file view
  fold: localStorage.getItem('sl-fold') || 'all',  // file view: 'all' | 'findings' | 'uncovered'
  density: false,      // file view: instructions-per-line gutter
  lens: null,          // file view: highlighted requirement tag
  defs: new Map(),     // identifier -> [tag] from the optional tags index (#32); empty when none
  hoverFn: localStorage.getItem('sl-hover-fn') === '1',   // hover a function row -> scroll source
  hoverReq: localStorage.getItem('sl-hover-req') === '1', // hover a requirement row -> scroll source
  fnHeaders: localStorage.getItem('sl-fnhdr') === '1',     // file view: sticky function headers (off = plain source)
  copyCounts: (() => { try { return localStorage.getItem('sl-copy'); } catch { return null; } })() === 'all' ? 'all' : 'this',  // function source pane: counts of the selected compiled copy (default, so the source agrees with its object code), or the sum over every copy
  varMarks: readVarMarks(),   // source pane: mark a hovered variable's declaration and accesses (#53). On unless switched off.
  varMark: { hover: null, focus: null },  // which Variables row the pointer and the keyboard are on
  traceInfo: null,   // `serve --trace`: { variant } the trace page is about, or null
  trace: null,       // the trace page's answer: { variant, loading | data, error, idx, at }
  traceOpen: false,  // whether the trace page is on screen
  traceDrawn: null,  // the mode the trace page was last drawn in, while it is open
  traceTop: null,    // where its body was scrolled to, kept through a reload
  fnAway: null,      // the function the trace page was opened from, kept as it was
  traceLens: null,   // the code view: { fn, id }, the requirement whose lines the source marks
  traceFilters: {},  // the trace page's sidebar search, one per mode
  traceShow: 'all',  // the requirements matrix: the outcome a row must hold to be shown
  traceQuery: '',    // the requirements matrix: its search
  traceSort: 'gaps', // the code view's function list: most gaps, file order or name
  traceTab: 'trace', // the code view's side pane: trace, obligations or findings
  traceOutside: false, // the code view's list: whether the functions outside the trace are unfolded
};

const $ = (sel, el = document) => el.querySelector(sel);
const h = (tag, attrs = {}, ...kids) => {
  const el = tag.includes('svg:') ? document.createElementNS('http://www.w3.org/2000/svg', tag.slice(4)) : document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (v == null || v === false) continue;
    if (k === 'class') el.setAttribute('class', v);
    else if (k.startsWith('on')) el.addEventListener(k.slice(2), v);
    else if (k === 'html') el.innerHTML = v;
    else el.setAttribute(k, v);
  }
  for (const k of kids.flat(Infinity)) {
    if (k == null || k === false) continue;
    el.append(k.nodeType ? k : document.createTextNode(String(k)));
  }
  return el;
};
const esc = s => String(s).replace(/[&<>"]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]));
const hex = n => '0x' + Number(n).toString(16);
const pct = (a, b) => b === 0 ? null : 100 * a / b;
const fmtPct = p => p == null ? '—' : (p >= 99.95 && p < 100 ? '99.9' : p.toFixed(1)) + '%';
const S2O = {
  traceable: 'Directly traceable — every instruction maps to a source statement; no additional code',
  analysed: 'Traceable with analysis — additional/compiler-generated code identified and explained (gaps resolved)',
  'not-traceable': 'Not traceable — compiler behaviour unacceptable; action required',
};
// The key a source-to-object review of `f` is recorded under, and whether a
// review under it is credited. Mirrors `butterfly_model::S2oIndex`, which the
// report, impact analysis and the server's key validation use (#22): a
// review is of the object code inspected, so its key names everything the
// evidence knows of that function, `s2o:<name>|sym:<mangled>|<file>|h:<text>`
// -- compiled symbol (none where the name is the symbol), file, and the hash
// of its source text -- since two overloads can display alike and swap, a
// function can be replaced under the same display name, and a Rust or lambda
// symbol is numbered by declaration order. `<file>` is the file as displayed
// unless another file is displayed alike, when its path. A review is credited
// only from a key that is one function's alone. Computed once per evidence:
// the review lists ask it of every function.
// A key past the length a stored resolution key may have (512 bytes,
// `resolutions::MAX_KEY_LEN`) is stored as `s2o:#<N>-<S>-<F>-<K>`, the FNV-1a
// 64 of name, symbol, file and whole key, exactly as
// `butterfly_model::s2o_bounded` makes it.
const S2O_MAX_KEY = 512;
function utf8(str) {
  const out = [];
  for (let i = 0; i < str.length; i++) {
    let c = str.charCodeAt(i);
    if (c >= 0xd800 && c < 0xdc00 && i + 1 < str.length) { const d = str.charCodeAt(i + 1); if (d >= 0xdc00 && d < 0xe000) { c = 0x10000 + ((c - 0xd800) << 10) + (d - 0xdc00); i++; } }
    if (c < 0x80) out.push(c);
    else if (c < 0x800) out.push(0xc0 | (c >> 6), 0x80 | (c & 63));
    else if (c < 0x10000) out.push(0xe0 | (c >> 12), 0x80 | ((c >> 6) & 63), 0x80 | (c & 63));
    else out.push(0xf0 | (c >> 18), 0x80 | ((c >> 12) & 63), 0x80 | ((c >> 6) & 63), 0x80 | (c & 63));
  }
  return out;
}
function fnv1a64(bytes) {
  let h = 0xcbf29ce484222325n;
  for (const b of bytes) h = ((h ^ BigInt(b)) * 0x100000001b3n) & 0xffffffffffffffffn;
  return h.toString(16).padStart(16, '0');
}
function s2oBounded(key, name, sym, file) {
  if (utf8(key).length <= S2O_MAX_KEY) return key;
  const h = x => fnv1a64(utf8(x));
  return `s2o:#${h(name)}-${h(sym)}-${h(file)}-${h(key)}`;
}
// `butterfly_model::source_text_hash`: FNV-1a 64 of the function's source
// lines, each followed by a newline.
function sourceTextHash(g) {
  const text = (S.ev.files[g.fileId] || {}).text || [];
  const from = Math.min(Math.max(g.lineStart - 1, 0), text.length), to = Math.min(Math.max(g.lineEnd, from), text.length);
  return fnv1a64(utf8(text.slice(from, to).map(l => l + '\n').join('')));
}
// `butterfly_model::stable_symbol`: a symbol not numbered by declaration
// order (Rust; C++ lambdas and unnamed types), so it names the same function
// wherever a rebuild moves it.
function stableSymbol(m) {
  const sym = m.slice(m.lastIndexOf(':') + 1);
  const rustLegacy = sym.length > 20 && /17h[0-9a-fA-F]{16}E$/.test(sym);
  return !(sym.startsWith('_R') || sym.startsWith('__R') || rustLegacy || sym.includes('Ul') || sym.includes('Ut') || sym.includes('$_'));
}
// `butterfly_model::file_local_symbol`: names a function only with its file.
const fileLocalSymbol = m => m.includes(':') || m.replace(/^_+/, '').startsWith('ZL') || m.includes('_GLOBAL__N');
let _s2o = null, _s2oOf = null;
const ownSymbol = g => g.mangled && g.mangled !== g.name ? g.mangled : '';
function s2oIndex() {
  if (_s2oOf !== S.ev) {
    _s2oOf = S.ev;
    const shown = new Map(), count = new Map();
    const bump = (m, k) => m.set(k, (m.get(k) || 0) + 1);
    for (const fl of S.ev.files) bump(shown, fl.display);
    const where = id => { const fl = S.ev.files[id]; return !fl ? '' : shown.get(fl.display) > 1 ? fl.path : fl.display; };
    const keys = S.ev.functions.map(g => {
      const m = ownSymbol(g), file = where(g.fileId);
      return s2oBounded(`s2o:${g.name}${m ? '|sym:' + m : ''}|${file}|h:${sourceTextHash(g)}`, g.name, m, file);
    });
    for (const k of keys) bump(count, k);
    _s2o = { keys, count, maps: null };
  }
  return _s2o;
}
const s2oKey = f => s2oIndex().keys[f.id];
const s2oCredited = f => s2oIndex().count.get(s2oKey(f)) === 1;
// `butterfly_model::S2oIndex::credits`: the review's key is the function's
// alone, and the object code it was stamped with (`object`, recorded by the
// server on write) is the function's now (`objectFingerprint`) -- a source
// move can change the instructions reviewed with no line of the function
// changed (#22 review).
const s2oCredits = (f, r) => !!(r && s2oCredited(f) && r.object && r.object === f.objectFingerprint);
const s2oOf = f => { const r = resFor(s2oKey(f)); return s2oCredits(f, r) ? r : undefined; };
// The one function `key` is the key of, if any.
const s2oOwner = key => {
  const ix = s2oIndex();
  if (!ix.ownerOf) { ix.ownerOf = new Map(); ix.keys.forEach((k, i) => { if (ix.count.get(k) === 1) ix.ownerOf.set(k, i); }); }
  const i = ix.ownerOf.get(key);
  return i == null ? undefined : S.ev.functions[i];
};
const s2oReviewKey = key => key.startsWith('s2o:') && !key.startsWith('s2o::');
// Whose review a saved `s2o:` key is: `butterfly_model::S2oIndex::resolve`.
// `{ ids, identified, nameOnly }`: identified, the one function whose key it
// is now or whose stable compiled symbol it names, wherever a rebuild moved
// it and however it changed; otherwise every function of the name it was
// saved for -- an earlier Butterfly's name-only key, a source position, a
// symbol numbered by declaration order or gone, or a hash of these -- none of
// which it credits.
function s2oResolve(key) {
  const ix = s2oIndex();
  if (!ix.maps) {
    const add = (m, k, i) => { const v = m.get(k); if (!v) m.set(k, [i]); else if (!v.includes(i)) v.push(i); };
    const owners = new Map(), byNameKey = new Map(), bySymbol = new Map(), byName = new Map(), byNameHash = new Map(), byDraft = new Map();
    const h = x => fnv1a64(utf8(x));
    const draft = k => utf8(k).length > S2O_MAX_KEY ? `s2o:#${h(k)}` : null;
    S.ev.functions.forEach((g, i) => {
      add(owners, ix.keys[i], i);
      const nameOnly = `s2o:${g.name}`, d = draft(nameOnly); if (d) byDraft.set(d, g.name);
      add(byNameKey, utf8(nameOnly).length > S2O_MAX_KEY ? `s2o:#${h(g.name)}` : nameOnly, i); add(byName, g.name, i); add(byNameHash, h(g.name), i);
      const fl = S.ev.files[g.fileId]; if (!fl) return;
      const files = [...new Set([fl.display, fl.path].filter(x => x != null))];
      const m = ownSymbol(g);
      if (m && stableSymbol(m)) {
        if (!fileLocalSymbol(m)) { add(bySymbol, `s2o:${g.name}|sym:${m}`, i); add(bySymbol, `${h(g.name)}-${h(m)}`, i); }
        for (const file of files) { add(bySymbol, `s2o:${g.name}|sym:${m}|${file}`, i); add(bySymbol, `${h(g.name)}-${h(m)}-${h(file)}`, i); }
      }
      for (const file of files) { const at = `s2o:${g.name}|${file}|L${g.lineStart}`; for (const k of [at, g.colStart != null ? `${at}C${g.colStart}` : '']) { const dk = draft(k); if (dk) byDraft.set(dk, g.name); } }
    });
    ix.maps = { owners, byNameKey, bySymbol, byName, byNameHash, byDraft };
  }
  const M = ix.maps, one = v => v && v.length === 1 ? v[0] : null;
  const identified = i => ({ ids: [i], identified: true, nameOnly: false });
  const unresolved = (ids, nameOnly = false) => ({ ids: [...(ids || [])].sort((a, b) => a - b), identified: false, nameOnly });
  const own = M.owners.get(key);
  if (own) return own.length === 1 ? identified(own[0]) : unresolved(own);
  if (!key.startsWith('s2o:')) return unresolved([]);
  const rest = key.slice(4);
  if (rest.startsWith('#')) {
    const parts = rest.slice(1).split('-');
    if (parts.length === 4) { const i = one(M.bySymbol.get(parts.slice(0, 3).join('-'))) ?? one(M.bySymbol.get(parts.slice(0, 2).join('-'))); if (i != null) return identified(i); }
    if (M.byNameKey.has(key)) return unresolved(M.byNameKey.get(key), true);
    if (M.byDraft.has(key)) return unresolved(M.byName.get(M.byDraft.get(key)));
    return unresolved(parts.length > 1 ? M.byNameHash.get(parts[0]) : []);
  }
  // longest first: symbol and file before the symbol alone
  for (let c = key.lastIndexOf('|'); c >= 0; c = c > 0 ? key.lastIndexOf('|', c - 1) : -1) { const i = one(M.bySymbol.get(key.slice(0, c))); if (i != null) return identified(i); }
  { const i = one(M.bySymbol.get(key)); if (i != null) return identified(i); }
  if (M.byNameKey.has(key)) return unresolved(M.byNameKey.get(key), true);
  const last = rest.lastIndexOf('|'); if (last < 0) return unresolved([]);
  if (!/^(L\d|h:)/.test(rest.slice(last + 1)) && !rest.includes('|sym:')) return unresolved([]);
  const found = [];
  for (let c = rest.indexOf('|'); c >= 0 && c <= last; c = rest.indexOf('|', c + 1)) for (const i of M.byName.get(rest.slice(0, c)) || []) if (!found.includes(i)) found.push(i);
  return unresolved(found);
}
// The saved `s2o:` reviews that credit no function, each with the functions
// it may be of.
function s2oUnmatched() {
  if (!S.res) return [];
  const out = [];
  for (const [key, r] of S.res) { if (!s2oReviewKey(key)) continue; const g = s2oOwner(key); if (!(g && s2oCredits(g, r))) out.push({ key, r, ids: s2oResolve(key).ids }); }
  return out;
}
// Delete a saved review that credits no function, once the right function
// has its own: otherwise it stays listed for good (#22). Two clicks, and no
// browser dialog; nothing in a read-only viewer.
function removeReviewButton(key) {
  if (readOnly()) return null;
  const b = h('button', { class: 'ghost danger', style: 'margin-left:8px;font-size:11px;padding:1px 6px', title: 'Delete this saved review from the resolutions sidecar. It credits no function; remove it once the right function has been reviewed.' }, 'Remove');
  let armed = false;
  b.onclick = async () => {
    if (!armed) { armed = true; b.textContent = 'Click again to remove'; return; }
    b.disabled = true;
    if (!await api('/api/resolutions/delete', { key }, true, { variant: S.variant, gen: variantGen })) { b.disabled = false; armed = false; b.textContent = 'Remove'; }
  };
  return b;
}
// The saved reviews that may be `f`'s but credit nothing: each with why.
function s2oPending(f) {
  if (!S.res || s2oOf(f)) return [];
  const out = [];
  for (const [key, r] of S.res) {
    if (!s2oReviewKey(key)) continue;
    const g = s2oOwner(key);
    if (g && s2oCredits(g, r)) continue;
    if (g && g.id === f.id) {
      out.push({ key, r, why: !r.object ? 'it was saved without a record of the object code reviewed (before Butterfly recorded one), so it cannot be verified against this build'
        : !f.objectFingerprint ? 'this evidence records no object code to compare it with'
        : 'the object code has changed since it was reviewed: the instructions or control flow are not the ones the reviewer saw' });
      continue;
    }
    const o = s2oResolve(key);
    if (o.ids.includes(f.id)) out.push({ key, r, why: o.nameOnly ? 'it was saved by an earlier Butterfly under the function’s name only, which cannot tell this function from another that replaced it under the same name' : o.identified ? 'it names this function’s compiled symbol, but the function has changed, moved, or had its name shared or unshared since it was reviewed' : o.ids.length > 1 ? `its key cannot say which of the ${o.ids.length} functions named ${f.name} it was of` : 'its key names a source position or a symbol, not this function as compiled now' });
  }
  return out;
}
const CATS = {
  a: '6.4.4.3.a — Shortcoming in requirements-based test cases/procedures',
  b: '6.4.4.3.b — Inadequacy in software requirements',
  c: '6.4.4.3.c — Extraneous code, including dead code',
  d1: '6.4.4.3.d — Deactivated code, Category One',
  d2: '6.4.4.3.d — Deactivated code, Category Two',
  analysis: '6.4.4.2.b — Compiler-generated code justified by analysis',
};

// The header strip is the first thing a reviewer reads, and a box labelled
// "OUTCOMES —" explains nothing on its own. Each box carries a `?` with the
// definition behind its number, and opens the tab that owns it.
const HELP = {
  calls: 'How many times the instrumented run entered this function. Zero is not by itself dead code: the function may only be reachable on a path the tests never took, or through a pointer.',
  instantiations: 'Separate coverage records with this function\'s name and source range — the same code built more than once — merged into this entry. The counts beside it are their sum. Instantiations at different types have different names and are listed as functions of their own.',
  lines: 'Executable source lines the run reached, over the lines the compiler emitted code for. Blank lines, comments and declarations are not counted. This is line coverage, and it is a proxy for statement coverage (A-7 obj 7), not proof of it: several statements on one line collapse into a single result, so a covered line can still hold a statement that never ran.',
  outcomes: 'Branch outcomes taken, over outcomes present: every decision contributes both its true and its false exit. This is what decision coverage (A-7 obj 6) is measured on, and it must reach 100%.',
  mcdc: 'Conditions shown to independently affect their decision outcome, over the conditions in the function. Level A (A-7 obj 5) needs every one of them, and a condition inside a covered decision can still be missing its pair.',
  vg: 'Cyclomatic complexity of the object-code control-flow graph: the number of linearly independent paths through the compiled function. Measured on the object CFG, not the source, so it counts branches the compiler added.',
  maxcond: 'The largest number of conditions in any single decision here. It sets the size of the MC/DC obligation for that decision — n+1 test cases at best.',
  objproj: 'Object-code instructions projected as covered, over the total. Projected from source coverage through the DWARF line table: inferred, not observed. A-7 obj 9.',
  objmeas: 'Object-code instructions observed executing in the imported trace. Unlike the projection, this is measured evidence.',
  objoutcomes: 'Branch edges in the object control-flow graph observed taken in the trace, over the edges present — the object-level counterpart of the source outcome count.',
  generated: 'Instructions the compiler added that no source statement asked for: stack checks, helper calls, register spills. Not directly traceable to source (6.4.4.2.b), so each needs an explanation before A-7 obj 9 can close.',
  stack: 'Worst-case stack this function needs, taken from the compiler stack-usage files. ∞ means the bound is unknown — usually recursion or a call through a pointer.',
  gaps: 'Object code that source coverage does not account for, unresolved over total. Each gap needs a reviewer justification (6.4.4.2.b) before the source-to-object review can be signed off.',
  reviewed: 'Functions in this file carrying a recorded source-to-object review decision, over those that have object code to review.',
  dead: 'Symbols nothing in the image calls, whose address nothing takes, and that are not the entry point. Candidates only: defensive structures and deactivated code are not dead code.',
};

// Anything that navigates on click has to be reachable without a mouse, so
// it takes a button's role, the tab order, and Enter/Space.
const activatable = handler => ({
  role: 'button',
  tabindex: '0',
  onclick: handler,
  onkeydown: e => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); handler(e); } },
});

/* ---------------- requirement text ---------------- */
// A `@satisfies` tag names an ID. The statement behind it lives in the
// requirements sidecar, which is thousands of entries in a real programme --
// so it is fetched for the handful on screen and never loaded whole. What
// arrives is cached by ID for the session; a requirement's text does not
// change while the page is open.
//
// `null` in the cache means "asked, and the sidecar does not have it" --
// distinct from "not asked yet", so a missing requirement is stated rather
// than retried on every hover.
//
// Scoped to the variant, and cleared when one is loaded. The server serves a
// sidecar per evidence file, so two variants may both carry `LLR-1` saying
// different things; a cache keyed on the ID alone would show the first
// variant's statement as the second's. A response that arrives after a
// switch is dropped for the same reason -- the same guard `S.defs` already
// uses for the definition index.
const REQ = new Map();
let reqPending = null;
let reqStale = [];
function resetReq() {
  REQ.clear();
  reqPending = null;
  reqStale = [];
  hideReq();
}

// Batch the IDs raised in one tick into a single request: a function with
// eight tags should cost one round trip, not eight.
function needReq(ids) {
  const want = ids.filter(id => !REQ.has(id));
  if (!want.length) return Promise.resolve();
  if (!reqPending) {
    const forVariant = S.variant;
    const pending = reqPending = { ids: new Set(), p: null };
    pending.p = Promise.resolve().then(async () => {
      const ids = [...pending.ids];
      if (reqPending === pending) reqPending = null;
      // Match the server's MAX_REQ_IDS, including functions with many tags.
      for (let offset = 0; offset < ids.length; offset += 256) {
        if (S.variant !== forVariant) return;
        const batch = ids.slice(offset, offset + 256);
        try {
          const d = await authJson(`/api/requirements${vq()}${vq() ? '&' : '?'}ids=${batch.map(encodeURIComponent).join(',')}`);
          // the variant changed while this was in flight: these statements
          // belong to a document that is no longer on screen
          if (S.variant !== forVariant) return;
          if (Array.isArray(d.stale)) reqStale = d.stale;
          for (const e of d.entries || []) REQ.set(e.id, e);
          for (const id of d.unknown || []) REQ.set(id, null);
          // a sidecar that is not there at all: remember that too, so every
          // tag on the page does not ask again
          if (d.present === false) for (const id of batch) REQ.set(id, null);
        } catch (e) {
          // A transport failure is not a "no such requirement". Caching null
          // here -- the same marker a genuinely-unknown id gets -- would make
          // the miss permanent until a full reload (BF-QA-04). Leave these ids
          // uncached so reopening the view, or switching back to it, retries
          // them once the server is reachable again.
          //
          // A 401 is not a failure to report, though: authFetch has already
          // raised the token page to re-authenticate, so this is an expected,
          // handled re-auth, not an error. Logging it is both noise and a
          // race -- authFetch shows the page before authJson finishes reading
          // the refused body, so the console.error can land after the page is
          // up, which a reviewer (and the token browser check) treats as the
          // "handled" boundary. Leave the ids uncached to retry once
          // re-authenticated, but do not report the re-auth as an error.
          if (!e.needsToken) console.error('butterfly requirements', e);
          if (S.variant !== forVariant) return;
        }
      }
    });
  }
  for (const id of want) reqPending.ids.add(id);
  return reqPending.p;
}

// The panel a requirement chip opens. Kept to one on the page: two open
// statements beside each other is two things to read and no clearer.
//
// Chip and panel are treated as one region. The panel holds the control that
// loads the rest, and hiding on the chip's own `mouseleave` made that control
// unreachable -- the pointer has to cross a gap to get to it, and Tab moves
// focus out of the chip before it can arrive (review of #56).
let reqHideTimer = null;
let reqPinned = false;
let activeReqChip = null;
// Set while closeReq() restores focus to the chip, so the chip's own focus
// handler does not immediately re-open the panel Escape just closed (BF-QA-03).
let reqSuppressOpen = false;
function reqPanel() {
  let el = document.getElementById('req-panel');
  if (!el) {
    el = h('div', { class: 'req-panel', id: 'req-panel', tabindex: '-1' });
    // moving into the panel is staying, not leaving
    el.addEventListener('mouseenter', cancelHideReq);
    el.addEventListener('mouseleave', () => { if (!reqPinned) scheduleHideReq(); });
    el.addEventListener('focusin', cancelHideReq);
    el.addEventListener('focusout', () => { if (!reqPinned) scheduleHideReq(); });
    el.addEventListener('keydown', e => { if (e.key === 'Escape') { e.stopPropagation(); closeReq(); } });
    document.body.append(el);
  }
  return el;
}
function cancelHideReq() {
  if (reqHideTimer) { clearTimeout(reqHideTimer); reqHideTimer = null; }
}
// A grace period, so the pointer can cross the gap between chip and panel.
function scheduleHideReq() {
  cancelHideReq();
  reqHideTimer = setTimeout(hideReq, 180);
}
function hideReq() {
  cancelHideReq();
  if (reqPinned) return;
  if (activeReqChip) { activeReqChip.dataset.open = '0'; activeReqChip = null; }
  const el = document.getElementById('req-panel');
  if (el) el.classList.remove('on');
}
// Pinned by keyboard or click; Escape and clicking away are the ways out.
function closeReq() {
  reqPinned = false;
  cancelHideReq();
  const el = document.getElementById('req-panel');
  if (el) el.classList.remove('on');
  const chip = activeReqChip || document.querySelector('.req.has-text[data-open="1"]');
  activeReqChip = null;
  // Restore focus to the chip, but suppress its focus-to-open so Escape does
  // not bounce the panel straight back open (BF-QA-03). focus() dispatches the
  // focus event synchronously, so the flag is only up for that one event.
  if (chip) { chip.dataset.open = '0'; reqSuppressOpen = true; chip.focus(); reqSuppressOpen = false; }
}
document.addEventListener('click', e => {
  if (!reqPinned) return;
  const el = document.getElementById('req-panel');
  if (el && !el.contains(e.target) && !(e.target.classList && e.target.classList.contains('req'))) closeReq();
});
document.addEventListener('keydown', e => { if (e.key === 'Escape' && reqPinned) closeReq(); });

async function showReq(chip, id) {
  await needReq([id]);
  // the pointer moved on while the fetch was in flight
  if (!chip.isConnected || chip !== activeReqChip || chip.dataset.open !== '1') return;
  const r = REQ.get(id);
  const el = reqPanel();
  el.innerHTML = '';
  if (!r) {
    el.append(h('div', { class: 'rp-id' }, id), h('div', { class: 'rp-none' },
      'No text for this requirement. Either the sidecar does not carry it, or none was produced — `butterfly requirements` writes it.'));
  } else {
    el.append(h('div', { class: 'rp-id' }, r.id,
      r.kind ? h('span', { class: 'rp-tag', title: r.kind === 'derived' ? 'derived: no parent requirement gave rise to it, so the safety assessment must see it (DO-178C 5.1.2.h)' : 'a low-level requirement' }, r.kind) : null,
      r.status ? h('span', { class: 'rp-tag ' + (r.status === 'implemented' ? 'ok' : '') }, r.status) : null));
    el.append(h('div', { class: 'rp-text' }, r.text || '(this requirement carries no statement)'));
    if (reqStale.length) {
      el.append(h('div', { class: 'rp-none', style: 'color:var(--unc)' }, 'Stale requirement text: ' + reqStale.join(' ')));
    }
    // The analysis around the statement is the larger half and is not wanted
    // to put one sentence beside a line, so it is a second request.
    el.append(h('button', { class: 'rp-more', onclick: async e => {
      e.stopPropagation();
      const d = await authJson(`/api/requirements${vq()}${vq() ? '&' : '?'}ids=${encodeURIComponent(id)}&full=1`).catch(() => null);
      const full = d && d.entries && d.entries[0];
      e.target.replaceWith(full ? reqDetail(full) : h('div', { class: 'rp-none' }, 'could not load the rest'));
    } }, 'rationale, safety, claim…'));
  }
  const verdicts = monarchVerdicts(id);
  if (verdicts) el.append(verdicts);
  const b = chip.getBoundingClientRect();
  el.classList.add('on');
  const w = el.offsetWidth || 340;
  el.style.top = `${Math.round(Math.min(b.bottom + 6, window.innerHeight - el.offsetHeight - 8))}px`;
  el.style.left = `${Math.round(Math.min(Math.max(8, b.left), window.innerWidth - w - 8))}px`;
}

// What a Monarch test's own profile gave (#20), in the report's words.
// `fork-free-not-established` says what Monarch did not establish, never that
// a fork happened.
const PROFILE_REASON = {
  'absent': 'no profile was written',
  'unreadable': 'Monarch could not read the profile',
  'not-exited': 'the process was ended by a signal, so its profile may be incomplete',
  'fork-free-not-established': 'Monarch did not establish that no fork occurred',
  'digest-mismatch': 'the file is not the one Monarch recorded',
  'missing-file': 'the profile file is not in the coverage directory',
  'wrong-path': 'the recorded path does not name this test\'s own directory',
};

// The lines requirement `id` claims, as the requirements matrix scopes them
// (crates/model/src/reqmatrix.rs, scoped_lines): a function-level tag claims
// the function's instrumented lines, a line-level tag only its own lines in
// the function. Per file, and the functions claiming each line, so that one
// source line shared by two functions counts once, and whose a hit on it is
// can be asked of each.
function reqScope(id) {
  const lines = new Map();
  for (const f of S.ev.functions) {
    const whole = (f.requirements || []).includes(id);
    const tagged = Object.entries(f.lineRequirements || {}).filter(([, rs]) => rs.includes(id)).map(([l]) => +l);
    if (!whole && !tagged.length) continue;
    const file = S.ev.files[f.fileId];
    const instrumented = ln => {
      if (ln < 1) return false;
      if (f.ownLines) { const c = f.ownLines[ln - f.lineStart]; return ln >= f.lineStart && c !== undefined && c !== null; }
      const l = file.lines[ln - 1];
      return !!l && l.count !== null && l.count !== undefined;
    };
    const at = lines.get(f.fileId) || new Map();
    const add = ln => { const fs = at.get(ln) || []; if (!fs.includes(f.id)) fs.push(f.id); at.set(ln, fs); };
    const end = Math.min(f.lineEnd, file.text.length);
    if (whole) { for (let ln = Math.max(1, f.lineStart); ln <= end; ln++) if (instrumented(ln)) add(ln); }
    for (const ln of tagged) if (ln >= f.lineStart && ln <= f.lineEnd && instrumented(ln)) add(ln);
    lines.set(f.fileId, at);
  }
  return lines;
}

// Whose code a line is, where more than one function holds it: the rule of
// crates/model/src/nesting.rs, mirrored (keep the two alike). Line coverage
// counts lines of a file; a hit is a function's own only where the other
// code that ran on the line is its own text: the same function compiled
// again, a copy written at the same place to the column, or code within it.
const fnCols = f => f.colStart != null && f.colEnd != null;
const fnColocated = (a, b) => a.fileId === b.fileId && a.lineStart === b.lineStart && a.lineEnd === b.lineEnd
  && fnCols(a) && a.colStart === b.colStart && a.colEnd === b.colEnd;
function fnWithin(inner, outer) {
  const at = f => [f.fileId, f.lineStart, f.lineEnd, f.colStart ?? null, f.colEnd ?? null].join(',');
  if (inner.fileId !== outer.fileId || at(inner) === at(outer)) return false;
  if (!(outer.lineStart <= inner.lineStart && inner.lineEnd <= outer.lineEnd)) return false;
  const strictly = outer.lineStart < inner.lineStart && inner.lineEnd < outer.lineEnd;
  const before = (l1, c1, l2, c2) => l1 < l2 || (l1 === l2 && c1 <= c2);
  const columns = fnCols(outer) && fnCols(inner) && before(outer.lineStart, outer.colStart, inner.lineStart, inner.colStart) && before(inner.lineEnd, inner.colEnd, outer.lineEnd, outer.colEnd);
  const rest = (inner.name || '').startsWith(outer.name || '\u0000') ? inner.name.slice(outer.name.length) : '';
  return strictly || columns || (rest.length > 2 && rest.startsWith('::'));
}
const fnSameDecl = (a, b) => a.fileId === b.fileId && a.lineStart === b.lineStart && a.lineEnd === b.lineEnd
  && (a.colStart ?? null) === (b.colStart ?? null) && (a.colEnd ?? null) === (b.colEnd ?? null) && a.name === b.name;
const fnPartOf = (o, f) => fnSameDecl(o, f) || fnColocated(o, f) || fnWithin(o, f);
// Whose is a hit on line `ln` of evidence function `fid`, given the
// functions that ran (`ran`)? 'its', 'notRun', or the other functions that
// ran there whose code is not its own text.
function hitOwner(ran, fid, ln) {
  const f = S.ev.functions[fid];
  if (!f || !(ran || []).includes(fid)) return 'notRun';
  const others = ran.filter(g => g !== fid).map(g => S.ev.functions[g])
    .filter(o => o && o.fileId === f.fileId && o.lineStart <= ln && ln <= o.lineEnd && !fnPartOf(o, f)).map(o => o.id);
  return others.length ? others : 'its';
}
// Is a hit on line `ln`, by a test that entered `ran`, a hit on code that
// claims it (`claiming`) for the requirement? Through a claimer that ran,
// with every other code that ran there its own text or a claimer too. Of a
// line hit that is not: the others whose hit it may be, for saying so.
function claimedHit(ran, ln, claiming) {
  let unclear = null;
  for (const fid of claiming) {
    const o = hitOwner(ran, fid, ln);
    if (o === 'its' || (Array.isArray(o) && o.every(g => claiming.includes(g)))) return { hit: true };
    if (Array.isArray(o)) unclear = (unclear || []).concat(o.filter(g => !claiming.includes(g)));
  }
  return { hit: false, unclear };
}

// A Monarch test's coverage beside its status: how many of the lines
// requirement `id` claims its own profile reached (none said as none), or
// why it has no attributed coverage (#20, #20 review).
function coverageTag(t, id) {
  const c = t.coverage;
  if (!c) return null;
  if (c.testRun == null) {
    if (c.eligible) return h('span', { class: 'rp-tag' }, 'coverage eligible, not attributed (see caveats)');
    return h('span', { class: 'rp-tag', style: 'color:var(--unc)' }, 'coverage not attributed: ' + (PROFILE_REASON[c.reason] || c.reason));
  }
  const run = S.ev.tests[c.testRun];
  const scope = reqScope(id);
  // a line it hit counts where its code that claims the line ran there: a
  // neighbour on the line that it entered instead, or as well, is not this
  // requirement's code (crates/model/src/reqmatrix.rs, claimed_hit)
  let total = 0, reached = 0;
  const unclear = new Set();
  for (const [fileId, at] of scope) {
    const ranges = (run && run.lines && run.lines[fileId]) || [];
    for (const [ln, claiming] of at) {
      total++;
      if (!ranges.some(([a, b]) => a <= ln && ln <= b)) continue;
      const got = claimedHit(run.functions, ln, claiming);
      if (got.hit) reached++;
      else if (got.unclear) got.unclear.forEach(g => unclear.add(g));
    }
  }
  // code tagged with it that the measurement left out: never shown
  // complete, and all of it left out is not measured, never "no code"
  // (ownership contract O-15, as the report and the summary say it)
  const left = ((S.ev.provenance || {}).unmeasuredFunctions || []).filter(u => (u.requirements || []).includes(id)).map(u => u.name);
  if (!total) {
    if (left.length) return h('span', { class: 'rp-tag', style: 'color:var(--unc)' }, `not measured: it is tagged in ${left.join(', ')}, which the measurement left out`);
    return h('span', { class: 'rp-tag' }, 'coverage attributed; no code here claims this requirement');
  }
  const part = left.length ? `; part not measured: ${left.join(', ')}, which the measurement left out, is tagged with it too` : '';
  const apart = unclear.size ? `; lines it hit that ${[...unclear].map(g => (S.ev.functions[g] || {}).name || g).join(', ')} also hold${unclear.size === 1 ? 's' : ''}, which it entered too, are not told apart and not counted` : '';
  return h('span', { class: 'rp-tag ' + (reached === total && !left.length ? 'ok' : ''), style: reached && !left.length ? '' : 'color:var(--unc)' },
    `its coverage reached ${reached} of ${total} line(s) this requirement claims${apart}${part}`);
}

// Monarch's verdicts for one requirement (#16), from the results file the
// evidence was ingested with. The statuses are Monarch's; the panel says so,
// so a reader does not take them for something Butterfly measured.
function monarchVerdicts(id) {
  const tr = S.ev && S.ev.testResults;
  if (!tr) return null;
  const cited = tr.tests.filter(t => t.requirements.includes(id));
  const wrap = h('div', { class: 'rp-detail monarch' });
  const head = h('div', { class: 'rp-row' }, h('b', {}, 'Monarch '),
    `${tr.mode} run, verdict ${tr.verdict}`);
  wrap.append(head);
  // Whether these verdicts are about the build on screen (#17).
  const b = tr.binding;
  const bound = b && b.executable.state === 'matches' && b.revision.state === 'matches';
  if (!bound) {
    wrap.append(h('div', { class: 'rp-none', style: 'color:var(--unc)' },
      'not shown to belong to this build: ' + (!b ? 'no binding recorded' :
        [['executable', b.executable], ['source revision', b.revision]]
          .filter(([, x]) => x.state !== 'matches')
          .map(([w, x]) => `${w} ${x.state === 'differs' ? 'differs' : 'cannot be compared (' + x.reason + ')'}`).join('; '))));
  }
  if (!cited.length) {
    wrap.append(h('div', { class: 'rp-none', style: 'color:var(--unc)' }, 'no Monarch test cites this requirement'));
    return wrap;
  }
  for (const t of cited) {
    const ok = t.status === 'pass';
    wrap.append(h('div', { class: 'rp-row' },
      h('code', {}, t.id), ' ',
      h('span', { class: ok ? 'ok' : '', style: ok ? '' : 'color:var(--unc)' }, t.status),
      t.disposition ? h('span', { class: 'rp-tag', title: t.disposition.explanation },
        t.disposition.legacy ? 'explained, reviewer and date not kept: re-ingest to credit it'
          : `explained by ${t.disposition.reviewer}, ${t.disposition.date}`) : null,
      coverageTag(t, id)));
  }
  wrap.append(h('div', { class: 'rp-none' }, 'statuses as Monarch recorded them, from ' + tr.path));
  return wrap;
}

function reqDetail(r) {
  const wrap = h('div', { class: 'rp-detail' });
  if (r.parent) wrap.append(h('div', { class: 'rp-row' }, h('b', {}, 'decomposes '), r.parent));
  for (const [k, v] of Object.entries(r.detail || {})) {
    wrap.append(h('div', { class: 'rp-row' }, h('b', {}, k.replace(/_/g, ' ') + ' '), v));
  }
  const c = r.claim || {};
  if ((c.code || []).length || (c.tests || []).length) {
    // The document's assertion, not a measurement. `butterfly claims`
    // compares the two; saying so here stops the panel reading as evidence.
    wrap.append(h('div', { class: 'rp-row claim' }, h('b', {}, 'the document claims '),
      [...(c.code || []), ...(c.tests || [])].join(', '),
      h('div', { class: 'rp-none' }, 'what the document asserts — `butterfly claims` checks it against what was measured')));
  }
  if (r.source) wrap.append(h('div', { class: 'rp-row src' }, h('b', {}, 'from '), r.source));
  return wrap;
}

// One requirement tag. Hovering or focusing it shows the statement; the text
// arrives on demand, so a page of tags costs nothing until one is asked
// about.
function reqChip(id, extra) {
  const chip = h('span', {
    class: 'req has-text', tabindex: '0', role: 'button',
    'aria-label': `requirement ${id} — press Enter to read it`,
    ...(extra || {}),
  }, id);
  const open = () => {
    cancelHideReq();
    if (activeReqChip && activeReqChip !== chip) activeReqChip.dataset.open = '0';
    activeReqChip = chip;
    chip.dataset.open = '1';
    showReq(chip, id);
  };
  chip.addEventListener('mouseenter', open);
  chip.addEventListener('mouseleave', () => { if (!reqPinned) scheduleHideReq(); });
  chip.addEventListener('focus', () => { if (reqSuppressOpen) return; open(); });
  chip.addEventListener('blur', () => { if (!reqPinned) scheduleHideReq(); });
  // Click pins the panel (it stays until Escape or a click away), matching the
  // keyboard activation and the "pinned by keyboard or click" contract (BF-QA-05).
  chip.addEventListener('click', e => { e.stopPropagation(); reqPinned = true; open(); });
  // Enter or Space pins it and moves focus inside, so the detail control is
  // reachable without a pointer. Escape closes and comes back here.
  chip.addEventListener('keydown', async e => {
    if (e.key !== 'Enter' && e.key !== ' ') return;
    e.preventDefault();
    reqPinned = true;
    open();
    await needReq([id]);
    const el = document.getElementById('req-panel');
    const first = el && (el.querySelector('.rp-more') || el);
    if (first) first.focus();
  });
  return chip;
}

// Show a `?`'s explanation, positioned in viewport coordinates. The strip is
// right-aligned and wraps, so a box can sit anywhere across the header, and
// #main clips whatever leaves it -- at 1100px three of the tips used to be
// chopped in half. Fixed positioning escapes the clip; the clamp keeps the
// panel on screen whichever box opened it.
function showTip(q) {
  const tip = q.nextElementSibling;
  if (!tip) return;
  const r = q.getBoundingClientRect();
  const w = tip.offsetWidth || 270;
  tip.style.top = `${Math.round(r.bottom + 7)}px`;
  tip.style.left = `${Math.round(Math.min(Math.max(8, r.right - w), window.innerWidth - w - 8))}px`;
  tip.classList.add('on');
}
const hideTip = q => q.nextElementSibling && q.nextElementSibling.classList.remove('on');

// One metric box: the number, its label, a `?` that explains what the number
// means, and -- when a tab of the middle pane owns it -- a click that opens
// that tab. `go` is the click, `help` a key into HELP.
let tipSeq = 0;
const metricBox = (v, label, cls, help, go, goLabel) => {
  const text = help ? HELP[help] : null;
  // the panel is named so the `?` can point a screen reader at it
  const tipId = text ? `tip-${++tipSeq}` : null;
  return h('div', {
      class: 'metric ' + (cls || '') + (go ? ' go' : ''),
      title: go ? `open the ${goLabel} tab` : null,
      ...(go ? activatable(go) : {}),
    },
    h('b', {}, v),
    h('span', {}, label),
    // The `?` sits in a reserved gutter, so it cannot collide with a wide
    // value. Its own empty title stops the browser inheriting the box's
    // "open the X tab" and stacking a second tooltip over this one; focus
    // opens it too, which is what makes it reachable by keyboard and tap.
    text ? h('i', {
      class: 'q', title: '', tabindex: '0', role: 'button',
      'aria-label': `what ${label} means`, 'aria-describedby': tipId,
      onclick: e => e.stopPropagation(),
      // The `?` sits inside a box that is itself a button, so an activation
      // key pressed here would bubble and navigate -- the opposite of what
      // the control does under the mouse. Swallow the keys the parent acts
      // on, and let Escape dismiss.
      onkeydown: e => {
        if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); e.stopPropagation(); showTip(e.currentTarget); return; }
        if (e.key === 'Escape') { hideTip(e.currentTarget); e.currentTarget.blur(); }
      },
      onkeyup: e => { if (e.key === 'Enter' || e.key === ' ') e.stopPropagation(); },
      onmouseenter: e => showTip(e.currentTarget),
      onmouseleave: e => hideTip(e.currentTarget),
      onfocus: e => showTip(e.currentTarget),
      onblur: e => hideTip(e.currentTarget),
    }, '?') : null,
    text ? h('div', { class: 'tip', role: 'tooltip', id: tipId }, text) : null);
};

/* ---------------- data helpers ---------------- */
const fn = id => S.ev.functions[id];
const file = id => S.ev.files[id];
const lineCount = (fileId, line) => { const l = file(fileId).lines[line - 1]; return l ? l.count : null; };
const resFor = key => S.res.get(key);
const lineKey = (fileId, line) => `line:${fileId}:${line}`;
// How a decision or branch is identified in a resolution key. gcov gives no
// columns, and macro expansions can place multiple decisions/branches on the
// same (line, col) site. The ordinal distinguishes them, written `#n` so it
// can never be mistaken for a column and an old key cannot accidentally match
// a new one. Mirrors Branch::site() and Decision::site() in the model.
const branchSite = b => (b.decisionOrdinal != null ? `${b.line}:#${b.decisionOrdinal}` : `${b.line}:${b.col}`);
const condKey = (fnId, d, i) => `cond:${fnId}:${branchSite(d)}:${i}`;
const branchKey = (fnId, b, o) => `branch:${fnId}:${branchSite(b)}:${o}`;
// The two outcomes, named by what the producer could establish. llvm-cov
// states each branch's polarity; gcov states a CFG edge, and which edge is
// the true one depends on the construct -- fall-through is the true path for
// `if`, and the loop *exit* for `while`/`for`. So a gcov decision keys and
// labels its outcomes A/B, and a justification never claims to be about the
// "true" outcome when nothing identified it as true (#45).
const dirKnown = b => b.directionKnown !== false;
const outcomeKeys = b => (dirKnown(b) ? ['T', 'F'] : ['A', 'B']);
const outcomeLabels = b => (dirKnown(b) ? ['true', 'false'] : ['outcome A', 'outcome B']);

// Every decision on a line, with the function it belongs to. Built once per
// evidence load: the source pane asks this for every visible line.
//
// Keyed to the evidence object itself, not reset at any call site: switching
// variants replaces S.ev, and an index left over from the previous variant
// would paint this one's lines with the other one's decisions.
let _brByLine = null, _brByLineOf = null;
function branchesOnLine(fileId, line) {
  if (!_brByLine || _brByLineOf !== S.ev) {
    _brByLineOf = S.ev;
    _brByLine = new Map();
    for (const f of S.ev.functions) {
      for (const b of f.branches || []) {
        const k = `${f.fileId}:${b.line}`;
        if (!_brByLine.has(k)) _brByLine.set(k, []);
        _brByLine.get(k).push([f, b]);
      }
    }
  }
  return _brByLine.get(`${fileId}:${line}`) || [];
}

// A line that was reached but whose decision has an outcome nobody took.
//
// `if (v > hi) return hi;` is one line holding two things: a condition that
// was evaluated and a statement that was not. The line count says 1 because
// control reached it, so painting on the count alone calls it covered -- and
// a reviewer scanning for what still needs a test scrolls past a statement
// that never ran (#74).
//
// Only an untaken *outcome* makes a line partial. Two statements sharing a
// line with no decision between them (`a(); b();`) cannot be told apart by
// anything in the evidence, and guessing there would be the same error in the
// other direction.
//
// An untaken outcome somebody has justified is closed work: the line reads as
// covered again, the way a justified uncovered line stops reading as a
// finding.
function lineIsPartial(fileId, line) {
  for (const [f, b] of branchesOnLine(fileId, line)) {
    const [k0, k1] = outcomeKeys(b);
    if (!b.trueCount && !resFor(branchKey(f.id, b, k0))) return true;
    if (!b.falseCount && !resFor(branchKey(f.id, b, k1))) return true;
  }
  return false;
}

// Which outcome went untaken, in words, for the row that shows it.
function partialWhy(fileId, line, only = null) {
  const parts = [];
  // `only`: the one compiled copy whose own counts the row shows, so its
  // explanation names its own untaken outcomes, not another copy's
  for (const [f, b] of branchesOnLine(fileId, line)) {
    if (only && f !== only) continue;
    const [k0, k1] = outcomeKeys(b), [w0, w1] = outcomeLabels(b);
    if (!b.trueCount && !resFor(branchKey(f.id, b, k0))) parts.push(w0);
    if (!b.falseCount && !resFor(branchKey(f.id, b, k1))) parts.push(w1);
  }
  if (!parts.length) return '';
  return `This line was reached, but ${parts.join(' and ')} never happened — so whatever this line does on that path has not run.\n`
    + 'Line coverage counts the line as executed because control arrived at it; the decision on it says otherwise.\n'
    + 'Open the MC/DC tab to record a justification, or add a test that takes it.';
}

function lineStatus(fileId, line) {
  if (plainMode()) return 'none';
  const c = lineCount(fileId, line);
  if (c == null) return 'none';
  if (c > 0) return lineIsPartial(fileId, line) ? 'part' : 'cov';
  return resFor(lineKey(fileId, line)) ? 'jus' : 'unc';
}
const sym = id => S.ev.symbols[id];
const hasMeasured = () => !!(S.ev.measured);
const measuredMode = () => S.mode === 'measured' && hasMeasured();
const plainMode = () => S.mode === 'plain';
// The file an instruction's line is in: the one the line table names, when
// the code was inlined from a header or another unit, else the function's
// own. Everything keyed by line number must use it -- line 12 of hdr.h is
// not line 12 of main.c (#317).
const insFileId = (f, ins) => ins.fileId ?? f.fileId;
// The requirement tags on an instruction's own source line. `lineRequirements`
// is per function and keyed by line of that function's OWN file, so a line of
// another file is read from the function that owns that file: the inlined
// callee, when the evidence names it and it lives there. Otherwise there is
// no per-line tag data for that file in the evidence, and the answer is
// "none" -- never the enclosing function's tags by line number alone.
function insLineTags(f, ins) {
  if (!ins.line) return [];
  const fid = insFileId(f, ins);
  if (fid === f.fileId) return (f.lineRequirements || {})[ins.line] || [];
  const inl = ins.inlined != null ? (f.inlined || [])[ins.inlined] : null;
  const callee = inl && inl.functionId != null ? fn(inl.functionId) : null;
  if (callee && callee.fileId === fid) return (callee.lineRequirements || {})[ins.line] || [];
  return [];
}
function instrStatus(f, ins) {
  if (plainMode()) return 'unk';
  if (measuredMode()) return ins.measured > 0 ? 'cov' : (ins.line && resFor(lineKey(insFileId(f, ins), ins.line)) ? 'jus' : 'unc');
  if (ins.projected === 'covered') return 'cov';
  if (ins.projected === 'uncovered') return ins.line && resFor(lineKey(insFileId(f, ins), ins.line)) ? 'jus' : 'unc';
  return 'unk';
}
function blockStatus(f, b) {
  const st = b.instrs.map(i => instrStatus(f, i));
  if (st.includes('cov')) return 'cov';
  if (st.includes('unc')) return 'unc';
  if (st.includes('jus')) return 'jus';
  return 'unk';
}
// The words beside a block's colour in the Object tab. The colour follows the
// overlay, so the words have to: with a trace loaded and Measured chosen, a
// block the trace never entered was drawn red and captioned "projected
// uncovered" -- on a block the projection calls COVERED. That contradiction
// is the one thing a reader switches to Measured to see (#164).
function blockStatusLabel(st) {
  if (st === 'jus') return 'justified';
  if (measuredMode()) return st === 'cov' ? 'measured executed' : st === 'unc' ? 'measured never executed' : 'unknown';
  return st === 'cov' ? 'projected covered' : st === 'unc' ? 'projected uncovered' : 'unknown';
}
function edgeStatus(f, b, e) {
  if (measuredMode() && e.measured != null) return e.measured > 0 ? 'cov' : 'unc';
  // An exception edge is not taken just because both its ends ran: nothing says
  // an exception was thrown along it. The backend projects it Unknown even when
  // both blocks are covered (#165), so respect e.projected rather than painting
  // it green from block coverage.
  if (e.kind === 'exception') return e.projected === 'covered' ? 'cov' : e.projected === 'uncovered' ? 'unc' : 'unk';
  const a = blockStatus(f, b), c = blockStatus(f, f.object.blocks[e.to]);
  if (a === 'cov' && c === 'cov') return 'cov';
  if (a === 'unc' || c === 'unc') return 'unc';
  if (a === 'jus' || c === 'jus') return 'jus';
  return 'unk';
}
// Every object body of a function: its own, then the variants of a C++
// constructor or destructor the compiler emits beside it (C1, D1, the
// deleting D0). Gaps and instruction totals are over all of them, so a
// variant's findings are neither lost nor counted twice (#266).
function fnObjects(f) { return [...(f.object ? [f.object] : []), ...(f.variants || [])]; }
function fnGaps(f) { return fnObjects(f).flatMap(o => o.gaps); }
// Instruction totals for the whole function: the base body plus every
// constructor/destructor variant shown in the Object tab (#266). The tab's
// toolbar and the function tiles must count what the table lists, or a fully
// covered base can read as full coverage above an uncounted variant (#283).
function objTotals(f) {
  const bodies = fnObjects(f);
  const sum = k => bodies.reduce((a, ob) => a + (ob[k] ?? 0), 0);
  const compilerGenerated = {};
  for (const ob of bodies) for (const [k, v] of Object.entries(ob.compilerGenerated || {})) compilerGenerated[k] = (compilerGenerated[k] || 0) + v;
  const compilerGeneratedTotal = Object.values(compilerGenerated).reduce((a, b) => a + b, 0);
  return {
    instrTotal: sum('instrTotal'),
    instrProjectedCovered: sum('instrProjectedCovered'),
    instrProjectedUncovered: sum('instrProjectedUncovered'),
    instrUnknown: sum('instrUnknown'),
    instrMeasuredCovered: sum('instrMeasuredCovered'),
    outcomeEdgesTotal: sum('outcomeEdgesTotal'),
    outcomeEdgesMeasured: sum('outcomeEdgesMeasured'),
    disagreements: bodies.flatMap(ob => ob.disagreements || []),
    compilerGenerated,
    compilerGeneratedTotal,
  };
}
const VARIANT_ROLE = { C1: 'complete-object constructor', C3: 'complete-object allocating constructor', CI1: 'complete-object inheriting constructor', D0: 'deleting destructor', D1: 'complete-object destructor' };
function unresolvedGaps(f) { return fnGaps(f).filter(g => !resFor(g.key)).length; }
/// A function with no coverage record of its own (#273): a closure rustc gave
/// none, a lambda thunk clang gave none. Its `count` of 0 means "not
/// counted", not "never ran", and its 0/0 lines mean the counts on its lines
/// are another function's. Nothing about it reads executed, unexecuted or
/// covered.
const unrecorded = f => f.unrecordedWithin != null;

function fnStats(f) {
  const br = f.branches.length * 2;
  const brc = f.branches.reduce((n, b) => n + (b.trueCount > 0) + (b.falseCount > 0), 0);
  const conds = f.decisions.reduce((n, d) => n + d.conditions.length, 0);
  const condc = f.decisions.reduce((n, d) => n + d.conditions.filter(c => c.independenceCovered).length, 0);
  return { linesPct: pct(f.linesCovered, f.linesTotal), br, brc, conds, condc, gaps: fnGaps(f).length, unresolved: unresolvedGaps(f) };
}

/* ---------------- access ----------------
   The server may require a bearer token on every API route. It reaches the
   page one of two ways, and neither puts it in a request:
     - typed into the token page below, for a token the operator chose;
     - as #token= in the URL butterfly prints for a token it minted.
   The fragment is the part of a URL a browser never sends, so the token is
   not in the request line, a proxy log or a Referer. It used to be ?token=,
   which went to the server in clear on the very first request, before this
   script could move it anywhere (#65). We keep it for the tab and clear the
   fragment before any request is made, so it is not left in history,
   bookmarks or a screenshot. A ?token= is deliberately NOT read: the server
   refuses such a URL, because by then the token has already travelled. */
const TOKEN_KEY = 'sl-token';
(function captureToken() {
  try {
    if (!location.hash.startsWith('#token=')) return;
    // Everything after `#token=` is the token. It is not a query string, so
    // `+`, `&` and `=` are the token's own characters -- URLSearchParams
    // turned `+` into a space and cut at `&`. Percent-escapes are decoded (a
    // `%` in the token is written %25); a value that is not valid
    // percent-encoding is taken as it stands (review of #65).
    const raw = location.hash.slice('#token='.length);
    let t = raw;
    try { t = decodeURIComponent(raw); } catch (e) { /* literal */ }
    history.replaceState(null, '', location.pathname + location.search);
    if (t) sessionStorage.setItem(TOKEN_KEY, t);
  } catch (e) { /* private mode: the header just won't be sent */ }
})();
/* The page shown when the server asks for a token: says what happened and
   takes the token in a password field, so an operator's own token never has
   to be written into a URL at all. */
let tokenPageShown = false;
// The viewer's document- and window-level listeners are registered with this
// signal (init() makes it). They outlive the body they were written for: on a
// 401 after the viewer had loaded, '/' was still the search shortcut, so it
// swallowed the keystroke and then threw on a #search that was no longer
// there -- a token with a slash in it lost its slashes on the way in -- and
// every click threw on the missing #prov (review of #65).
let viewerListeners = null;
function tokenPage(target) {
  // once: a 401 on every request in flight must not redraw it over itself
  if (tokenPageShown) return;
  tokenPageShown = true;
  // Put the viewer away before replacing it. The requirement panel's
  // handlers live at module scope and only act while it is pinned.
  if (viewerListeners) viewerListeners.abort();
  reqPinned = false;
  cancelHideReq();
  let had = false;
  try { had = !!sessionStorage.getItem(TOKEN_KEY); sessionStorage.removeItem(TOKEN_KEY); } catch (e) { }
  target.innerHTML = `<div style="max-width:46rem;margin:12vh auto;padding:0 1.5rem;font:15px/1.6 ui-sans-serif,system-ui,sans-serif;color:#c9d1d9">
      <h1 style="font-size:1.4rem;margin:0 0 .75rem">This viewer needs an access token</h1>
      <p style="margin:0 0 1rem">${had ? 'The token this tab had was not accepted. ' : ''}butterfly was started with a token, so every request must carry it.</p>
      <form id="tokenForm" style="display:flex;gap:.5rem;margin:0 0 1rem">
        <input id="tokenInput" type="password" autocomplete="off" spellcheck="false" placeholder="access token" aria-label="access token"
          style="flex:1;padding:.4rem .6rem;font:inherit;background:#0d1117;color:inherit;border:1px solid #30363d;border-radius:6px">
        <button type="submit" style="padding:.4rem 1rem;font:inherit">Open</button>
      </form>
      <p style="margin:0 0 1rem">If butterfly minted the token, it printed a link to open instead. The token is kept for this tab only.</p>
      <p style="margin:0;color:#8b949e">If you do not have it, ask whoever started the server.</p>
    </div>`;
  const form = document.getElementById('tokenForm');
  if (form) form.addEventListener('submit', ev => {
    ev.preventDefault();
    const t = (document.getElementById('tokenInput') || {}).value || '';
    if (!t) return;
    try { sessionStorage.setItem(TOKEN_KEY, t); } catch (e) { }
    location.reload();
  });
}
function authFetch(url, opts = {}) {
  let t = null;
  try { t = sessionStorage.getItem(TOKEN_KEY); } catch (e) { }
  const headers = Object.assign({}, opts.headers, t ? { authorization: 'Bearer ' + t } : {});
  return fetch(url, Object.assign({}, opts, { headers })).then(r => {
    // A 401 after the viewer has loaded -- the server restarted with a new
    // token, say -- means the one this tab holds is no longer good. A read
    // goes to the token page, which forgets it. A write keeps its own
    // message, so a reviewer's unsaved justification is not thrown away
    // with the page (review of #65).
    if (r.status === 401 && (!opts.method || opts.method.toUpperCase() === 'GET')) tokenPage(document.body);
    return r;
  });
}
/* Every GET of a JSON API goes through here. A refusal is plain text, so
   parsing it as JSON turns "you need a token" into a syntax error somewhere
   else entirely -- which is what a bare fetch of a second variant did
   (review of #24). Check the status, then parse. */
async function authJson(url) {
  const r = await authFetch(url);
  if (!r.ok) {
    const e = new Error('butterfly refused ' + url + ' (' + r.status + '): ' + (await r.text()).trim());
    e.needsToken = r.status === 401;
    throw e;
  }
  return r.json();
}

/* ---------------- init ---------------- */
async function init() {
  // Made before anything is fetched: if a 401 brings up the token page while
  // this is still loading, the signal is already aborted, and a listener
  // added with an aborted signal is never added at all.
  viewerListeners = new AbortController();
  const on = { signal: viewerListeners.signal };
  const theme = localStorage.getItem('sl-theme');
  if (theme) document.documentElement.dataset.theme = theme;

  const boot = await authJson('/api/variants');
  S.variants = boot.variants || [];
  S.access = boot.access || { readOnly: false, requiresToken: false };
  // `serve --min-mcdc`: the threshold the deciding MC/DC fraction is judged
  // against instead of the saved one, named wherever a verdict is shown.
  S.minMcdc = boot.minMcdc == null ? null : boot.minMcdc;
  // `serve --trace`: the variant the trace page is about, or null
  S.traceInfo = boot.trace || null;
  const wanted = localStorage.getItem('sl-variant');
  S.variant = (S.variants.find(v => v.name === wanted) || S.variants[0] || { name: null }).name;
  // At startup there is no prior view to keep, so a load failure is fatal:
  // re-throw into init()'s handler rather than rendering an empty page.
  if (!await loadVariant(S.variant, false)) throw new Error('butterfly could not load the initial evidence');

  $('#brand').onclick = () => navigate('#/overview');
  $('#themeBtn').onclick = () => {
    const t = document.documentElement.dataset.theme === 'light' ? 'dark' : 'light';
    document.documentElement.dataset.theme = t;
    localStorage.setItem('sl-theme', t);
  };
  const rb = $('#reportBtn');
  if (rb) rb.onclick = async () => {
    // Fetched rather than linked so the token travels in a header. The tab
    // is opened inside the click, before any await: a popup blocker permits
    // window.open only while the user's activation is fresh, and a large
    // report can take longer than that to build.
    const tab = window.open('', '_blank');
    const r = await authFetch('/api/report' + vq());
    if (!r.ok) { if (tab) tab.close(); alert('butterfly could not build the report: ' + (await r.text())); return; }
    const url = URL.createObjectURL(await r.blob());
    if (tab) tab.location = url; else window.open(url, '_blank');
  };
  // Go-to-definition. Delegated once, because `highlight()` returns HTML that
  // is set with innerHTML, so the spans it makes carry no handlers of their
  // own -- and this covers both source panes without either knowing about it.
  document.addEventListener('click', e => {
    const d = e.target.closest && e.target.closest('.def');
    if (!d) return;
    // A definition we cannot open -- one in a header this evidence does not
    // carry -- swallows the click rather than letting the row handler send
    // the reader somewhere unrelated. It is marked and explained by its
    // tooltip; going nowhere is the honest outcome.
    e.preventDefault();
    e.stopPropagation();
    if (d.dataset.def) gotoDef(d.dataset.def);
    // Capture phase: a document-level listener otherwise runs LAST in the
    // bubble, after the source row's own click handler has already navigated
    // somewhere else. Catching it on the way down is what makes the
    // identifier the click target rather than the line.
  }, { capture: true, ...on });

  const tb = $('#traceBtn');
  if (tb) { tb.classList.toggle('hidden', !S.traceInfo); tb.onclick = () => navigate('#/trace'); }
  $('#provBtn').onclick = () => { const p = $('#prov'); p.classList.toggle('hidden'); if (!p.classList.contains('hidden')) renderProvenance(p); };
  $('#sort').value = S.sort;
  $('#sort').onchange = e => { S.sort = e.target.value; renderSidebar(); };
  $('#search').oninput = e => { S.filter = e.target.value.trim().toLowerCase(); renderSidebar(); };
  document.addEventListener('keydown', viewerKeydown, on);
  document.addEventListener('click', e => { const p = $('#prov'); if (p && !e.target.closest('#prov') && !e.target.closest('#provBtn')) p.classList.add('hidden'); }, on);
  window.addEventListener('hashchange', route, on);

  renderTop();
  renderSidebar();
  renderCaveat();
  route();
}

// Where typing goes, so a keystroke there is text and not a shortcut.
function isEditable(el) {
  return !!el && (!!el.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(el.tagName || ''));
}
// The viewer's keyboard shortcuts. Escape closes what is open from anywhere;
// the rest are single characters, so they stand down while the reader is
// typing -- in the search box, a review dialog or the token field. '/' used
// to be tested before that, so a slash typed into a justification moved
// focus to the search box instead of going into the text (review of #65).
function viewerKeydown(e) {
  if (e.key === 'Escape') { closeModal(); const p = $('#prov'); if (p) p.classList.add('hidden'); }
  if (isEditable(e.target) || isEditable(document.activeElement)) return;
  // On the trace page '/' finds in its own list, and the function view's
  // keys stand down: they would leave the page.
  if (S.traceOpen) { const q = $('#traceSearch'); if (e.key === '/' && q) { e.preventDefault(); q.focus(); } return; }
  const search = $('#search');
  if (e.key === '/' && search) { e.preventDefault(); search.focus(); return; }
  if (e.key === 'f') { if (S.fnId != null) navigate(`#/file/${fn(S.fnId).fileId}/L${fn(S.fnId).lineStart}`); else if (S.fileId != null && S.ev.files[S.fileId].functionIds.length) navigate(`#/fn/${S.ev.files[S.fileId].functionIds[0]}`); }
  if (S.fileId != null && S.fnId == null && (e.key === ']' || e.key === '[')) jumpUncovered(e.key === ']' ? 1 : -1);
  // 1-9 pick the first nine tabs; 0 is the tenth, not a tenth-of-nothing.
  if (/^[0-9]$/.test(e.key) && S.fnId != null) { const t = TABS[(+e.key + 9) % 10]; if (t) setTab(t); }
  if ((e.key === 'j' || e.key === 'k') && S.fnId != null) {
    const ids = visibleFnIds(); const i = ids.indexOf(S.fnId);
    const n = ids[(i + (e.key === 'j' ? 1 : -1) + ids.length) % ids.length];
    if (n != null) navigate(`#/fn/${n}`);
  }
}

// The write target: reviews POST to ?v=<the variant on screen>. It is only
// ever the committed S.variant, never a variant still being loaded.
const vq = () => S.variant ? `?v=${encodeURIComponent(S.variant)}` : '';
// The query for a specific requested name, used while its evidence is loading
// and is not yet the active variant.
const vqOf = name => name ? `?v=${encodeURIComponent(name)}` : '';

// A variant switch is not atomic, so it is made to commit atomically (BF-QA-01).
// The requested name is kept separate from the active S.variant: its evidence
// and resolutions are fetched by name, and only when both arrive for the
// still-current selection are the active variant, evidence and resolutions
// swapped in together. Until then S.variant -- the write target for reviews --
// keeps naming the build actually on screen, so a review can never be saved
// against a variant that is not displayed.
//   * A superseded load (a newer selection started) commits nothing and does
//     not render.
//   * A failed load (evidence/resolutions could not be fetched) commits nothing
//     and leaves the current view and write target untouched.
// Every call takes the next generation number, so an out-of-order or A->B->A
// response is recognised as stale. Returns true only when it committed.
let variantGen = 0;
async function loadVariant(name, rerender = true) {
  const gen = ++variantGen;
  let ev, res;
  try {
    // Fetch by the requested name, not S.variant: the active variant has not
    // changed yet, and must not until these succeed.
    [ev, res] = await Promise.all([authJson('/api/evidence' + vqOf(name)), authJson('/api/resolutions' + vqOf(name))]);
  } catch (e) {
    console.error('butterfly variant', e);
    // Only tell the user when there was a working view to keep; at startup a
    // failure surfaces through init()'s fatal handler instead.
    if (gen === variantGen && S.ev) alert(`butterfly could not load variant "${name}". The view is unchanged.`);
    return false;
  }
  // A newer selection started while these were in flight: drop this one whole.
  if (gen !== variantGen) return false;
  // Commit identity and data together. Close any open resolution modal from
  // the previous variant so a reviewer cannot accidentally save it against
  // the variant that just took over.
  closeModal();
  S.variant = name;
  if (name) localStorage.setItem('sl-variant', name);
  // Requirement text is per variant: drop the last one's now that a new variant
  // is actually in effect -- not before, so a failed load never wipes the cache
  // of the variant still on screen.
  resetReq();
  // a function kept as it was is the last variant's, not this one's
  S.fnAway = null;
  S.ev = ev; S.evCache.set(name, ev);
  S.res = new Map((res.entries || []).map(e => [e.key, e]));
  if (S.mode === 'measured' && !ev.measured) S.mode = 'plain';
  S.fresh = null;
  loadFreshness(name, gen);
  // The definition index is optional in every direction: no sidecar, no ctags,
  // a stale index -- all mean an empty map and no jump links, never a broken
  // page. Fetched without blocking the render, and dropped if a newer variant
  // has since taken over (its ids would not match the new evidence).
  S.defs = new Map();
  authJson('/api/tags' + vqOf(name)).then(t => {
    if (gen !== variantGen) return;
    const m = new Map();
    for (const e of t.entries || []) {
      if (!m.has(e.name)) m.set(e.name, []);
      m.get(e.name).push(e);
    }
    S.defs = m;
    // Whatever is already on screen was rendered without links, so redraw it.
    // the trace page draws no definition links, and a redraw would take its
    // search's focus and close what is open
    if (m.size && !S.traceOpen) route();
  }).catch(() => {});
  if (rerender) { renderTop(); renderSidebar(); renderCaveat(); route(); }
  return true;
}
/* switch variant, keeping the current function by name */
async function switchVariant(name) {
  const cur = S.fnId != null ? fn(S.fnId).name : null;
  // Do not render on a superseded or failed load: the view -- and the variant a
  // review would save against -- must stay consistent with what actually loaded.
  if (!await loadVariant(name, false)) return;
  renderTop(); renderSidebar(); renderCaveat();
  if (cur != null) { const f = S.ev.functions.find(x => x.name === cur); if (f) { S.fnId = f.id; location.hash = `#/fn/${f.id}/${S.tab}`; } else navigate('#/overview'); }
  route();
}
async function allVariants() {
  // Compare loads the variants the user has not opened yet. This was a bare
  // fetch, so with --token every one of them came back 401 and the plaintext
  // refusal was parsed as JSON (review of #24).
  for (const v of S.variants) if (!S.evCache.has(v.name)) S.evCache.set(v.name, await authJson(`/api/evidence?v=${encodeURIComponent(v.name)}`));
  return S.variants.map(v => [v.name, S.evCache.get(v.name)]);
}
function navigate(hash) { if (location.hash === hash) route(); else location.hash = hash; }
// A sidebar badge is a shortcut into the tab that explains its number, not
// decoration on the row. It has to stop the row's own click, or the row would
// navigate second and drop the tab, landing the reader on Flow instead.
const badgeTo = (id, tab) => e => { e.stopPropagation(); navigate(`#/fn/${id}/${tab}`); };
function route() {
  // The token page has replaced the viewer; a late response has nothing to
  // draw into.
  if (!$('#content')) return;
  try { routeInner(); } catch (e) { console.error(e); $('#content').innerHTML = `<div class="empty" style="color:var(--unc);text-align:left"><b>View failed to render</b><pre style="white-space:pre-wrap">${esc(e.stack || e)}</pre></div>`; }
}
// Valid tab segments, plus renames so old links keep working.
// Order matters twice over: it is the order the tabs are drawn in, and the
// number key that selects each one. `variables` goes beside `data` -- the
// two are the same question about different storage, globals there and
// parameters and locals here -- which moves `changes` to 9 and takes
// `requirements` past the nine digits, so `0` selects the tenth (README).
const TABS = ['flow', 'calls', 'object', 'gaps', 'mcdc', 'stack', 'data', 'variables', 'changes', 'requirements'];
const TAB_ALIAS = { butterfly: 'calls' };
const tabOf = t => TABS.includes(t) ? t : (TAB_ALIAS[t] || 'flow');

function routeInner() {
  // the trace page keeps the sidebar and the top bar for its own
  if (traceRoute(location.hash)) { if (S.fnId != null) S.fnAway = S.fnId; S.fnId = null; renderTrace(); return; }
  leaveTrace();
  // only straight back from the trace page does a function keep its state
  const away = S.fnAway;
  S.fnAway = null;
  const m = location.hash.match(/^#\/fn\/(\d+)(?:\/(\w+))?/);
  if (location.hash.startsWith('#/compare')) { S.fnId = null; renderCompare(); renderSidebar(true); return; }
  const fm = location.hash.match(/^#\/file\/(\d+)(?:\/L(\d+))?/);
  if (fm && file(+fm[1])) { S.fnId = null; S.fileId = +fm[1]; renderFile(+fm[1], fm[2] ? +fm[2] : null); renderSidebar(true); return; }
  if (m && fn(+m[1])) {
    // back from the trace page to the function it was opened from: as it was
    const back = away === +m[1];
    if (S.fnId !== +m[1] && !back) { S.selBlock = null; S.focusGap = null; S.zoom = 'fit'; }
    S.fnId = +m[1];
    if (m[2]) S.tab = tabOf(m[2]);
    renderFunction();
  } else {
    S.fnId = null;
    renderOverview();
  }
  renderSidebar(true);
}
function setTab(t) { S.tab = t; location.hash = `#/fn/${S.fnId}/${t}`; }

/* ---------------- top bar ---------------- */
function renderTop() {
  const s = S.ev.summary;
  const roots = new Set(S.ev.files.map(f => f.display.split('/')[0]));
  $('#project').textContent = S.ev.provenance.buildInfo.project || (roots.size === 1 ? [...roots][0] : `${s.files} files`);
  const vbar = $('#variants'); vbar.innerHTML = '';
  if (S.variants.length > 1) {
    const seg = h('div', { class: 'seg', title: 'build variant (exploratory build)' });
    for (const v of S.variants) seg.append(h('button', { class: v.name === S.variant ? 'on' : '', onclick: () => switchVariant(v.name) }, v.name));
    vbar.append(seg, h('button', { class: 'ghost', onclick: () => navigate('#/compare') }, 'Compare'));
  }
  const chips = $('#chips'); chips.innerHTML = '';
  if (S.traceOpen) { traceChips(chips); return; }
  const chip = (label, val, cls) => chips.append(h('span', { class: 'chip', title: label }, h('i', { class: 'dot', style: `background: var(--${cls})` }), h('span', { class: 'lbl' }, label), h('b', {}, val)));
  chip('Lines', fmtPct(pct(s.linesCovered, s.linesTotal)), 'cov');
  chip('Branches', fmtPct(pct(s.branchesCovered, s.branchesTotal)), 'cov');
  // The fraction that decides (§5), beside the threshold it was judged
  // against; conditionally witnessed conditions beside it, never in it.
  const om = omView();
  if (om) {
    const val = om.error ? 'error' : omFraction(om) + omVerdict(om);
    chips.append(h('span', { class: 'chip om-chip', title: om.error ? `the stored object-code MC/DC does not re-derive: ${om.error}` : omText(om) },
      h('i', { class: 'dot', style: `background: var(--${omCls(om) || 'accent-2'})` }), h('span', { class: 'lbl' }, 'MC/DC deciding'), h('b', {}, val),
      !om.error && om.conditionallyWitnessed ? h('span', { class: 'cw-beside' }, ` +${om.conditionallyWitnessed} conditionally witnessed`) : null));
  }
  chip(omObjectDecides() ? 'MC/DC (LLVM, informational)' : 'MC/DC', s.decisionsTotal ? `${s.decisionsMcdcCovered}/${s.decisionsTotal}` : '—', 'accent-2');
  chip('Object (projected)', fmtPct(pct(s.instructionsProjectedCovered, s.instructionsTotal)), 'jus');
  const unresolved = S.ev.functions.reduce((n, f) => n + unresolvedGaps(f), 0);
  chip('Gaps unresolved', `${unresolved}/${s.gapsTotal}`, unresolved ? 'unc' : 'cov');
  if (hasMeasured()) chip('Object (measured)', fmtPct(pct(s.instructionsMeasuredCovered, s.instructionsTotal)), 'accent');
  if (S.fresh && S.fresh.stale) chip(S.ev.changes ? 'Change history' : 'Requirements', 'stale', 'unc');
  else if (S.fresh && S.fresh.unknown) chip('Change history', 'unknown', 'unc');
}

// The footer is the standing statement of what the colours on the page mean,
// so it has to follow the overlay: it used to print the first provenance
// caveat whatever was selected, and read "Projected, not measured" above
// blocks the Measured overlay had just coloured from a trace (#209).
//
// A pure function of its arguments, so every combination can be tested
// without a page. `measured` is `ev.measured` or nothing.
//
// The branches are the branches of `instrStatus()`, in the same order and on
// the same conditions, because the footer's whole job is to say what that
// function did to the colours:
//
//   'plain'                     -> no overlay
//   'measured' AND a trace      -> measured   (`measuredMode()`)
//   ANYTHING ELSE               -> projected
//
// The last line is not a formality. `S.mode` comes from localStorage, so a
// value left there by an older build -- or a 'measured' that survived into
// evidence with no trace -- is not 'plain' and is not valid-measured, and
// `instrStatus()` colours it PROJECTED. The catch-all used to be the
// no-overlay branch, which put projected colours under a footer denying that
// any overlay was applied: #209 inverted (#212 S17). `loadVariant()` also
// coerces a remembered 'measured' to 'plain' when the evidence carries no
// trace, so the page itself does not reach the fall-through in that case.
//
// What ingest stamps as invalidating is recognised the way the exported
// report recognises it (crates/view/src/report.rs), and is shown ahead of
// the overlay statement in every mode -- a changed baseline matters with no
// overlay at all.
const SERIOUS_CAVEAT = /^(BASELINE CHANGED|EXPLORATORY|INCOMPLETE COVERAGE)/;
const PROJECTED_CAVEAT = "Object-code coverage is PROJECTED from source-level coverage through the DWARF line table; it is not measured. Treat green instructions as 'implied by source coverage', not as executed.";
function caveatParts(mode, measured, caveats) {
  caveats = caveats || [];
  const parts = caveats.filter(c => SERIOUS_CAVEAT.test(c)).map(c => ({
    lead: c.startsWith('BASELINE CHANGED') ? 'Baseline changed' : c.startsWith('INCOMPLETE COVERAGE') ? 'Incomplete coverage' : 'Exploratory build', text: c, serious: true }));
  if (mode === 'measured' && measured) {
    const from = [measured.format, measured.source].filter(Boolean).join(': ');
    // The trace's OWN caveats (crates/model Measured.caveats, written by
    // crates/ingest/src/trace.rs: a block whose extent had to be
    // reconstructed from the disassembly, executed blocks with no in_asm
    // listing). The footer used to say "Whether an instruction executed is
    // exact" over exactly those (#212 S16); where the trace says otherwise,
    // the trace is what the footer reports.
    const own = (measured.caveats || []).filter(Boolean);
    const limits = own.length
      ? `Execution counts from an emulator trace are an upper bound, and the trace states its own limits on what it recorded: ${own.join(' ')}`
      : 'Whether an instruction executed is exact; execution counts from an emulator trace are an upper bound.';
    parts.push({ lead: 'Measured, not projected',
      text: `Object-code colouring is MEASURED from the imported execution trace${from ? ` (${from})` : ''}; it shows the traced run only. ${limits} An emulator is not the target, and measured coverage is not the source-to-object correspondence review (A-7 obj 9), which stays a human review.` });
  } else if (mode === 'plain') {
    parts.push({ lead: 'No coverage overlay',
      text: 'No coverage overlay is applied: the colours on this page say nothing about what executed. Projected colours object code from source coverage through the DWARF line table'
        + (measured ? '; Measured colours it from the imported execution trace.' : '; no execution trace was imported, so there is no measured overlay.') });
  } else {
    // ingest's own sentence when the evidence carries it, so the footer and
    // the provenance panel cannot drift apart
    const own = caveats.find(c => /\bPROJECTED\b/.test(c) && !SERIOUS_CAVEAT.test(c));
    parts.push({ lead: 'Projected, not measured',
      text: (own || PROJECTED_CAVEAT) + (measured ? ' An execution trace was imported: a Measured overlay is available.' : '') });
  }
  return parts;
}
// The one place the overlay changes by hand, so the footer cannot be left
// describing the overlay that was on screen a click ago.
function setMode(mode) { S.mode = mode; localStorage.setItem('sl-mode', mode); renderCaveat(); }
function renderCaveat() {
  // the trace page's own statement: what its outcomes are, and are not
  const parts = S.traceOpen ? traceCaveatText() : caveatParts(S.mode, S.ev.measured, S.ev.provenance.caveats);
  if (!S.traceOpen) {
    // The object-code MC/DC trace is from an emulator (§9.3).
    if (S.ev.objectMcdc) parts.push({ lead: 'Object-code MC/DC', text: 'traced under QEMU, an emulator, not the target computer.', serious: false });
  }
  // `stmt`, not `t`: `.t` is the SYNTAX-TOKEN class (app.css `.t { color:
  // #82aaff }`), picked here as a layout hook without noticing it already
  // carried a colour, so the one sentence on the page whose job is to say
  // what the colours mean was itself rendered in a semantic colour -- in a
  // tool where blue is a token and also reads as an accent (#217). Its own
  // class inherits `#caveat`'s `var(--fg-2)` and cannot collide as the token
  // palette changes.
  $('#caveat').innerHTML = parts.map(p => `<span class="w${p.serious ? ' bad' : ''}${p.plain ? ' plain' : ''}">${esc(p.lead)}</span><span class="stmt">${esc(p.text)}</span>`).join('');
}
const stale = f => !!(S.ev.baseline && s2oOf(f) && (S.ev.baseline.functionsSourceChanged.includes(f.name) || S.ev.baseline.functionsObjectChanged.includes(f.name) || S.ev.baseline.status === 'changed'));
const staleWhy = f => { const b = S.ev.baseline; if (!b) return ''; if (b.functionsSourceChanged.includes(f.name)) return 'source changed since the baseline'; if (b.functionsObjectChanged.includes(f.name)) return 'object code changed for unchanged source (compiler/options)'; return 'compiler, options or constructs changed since the baseline'; };

// Which build of butterfly wrote the evidence (#117). The version names a
// release; the commit names the build. The same words as
// `Provenance::tool_build` in crates/model, and `butterfly --version`:
// `commit <id>, clean tree` / `tree modified at build` / `tree state
// unknown`; `commit unknown` when the build could not establish it; and
// `commit not recorded` for evidence written before the field existed,
// which never reads as a clean build.
function toolBuild(pv) {
  const commit = pv.toolCommit || '';
  if (commit === '') return 'commit not recorded';
  if (commit === 'unknown') return 'commit unknown';
  const tree = pv.toolDirty === true ? 'tree modified at build' : pv.toolDirty === false ? 'clean tree' : 'tree state unknown';
  return `commit ${commit}, ${tree}`;
}

function renderProvenance(p) {
  const pv = S.ev.provenance;
  p.innerHTML = '';
  p.append(h('h3', {}, 'Provenance'));
  const dl = h('dl', { class: 'kv' });
  const kv = (k, v) => dl.append(h('dt', {}, k), h('dd', {}, v));
  kv('Tool', `${pv.tool} ${pv.toolVersion}`);
  kv('Tool commit', toolBuild(pv));
  kv('Created', new Date(pv.createdUnix * 1000).toISOString());
  kv('Host', pv.host);
  kv('Coverage export', `llvm-cov json ${pv.coverageExportVersion}`);
  kv('Object format', `${pv.objectFormat} / ${pv.arch}`);
  for (const [k, v] of Object.entries(pv.buildInfo)) kv(k, v);
  for (const t of pv.externalTools || []) kv(`Tool: ${t.name}`, `${t.path} — ${t.version || 'version not recorded'}`);
  p.append(dl, h('h3', { style: 'margin-top:14px' }, 'Inputs (SHA-256)'));
  const t = h('table', { class: 'tbl' }, h('tr', {}, h('th', {}, 'role'), h('th', {}, 'path'), h('th', {}, 'sha256'), h('th', {}, 'bytes')));
  for (const i of pv.inputs) t.append(h('tr', {}, h('td', {}, i.role), h('td', { class: 'mono' }, i.path.split('/').slice(-2).join('/')), h('td', { class: 'mono', title: i.sha256 }, i.sha256.slice(0, 16) + '…'), h('td', {}, i.bytes)));
  p.append(t, h('h3', { style: 'margin-top:14px' }, 'Caveats'), h('ul', { class: 'caveat-list' }, pv.caveats.map(c => h('li', {}, c))),
    h('p', { class: 'muted', style: 'margin-top:14px;font-size:11px;border-top:1px solid var(--line);padding-top:8px' },
      `butterfly ${pv.toolVersion} · free and open source under MIT OR Apache-2.0 · evidence and reports are your project's data.`));
}

/* ---------------- sidebar ---------------- */
function visibleFnIds() {
  let fns = S.ev.functions.filter(f => fnMatches(f, S.filter));
  const st = new Map(fns.map(f => [f.id, fnStats(f)]));
  const cmp = {
    file: (a, b) => a.fileId - b.fileId || a.lineStart - b.lineStart,
    name: (a, b) => a.name.localeCompare(b.name),
    cov: (a, b) => (st.get(a.id).linesPct ?? 101) - (st.get(b.id).linesPct ?? 101) || a.name.localeCompare(b.name),
    cyc: (a, b) => (b.complexity.cyclomaticObject ?? 0) - (a.complexity.cyclomaticObject ?? 0) || a.name.localeCompare(b.name),
    gaps: (a, b) => st.get(b.id).unresolved - st.get(a.id).unresolved || st.get(b.id).gaps - st.get(a.id).gaps || a.name.localeCompare(b.name),
  }[S.sort];
  fns.sort(cmp);
  return fns.map(f => f.id);
}
const collapsed = new Set();
// Whether function `f` matches the search `q`. Spaces and angle brackets are
// ignored: a compiler spells a generic name with them where a reader does not
// type them, as `<demo::config::Buffer<1, 0>>::new::<8, 4>` for
// `Buffer<1,0>::new::<8,4>`. Each word of the search must appear in the
// function's name or in its file's.
function fnMatches(f, q) {
  if (!q) return true;
  const squash = t => t.toLowerCase().replace(/[\s<>]+/g, '');
  const name = squash(f.name), path = squash(file(f.fileId).display);
  return q.split(/\s+/).filter(Boolean).every(w => { w = squash(w); return name.includes(w) || path.includes(w); });
}
function renderSidebar(onlyActive = false) {
  const list = $('#fnlist');
  if (onlyActive && list.childElementCount) {
    list.querySelectorAll('.fn-row').forEach(r => r.classList.toggle('active', +r.dataset.id === S.fnId));
    const a = list.querySelector('.fn-row.active'); if (a) a.scrollIntoView({ block: 'nearest' });
    return;
  }
  list.innerHTML = '';
  const ids = visibleFnIds();
  const byFile = S.sort === 'file';
  let group = null, lastFile = -1;
  for (const id of ids) {
    const f = fn(id); const st = fnStats(f);
    if (byFile && f.fileId !== lastFile) {
      lastFile = f.fileId;
      const fl = file(f.fileId);
      group = h('div', { class: 'file-group' + (collapsed.has(f.fileId) ? ' collapsed' : '') },
        h('div', { class: 'file-head' + (S.fileId === f.fileId && S.fnId == null ? ' active' : '') },
          h('span', { class: 'tri', title: 'collapse', onclick: e => { e.stopPropagation(); collapsed.has(f.fileId) ? collapsed.delete(f.fileId) : collapsed.add(f.fileId); group.classList.toggle('collapsed'); } }, '▾'),
          h('span', { style: 'flex:1;overflow:hidden;text-overflow:ellipsis;cursor:pointer', title: 'open file view (f)', onclick: () => navigate(`#/file/${f.fileId}`) }, fl.display),
          h('span', { class: 'badge' }, fmtPct(pct(fl.linesCovered, fl.linesTotal)))));
      list.append(group);
    }
    const p = st.linesPct;
    const badges = [];
    if (unrecorded(f)) badges.push(h('span', { class: 'badge go amber', title: 'no coverage record of its own: whether it ran is not established — open the Gaps tab', ...activatable(badgeTo(id, 'gaps')) }, 'no record'));
    else if (f.count === 0) badges.push(h('span', { class: 'badge go red', title: 'never executed — open the Calls tab', ...activatable(badgeTo(id, 'calls')) }, '0×'));
    if (st.conds) badges.push(h('span', { class: 'badge go ' + (st.condc === st.conds ? 'green' : 'red'), title: `MC/DC conditions with independence pair${omObjectDecides() ? ' (LLVM, informational: the saved policy decides on the object trace)' : ''} — open the MC/DC tab`, ...activatable(badgeTo(id, 'mcdc')) }, omObjectDecides() ? `LLVM MC/DC ${st.condc}/${st.conds} (info)` : `MC/DC ${st.condc}/${st.conds}`));
    // Its object-trace decisions under the policy form: its contribution to
    // the campaign fraction, drawn neutral. Pass and fail belong to the
    // campaign at its threshold (chip, tile), never to one function's share
    // (review of d437262). Conditionally witnessed beside it, never in it.
    const omd = omDecisionsOf(f);
    if (omd.length) {
      const err = omError();
      const c = err ? null : omCounts(omd);
      badges.push(h('span', { class: 'badge go om-badge' + (err ? ' red' : ''), title: err ? `the object-code MC/DC does not re-derive: ${err}` : `object-code MC/DC, ${S.ev.objectMcdc.policy.form}: this function's share of the campaign — ${c.p} of its ${c.n} condition(s) proven${c.cw ? `; ${c.cw} more conditionally witnessed, not counted` : ''}. ${omObjectDecides() ? 'The campaign is judged as a whole: see the MC/DC deciding chip.' : 'Informational: the saved policy decides on LLVM.'} — open the MC/DC tab`, ...activatable(badgeTo(id, 'mcdc')) },
        err ? 'obj MC/DC error' : `obj share ${c.p}/${c.n}${c.cw ? ` +${c.cw}cw` : ''}`));
    }
    if (f.complexity.cyclomaticObject != null) badges.push(h('span', { class: 'badge go', title: 'cyclomatic complexity (object CFG) — open the Flow tab', ...activatable(badgeTo(id, 'flow')) }, `v(G) ${f.complexity.cyclomaticObject}`));
    if (st.gaps) badges.push(h('span', { class: 'badge go ' + (st.unresolved ? 'amber' : ''), title: 'object-code gaps (unresolved/total) — open the Gaps tab', ...activatable(badgeTo(id, 'gaps')) }, `${st.unresolved}/${st.gaps} gaps`));
    const row = h('div', { class: 'fn-row' + (id === S.fnId ? ' active' : ''), 'data-id': id, onclick: () => navigate(`#/fn/${id}`) },
      h('span', { class: 'name', title: f.name }, f.name),
      h('span', { class: 'badges' }, badges),
      h('div', { class: 'bar ' + (p == null ? '' : p < 50 ? 'unc' : p < 100 ? 'mid' : '') }, h('i', { style: `width:${p ?? 0}%` })));
    (byFile ? group : list).append(row);
  }
  if (!ids.length) list.append(h('div', { class: 'empty' }, 'No functions match.'));
}

/* ---------------- overview ---------------- */

/// What to test next, ranked by what one test would close (#44).
///
/// Mirrors crates/ingest/src/worklist.rs, and must keep doing so: the CLI
/// summary and this panel are two views of one worklist, and a reader who
/// sees different orders in them will trust neither. Test obligations only:
/// unresolved gaps are reviewer work (a justification, 6.4.4.3) and live in
/// the Gaps tab, where writing one is a click away.
function worklist() {
  const out = [];
  const condText = (fl, d, i) => {
    const c = d.conditions[i];
    const line = fl.text[c.line - 1] || '';
    const next = d.conditions[i + 1];
    const end = next && next.line === c.line ? next.col - 1 : (c.line === d.lineEnd ? d.colEnd - 1 : line.length);
    let t = line.slice(c.col - 1, end).trim().replace(/(\&\&|\|\|)\s*$/, '').trim();
    const bal = str => [...str].reduce((n, ch) => n + (ch === '(' ? 1 : ch === ')' ? -1 : 0), 0);
    while (t.endsWith(')') && bal(t) < 0) t = t.slice(0, -1).trim();
    while (t.startsWith('(') && bal(t) > 0) t = t.slice(1).trim();
    return t || `condition ${i + 1}`;
  };
  for (const f of S.ev.functions) {
    // no record: its 0 is "not counted", and its gaps are reviewer work, not
    // a test obligation (mirrors worklist.rs, #273)
    if (unrecorded(f)) continue;
    if (f.count === 0) {
      if (resFor(`fn:${f.id}`) || resFor(`dead:${f.name}`)) continue;
      // only *open* items score: a justified line, outcome or condition is
      // closed work whichever function it sits in (mirrors worklist.rs)
      const wfl = file(f.fileId);
      let linesOpen = 0;
      for (let ln = f.lineStart; ln <= f.lineEnd; ln++) {
        if (wfl.lines[ln - 1] && wfl.lines[ln - 1].count != null && !resFor(`line:${f.fileId}:${ln}`)) linesOpen++;
      }
      const outcomesOpen = f.branches.reduce((n, b) => n + outcomeKeys(b).filter(o => !resFor(branchKey(f.id, b, o))).length, 0);
      const condsOpen = f.decisions.reduce((n, d) => n + d.conditions.filter((c, i) => !resFor(condKey(f.id, d, i))).length, 0);
      const closes = 1 + linesOpen + outcomesOpen + condsOpen;
      out.push({ closes, kind: 'function', f, line: f.lineStart, tab: 'calls',
        what: `never executed: ${linesOpen} line(s), ${outcomesOpen} outcome(s) and ${condsOpen} condition(s) are unreachable until something calls it`,
        next: 'add a test that calls it — the Calls tab shows who could' });
      continue; // its inner items are subsumed by the call itself
    }
    const fl = file(f.fileId);
    for (const d of f.decisions) {
      const open = d.conditions.map((c, i) => [c, i]).filter(([c, i]) => !c.independenceCovered && !resFor(condKey(f.id, d, i)));
      if (!open.length) continue;
      const steps = open.map(([c, i]) => {
        const name = condText(fl, d, i);
        if (c.trueCount + c.falseCount === 0) return `reach \`${name}\` at all (every vector short-circuited before it)`;
        if (c.falseCount === 0) return `reach \`${name}\` with it false`;
        if (c.trueCount === 0) return `reach \`${name}\` with it true`;
        return `flip \`${name}\` while the other conditions hold still`;
      });
      out.push({ closes: open.length, kind: 'decision', f, line: d.line, tab: 'mcdc',
        what: `${open.length} of ${d.conditions.length} MC/DC condition(s) unproven at L${d.line}`, next: steps.join('; ') });
    }
    const inDec = new Set(f.decisions.flatMap(d => d.conditions.map(c => `${c.line}:${c.col}`)));
    for (const b of f.branches) {
      if (inDec.has(`${b.line}:${b.col}`)) continue;
      const [k0, k1] = outcomeKeys(b), [w0, w1] = outcomeLabels(b);
      for (const [key, word, other, otherWord, taken] of [[k0, w0, b.falseCount, w1, b.trueCount], [k1, w1, b.trueCount, w0, b.falseCount]]) {
        if (taken > 0 || resFor(branchKey(f.id, b, key))) continue;
        out.push({ closes: 1, kind: 'outcome', f, line: b.line, tab: 'mcdc',
          what: dirKnown(b) ? `the ${word} outcome at L${branchSite(b)} was never taken`
                            : `${word} at L${branchSite(b)} was never taken (gcov does not say which is true)`,
          next: other > 0 ? `${dirKnown(b) ? `the ${otherWord} outcome` : otherWord} ran ${other}x, so this is one input away`
                         : 'neither outcome ran; a test must reach this line first' });
      }
    }
  }
  out.sort((a, b) => b.closes - a.closes || a.f.name.localeCompare(b.f.name) || a.line - b.line);
  return out;
}

// The gate thresholds a reader has chosen. Kept per browser: they are the
// project's policy, not a property of the evidence, and two people reviewing
// the same file may hold different ones until a project fixes them in CI.
const GATE_KEYS = ['min_lines', 'min_outcomes', 'min_mcdc', 'max_unresolved_gaps'];
function gateThresholds() {
  try {
    return JSON.parse(localStorage.getItem('sl-gates') || '{}');
  } catch { return {}; }
}
function setGateThreshold(k, v) {
  const t = gateThresholds();
  if (v === '' || v == null) delete t[k]; else t[k] = v;
  try { localStorage.setItem('sl-gates', JSON.stringify(t)); } catch { /* private window */ }
  renderOverview();
}

/// Ask the server what the gates say, and show it.
function renderGates() {
  const box = h('div', { class: 'gates' });
  const th = gateThresholds();
  const label = { min_lines: 'lines %', min_outcomes: 'outcomes %', min_mcdc: 'MC/DC %', max_unresolved_gaps: 'max gaps' };
  const row = h('div', { class: 'gate-inputs' });
  for (const k of GATE_KEYS) {
    row.append(h('label', {}, label[k], h('input', {
      type: 'number', min: '0', max: k === 'max_unresolved_gaps' ? null : '100', value: th[k] ?? '',
      placeholder: '—', 'aria-label': `${label[k]} floor`,
      onchange: e => setGateThreshold(k, e.target.value),
    })));
  }
  const verdict = h('div', { class: 'gate-verdict muted' }, 'checking…');
  const detail = h('div', {});
  box.append(h('h2', {}, 'Gates'), row, verdict, detail);

  const qs = GATE_KEYS.filter(k => th[k] !== undefined && th[k] !== '').map(k => `${k}=${encodeURIComponent(th[k])}`).join('&');
  const forVariant = S.variant;
  authJson(`/api/gates${vq()}${vq() ? (qs ? '&' : '') : (qs ? '?' : '')}${qs}`).then(g => {
    if (S.variant !== forVariant) return;
    verdict.innerHTML = '';
    detail.innerHTML = '';
    // The MC/DC floor in effect when none was typed here: the saved policy's
    // or `serve --min-mcdc`, resolved by the server as `check` resolves it
    // (review of d437262).
    if (g.mcdcThreshold && (th.min_mcdc === undefined || th.min_mcdc === '')) {
      detail.append(h('div', { class: 'muted om-gate-floor' }, `MC/DC is judged against ${g.mcdcThreshold.value}% from ${g.mcdcThreshold.from}; enter a floor above to judge against another.`));
    }
    if (!g.thresholdsGiven) {
      verdict.className = 'gate-verdict muted';
      verdict.append('No thresholds set, so nothing is being gated. Enter a floor above to check one.');
    } else if (g.breaches.length) {
      verdict.className = 'gate-verdict bad';
      verdict.append(`${g.breaches.length} breach(es) — this build would fail CI.`);
      for (const b of g.breaches) detail.append(h('div', { class: 'gate-breach' }, h('b', { class: 'mono' }, b.kind), ' ', b.message));
    } else {
      verdict.className = 'gate-verdict ok';
      verdict.append('Every threshold met.');
    }
    // The command that does the same thing, so this can go into CI and a
    // manager can hand it to an engineer -- shown only once a floor is set.
    // With nothing gated there is nothing the command would check, and a
    // verdict about nothing reads as a claim ("exits 0") the panel is not
    // making. The sentence above already says what to do instead.
    if (g.thresholdsGiven && g.command) detail.append(h('div', { class: 'gate-cmd' }, h('code', {}, g.command),
      h('span', { class: 'muted' }, ` · exits ${g.wouldExit}`)));
    if (g.projectChanges && g.projectChanges.length) {
      const old = g.historicalClaims;
      const back = h('div', {});
      detail.append(projectChangedBanner(g.projectChanges, old ? () => {
        back.innerHTML = '';
        back.append(historicalBanner(null), h('div', { class: 'muted' },
          `previous claims: ${(old.agreed || []).length} agreed, ${(old.disagreements || []).length} disagreed, ${(old.notChecked || []).length} not checked`));
      } : null, () => location.reload()), back);
    }
    if (g.claims && g.claims.disagreements && g.claims.disagreements.length) {
      detail.append(h('div', { class: 'gate-breach' }, h('b', {}, 'claims'), ` ${g.claims.disagreements.length} place(s) where the requirements document and the measurement disagree`));
    }
  }).catch(e => {
    verdict.className = 'gate-verdict bad';
    verdict.textContent = `Could not reach the gates: ${e.message}`;
  });
  return box;
}

function renderOverview() {
  const s = S.ev.summary; const c = $('#content'); c.innerHTML = '';
  const o = h('div', { class: 'overview' });
  const unresolved = S.ev.functions.reduce((n, f) => n + unresolvedGaps(f), 0);
  const tile = (v, t, cls, bar) => h('div', { class: 'tile ' + (cls || '') }, h('div', { class: 'v', html: v }), h('div', { class: 't' }, t), bar != null && h('div', { class: 'bar' }, h('i', { style: `width:${bar}%` })));
  const lp = pct(s.linesCovered, s.linesTotal), bp = pct(s.branchesCovered, s.branchesTotal), op = pct(s.instructionsProjectedCovered, s.instructionsTotal);
  // "Does this pass?" is the first question anyone asks, so it goes first.
  // The thresholds live in the browser, not the evidence: they are project
  // policy, and butterfly does not get to decide them.
  if (!S.ev.changes && S.fresh && S.fresh.stale) freshnessBanner(o);
  o.append(renderGates());
  o.append(h('h2', {}, 'Structural coverage — Annex A table A-7'),
    h('div', { class: 'tiles' },
      // A function with no coverage record is neither executed nor not, so it
      // is out of the denominator, and the tile says how many there are (#273).
      (() => {
        const none = s.functionsUnrecorded || 0, recorded = s.functions - none;
        return tile(`${s.functionsExecuted}<small>/ ${recorded}${none ? ` · +${none} with no record` : ''}</small>`,
          none ? 'functions executed · with no coverage record: not established' : 'functions executed',
          s.functionsExecuted !== recorded ? 'unc' : none ? 'jus' : 'cov');
      })(),
      tile(`${fmtPct(lp)}<small>${s.linesCovered}/${s.linesTotal}</small>`, 'statement (line) coverage · obj 7', lp === 100 ? 'cov' : 'unc', lp),
      tile(`${fmtPct(bp)}<small>${s.branchesCovered}/${s.branchesTotal}</small>`, 'decision outcomes · obj 6', bp === 100 ? 'cov' : 'unc', bp),
      (() => {
        const v = omView();
        if (!v) return null;
        if (v.error) return tile('error', `MC/DC, deciding: the stored object-code fraction does not re-derive — ${v.error}`, 'unc');
        return h('div', { class: 'tile om-tile ' + omCls(v) }, h('div', { class: 'v' }, omFraction(v), h('small', {}, omVerdict(v))),
          h('div', { class: 't' }, `MC/DC, deciding · ${omScope(v)}`),
          v.conditionallyWitnessed ? h('div', { class: 't cw-beside' }, `+${v.conditionallyWitnessed} conditionally witnessed, not counted`) : null);
      })(),
      tile(`${s.decisionsMcdcCovered}<small>/ ${s.decisionsTotal} decisions</small>`, `MC/DC${omObjectDecides() ? ' (LLVM, informational)' : ''} · obj 5 · ${s.conditionsIndependenceCovered}/${s.conditionsTotal} conditions`, s.decisionsMcdcCovered === s.decisionsTotal ? 'cov' : 'unc', pct(s.conditionsIndependenceCovered, s.conditionsTotal)),
      tile(`${fmtPct(op)}<small>${s.instructionsProjectedCovered}/${s.instructionsTotal}</small>`, 'object code, projected · obj 9', 'jus', op),
      tile(`${unresolved}<small>/ ${s.gapsTotal}</small>`, 'object-code gaps unresolved', unresolved ? 'unc' : 'cov'),
      s.instructionsTotal ? tile(`${fmtPct(pct(s.instructionsCompilerGenerated, s.instructionsTotal))}<small>${s.instructionsCompilerGenerated}/${s.instructionsTotal}</small>`, 'instructions compiler-generated · obj 9 · ' + Object.entries(s.compilerGeneratedByOrigin || {}).map(([k, v]) => `${k} ${v}`).join(' · '), 'jus', pct(s.instructionsCompilerGenerated, s.instructionsTotal)) : null,
      hasMeasured() ? tile(`${fmtPct(pct(s.instructionsMeasuredCovered, s.instructionsTotal))}<small>${s.instructionsMeasuredCovered}/${s.instructionsTotal}</small>`, `object code, measured · ${S.ev.measured.format}`, 'cov', pct(s.instructionsMeasuredCovered, s.instructionsTotal)) : null,
      hasMeasured() ? tile(`${s.disagreements}`, 'projection ≠ trace (instructions)', s.disagreements ? 'jus' : 'cov') : null,
      hasMeasured() && s.outcomeEdgesTotal ? tile(`${fmtPct(pct(s.outcomeEdgesMeasured, s.outcomeEdgesTotal))}<small>${s.outcomeEdgesMeasured}/${s.outcomeEdgesTotal}</small>`, 'object branch outcomes, measured · CAST-17 route', s.outcomeEdgesMeasured === s.outcomeEdgesTotal ? 'cov' : 'unc', pct(s.outcomeEdgesMeasured, s.outcomeEdgesTotal)) : null,
      s.stackWorstCase != null ? tile(`${fmtB(s.stackWorstCase)}`, `stack worst case · ${sym(s.stackWorstSymbol).name.slice(0, 28)}`, s.stackUnbounded ? 'jus' : 'cov') : null,
      s.stackWorstCase != null ? tile(`${s.stackUnbounded}<small>/ ${S.ev.symbols.length} symbols</small>`, 'stack not bounded (recursion / indirect / dynamic)', s.stackUnbounded ? 'jus' : 'cov') : null,
      S.ev.globals.length ? tile(`${s.globals}<small>globals · ${s.dataRefs} refs</small>`, 'data coupling · obj 8', '') : null));
  renderObjectMcdcOverview(o);
  {
    const work = worklist();
    if (work.length) {
      const total = work.reduce((n, i) => n + i.closes, 0);
      const list = h('div', { class: 'worklist' });
      for (const item of work.slice(0, 8)) {
        list.append(h('div', { class: 'wl-item', ...activatable(() => navigate(`#/fn/${item.f.id}/${item.tab}`)) },
          h('span', { class: 'wl-score', title: 'how many open obligations one test could close here, at most' }, `closes ${item.closes}`),
          h('div', {},
            h('div', {}, h('b', { class: 'mono' }, item.f.name), h('span', { class: 'muted' }, ` L${item.line} — ${item.what}`)),
            h('div', { class: 'wl-next' }, '→ ', item.next))));
      }
      o.append(h('h2', {}, `What to test next — ${total} open obligation(s), best leverage first`), list);
      if (work.length > 8) list.append(h('div', { class: 'muted', style: 'padding:6px 2px' }, `… and ${work.length - 8} more. Unresolved gaps are reviewer work, not test work, and are not in this list.`));
    }
  }

  if (s.gapsTotal) {
    o.append(h('h2', {}, 'Gaps by kind (6.4.4.2.b — code not directly traceable to source)'));
    const t = h('table', { class: 'tbl' }, h('tr', {}, h('th', {}, 'kind'), h('th', {}, 'meaning'), h('th', {}, 'total'), h('th', {}, 'unresolved')));
    const meaning = {
      'predicated-decision': 'Source decision with no object-level branch (conditional select / merged / table)',
      'extra-object-branch': 'More conditional branches in object code than source branch regions on that line',
      'line-zero': 'Instructions DWARF attributes to line 0 (compiler-generated)',
      'no-source-line': 'Instructions with no line-table entry at all',
      'helper-call': 'Call outside the covered source set (libc, runtime, compiler helper)',
      'indirect-branch': 'Indirect branch or call: target set must be established by analysis',
      'not-instrumented': 'Maps to a source line with no coverage count',
      'shared-line': 'Block whose own source lines do not describe it (merged return / common epilogue): projected uncovered when reached only via a never-taken branch outcome, or covered when a block that ran must enter it — by inference, see the block note',
      'folded-call': 'Call written in the source with no call instruction and no inlined subroutine in the object code — evaluated away by the compiler',
      'no-coverage-record': 'Object code of a function the compiler gave no coverage record (a closure or lambda thunk): the count on its line is the enclosing function\'s, so whether this code ran is not established',
      'uncounted-variant': 'C++ constructor/destructor variant (C1, D1, deleting D0) with no coverage counter of its own: whether it ran is not established',
    };
    const unres = {};
    for (const f of S.ev.functions) for (const g of fnGaps(f)) if (!resFor(g.key)) unres[slug(g.kind)] = (unres[slug(g.kind)] || 0) + 1;
    for (const [k, n] of Object.entries(s.gapsByKind)) t.append(h('tr', {}, h('td', {}, h('span', { class: 'kind ' + k }, k)), h('td', {}, meaning[k] || ''), h('td', {}, n), h('td', { style: unres[k] ? 'color:var(--unc);font-weight:600' : 'color:var(--cov)' }, unres[k] || 0)));
    const cls = {}; const clsUn = {};
    for (const f of S.ev.functions) for (const g of fnGaps(f)) if (slug(g.kind) === 'helper-call') { const c = g.class || 'unknown'; cls[c] = (cls[c] || 0) + 1; if (!resFor(g.key)) clsUn[c] = (clsUn[c] || 0) + 1; }
    const clsMeaning = { 'runtime-check': 'compiler / runtime checks (panics, bounds, stack protector) — defensive structures', 'arith-helper': 'compiler-rt / libgcc arithmetic helpers', 'memory-helper': 'memcpy / memset family', 'core-lib': 'language core / std library code', 'libc': 'C library', 'project-uncovered': 'project code without coverage evidence in this export', unknown: 'unclassified' };
    for (const [k, n] of Object.entries(cls).sort((a, b) => b[1] - a[1])) t.append(h('tr', {}, h('td', { style: 'padding-left:24px' }, h('span', { class: 'kind cls-' + k }, k)), h('td', {}, 'helper-call · ' + (clsMeaning[k] || '')), h('td', {}, n), h('td', { style: clsUn[k] ? 'color:var(--unc);font-weight:600' : 'color:var(--cov)' }, clsUn[k] || 0)));
    o.append(t);
  }

  o.append(h('h2', {}, 'Functions'));
  const t = h('table', { class: 'tbl nowrap' }, h('tr', {}, h('th', {}, 'function'), h('th', {}, 'file'), h('th', {}, 'requirements'), h('th', {}, 'calls'), h('th', {}, 'lines'), h('th', {}, ''), h('th', {}, 'branches'), h('th', {}, 'MC/DC'), h('th', {}, 'v(G)'), h('th', {}, 'object (proj.)'), h('th', {}, 'gaps')));
  for (const f of S.ev.functions) {
    const st = fnStats(f); const o2 = f.object;
    t.append(h('tr', { class: 'row', onclick: () => navigate(`#/fn/${f.id}`) },
      h('td', { class: 'mono' }, f.name), h('td', { class: 'mono muted' }, file(f.fileId).display + ':' + f.lineStart),
      h('td', {}, f.requirements.map(r => reqChip(r, { style: 'margin-right:4px' }))),
      unrecorded(f) ? h('td', { style: 'color:var(--jus)', title: 'no coverage record of its own: whether it ran is not established' }, 'no record') : h('td', { style: f.count ? '' : 'color:var(--unc);font-weight:600' }, f.count),
      h('td', {}, unrecorded(f) ? '—' : `${f.linesCovered}/${f.linesTotal}`), h('td', {}, h('div', { class: 'bar ' + (st.linesPct < 100 ? 'unc' : '') }, h('i', { style: `width:${st.linesPct ?? 0}%` }))),
      h('td', {}, st.br ? `${st.brc}/${st.br}` : '—'), h('td', {}, st.conds ? `${st.condc}/${st.conds}` : '—'),
      h('td', {}, f.complexity.cyclomaticObject ?? '—'),
      h('td', {}, o2 ? `${fnObjects(f).reduce((a, o) => a + o.instrProjectedCovered, 0)}/${fnObjects(f).reduce((a, o) => a + o.instrTotal, 0)}` : '—'),
      h('td', { style: st.unresolved ? 'color:var(--jus);font-weight:600' : '' }, st.gaps ? `${st.unresolved}/${st.gaps}` : '—')));
  }
  o.append(h('div', { class: 'scroll-x' }, t));

  {
    const fns = S.ev.functions.filter(f => f.object);
    const reviewed = fns.filter(f => s2oOf(f));
    const linesOf = f => f.linesTotal || 0;
    const instrOf = f => fnObjects(f).reduce((a, o) => a + o.instrTotal, 0);
    const totLines = fns.reduce((a, f) => a + linesOf(f), 0), revLines = reviewed.reduce((a, f) => a + linesOf(f), 0);
    const totInstr = fns.reduce((a, f) => a + instrOf(f), 0), revInstr = reviewed.reduce((a, f) => a + instrOf(f), 0);
    const byVerdict = {}; for (const f of reviewed) { const c = s2oOf(f).category; byVerdict[c] = (byVerdict[c] || 0) + 1; }
    const staleN = reviewed.filter(stale).length;
    o.append(h('h2', {}, 'Source-to-object traceability analysis — A-7 obj 9 (CAST-12 sample adequacy)'),
      h('div', { class: 'tiles' },
        tile(`${reviewed.length}<small>/ ${fns.length} functions</small>`, 'reviewed source ↔ object', reviewed.length === fns.length ? 'cov' : reviewed.length ? 'jus' : 'unc'),
        tile(`${fmtPct(pct(revLines, totLines))}<small>${revLines}/${totLines} lines</small>`, 'code base covered by the reviewed sample (≥ 10 % expected)', pct(revLines, totLines) >= 10 ? 'cov' : 'unc', pct(revLines, totLines)),
        tile(`${fmtPct(pct(revInstr, totInstr))}<small>${revInstr}/${totInstr} instr</small>`, 'object code covered by the reviewed sample', pct(revInstr, totInstr) >= 10 ? 'cov' : 'unc', pct(revInstr, totInstr)),
        tile(`${byVerdict.traceable || 0}<small> traceable · ${byVerdict.analysed || 0} analysed · ${byVerdict['not-traceable'] || 0} not</small>`, 'verdicts', byVerdict['not-traceable'] ? 'unc' : ''),
        S.ev.baseline ? tile(`${staleN}<small>/ ${reviewed.length} reviews</small>`, 'stale since baseline (4.4.2.c)', staleN ? 'unc' : 'cov') : null));
    // saved reviews that credit no function: each with the functions it may
    // be of, so none is lost and none is counted above (#22)
    const unmatched = s2oUnmatched();
    if (unmatched.length) o.append(h('div', { class: 'note' }, h('b', {}, `${unmatched.length} saved review${unmatched.length === 1 ? '' : 's'} match${unmatched.length === 1 ? 'es' : ''} no function`),
      ' and count for none. Each may be of the functions listed; redo the review on the right one.',
      h('ul', {}, unmatched.map(u => h('li', {}, h('span', { class: 'muted' }, u.key), ` (${u.r.category}${u.r.author ? ', ' + u.r.author : ''}): `,
        u.ids.length ? u.ids.map(fn).map(f => h('a', { class: 'lnk', style: 'margin-right:8px', onclick: () => navigate(`#/fn/${f.id}`) }, `${f.name} (L${f.lineStart})`)) : 'no function of its name is left',
        removeReviewButton(u.key))))));
    if (S.ev.changes) {
      // change impact: ticket -> functions -> requirements -> verification state
      const c = S.ev.changes;
      o.append(h('h2', {}, `Change impact (12.1.1) — ${c.commits.length} commit${c.commits.length === 1 ? '' : 's'} · ${c.tickets.length} ticket${c.tickets.length === 1 ? '' : 's'} · ${c.unticketed.length} unticketed`),
        h('div', { class: 'note', style: 'margin-bottom:8px' }, `History read at ${c.head.slice(0, 12)}${c.since ? ' since ' + c.since : ''}, following each function's line range with git log -L. Ticket patterns: ${c.patterns.join('  |  ')}`));
      freshnessBanner(o);
      const im = c.impact;
      if (c.tickets.length) {
        const t = h('table', { class: 'tbl nowrap' }, h('tr', {}, h('th', {}, 'ticket'), h('th', {}, 'commits'), h('th', {}, 'added'), h('th', {}, 'modified'), h('th', {}, 'deleted'), h('th', {}, 'files'), h('th', {}, 'requirements'), h('th', {}, 'unresolved gaps'), h('th', {}, 'not reviewed'), im ? h('th', {}, 'blockers') : null, im ? h('th', {}, 'obligations') : null));
        c.tickets.forEach((tk, ti) => {
          const fs = tk.functions.map(fn);
          const reqs = [...new Set(fs.flatMap(f => f.requirements))];
          const gaps = fs.reduce((a, f) => a + unresolvedGaps(f), 0);
          const unrev = fs.filter(f => !s2oOf(f)).length;
          const bt = im && im.byTicket.find(x => x.ticket === ti);
          const fnLinks = ids => (ids || []).map(fn).map(f => h('a', { class: 'lnk', style: 'margin-right:8px', onclick: () => navigate(`#/fn/${f.id}`) }, f.name));
          const untraced = (tk.files || []).filter(x => !x.functions);
          t.append(h('tr', {}, h('td', {}, h('b', {}, tk.id)),
            h('td', {}, tk.commits.map(i => h('span', { class: 'muted', title: c.commits[i].subject, style: 'margin-right:6px' }, c.commits[i].short.slice(0, 7)))),
            h('td', {}, fnLinks(tk.added)),
            h('td', {}, fnLinks(tk.modified)),
            h('td', { class: (tk.deleted || []).length ? 'bad' : '' }, (tk.deleted || []).map(i => h('code', { style: 'margin-right:6px', title: `${c.deleted[i].file}:${c.deleted[i].lineStart}-${c.deleted[i].lineEnd}` }, c.deleted[i].name))),
            h('td', { title: (tk.files || []).map(x => `${x.status} ${x.path}${x.functions ? '' : '  (no function in the evidence)'}`).join('\n') }, `${(tk.files || []).length}`, untraced.length ? h('span', { class: 'bad' }, ` · ${untraced.length} untraced`) : null),
            h('td', {}, reqs.map(r => h('span', { class: 'req', style: 'margin-right:4px' }, r))),
            h('td', { class: gaps ? 'bad' : 'ok' }, gaps), h('td', { class: unrev ? 'bad' : 'ok' }, unrev),
            im ? h('td', { class: bt && bt.blockers ? 'bad' : 'ok' }, bt ? bt.blockers : 0) : null,
            im ? h('td', {}, bt ? bt.obligations.length : 0) : null));
        });
        o.append(t);
      }
      if (im) {
        // the re-verification obligations: what the changes invalidate and what must be re-run
        const sev = im.bySeverity || {};
        o.append(h('div', { class: 'sub-h', style: 'margin-top:10px' }, `Re-verification obligations (${im.obligations.length}) — ${sev.blocker || 0} blocker · ${sev.major || 0} major · ${sev.advisory || 0} advisory${im.bounded ? '' : ' — whole history, no --since: every function with a commit counts as changed'}`));
        if (im.obligations.length) {
          // two rows per obligation: the four short columns on one line, the
          // sentence of detail beneath them. Reads the same at any pane width.
          const ot = h('table', { class: 'tbl' }, h('tr', {}, h('th', {}, 'severity'), h('th', {}, 'kind'), h('th', {}, 'function'), h('th', {}, 'target / key / requirement')));
          for (const ob of im.obligations.slice(0, 200)) {
            const f = ob.functionId != null ? fn(ob.functionId) : null; const tgt = ob.targetFunction != null ? fn(ob.targetFunction) : null;
            const nw = 'white-space:nowrap;border-bottom:none;padding-bottom:0';
            ot.append(h('tr', {},
              h('td', { style: nw }, h('span', { class: 'k ' + (ob.severity === 'blocker' ? 'bad' : ob.severity === 'major' ? 'jus' : 'muted'), style: 'font-weight:600' }, ob.severity)),
              h('td', { style: nw }, h('code', {}, ob.kind)),
              h('td', { style: nw }, f ? h('a', { class: 'lnk', onclick: () => navigate(`#/fn/${f.id}`) }, f.name) : ob.ticket != null ? h('b', {}, c.tickets[ob.ticket].id) : h('span', { class: 'muted' }, '—')),
              h('td', { style: nw }, tgt ? h('a', { class: 'lnk', onclick: () => navigate(`#/fn/${tgt.id}`) }, tgt.name) : ob.requirement ? h('span', { class: 'req' }, ob.requirement) : h('code', {}, ob.key || ob.file || ''))));
            ot.append(h('tr', {}, h('td', { colspan: 4, class: 'muted', style: 'font-size:11px;padding-top:0;white-space:normal' }, ob.detail)));
          }
          if (im.obligations.length > 200) ot.append(h('tr', {}, h('td', { colspan: 5, class: 'muted' }, `… ${im.obligations.length - 200} more — butterfly impact --json for all`)));
          o.append(ot);
        }
        // retests a Monarch run bound to this build already did (#18)
        if ((im.discharged || []).length) {
          o.append(h('div', { class: 'sub-h', style: 'margin-top:10px' }, `Discharged by Monarch (${im.discharged.length}) — every test citing the requirement passed, in a run bound to this build`));
          const dt = h('table', { class: 'tbl' }, h('tr', {}, h('th', {}, 'function'), h('th', {}, 'requirement'), h('th', {}, 'passing tests')));
          for (const d of im.discharged) {
            const f = fn(d.functionId);
            dt.append(h('tr', {},
              h('td', {}, f ? h('a', { class: 'lnk', onclick: () => navigate(`#/fn/${f.id}`) }, f.name) : '—'),
              h('td', {}, h('span', { class: 'req' }, d.requirement)),
              h('td', {}, h('code', {}, d.tests.join(', ')))));
          }
          o.append(dt);
        }
        for (const x of im.caveats || []) o.append(h('div', { class: 'note' }, x));
      } else {
        o.append(h('div', { class: 'note' }, 'No obligations computed yet: run `butterfly impact <evidence> --write` (or `butterfly changes`, which computes them).'));
      }
      if (c.unticketed.length) {
        o.append(h('div', { class: 'sub-h', style: 'margin-top:10px' }, `Commits with no ticket (${c.unticketed.length}) — code changed outside change control`));
        const u = h('table', { class: 'tbl nowrap' }, h('tr', {}, h('th', {}, 'commit'), h('th', {}, 'date'), h('th', {}, 'author'), h('th', {}, 'subject'), h('th', {}, 'functions')));
        for (const i of c.unticketed.slice(0, 50)) { const cm = c.commits[i]; u.append(h('tr', {}, h('td', {}, cm.short.slice(0, 7)), h('td', {}, cm.date.slice(0, 10)), h('td', {}, cm.author), h('td', {}, cm.subject), h('td', {}, cm.functions.length))); }
        if (c.unticketed.length > 50) u.append(h('tr', {}, h('td', { colspan: 5, class: 'muted' }, `… ${c.unticketed.length - 50} more`)));
        o.append(u);
      }
      for (const x of c.caveats.filter(x => /uncommitted|different checkout|could not be walked|not tracked|outside/.test(x))) o.append(h('div', { class: 'note', style: 'color:var(--unc)' }, x));
    }
    if (S.ev.baseline) {
      const b = S.ev.baseline;
      o.append(h('h3', { style: 'margin:14px 0 6px;font-size:12px' }, `Baseline ${b.path.split('/').pop()} · frozen ${new Date(b.createdUnix * 1000).toISOString().slice(0, 10)} · `, h('span', { style: b.status === 'matches' ? 'color:var(--cov)' : b.status === 'changed' ? 'color:var(--unc)' : 'color:var(--jus)' }, b.status)));
      if (b.differences.length) o.append(h('ul', { class: 'caveat-list' }, b.differences.map(d => h('li', {}, h('span', { class: 'kind ' + (d.invalidates ? 'no-source-line' : 'not-instrumented'), style: 'margin-right:6px' }, d.invalidates ? 'invalidates' : 'note'), h('b', {}, d.kind + ': '), d.detail))));
      else o.append(h('p', { class: 'muted' }, 'Compiler, options, target, constructs and every function fingerprint match the baseline: earlier analyses remain valid.'));
      const lists = [['source changed', b.functionsSourceChanged], ['object changed (same source)', b.functionsObjectChanged], ['added', b.functionsAdded], ['removed', b.functionsRemoved]].filter(([, l]) => l.length);
      if (lists.length) o.append(h('table', { class: 'tbl' }, lists.map(([k, l]) => h('tr', {}, h('td', { style: 'white-space:nowrap' }, k), h('td', { class: 'mono', style: 'font-size:11px' }, l.slice(0, 30).join(', ') + (l.length > 30 ? ` … +${l.length - 30}` : ''))))));
    } else o.append(h('p', { class: 'muted' }, 'No baseline: run `butterfly baseline evidence.json` once the analyses are done, keep the file under CM, and pass it (or drop it next to the artifacts as butterfly-baseline.json) on later ingests.'));
    // construct coverage of the sample
    const all = new Map();
    for (const f of fns) for (const k of Object.keys(f.constructs || {})) { if (!all.has(k)) all.set(k, { total: 0, reviewed: 0 }); all.get(k).total++; if (s2oOf(f)) all.get(k).reviewed++; }
    const t = h('table', { class: 'tbl' }, h('tr', {}, h('th', {}, 'construct'), h('th', {}, 'functions using it'), h('th', {}, 'reviewed functions using it'), h('th', {}, 'covered by sample')));
    for (const [k, v] of [...all.entries()].sort((a, b) => a[0].localeCompare(b[0]))) t.append(h('tr', {}, h('td', { class: 'mono' }, k), h('td', {}, v.total), h('td', {}, v.reviewed), h('td', { style: v.reviewed ? 'color:var(--cov)' : 'color:var(--unc);font-weight:600' }, v.reviewed ? '✓' : '✗ not yet')));
    o.append(t);
    // greedy suggestion: functions adding the most uncovered constructs
    const uncovered = new Set([...all.entries()].filter(([, v]) => !v.reviewed).map(([k]) => k));
    if (uncovered.size) {
      const sug = []; const left = new Set(uncovered);
      const cand = fns.filter(f => !s2oOf(f));
      while (left.size && sug.length < 6) {
        let best = null, bestGain = 0;
        for (const f of cand) { const gain = Object.keys(f.constructs || {}).filter(k => left.has(k)).length; if (gain > bestGain) { best = f; bestGain = gain; } }
        if (!best) break;
        sug.push([best, Object.keys(best.constructs).filter(k => left.has(k))]);
        for (const k of Object.keys(best.constructs)) left.delete(k);
      }
      o.append(h('p', { class: 'muted', style: 'margin:8px 0 4px' }, 'Suggested next reviews (greedy: most not-yet-covered constructs first):'),
        h('table', { class: 'tbl' }, sug.map(([f, ks]) => h('tr', { class: 'row', onclick: () => navigate(`#/fn/${f.id}/object`) }, h('td', { class: 'mono' }, f.name), h('td', {}, f.object ? `${f.object.instrTotal} instr` : ''), h('td', { class: 'mono muted' }, ks.join(' · '))))));
    }
  }
  if (S.ev.image) {
    const im = S.ev.image;
    o.append(h('h2', {}, `Image — ${im.format} ${im.arch} · ${im.path.split('/').pop()} (6.3.5 integration outputs)`));
    if (im.findings.length) o.append(h('ul', { class: 'caveat-list' }, im.findings.map(x => h('li', {}, x))));
    const st = h('table', { class: 'tbl' }, h('tr', {}, h('th', {}, 'section'), h('th', {}, 'address'), h('th', {}, 'size'), h('th', {}, 'flags'), h('th', {}, 'symbols'), h('th', {}, 'largest')));
    for (const sec of im.sections) st.append(h('tr', {}, h('td', { class: 'mono' }, sec.name), h('td', { class: 'mono' }, hex(sec.address)), h('td', {}, fmtB(sec.size)), h('td', { class: 'mono' }, sec.flags), h('td', {}, sec.symbols), h('td', { class: 'mono muted', style: 'font-size:11px' }, sec.largest.map(([n, b]) => `${n.slice(0, 36)} (${b})`).join(' · '))));
    const sg = h('table', { class: 'tbl', style: 'margin-top:8px' }, h('tr', {}, h('th', {}, 'segment'), h('th', {}, 'address'), h('th', {}, 'memory size'), h('th', {}, 'file size'), h('th', {}, 'flags')));
    for (const g of im.segments) sg.append(h('tr', {}, h('td', { class: 'mono' }, g.name), h('td', { class: 'mono' }, hex(g.address)), h('td', {}, fmtB(g.size)), h('td', {}, fmtB(g.fileSize)), h('td', { class: 'mono' }, g.flags)));
    o.append(st, sg);
    if (im.textSymbolsUncovered.length) {
      const ut = h('table', { class: 'tbl', style: 'margin-top:8px' }, h('tr', {}, h('th', {}, 'code in image without source-coverage evidence (largest first)'), h('th', {}, 'bytes'), h('th', {}, 'executed in trace')));
      for (const id of im.textSymbolsUncovered.slice(0, 25)) { const y = sym(id); ut.append(h('tr', {}, h('td', { class: 'mono' }, y.name), h('td', {}, y.size), h('td', {}, hasMeasured() ? (y.measured ? `${y.measured}×` : h('span', { style: 'color:var(--unc)' }, 'no')) : '—'))); }
      if (im.textSymbolsUncovered.length > 25) ut.append(h('tr', {}, h('td', { colspan: 3, class: 'muted' }, `… ${im.textSymbolsUncovered.length - 25} more`)));
      o.append(ut);
    }
  }
  if (S.ev.image && S.ev.image.deadCandidates) {
    const dc = S.ev.image.deadCandidates;
    const unreach = S.ev.functions.filter(f => f.object && f.object.unreachableBlocks.length);
    o.append(h('h2', {}, `Dead-code candidates — 6.4.4.3.c (${dc.length} unreferenced symbol${dc.length === 1 ? '' : 's'}, ${unreach.length} function${unreach.length === 1 ? '' : 's'} with unreachable blocks)`),
      h('div', { class: 'note', style: 'margin-bottom:8px' }, 'A symbol is a candidate when nothing in the image calls it directly, nothing takes its address (code or data tables), and it is not the entry point. Executed-in-trace candidates are reached by a path static analysis cannot see (interrupt vectors, indirect jumps, callers outside the image) — they are not dead, but the reaching mechanism must be identified. Remember the glossary exceptions: defensive structures and deactivated code are not dead code.'));
    if (dc.length) {
      const t = h('table', { class: 'tbl' }, h('tr', {}, h('th', {}, 'symbol'), h('th', {}, 'bytes'), h('th', {}, 'source coverage'), h('th', {}, 'trace'), h('th', {}, 'resolution'), h('th', {}, '')));
      for (const d of dc) {
        const r = resFor(d.key);
        t.append(h('tr', {}, h('td', { class: 'mono' }, d.functionId != null ? h('a', { class: 'lnk', onclick: () => navigate(`#/fn/${d.functionId}`) }, d.name) : d.name), h('td', {}, d.size),
          h('td', {}, d.count == null ? h('span', { class: 'muted' }, 'no coverage function') : d.count === 0 ? h('span', { style: 'color:var(--unc)' }, 'never executed') : `${d.count}×`),
          h('td', {}, d.measured == null ? '—' : d.measured === 0 ? h('span', { style: 'color:var(--unc)' }, 'never executed') : h('span', { style: 'color:var(--jus)' }, `executed (${d.measured}) — hidden reaching path`)),
          h('td', {}, r ? [h('b', { style: 'color:var(--jus)' }, r.category.toUpperCase()), ' ', r.justification] : h('span', { class: 'muted' }, 'unresolved')),
          h('td', {}, h('button', { class: 'ghost', style: 'padding:2px 8px', onclick: () => openResolution(d.key, `Dead-code candidate ${d.name}`, d.reasons.join(' · ')) }, r ? 'Edit' : 'Resolve'))));
      }
      o.append(t);
    }
    if (unreach.length) {
      o.append(h('table', { class: 'tbl', style: 'margin-top:8px' }, h('tr', {}, h('th', {}, 'function with unreachable block(s)'), h('th', {}, 'blocks'), h('th', {}, 'note')),
        unreach.map(f => h('tr', { class: 'row', onclick: () => navigate(`#/fn/${f.id}/flow`) }, h('td', { class: 'mono' }, f.name), h('td', { class: 'mono' }, f.object.unreachableBlocks.map(b => 'B' + b).join(', ')), h('td', { class: 'muted' }, 'no incoming edge inside the function: trap after a no-return call, jump-table target, or genuinely unreachable')))));
    }
  }
  if (S.ev.symbols.length) {
    o.append(h('h2', {}, 'Stack — deepest chains (6.3.4.f)'));
    const top = [...S.ev.symbols].filter(y => y.stack.worstCase != null).sort((a, b) => b.stack.worstCase - a.stack.worstCase).slice(0, 12);
    const t = h('table', { class: 'tbl' }, h('tr', {}, h('th', {}, 'symbol'), h('th', {}, 'own frame'), h('th', {}, 'worst case'), h('th', {}, 'depth'), h('th', {}, 'bounded')));
    for (const y of top) t.append(h('tr', { class: y.functionId != null ? 'row' : '', onclick: y.functionId != null ? () => navigate(`#/fn/${y.functionId}/stack`) : null }, h('td', { class: 'mono' }, y.name), h('td', {}, fmtB(y.frame.bytes)), h('td', {}, fmtB(y.stack.worstCase)), h('td', {}, y.stack.depth), h('td', { style: y.stack.bounded ? 'color:var(--cov)' : 'color:var(--jus)' }, y.stack.bounded ? 'yes' : y.stack.reason)));
    o.append(t);
  }
  if (S.ev.globals.length) {
    o.append(h('h2', {}, 'Data coupling — globals and their accessors (A-7 obj 8)'));
    const t = h('table', { class: 'tbl' }, h('tr', {}, h('th', {}, 'global'), h('th', {}, 'section'), h('th', {}, 'size'), h('th', {}, 'readers'), h('th', {}, 'writers'), h('th', {}, 'address taken by')));
    for (const g of S.ev.globals) t.append(h('tr', {}, h('td', { class: 'mono' }, g.name), h('td', { class: 'mono muted' }, g.section), h('td', {}, g.size), h('td', {}, accessorList(g.readerSymbols, false)), h('td', {}, accessorList(g.writerSymbols, false)), h('td', {}, accessorList(g.addressTakerSymbols, false))));
    o.append(t);
  }
  const pv = S.ev.provenance;
  o.append(h('h2', {}, 'Build & provenance'));
  const dl = h('dl', { class: 'kv' });
  const kv = (k, v) => dl.append(h('dt', {}, k), h('dd', {}, v));
  kv('tool', `${pv.tool} ${pv.toolVersion} — ${toolBuild(pv)}`);
  for (const [k, v] of Object.entries(pv.buildInfo)) kv(k, v);
  kv('object', `${pv.objectFormat} ${pv.arch}`);
  kv('inputs', `${pv.inputs.length} artifacts hashed — see Provenance`);
  o.append(dl, h('h2', {}, 'Caveats'), h('ul', { class: 'caveat-list' }, pv.caveats.map(c => h('li', {}, c))),
    h('p', { class: 'muted', style: 'margin-top:20px' }, 'Keys: ', h('kbd', {}, '/'), ' search · ', h('kbd', {}, 'j'), '/', h('kbd', {}, 'k'), ' next/prev function · ', h('kbd', {}, '1'), '–', h('kbd', {}, '9'), ', ', h('kbd', {}, '0'), ' tabs · ', h('kbd', {}, 'f'), ' function ⇄ file view · ', h('kbd', {}, ']'), '/', h('kbd', {}, '['), ' next/prev uncovered region (file view) · ', h('kbd', {}, 'Esc'), ' close'));
  c.append(o);
}
const slug = k => k.replace(/[A-Z]/g, m => '-' + m.toLowerCase());

/* ---------------- file view ---------------- */
function fileFns(fileId) { return file(fileId).functionIds.map(fn); }
function fnAtLine(fileId, ln) { return fileFns(fileId).find(f => ln >= f.lineStart && ln <= f.lineEnd) || null; }
/* per-line facts for a file: branches, decisions, gaps, inferred, density, tags */
function fileIndex(fileId) {
  const fl = file(fileId); const n = fl.text.length;
  const ix = { branches: new Map(), decisions: new Map(), gaps: new Map(), inferred: new Set(), density: new Array(n + 1).fill(0), tags: new Map(), changed: new Set(), gen: new Array(n + 1).fill(0) };
  const b = S.ev.baseline;
  for (const f of fileFns(fileId)) {
    for (const br of f.branches) { if (!ix.branches.has(br.line)) ix.branches.set(br.line, []); ix.branches.get(br.line).push([f, br]); }
    f.decisions.forEach((d, i) => { if (!ix.decisions.has(d.line)) ix.decisions.set(d.line, []); ix.decisions.get(d.line).push([f, d, i]); });
    for (const r of f.requirements) for (let l = f.lineStart; l <= f.lineEnd; l++) { if (!ix.tags.has(l)) ix.tags.set(l, new Set()); ix.tags.get(l).add(r); }
    for (const [l, rs] of Object.entries(f.lineRequirements || {})) { if (!ix.tags.has(+l)) ix.tags.set(+l, new Set()); for (const r of rs) ix.tags.get(+l).add(r); }
    if (b && (b.functionsSourceChanged.includes(f.name) || b.functionsObjectChanged.includes(f.name))) for (let l = f.lineStart; l <= f.lineEnd; l++) ix.changed.add(l);
    for (const g of fnGaps(f)) if (g.line) { if (!ix.gaps.has(g.line)) ix.gaps.set(g.line, []); ix.gaps.get(g.line).push([f, g]); }
    for (const blk of fnObjects(f).flatMap(o => o.blocks)) {
      if (blk.note) for (const l of [...blk.lines, ...(blk.inferredLines || [])]) ix.inferred.add(l);
      for (const i of blk.instrs) if (i.line && insFileId(f, i) === fileId && i.line <= n) { ix.density[i.line]++; if (i.origin && !i.origin.startsWith('inlined:')) ix.gen[i.line]++; }
    }
  }
  return ix;
}
function renderFile(fileId, gotoLine) {
  const fl = file(fileId); const c = $('#content'); c.innerHTML = '';
  const fns = fileFns(fileId); const ix = fileIndex(fileId); S.fileIx = ix;
  const stats = fns.map(fnStats);
  const unresolved = fns.reduce((a, f) => a + unresolvedGaps(f), 0);
  const gapsTotal = fns.reduce((a, f) => a + fnGaps(f).length, 0);
  const reviewed = fns.filter(f => f.object && s2oOf(f)).length, staleN = fns.filter(f => f.object && s2oOf(f) && stale(f)).length;
  const gen = fns.reduce((a, f) => a + (f.object ? objTotals(f).compilerGeneratedTotal : 0), 0);
  const instr = fns.reduce((a, f) => a + (f.object ? objTotals(f).instrTotal : 0), 0);
  const br = stats.reduce((a, s) => a + s.br, 0), brc = stats.reduce((a, s) => a + s.brc, 0);
  const conds = stats.reduce((a, s) => a + s.conds, 0), condc = stats.reduce((a, s) => a + s.condc, 0);
  const dead = (S.ev.image ? S.ev.image.deadCandidates : []).filter(d => d.functionId != null && fn(d.functionId).fileId === fileId);
  // the file view has no tabs to open, so its boxes carry the `?` alone; the
  // same numbers become clickable once you are inside a function
  const metric = (v, label, cls, help) => metricBox(v, label, cls, help, null);
  const head = h('div', { class: 'fn-head' },
    h('h1', {}, fl.display), h('span', { class: 'loc' }, `${fl.text.length} lines · ${fns.length} functions · sha256 ${fl.sha256.slice(0, 12)}…`),
    h('div', { class: 'metrics' },
      metric(fmtPct(pct(fl.linesCovered, fl.linesTotal)), 'lines', fl.linesCovered === fl.linesTotal ? 'cov' : 'unc', 'lines'),
      metric(br ? `${brc}/${br}` : '—', 'outcomes', br ? (brc === br ? 'cov' : 'unc') : '', 'outcomes'),
      metric(conds ? `${condc}/${conds}` : '—', 'MC/DC', conds ? (condc === conds ? 'cov' : 'unc') : '', 'mcdc'),
      metric(gapsTotal ? `${unresolved}/${gapsTotal}` : '0', 'gaps', unresolved ? 'jus' : '', 'gaps'),
      metric(instr ? `${gen}/${instr}` : '—', 'generated', 'jus', 'generated'),
      metric(`${reviewed}/${fns.filter(f => f.object).length}`, 'reviewed', staleN ? 'unc' : reviewed ? 'cov' : '', 'reviewed'),
      dead.length ? metric(dead.length, 'dead cand.', 'unc', 'dead') : null),
    h('div', { class: 'seg', title: 'coverage overlay' },
      h('button', { class: S.mode === 'plain' ? 'on' : '', onclick: () => { setMode('plain'); renderFile(fileId); } }, 'No coverage'),
      h('button', { class: S.mode === 'projected' ? 'on' : '', onclick: () => { setMode('projected'); renderFile(fileId); } }, 'Projected'),
      hasMeasured() ? h('button', { class: S.mode === 'measured' ? 'on' : '', onclick: () => { setMode('measured'); renderFile(fileId); } }, 'Measured') : null));
  const left = h('div', { class: 'pane' }); const right = h('div', { class: 'pane' });
  c.append(head, h('div', { class: 'panes' }, left, right));
  renderFileDashboard(left, fileId, ix, fns, stats, dead);
  renderFileSource(right, fileId, ix, fns, gotoLine);
}

function renderFileDashboard(pane, fileId, ix, fns, stats, dead) {
  const body = h('div', { class: 'pane-body' }); const wrap = h('div', { class: 'stack' });
  // functions by risk
  const risk = f => { const st = fnStats(f); return (f.linesTotal ? (1 - (st.linesPct ?? 0) / 100) : 0) * 10 + unresolvedGaps(f) * 2 + (f.object && !s2oOf(f) ? 3 : 0) + (f.object && stale(f) ? 5 : 0) + (f.count === 0 ? 4 : 0); };
  const sorted = [...fns].sort((a, b) => risk(b) - risk(a));
  const t = h('table', { class: 'mat', style: 'width:100%' }, h('tr', {}, h('th', {}, 'function (by risk)'), h('th', {}, 'lines'), h('th', {}, 'gaps'), h('th', {}, 'review'), h('th', {}, 'v(G)')));
  for (const f of sorted) {
    const st = fnStats(f); const r = s2oOf(f);
    t.append(h('tr', { class: 'frow', style: 'cursor:pointer', title: 'click: open the function view (hover-scroll can be switched on above)',
      onmouseenter: () => { if (S.hoverFn) revealFunction(f); }, onclick: () => navigate(`#/fn/${f.id}`) },
      h('td', { class: 'mono' }, f.name, unrecorded(f) ? h('span', { class: 'badge amber', style: 'margin-left:6px', title: 'no coverage record of its own' }, 'no record') : f.count === 0 ? h('span', { class: 'badge red', style: 'margin-left:6px' }, '0×') : null),
      h('td', { style: st.linesPct != null && st.linesPct < 100 ? 'color:var(--unc)' : 'color:var(--cov)' }, f.linesTotal ? `${f.linesCovered}/${f.linesTotal}` : '—'),
      h('td', { style: st.unresolved ? 'color:var(--jus);font-weight:600' : '' }, st.gaps ? `${st.unresolved}/${st.gaps}` : '—'),
      h('td', {}, !f.object ? h('span', { class: 'muted' }, 'no object') : !r ? h('span', { style: 'color:var(--jus)' }, 'not reviewed') : stale(f) ? h('span', { style: 'color:var(--unc)' }, 'STALE') : h('span', { style: r.category === 'not-traceable' ? 'color:var(--unc)' : 'color:var(--cov)' }, r.category)),
      h('td', {}, f.complexity.cyclomaticObject ?? '—')));
  }
  wrap.append(h('div', { class: 'sub-h' }, 'Functions'), t);
  // requirement lens
  const tagFns = new Map();
  for (const f of fns) { for (const r of f.requirements) { if (!tagFns.has(r)) tagFns.set(r, new Set()); tagFns.get(r).add(f.id); } for (const rs of Object.values(f.lineRequirements || {})) for (const r of rs) { if (!tagFns.has(r)) tagFns.set(r, new Set()); tagFns.get(r).add(f.id); } }
  if (tagFns.size) {
    const rt = h('table', { class: 'mat', style: 'width:100%' }, h('tr', {}, h('th', {}, 'requirement'), h('th', {}, 'functions'), h('th', {}, 'lines'), h('th', {}, 'outcomes'), h('th', {}, 'gaps')));
    for (const [tag, ids] of [...tagFns.entries()].sort((a, b) => a[0].localeCompare(b[0]))) {
      const fs = [...ids].map(fn);
      // lines belonging to this tag: whole function if function-level, else the tagged lines
      let lt = 0, lc = 0, bt = 0, bc = 0, g = 0;
      for (const f of fs) {
        const lineLevel = Object.entries(f.lineRequirements || {}).filter(([, rs]) => rs.includes(tag)).map(([l]) => +l);
        const lines = f.requirements.includes(tag) ? Array.from({ length: f.lineEnd - f.lineStart + 1 }, (_, i) => f.lineStart + i) : lineLevel;
        for (const l of lines) { const cnt = lineCount(f.fileId, l); if (cnt != null) { lt++; if (cnt > 0) lc++; } }
        for (const b of f.branches) if (lines.includes(b.line)) { bt += 2; bc += (b.trueCount > 0) + (b.falseCount > 0); }
        for (const gp of fnGaps(f)) if (gp.line && lines.includes(gp.line) && !resFor(gp.key)) g++;
      }
      const firstLine = Math.min(...fs.map(f => f.requirements.includes(tag) ? f.lineStart : Math.min(...Object.entries(f.lineRequirements || {}).filter(([, rs]) => rs.includes(tag)).map(([l]) => +l))));
      rt.append(h('tr', { class: 'frow' + (S.lens === tag ? ' lens-on' : ''), style: 'cursor:pointer', title: 'click: highlight every line implementing this requirement (hover-scroll can be switched on above)',
        onmouseenter: () => { if (S.hoverReq) revealLine(firstLine); },
        onclick: e => { S.lens = S.lens === tag ? null : tag; pane.querySelectorAll('tr.lens-on').forEach(x => x.classList.remove('lens-on')); if (S.lens) e.currentTarget.classList.add('lens-on'); applyLens(fileId, firstLine); } },
        h('td', {}, h('span', { class: 'req' }, tag)), h('td', { class: 'mono', style: 'font-size:11px' }, fs.map(f => f.name).join(', ')),
        h('td', { style: lc === lt ? 'color:var(--cov)' : 'color:var(--unc)' }, `${lc}/${lt}`), h('td', { style: bt && bc < bt ? 'color:var(--unc)' : '' }, bt ? `${bc}/${bt}` : '—'), h('td', { style: g ? 'color:var(--jus);font-weight:600' : '' }, g)));
    }
    wrap.append(h('div', { class: 'sub-h' }, 'Requirement lens — click a requirement to highlight its implementation'), rt);
  }
  // coupling with other files
  const out = new Map(), inn = new Map(), globs = new Map();
  for (const f of fns) {
    for (const e of f.callees) if (e.functionId != null && fn(e.functionId).fileId !== fileId) { const d = file(fn(e.functionId).fileId).display; if (!out.has(d)) out.set(d, new Set()); out.get(d).add(`${f.name} → ${fn(e.functionId).name}`); }
    for (const e of f.callers) if (e.functionId != null && fn(e.functionId).fileId !== fileId) { const d = file(fn(e.functionId).fileId).display; if (!inn.has(d)) inn.set(d, new Set()); inn.get(d).add(`${fn(e.functionId).name} → ${f.name}`); }
    for (const d of (f.dataRefs || [])) { const g = glob(d.globalId); const others = [...g.readers, ...g.writers, ...g.addressTakers].filter(id => fn(id).fileId !== fileId); if (others.length) { if (!globs.has(g.name)) globs.set(g.name, new Set()); for (const o of others) globs.get(g.name).add(file(fn(o).fileId).display); } }
  }
  if (out.size || inn.size || globs.size) {
    const ct = h('table', { class: 'mat', style: 'width:100%' }, h('tr', {}, h('th', {}, 'coupling'), h('th', {}, 'with'), h('th', {}, 'edges')));
    for (const [d, es] of out) ct.append(h('tr', {}, h('td', {}, 'calls into'), h('td', { class: 'mono' }, d), h('td', { class: 'mono muted', style: 'font-size:11px' }, [...es].slice(0, 6).join(' · ') + (es.size > 6 ? ` · +${es.size - 6}` : ''))));
    for (const [d, es] of inn) ct.append(h('tr', {}, h('td', {}, 'called from'), h('td', { class: 'mono' }, d), h('td', { class: 'mono muted', style: 'font-size:11px' }, [...es].slice(0, 6).join(' · ') + (es.size > 6 ? ` · +${es.size - 6}` : ''))));
    for (const [g, ds] of globs) ct.append(h('tr', {}, h('td', {}, 'shares global'), h('td', { class: 'mono' }, g), h('td', { class: 'mono muted', style: 'font-size:11px' }, [...ds].join(' · '))));
    wrap.append(h('div', { class: 'sub-h' }, 'Coupling with other files (A-7 obj 8 / 6.3.4.b)'), ct);
  }
  if (dead.length) wrap.append(h('div', { class: 'sub-h' }, 'Dead-code candidates in this file'), h('div', { class: 'mono', style: 'padding:4px 8px;font-size:12px' }, dead.map(d => h('div', {}, h('a', { class: 'lnk', onclick: () => navigate(`#/fn/${d.functionId}`) }, d.name), ` · ${d.size} B · ${d.count === 0 ? 'never executed' : d.count + '×'}`))));
  if (S.ev.baseline && ix.changed.size) wrap.append(h('div', { class: 'note' }, `${ix.changed.size} line(s) belong to functions changed since the baseline — marked ∆ in the gutter.`));
  body.append(wrap); pane.append(h('div', { class: 'pane-tools' }, h('span', {}, 'File dashboard'),
    h('label', { title: 'hovering a function row scrolls the source to it' }, h('input', { type: 'checkbox', checked: S.hoverFn || null, onchange: e => { S.hoverFn = e.target.checked; localStorage.setItem('sl-hover-fn', S.hoverFn ? '1' : '0'); } }), ' hover-scroll functions'),
    h('label', { title: 'hovering a requirement row scrolls the source to its implementation' }, h('input', { type: 'checkbox', checked: S.hoverReq || null, onchange: e => { S.hoverReq = e.target.checked; localStorage.setItem('sl-hover-req', S.hoverReq ? '1' : '0'); } }), ' hover-scroll requirements'),
    h('span', { class: 'muted hint', style: 'margin-left:auto' }, 'f = back to function · ] / [ = next / previous uncovered region')), body);
}

function renderFileSource(pane, fileId, ix, fns, gotoLine) {
  const fl = file(fileId); const n = fl.text.length;
  const tools = h('div', { class: 'pane-tools' }, h('span', {}, 'Source'),
    h('label', { title: 'sticky headers at each function with coverage, gaps, review state and tags (off = plain source)' }, h('input', { type: 'checkbox', checked: S.fnHeaders || null, onchange: e => { S.fnHeaders = e.target.checked; localStorage.setItem('sl-fnhdr', S.fnHeaders ? '1' : '0'); renderFile(fileId); } }), ' function headers'),
    h('label', { title: 'all lines · findings only (uncovered, partly covered, gaps, decisions, inferred, changed) · uncovered and partly covered only' }, 'show ', h('select', { onchange: e => { S.fold = e.target.value; localStorage.setItem('sl-fold', S.fold); renderFile(fileId); } },
      h('option', { value: 'all', selected: S.fold === 'all' || null }, 'all lines'),
      h('option', { value: 'findings', selected: S.fold === 'findings' || null }, 'findings only'),
      h('option', { value: 'uncovered', selected: S.fold === 'uncovered' || null }, 'uncovered only'))),
    h('label', {}, h('input', { type: 'checkbox', checked: S.density || null, onchange: e => { S.density = e.target.checked; renderFile(fileId); } }), ' instructions / line'),
    h('span', { class: 'muted hint', style: 'margin-left:auto' }, 'strip on the right = whole file · click to jump'));
  const body = h('div', { class: 'src-scroll' });
  const shell = h('div', { class: 'pane-body file-body' }, body);
  const t = h('table', { class: 'src' + (plainMode() ? ' plain' : '') });
  const fnStart = new Map(fns.map(f => [f.lineStart, f]));
  // folding looks at the coverage *data*, not the overlay: an uncovered line is
  // a finding even when the view is in "No coverage" mode
  // A line that ran but holds a statement that did not is work still to do,
  // so "uncovered only" shows it too -- somebody filtering for what is left
  // is not helped by hiding a return that never executed (#74).
  const uncovered = ln => fnAtLine(fileId, ln) && (lineCount(fileId, ln) === 0 || lineIsPartial(fileId, ln));
  const finding = S.fold === 'uncovered'
    ? ln => uncovered(ln) || (S.lens && ix.tags.get(ln)?.has(S.lens))
    : ln => uncovered(ln) || ix.gaps.has(ln) || ix.inferred.has(ln) || ix.branches.has(ln) || ix.decisions.has(ln) || (S.fnHeaders && fnStart.has(ln)) || ix.changed.has(ln) || (S.lens && ix.tags.get(ln)?.has(S.lens));
  const interesting = ln => finding(ln) || finding(ln - 1) || finding(ln + 1); // one line of context each side
  const maxD = Math.max(1, ...ix.density);
  let ln = 1;
  while (ln <= n) {
    if (S.fold !== 'all') {
      // collapse a run of >= 4 uninteresting lines
      let e = ln; while (e <= n && !interesting(e)) e++;
      if (e - ln >= 4) {
        const from = ln, to = e - 1;
        const row = h('tr', { class: 'fold' }, h('td', { colspan: 5, onclick: () => { row.replaceWith(...Array.from({ length: to - from + 1 }, (_, i) => lineRow(from + i))); } }, `… ${to - from + 1} lines ${S.fold === 'uncovered' ? 'covered or not instrumented' : 'without findings'} — click to expand …`));
        t.append(row); ln = e; continue;
      }
    }
    t.append(lineRow(ln)); ln++;
  }
  function lineRow(ln) {
    const f = fnAtLine(fileId, ln);
    const frag = document.createDocumentFragment();
    if (S.fnHeaders && fnStart.has(ln)) {
      // optional sticky header: name, range, tags, and the per-function facts
      const ff = fnStart.get(ln); const st = fnStats(ff); const r = ff.object ? s2oOf(ff) : null;
      frag.append(h('tr', { class: 'fnhdr' }, h('td', { colspan: 5 },
        h('a', { class: 'lnk mono', style: 'font-weight:600', onclick: () => navigate(`#/fn/${ff.id}`) }, ff.name),
        h('span', { class: 'muted' }, ` · L${ff.lineStart}–${ff.lineEnd}`),
        plainMode() ? null : [h('span', { class: 'muted' }, ' · '), h('span', { style: st.linesPct === 100 ? 'color:var(--cov)' : 'color:var(--unc)' }, fmtPct(st.linesPct)), st.conds ? h('span', { class: 'muted' }, ` · MC/DC ${st.condc}/${st.conds}`) : null],
        st.gaps ? h('span', { style: st.unresolved ? 'color:var(--jus)' : 'color:var(--fg-2)' }, ` · gaps ${st.unresolved}/${st.gaps}`) : null,
        ff.object ? h('span', { class: 'muted' }, ` · v(G) ${ff.complexity.cyclomaticObject ?? '—'} · `) : h('span', { class: 'muted' }, ' · no object code'),
        ff.object ? h('span', { style: !r ? 'color:var(--jus)' : stale(ff) ? 'color:var(--unc)' : 'color:var(--cov)' }, !r ? 'not reviewed' : stale(ff) ? 'review STALE' : `reviewed: ${r.category}`) : null,
        ff.requirements.map(q => reqChip(q, { style: 'margin-left:6px' })))));
    }
    const stt = f ? lineStatus(fileId, ln) : 'none'; const cnt = lineCount(fileId, ln);
    const tr = h('tr', { class: 'l ' + stt + (S.lens && ix.tags.get(ln)?.has(S.lens) ? ' lens' : ''), 'data-line': ln, onclick: () => { if (f) navigate(`#/fn/${f.id}`); } });
    const lnCell = h('td', { class: 'ln' }, ln, ix.changed.has(ln) ? h('span', { class: 'delta', title: 'function changed since baseline' }, '∆') : null);
    if (f && (stt === 'unc' || stt === 'jus')) { lnCell.title = 'Resolve this uncovered line'; lnCell.onclick = e => { e.stopPropagation(); openResolution(lineKey(fileId, ln), `Uncovered line ${ln}`, `${fl.display}:${ln}  ${fl.text[ln - 1].trim()}`); }; }
    tr.append(lnCell, h('td', { class: 'ct' }, cnt == null ? '' : cnt));
    if (S.density) { const d = ix.density[ln] || 0; tr.append(h('td', { class: 'dens', title: `${d} instruction(s) attributed to this line${ix.gen[ln] ? `, ${ix.gen[ln]} compiler-generated` : ''}` }, d ? h('span', { class: 'dbar' }, h('i', { style: `width:${Math.max(4, 100 * d / maxD)}%` }), h('b', {}, d)) : h('span', { class: 'muted', style: 'font-size:10px' }, f && cnt != null ? '0' : ''))); }
    else tr.append(h('td', { class: 'dens', style: 'width:0;padding:0' }));
    const codeTd = h('td', { class: 'code', html: highlight(fl.text[ln - 1] || '') });
    for (const [ff, g] of (ix.gaps.get(ln) || [])) codeTd.append(h('span', { class: 'gapmark' + (resFor(g.key) ? ' res' : ''), style: 'margin-left:8px', title: `${slug(g.kind)}: ${g.description}`, onclick: e => { e.stopPropagation(); S.focusGap = g.key; navigate(`#/fn/${ff.id}/gaps`); } }, '▲'));
    if (ix.inferred.has(ln)) codeTd.append(h('span', { class: 'badge amber', style: 'margin-left:8px;font-size:9px' }, 'inferred'));
    for (const r of ((f && f.lineRequirements || {})[ln] || [])) codeTd.append(reqChip(r, { style: 'margin-left:8px;font-size:10px' }));
    tr.append(codeTd);
    frag.append(tr);
    const brs = ix.branches.get(ln), decs = ix.decisions.get(ln);
    if ((brs || decs) && !plainMode()) {
      const ann = h('div', { class: 'ann-row' });
      for (const [ff, d, i] of decs || []) ann.append(h('span', { class: 'bchip dec', onclick: () => navigate(`#/fn/${ff.id}/mcdc`) }, 'MC/DC', h('span', { class: 'o ' + (d.mcdcCovered ? 'cov' : 'unc') }, `${d.conditions.filter(c => c.independenceCovered).length}/${d.conditions.length}`), `T ${d.trueCount} · F ${d.falseCount}`));
      for (const [ff, b] of brs || []) {
        const [bk0, bk1] = outcomeKeys(b), [bl0, bl1] = outcomeLabels(b);
        const short = l => (l === 'true' ? 'T' : l === 'false' ? 'F' : l === 'outcome A' ? 'A' : 'B');
        ann.append(h('span', { class: 'bchip', title: dirKnown(b) ? null : 'gcov reports a CFG edge, not the polarity of the condition, so these are the two outcomes rather than true and false' }, `${branchSite(b)}`,
          h('span', { class: 'o ' + (b.trueCount ? 'cov' : resFor(branchKey(ff.id, b, bk0)) ? 'jus' : 'unc'), title: bl0 }, `${short(bl0)} ${b.trueCount}`),
          h('span', { class: 'o ' + (b.falseCount ? 'cov' : resFor(branchKey(ff.id, b, bk1)) ? 'jus' : 'unc'), title: bl1 }, `${short(bl1)} ${b.falseCount}`)));
      }
      frag.append(h('tr', { class: 'ann' }, h('td', { colspan: 5 }, ann)));
    }
    return frag;
  }
  body.append(t);
  // minimap: a sibling column of the scroll area, never scrolls itself
  const mm = h('canvas', { class: 'minimap', title: 'whole file: green covered · striped partly covered · red uncovered · amber gap · purple inferred · click to jump' });
  shell.append(mm);
  pane.append(tools, shell);
  const paint = () => {
    const H = shell.clientHeight; if (H <= 0) return; mm.width = 14; mm.height = H; mm.style.height = H + 'px';
    const g = mm.getContext('2d'); g.clearRect(0, 0, 14, H);
    const css = k => getComputedStyle(document.documentElement).getPropertyValue(k).trim();
    const col = { cov: css('--cov'), unc: css('--unc'), jus: css('--jus'), unk: css('--line-2'), part: css('--jus') };
    const scale = H / n;
    for (let l = 1; l <= n; l++) {
      const st = fnAtLine(fileId, l) ? lineStatus(fileId, l) : 'none';
      const y = (l - 1) * scale, hh = Math.max(1, scale);
      if (st === 'cov' || st === 'unc' || st === 'jus') { g.fillStyle = col[st]; g.fillRect(0, y, 8, hh); }
      // Partly covered: half the width in the same amber the row uses, so the
      // strip does not show a gap where the source pane shows a finding.
      if (st === 'part') { g.fillStyle = col.cov; g.fillRect(0, y, 8, hh); g.fillStyle = col.part; g.fillRect(0, y, 4, hh); }
      if (ix.gaps.has(l)) { g.fillStyle = col.jus; g.fillRect(9, y, 5, Math.max(1.5, hh)); }
      if (ix.inferred.has(l)) { g.fillStyle = css('--accent-2'); g.fillRect(9, y, 5, Math.max(1.5, hh)); }
      if (S.lens && ix.tags.get(l)?.has(S.lens)) { g.fillStyle = css('--accent'); g.fillRect(0, y, 2, Math.max(1, hh)); }
    }
    // viewport indicator
    const rows = body.querySelectorAll('tr.l'); if (!rows.length) return;
    const first = [...rows].find(r => r.getBoundingClientRect().bottom > body.getBoundingClientRect().top);
    const last = [...rows].reverse().find(r => r.getBoundingClientRect().top < body.getBoundingClientRect().bottom);
    if (first && last) { g.strokeStyle = css('--fg-2'); g.lineWidth = 1; g.strokeRect(0.5, (+first.dataset.line - 1) * scale + 0.5, 13, Math.max(3, (+last.dataset.line - +first.dataset.line + 1) * scale)); }
  };
  mm.onclick = e => { const l = Math.max(1, Math.min(n, Math.round(e.offsetY / (mm.height / n)))); const row = body.querySelector(`tr[data-line="${l}"]`) || [...body.querySelectorAll('tr.l')].find(r => +r.dataset.line >= l); if (row) row.scrollIntoView({ block: 'center' }); };
  shell._paint = paint;
  body.addEventListener('scroll', () => requestAnimationFrame(paint));
  setTimeout(() => { paint(); if (gotoLine) { const row = body.querySelector(`tr[data-line="${gotoLine}"]`); if (row) { row.scrollIntoView({ block: 'center' }); row.classList.add('sel'); } } }, 0);
  new ResizeObserver(() => paint()).observe(shell);
}
function applyLens(fileId, firstLine) {
  const body = $('#content .src-scroll'); const ix = S.fileIx; if (!body || !ix) { renderFile(fileId); return; }
  for (const tr of body.querySelectorAll('tr.l')) { const ln = +tr.dataset.line; tr.classList.toggle('lens', !!(S.lens && ix.tags.get(ln)?.has(S.lens))); }
  // a fold may hide the first line: expand it
  if (S.lens && firstLine && !body.querySelector(`tr[data-line="${firstLine}"]`)) for (const fold of body.querySelectorAll('tr.fold')) { fold.querySelector('td').click(); if (body.querySelector(`tr[data-line="${firstLine}"]`)) break; }
  const shell = body.parentElement; if (shell && shell._paint) shell._paint();
  if (S.lens && firstLine) { const f = fnAtLine(fileId, firstLine); if (f && f.lineStart === firstLine) revealFunction(f); else revealLine(firstLine); }
}
/* scroll the file source so line `ln` sits just below the sticky function header */
function revealLine(ln) {
  const body = $('#content .src-scroll'); if (!body) return;
  let row = body.querySelector(`tr[data-line="${ln}"]`);
  if (!row) { for (const fold of body.querySelectorAll('tr.fold')) { fold.querySelector('td').click(); row = body.querySelector(`tr[data-line="${ln}"]`); if (row) break; } }
  if (!row) return;
  const hdr = body.querySelector('tr.fnhdr td'); const hdrH = hdr ? hdr.getBoundingClientRect().height : 0;
  body.scrollTop = Math.max(0, row.getBoundingClientRect().top - body.getBoundingClientRect().top + body.scrollTop - hdrH - 2);
  body.querySelectorAll('tr.l.flash').forEach(e => e.classList.remove('flash'));
  row.classList.add('flash');
  clearTimeout(revealLine.timer); revealLine.timer = setTimeout(() => row.classList.remove('flash'), 1400);
}
/* the function view's source pane: scroll line `ln` into view and flash it */
function revealFnLine(ln) {
  const t = $('#content table.src'); const body = t && t.closest('.pane-body'); if (!body) return;
  const row = t.querySelector(`tr[data-line="${ln}"]`); if (!row) return;
  body.scrollTop = Math.max(0, row.getBoundingClientRect().top - body.getBoundingClientRect().top + body.scrollTop - body.clientHeight / 3);
  t.querySelectorAll('tr.l.flash').forEach(e => e.classList.remove('flash'));
  row.classList.add('flash');
  clearTimeout(revealFnLine.timer); revealFnLine.timer = setTimeout(() => row.classList.remove('flash'), 1400);
}
/* scroll the file source so `f` starts at the top (its sticky header lands in place) and flash its lines */
function revealFunction(f) {
  const body = $('#content .src-scroll'); if (!body) return;
  // expand a fold that hides the function start
  let row = body.querySelector(`tr[data-line="${f.lineStart}"]`);
  if (!row) { for (const fold of body.querySelectorAll('tr.fold')) { fold.querySelector('td').click(); row = body.querySelector(`tr[data-line="${f.lineStart}"]`); if (row) break; } }
  if (!row) return;
  const hdr = row.previousElementSibling && row.previousElementSibling.classList.contains('fnhdr') ? row.previousElementSibling : row;
  const top = hdr.getBoundingClientRect().top - body.getBoundingClientRect().top + body.scrollTop;
  body.scrollTop = Math.max(0, top - 2);
  body.querySelectorAll('tr.l.flash').forEach(e => e.classList.remove('flash'));
  for (let l = f.lineStart; l <= f.lineEnd; l++) { const r = body.querySelector(`tr[data-line="${l}"]`); if (r) r.classList.add('flash'); }
  clearTimeout(revealFunction.timer);
  revealFunction.timer = setTimeout(() => body.querySelectorAll('tr.l.flash').forEach(e => e.classList.remove('flash')), 1400);
}
function jumpUncovered(dir) {
  const body = $('#content .src-scroll'); if (!body) return;
  const rows = [...body.querySelectorAll('tr.l.unc, tr.l.jus, tr.l.lens')]; if (!rows.length) return;
  const top = body.getBoundingClientRect().top + 40;
  let target;
  if (dir > 0) target = rows.find(r => r.getBoundingClientRect().top > top + 20) || rows[0];
  else target = [...rows].reverse().find(r => r.getBoundingClientRect().top < top - 20) || rows[rows.length - 1];
  target.scrollIntoView({ block: 'center' }); body.querySelectorAll('tr.sel').forEach(e => e.classList.remove('sel')); target.classList.add('sel');
}

/* ---------------- compare (variants) ---------------- */
async function renderCompare() {
  const c = $('#content'); c.innerHTML = '';
  const o = h('div', { class: 'overview' });
  o.append(h('h2', {}, 'Compare build variants — what the optimiser did to each function'), h('div', { class: 'note', style: 'margin-bottom:12px' }, 'Exploratory builds compiled by `butterfly build`. Use them to understand merged returns, predication, inlining and stack growth; the certification evidence is the configuration-controlled build.'));
  c.append(o);
  const list = await allVariants();
  const names = list.map(([n]) => n);
  // summary tiles per variant
  const st = h('table', { class: 'tbl' }, h('tr', {}, h('th', {}, 'variant'), h('th', {}, 'flags'), h('th', {}, 'functions with object code'), h('th', {}, 'instructions'), h('th', {}, 'obj projected'), h('th', {}, 'gaps'), h('th', {}, 'inferred blocks'), h('th', {}, 'stack worst case')));
  for (const [n, ev] of list) {
    const s = ev.summary; const inferred = ev.functions.reduce((a, f) => a + fnObjects(f).reduce((x, ob) => x + ob.blocks.filter(b => b.note).length, 0), 0);
    st.append(h('tr', { class: 'row', onclick: () => switchVariant(n) }, h('td', { class: 'mono' }, h('b', {}, n)), h('td', { class: 'mono muted', style: 'font-size:11px;white-space:nowrap' }, (ev.provenance.buildInfo.flags_target || '').split(' ').filter(f => !['-std=c11','-Wall','-Wextra','-g'].includes(f)).join(' ')), h('td', {}, ev.functions.filter(f => f.object).length + ' / ' + ev.functions.length), h('td', {}, s.instructionsTotal), h('td', {}, `${fmtPct(pct(s.instructionsProjectedCovered, s.instructionsTotal))} (${s.instructionsProjectedUncovered} uncovered)`), h('td', {}, s.gapsTotal), h('td', {}, inferred), h('td', {}, s.stackWorstCase != null ? fmtB(s.stackWorstCase) : '—')));
  }
  o.append(st, h('h2', {}, 'Per function'));
  const metrics = [
    ['instr', f => f.object ? objTotals(f).instrTotal : null],
    ['blocks', f => f.object ? f.complexity.objectBlocks : null],
    ['v(G)', f => f.complexity.cyclomaticObject],
    ['uncov', f => f.object ? objTotals(f).instrProjectedUncovered : null],
    ['gaps', f => f.object ? fnGaps(f).length : null],
    ['inferred', f => f.object ? fnObjects(f).reduce((a, ob) => a + ob.blocks.filter(b => b.note).length, 0) : null],
    ['stack', f => f.symbolId != null && S.evCache ? null : null],
  ].filter(m => m[0] !== 'stack');
  const stackOf = (ev, f) => f.symbolId != null ? ev.symbols[f.symbolId].stack.worstCase : null;
  metrics.push(['stack B', null]);
  const t = h('table', { class: 'tbl nowrap' });
  const hdr = h('tr', {}, h('th', {}, 'function'));
  for (const n of names) hdr.append(h('th', { colspan: metrics.length, style: 'text-align:center;border-left:1px solid var(--line)' }, n));
  t.append(hdr);
  const hdr2 = h('tr', {}, h('th', {}));
  for (const _ of names) metrics.forEach((m, i) => hdr2.append(h('th', { style: i === 0 ? 'border-left:1px solid var(--line)' : '' }, m[0])));
  t.append(hdr2);
  const fnames = [...new Set(list.flatMap(([, ev]) => ev.functions.map(f => f.name)))].sort();
  for (const name of fnames) {
    const row = h('tr', { class: 'row' });
    row.append(h('td', { class: 'mono' }, name));
    const base = list[0][1].functions.find(f => f.name === name);
    let firstVariantWith = null;
    list.forEach(([n, ev], vi) => {
      const f = ev.functions.find(x => x.name === name);
      if (f && f.object && firstVariantWith == null) firstVariantWith = [n, f.id];
      metrics.forEach((m, i) => {
        const val = !f ? null : m[1] ? m[1](f) : stackOf(ev, f);
        const bval = !base ? null : m[1] ? m[1](base) : stackOf(list[0][1], base);
        const diff = vi > 0 && val !== bval && (val != null || bval != null);
        const worse = diff && (m[0] === 'uncov' || m[0] === 'gaps' || m[0] === 'inferred') && (val ?? 0) > (bval ?? 0);
        row.append(h('td', { style: (i === 0 ? 'border-left:1px solid var(--line);' : '') + (diff ? (worse ? 'color:var(--unc);font-weight:600' : 'color:var(--accent);font-weight:600') : ''), title: !f ? 'not in this variant' : val == null ? 'no object code (inlined / removed)' : '' }, !f ? '·' : val == null ? '—' : val));
      });
    });
    row.onclick = () => { if (firstVariantWith) { const [n, id] = firstVariantWith; if (n === S.variant) navigate(`#/fn/${id}`); else switchVariant(n).then(() => { const f = S.ev.functions.find(x => x.name === name); if (f) navigate(`#/fn/${f.id}`); }); } };
    t.append(row);
  }
  o.append(h('div', { class: 'scroll-x' }, t), h('p', { class: 'muted', style: 'margin-top:10px' }, 'Blue = differs from the first variant · red = more uncovered instructions, gaps or inferred blocks than the first variant · — = no object code for the function in that variant (inlined or removed).'));
}

/* ---------------- function view ---------------- */
function renderFunction() {
  const f = fn(S.fnId); const c = $('#content'); c.innerHTML = '';
  const st = fnStats(f); const fl = file(f.fileId);
  // every box here explains itself through its `?` and opens its own tab
  const go = t => () => navigate(`#/fn/${f.id}/${t}`);
  const metric = (v, label, cls, help, tab, tabLabel) => metricBox(v, label, cls, help, tab ? go(tab) : null, tabLabel);
  const head = h('div', { class: 'fn-head' },
    h('h1', {}, f.name),
    h('span', { class: 'loc' }, `${fl.display}:${f.lineStart}–${f.lineEnd}`, f.object ? ` · ${f.object.symbol} @ ${hex(f.object.address)} (${f.object.size} B)` : ' · no object code',
      (f.variants || []).length ? h('a', { class: 'lnk', style: 'margin-left:6px', title: 'constructor/destructor variants the compiler emits beside the body: analysed in the Object tab, with no coverage counter of their own', onclick: () => setTab('object') }, `+ ${f.variants.map(v => v.variant).join(' ')} (${f.variants.reduce((a, v) => a + v.size, 0)} B)`) : null),
    // A function defined in a header is compiled into every translation unit
    // that includes it, and the evidence carries each one separately. Name the
    // others: otherwise the reader cannot tell which copy this is, or that the
    // rest exist, and a go-to-definition that picked one looks arbitrary
    // rather than considered.
    ...(() => {
      const sibs = tuSiblings(f);
      if (!sibs.length) return [];
      // "copies", not "instantiations": the header already has an
      // INSTANTIATIONS metric, and there it means merged coverage records
      return [h('span', { class: 'loc sibs', title: 'the same function, compiled separately into each translation unit that includes its header' },
        `compiled into ${sibs.length + 1} units · also `,
        ...sibs.map((g, i) => [i ? ', ' : null, h('a', { class: 'lnk', title: g.name, onclick: () => navigate(`#/fn/${g.id}`) }, tuOf(g))]).flat())];
    })(),
    // A generic function is compiled once per set of parameters, each copy
    // with object code of its own. Say that this is one copy, where it is
    // opened: its object code is coloured by its own runs, so a line another
    // copy ran is red in the graph while the source, summed, reads green.
    ...(() => {
      const tu = new Set(tuSiblings(f).map(g => g.id));
      const gens = otherCopies(f).filter(g => !tu.has(g.id));
      if (!gens.length) return [];
      const def = isDefinitionRecord(f);
      const pickCopy = h('label', {}, 'Open ', def ? 'a copy' : 'another copy', ': ', h('select', { 'aria-label': 'open another compiled copy of this function', onchange: e => { if (e.target.value !== '') navigate(`#/fn/${e.target.value}`); } },
        h('option', { value: '' }, def ? `${gens.length} cop${gens.length === 1 ? 'y' : 'ies'}…` : `${gens.length} other${gens.length === 1 ? '' : 's'}…`),
        ...gens.map(g => h('option', { value: g.id }, `${g.name} · run ${g.count}×${g.object ? '' : ' · no object code'}`))));
      if (def) return [h('div', { class: 'note copies' },
        h('b', {}, 'The generic definition\'s own coverage record. '),
        `No copy was built from it, and it has no object code: the code that ran is in its ${gens.length} cop${gens.length === 1 ? 'y' : 'ies'}, each with line counts of its own. The source shows the file's total for each line. `, pickCopy)];
      return [h('div', { class: 'note copies' },
        h('b', {}, `One of ${gens.length + 1} copies of a generic function. `),
        'It is compiled once per set of generic parameters, and this is one copy, run ', h('b', {}, `${f.count}×`), '. ',
        f.object ? 'The Flow, Object and Gaps tabs show this copy\'s object code, coloured by this copy\'s runs, so a line another copy ran can be red here. '
          : 'Its object code was not matched, so the Flow, Object and Gaps tabs have none for it; its line counts are still its own. ',
        'The source shows this copy\'s own line counts; the "counts" switch in the Source pane shows the file\'s total for each line instead.',
        // What this copy left unrun, said here: summed over the copies, a
        // line another copy ran reads covered.
        ...(() => {
          if (!Array.isArray(f.ownLines)) return [];
          const counted = f.ownLines.map((c, i) => [f.lineStart + i, c]).filter(([, c]) => c != null);
          const unrun = counted.filter(([, c]) => c === 0).map(([ln]) => ln);
          if (!unrun.length) return [' ', h('b', { style: 'color:var(--cov)' }, `In this copy, every one of its ${counted.length} lines ran.`)];
          const shown = unrun.slice(0, 40);
          // Which other copies ran a line this one did not: each opens that
          // copy at the line, where its own counts show it covered.
          const where = h('div', { class: 'copies-where' });
          const pick = ln => {
            revealFnLine(ln);
            const ran = gens.filter(g => Array.isArray(g.ownLines) && (g.ownLines[ln - g.lineStart] || 0) > 0);
            // replaceChildren, unlike h(), would print a null as text
            where.replaceChildren(...(!ran.length ? [h('b', {}, `No copy ran line ${ln}.`)] : [
              h('b', {}, `Line ${ln} ran in ${ran.length} other cop${ran.length === 1 ? 'y' : 'ies'}: `),
              ...ran.map((g, i) => [i ? ', ' : null, h('a', { class: 'lnk', title: `open this copy at line ${ln}`,
                onclick: () => { S.revealAfter = { fnId: g.id, line: ln }; navigate(`#/fn/${g.id}`); } }, `${g.name} (${g.ownLines[ln - g.lineStart]}×)`)]).flat()]).filter(x => x != null));
          };
          return [' ', h('b', {}, `In this copy, ${unrun.length} of its ${counted.length} lines did not run: `),
            ...shown.map((ln, i) => [i ? ', ' : null, h('a', { class: 'lnk', title: `show line ${ln}, and which other copies ran it`, onclick: () => pick(ln) }, String(ln))]).flat(),
            unrun.length > shown.length ? ` and ${unrun.length - shown.length} more` : null, '. ', h('span', { class: 'muted' }, 'Select a line to see which copies ran it.'), where];
        })(),
        ' ', pickCopy)];
    })(),
    f.requirements.map(r => reqChip(r, { title: 'requirement tag from source' })),
    // Say it where the function is opened: the line it is written on reads
    // covered, and nothing of that is this code's (#273).
    unrecorded(f) ? h('div', { class: 'note unrecorded' },
      h('b', {}, 'No coverage record of its own. '), 'The compiler gave this code no coverage record; it is written inside ',
      h('a', { class: 'lnk', onclick: () => navigate(`#/fn/${f.unrecordedWithin}`) }, fn(f.unrecordedWithin).name),
      ', and the counts on its lines are that function\'s. Whether this code ran is not established by source coverage: its object code is analysed, nothing of it is projected covered or uncovered, and every instruction with a source line carries a no-coverage-record gap. A trace (measured coverage) is what can show it ran.') : null,
    h('div', { class: 'metrics' },
      unrecorded(f) ? metric('—', 'calls', 'jus', 'calls', 'calls', 'Calls') : metric(f.count, 'calls', f.count ? '' : 'unc', 'calls', 'calls', 'Calls'),
      // no tab owns an instantiation count; the `?` is the whole answer
      f.instantiations > 1 ? metric(f.instantiations, 'instantiations', '', 'instantiations') : null,
      unrecorded(f) ? metric('—', 'lines', 'jus', 'lines') : metric(`${f.linesCovered}/${f.linesTotal}`, 'lines', f.linesCovered === f.linesTotal ? 'cov' : 'unc', 'lines'),
      metric(st.br ? `${st.brc}/${st.br}` : '—', 'outcomes', st.br ? (st.brc === st.br ? 'cov' : 'unc') : '', 'outcomes', 'mcdc', 'MC/DC'),
      metric(st.conds ? `${st.condc}/${st.conds}` : '—', 'MC/DC', st.conds ? (st.condc === st.conds ? 'cov' : 'unc') : '', 'mcdc', 'mcdc', 'MC/DC'),
      metric(f.complexity.cyclomaticObject ?? '—', 'v(G)', '', 'vg', 'flow', 'Flow'),
      metric(f.complexity.maxConditionsPerDecision, 'max cond', '', 'maxcond', 'mcdc', 'MC/DC'),
      ...(() => {
        const tot = f.object ? objTotals(f) : null;
        return [
          metric(tot ? `${tot.instrProjectedCovered}/${tot.instrTotal}` : '—', 'obj proj.', 'jus', 'objproj', 'object', 'Object'),
          hasMeasured() && tot ? metric(`${tot.instrMeasuredCovered}/${tot.instrTotal}`, 'obj meas.', tot.instrMeasuredCovered === tot.instrTotal ? 'cov' : '', 'objmeas', 'object', 'Object') : null,
          hasMeasured() && tot && tot.outcomeEdgesTotal ? metric(`${tot.outcomeEdgesMeasured}/${tot.outcomeEdgesTotal}`, 'obj outcomes', tot.outcomeEdgesMeasured === tot.outcomeEdgesTotal ? 'cov' : 'unc', 'objoutcomes', 'object', 'Object') : null,
          tot ? metric(`${tot.compilerGeneratedTotal}`, 'generated', 'jus', 'generated', 'object', 'Object') : null,
        ];
      })(),
      f.symbolId != null ? metric(sym(f.symbolId).stack.worstCase != null ? `${sym(f.symbolId).stack.worstCase} B` : '∞', 'stack', sym(f.symbolId).stack.bounded ? '' : 'jus', 'stack', 'stack', 'Stack') : null,
      metric(st.gaps ? `${st.unresolved}/${st.gaps}` : '0', 'gaps', st.unresolved ? 'jus' : '', 'gaps', 'gaps', 'Gaps')),
    // Beside the coverage overlay, because the two answer the same question
    // about the source pane: what is painted on it. A real button with a
    // pressed state, in the same segmented control the overlay uses, so it
    // is reachable and readable the same way.
    h('div', { class: 'seg', title: 'Variables tab: mark a hovered variable’s declaration and every line the object code touches it on. Off, hovering marks nothing — the panel still lists every access.' },
      h('button', { class: S.varMarks ? 'on' : '', 'aria-pressed': S.varMarks ? 'true' : 'false',
        onclick: () => { setVarMarks(!S.varMarks); renderFunction(); } }, 'Variable marks')),
    h('div', { class: 'seg', title: 'coverage overlay: none, source-projected, or from the imported execution trace' },
      h('button', { class: S.mode === 'plain' ? 'on' : '', onclick: () => { setMode('plain'); renderFunction(); } }, 'No coverage'),
      h('button', { class: S.mode === 'projected' ? 'on' : '', onclick: () => { setMode('projected'); renderFunction(); } }, 'Projected'),
      hasMeasured() ? h('button', { class: S.mode === 'measured' ? 'on' : '', onclick: () => { setMode('measured'); renderFunction(); } }, 'Measured') : null));
  {
    const r = s2oOf(f);
    const isStale = r && stale(f);
    const cls = !r ? 'amber' : isStale ? 'red' : r.category === 'traceable' ? 'green' : r.category === 'analysed' ? 'blue' : 'red';
    const label = !r ? 'source→object: not reviewed' : `source→object: ${r.category}${r.author ? ' · ' + r.author : ''}${r.date ? ' · ' + r.date : ''}${isStale ? ' · STALE — ' + staleWhy(f) : ''}`;
    const cons = Object.entries(f.constructs || {}).map(([k, v]) => v > 1 ? `${k}×${v}` : k).join(' · ');
    head.append(h('div', { class: 'vrow' },
      h('button', { class: 'badge ' + cls, style: 'cursor:pointer;font-size:11px;padding:3px 8px;background:transparent', title: r ? r.justification : 'Record the CAST-12 source-to-object traceability review for this function', onclick: () => openReview(f) }, label),
      S.ev.changes && (f.commits || []).length ? (() => { const c = S.ev.changes; const ts = [...new Set(f.commits.flatMap(i => c.commits[i].tickets))].map(t => c.tickets[t].id);
        return h('span', { class: 'badge blue', style: 'cursor:help', title: f.commits.map(i => { const cm = c.commits[i]; return `${cm.short.slice(0, 7)} ${cm.date.slice(0, 10)} ${cm.subject}${cm.tickets.length ? '  [' + cm.tickets.map(t => c.tickets[t].id).join(' ') + ']' : ''}`; }).join('\n') }, `${f.commits.length} commit${f.commits.length > 1 ? 's' : ''}${ts.length ? ' · ' + ts.slice(0, 3).join(' ') + (ts.length > 3 ? ' …' : '') : ''}`); })() : null,
      (f.inlined || []).length ? h('span', { class: 'badge blue', title: (f.inlined || []).map(i => `${i.name} at L${i.callLine ?? '?'} (${i.instrCount || 'folded'})`).join('\n'), style: 'cursor:help', onclick: () => setTab('calls') }, `${f.inlined.length} inlined callee${f.inlined.length > 1 ? 's' : ''}`) : null,
      h('span', { class: 'muted', style: 'font-size:11px', title: 'source constructs in this function (for sample adequacy)' }, cons ? 'constructs: ' + cons : 'constructs: none detected')));
    // A saved review that may be this function's but cannot be matched to
    // it stays in view, crediting nothing, until it is redone (#22).
    for (const p of s2oPending(f)) head.append(h('div', { class: 'note' },
      h('b', {}, 'Unmatched review: '), `a source→object review (${p.r.category}${p.r.author ? ', ' + p.r.author : ''}${p.r.date ? ', ' + p.r.date : ''}) may be this function’s, but ${p.why}. It counts for no function. Record a review for this function to replace it.`,
      h('br'), h('span', { class: 'muted' }, 'saved key: ' + p.key), removeReviewButton(p.key)));
  }
  if (S.variants.length > 1) {
    const row = h('div', { class: 'vrow' }, h('span', { class: 'muted' }, 'variants:'));
    head.append(row);
    allVariants().then(list => {
      for (const [name, ev] of list) {
        const g = ev.functions.find(x => x.name === f.name);
        const o = g && g.object;
        row.append(h('button', { class: 'vchip' + (name === S.variant ? ' on' : ''), onclick: () => switchVariant(name), title: o ? `${o.instrTotal} instr · ${g.complexity.objectBlocks} blocks · ${o.instrProjectedUncovered} uncovered · ${o.gaps.length} gaps` : 'no object code (inlined / removed)' },
          h('b', {}, name), o ? ` ${o.instrTotal}i · ${g.complexity.objectBlocks}b · ${o.gaps.length}g` : ' — inlined'));
      }
    });
  }
  const left = h('div', { class: 'pane' });
  const right = h('div', { class: 'pane' });
  c.append(head, h('div', { class: 'panes' }, left, right));
  renderLeft(left, f);
  renderSource(right, f);
}

function renderLeft(pane, f) {
  const disN = f.object ? objTotals(f).disagreements.length : 0;
  const tabs = [['flow', 'Flow'], ['calls', 'Calls'], ['object', 'Object'], ['gaps', 'Gaps', fnGaps(f).length + disN, unresolvedGaps(f)], ['mcdc', 'MC/DC', (f.decisions.length || f.branches.length) + omDecisionsOf(f).length], ['stack', 'Stack'], ['data', 'Data', f.data_refs ? f.data_refs.length : (f.dataRefs || []).length], ['variables', 'Variables', (f.variables || []).length], ['changes', 'Changes', (f.commits || []).length, S.ev.changes && S.ev.changes.impact && S.ev.changes.impact.obligations.some(o => o.functionId === f.id && o.severity === 'blocker')]];
  const tb = h('div', { class: 'tabs' });
  tabs.push(['requirements', 'Requirements', functionReqIds(f).length]);
  for (const [id, label, n, red] of tabs) tb.append(h('div', { class: 'tab' + (S.tab === id ? ' active' : ''), ...activatable(() => setTab(id)) }, label, n ? h('span', { class: 'n' + (red ? ' red' : '') }, n) : null));
  const body = h('div', { class: 'pane-body' });
  pane.append(tb, body);
  // Requirements belong to source, even when a function has no object code.
  if (S.tab === 'requirements') { renderRequirements(body, f); return; }
  // the change history does not need object code
  if (S.tab === 'changes') { renderChanges(body, f); return; }
  if (!f.object && S.tab !== 'mcdc') {
    // say *why* there is none: inlined, folded away, or simply not linked
    const inlinedInto = S.ev.functions.filter(g => (g.inlined || []).some(i => i.functionId === f.id));
    const foldedIn = S.ev.functions.filter(g => (g.foldedCalls || []).some(c => c.functionId === f.id));
    const link = g => h('a', { class: 'lnk', onclick: () => navigate(`#/fn/${g.id}`) }, g.name);
    const join = gs => gs.slice(0, 6).map((g, i) => [i ? ', ' : null, link(g)]).concat(gs.length > 6 ? [` … +${gs.length - 6}`] : []);
    let msg;
    if (inlinedInto.length) {
      msg = h('div', {}, h('b', {}, 'No object code of its own — the compiler inlined it.'), h('br'),
        'Its instructions live inside ', join(inlinedInto), '. Open a caller and look for the ',
        h('code', {}, '⤷ inlined ' + f.name.split('::').pop()), ' markers in the Object view.');
    } else if (foldedIn.length) {
      msg = h('div', {}, h('b', {}, 'No object code — every call was evaluated away.'), h('br'),
        'Called in the source from ', join(foldedIn), ', but the compiler folded the call (constant arguments or interprocedural optimisation), so nothing of this function survives in the image.');
    } else {
      msg = h('div', {}, h('b', {}, 'Not present in the analysed image.'), h('br'),
        'The coverage run exercised this function ', h('b', {}, `${f.count}×`), ', but no symbol of this name is in the binary being analysed. Usually one of: it is not linked into this image (host-only or test-only code — the coverage run and the target build are different builds), it was inlined everywhere without a DWARF inline record, or it is a generic instantiated only in the coverage build.',
        f.instantiations > 1 ? h('div', { class: 'note', style: 'margin-top:8px' }, `${f.instantiations} coverage instantiations were merged into this entry.`) : null);
    }
    body.append(h('div', { class: 'empty', style: 'text-align:left;max-width:52em' }, msg));
    return;
  }
  ({ flow: renderFlow, calls: renderCalls, object: renderObject, gaps: renderGaps, mcdc: renderMcdc, stack: renderStack, data: renderData, variables: renderVariables, changes: renderChanges })[S.tab](body, f);
}

function functionReqIds(f) {
  return [...new Set([...(f.requirements || []), ...Object.values(f.lineRequirements || {}).flat()])];
}

async function renderRequirements(body, f) {
  const ids = functionReqIds(f);
  const forVariant = S.variant;
  body.append(h('div', { class: 'pane-tools' }, h('b', {}, 'Requirements'),
    h('span', { class: 'hint' }, 'Function and line tags · select an ID for details')));
  if (!ids.length) {
    body.append(h('div', { class: 'empty' }, 'No requirement tags are linked to this function.'));
    return;
  }
  const rows = h('tbody');
  const table = h('table', { class: 'requirements-table', 'aria-busy': 'true' },
    h('caption', {}, `Requirements linked to ${f.name}`),
    h('thead', {}, h('tr', {}, h('th', { scope: 'col' }, 'Requirement ID'), h('th', { scope: 'col' }, 'Requirement text'))), rows);
  const cells = ids.map(id => {
    const cell = h('td', { class: 'requirement-text muted' }, 'Loading requirement text…');
    rows.append(h('tr', {}, h('th', { scope: 'row' }, reqChip(id)), cell));
    return cell;
  });
  body.append(table);
  await needReq(ids);
  // Navigation may have replaced the pane while the sidecar was loading.
  if (!body.isConnected || S.variant !== forVariant) return;
  if (reqStale.length) {
    table.before(h('div', { class: 'note', style: 'color:var(--unc);border-left:3px solid var(--unc);padding-left:10px;margin:6px 10px' },
      h('b', {}, 'Requirement statements may be stale. '), reqStale.join(' ')));
  }
  ids.forEach((id, i) => {
    const r = REQ.get(id);
    cells[i].textContent = r ? (r.text || '(this requirement carries no statement)') :
      'Requirement text unavailable. Check the requirements sidecar and server connection.';
    cells[i].classList.toggle('muted', !r);
  });
  table.setAttribute('aria-busy', 'false');
}

/* ---------------- source pane ---------------- */
// The generic argument lists of `name`: each `<...>` that follows a name or
// `::` (the leading `<` of a qualified path is not one), as [start, end]
// index pairs. A `<` with no matching `>`, as in `operator<`, is not one; the
// `>` of an arrow, as in the Rust argument `fn(u8) -> u16`, closes nothing.
const isArrow = (t, k) => t[k] === '>' && t[k - 1] === '-';
function genericArgLists(name) {
  const lists = [];
  for (let i = 0; i < name.length; i++) {
    if (name[i] === '<' && i > 0 && /[\w:]/.test(name[i - 1])) {
      let depth = 0, j = i;
      for (; j < name.length; j++) { if (name[j] === '<') depth++; else if (name[j] === '>' && !isArrow(name, j) && --depth === 0) break; }
      if (j < name.length) { lists.push([i, j]); i = j; }
    }
  }
  return lists;
}
// A function's identity across its compiled copies: its name with the
// generic arguments left out, so `<a::Buffer<0, 0>>::new::<4, 4>` and
// `<a::Buffer<1, 0>>::new::<8, 4>` are both `<a::Buffer<>>::new::<>`.
//
// Only a generic's name is normalised: one whose qualified name -- set apart
// from a C++ return type and parameter list -- has generic arguments. Any
// other name is its own identity, so overloads (`flight::step(int)`,
// `flight::step(double)`, or `std::vector<int> g(int)` beside `g(double)`)
// stay apart. Parentheses inside generic arguments, as in the Rust tuple
// `demo::f::<(u8, u8)>`, are not a parameter list.
//
// A C++ template instance carries its substituted return and parameter
// types. The evidence has no column to tell two template declarations on
// one line apart, so an instance keeps the shape of its declaration: its
// parameter list with its own template arguments written `T`.
// `scale_by<int>(int, int, int)` and `scale_by<short>(short, short, short)`
// are both `flight::scale_by<>(T,T,T)`; `step<int>(int)` and `step<int>(int*)`
// are `(T)` and `(T*)`, apart. Where the shape cannot tell two declarations
// apart from two instances of one, they are kept apart: a copy left
// unlinked loses navigation, a wrong link credits a line another
// declaration ran.
function genericIdentity(name) {
  const lists = genericArgLists(name);
  const inArgs = k => lists.some(([i, j]) => i < k && k < j);
  // a top-level parameter list: the `(` matching the last `)` outside the
  // generic arguments; what follows it, such as ` const`, goes with it
  let head = name, params = null;
  const close = name.lastIndexOf(')');
  if (close > 0 && !inArgs(close)) {
    let depth = 0, open = -1;
    for (let k = close; k >= 0; k--) { if (name[k] === ')') depth++; else if (name[k] === '(' && --depth === 0) { open = k; break; } }
    if (open > 0 && !inArgs(open)) { params = name.slice(open + 1, close); head = name.slice(0, open); }
  }
  // set a C++ return type apart: what precedes the last space outside `<...>`
  let qual = head;
  if (params != null) {
    let depth = 0;
    for (let k = head.length - 1; k >= 0; k--) {
      if (head[k] === '>' && !isArrow(head, k)) depth++; else if (head[k] === '<') depth--;
      else if (head[k] === ' ' && depth === 0) { qual = head.slice(k + 1); break; }
    }
  }
  const own = genericArgLists(qual);
  if (!own.length) return name;
  let out = '', at = 0;
  const args = [];
  for (const [i, j] of own) {
    out += qual.slice(at, i) + '<>'; at = j + 1;
    // this instance's template arguments, split at top-level commas
    let d = 0, from = i + 1;
    for (let k = i + 1; k <= j; k++) {
      const c = qual[k];
      if (k === j || (c === ',' && d === 0)) { const a = qual.slice(from, k).trim(); if (a) args.push(a); from = k + 1; }
      else if ('<(['.includes(c)) d++;
      else if ((c === '>' && !isArrow(qual, k)) || c === ')' || c === ']') d--;
    }
  }
  out += qual.slice(at);
  if (params == null) return out.trim();
  // the declaration's shape: each of the instance's own arguments, as a
  // whole token, written T
  let shape = params;
  for (const a of [...new Set(args)].sort((x, y) => y.length - x.length)) {
    const esc = a.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
    shape = shape.replace(new RegExp(`(?<![\\w:])${esc}(?![\\w:])`, 'g'), 'T');
  }
  return `${out.trim()}(${shape.replace(/\s+/g, '')})`;
}
// Whether `f` is LLVM's coverage record of a generic definition no copy was
// built from: every generic argument in its name is `_`, as in
// `<a::Buffer<_, _>>::new::<_, _>`. It is no compiled copy, has no object
// code, and its counts are those of code that never existed.
function isDefinitionRecord(f) {
  const lists = genericArgLists(f.name);
  return lists.length > 0 && lists.every(([i, j]) => f.name.slice(i + 1, j).split(',').every(a => a.trim() === '_'));
}
// The other copies of `f`: specialisations of the same declaration, built
// once per set of parameters. A specialization is a copy whether or not its
// object code was matched -- its coverage records are its own either way;
// the definition's record is not one.
//
// One declaration is told by where it is: the same lines and the same start
// and end columns, which the evidence records from the coverage (#22). Two
// declarations on one line -- C++ overloads such as `step(A, B)` and
// `step(B, A)`, however their names reduce -- start at different columns.
// The identity must agree as well, so two functions a macro expanded at one
// place (`<X as Debug>::fmt`, `<X as Clone>::clone`) are not copies.
//
// Evidence made before columns were recorded, or from gcov, cannot place a
// declaration, and then no copy is claimed at all: two declarations on one
// line -- C++ overloads, or two Rust method bodies of `S<u8>::step` and
// `S<u16>::step` -- would otherwise be linked by their names alone, and one
// told that the other ran its line. Re-ingesting the evidence records the
// columns.
function otherCopies(f) {
  const id = genericIdentity(f.name);
  const placed = g => g.colStart != null && g.colEnd != null;
  return S.ev.functions.filter(g => g !== f && !isDefinitionRecord(g) && g.fileId === f.fileId && g.lineStart === f.lineStart && g.lineEnd === f.lineEnd
    && genericIdentity(g.name) === id
    && placed(f) && placed(g) && g.colStart === f.colStart && g.colEnd === f.colEnd);
}
// A line's count and status in the source pane: the sum over every copy, or,
// when the reader chose this copy, the selected copy's own, so the source
// agrees with the object code drawn beside it. A line outside the copy's own
// range has no count of its own.
//
// A line this function never ran but the file's count says ran (another
// function on the same lines ran it) is `copyOnly`: the source line is
// covered, so a line-level justification, which is keyed by file and line
// alone, neither applies to it nor is read for it. It is shown uncovered, as
// its object code is, and resolved, if at all, in the object code's gaps.
function copyLine(f, ln, own) {
  if (!own) return { cnt: lineCount(f.fileId, ln), stt: lineStatus(f.fileId, ln) };
  const c = ln >= f.lineStart ? f.ownLines[ln - f.lineStart] : undefined;
  if (c == null) return { cnt: null, stt: 'none' };
  if (plainMode()) return { cnt: c, stt: 'none' };
  if (c === 0) {
    if ((lineCount(f.fileId, ln) || 0) > 0) return { cnt: c, stt: 'unc', copyOnly: true };
    return { cnt: c, stt: resFor(lineKey(f.fileId, ln)) ? 'jus' : 'unc' };
  }
  // partly covered by this copy's own branch outcomes, not the other copies'
  const part = branchesOnLine(f.fileId, ln).some(([g, b]) => {
    if (g !== f) return false;
    const [k0, k1] = outcomeKeys(b);
    return (!b.trueCount && !resFor(branchKey(f.id, b, k0))) || (!b.falseCount && !resFor(branchKey(f.id, b, k1)));
  });
  return { cnt: c, stt: part ? 'part' : 'cov' };
}
// Whether the source pane shows `f`'s own line counts: whenever it has them,
// unless the reader chose the file's total; the generic definition's own
// record only when the reader chose it for that record.
function ownCounts(f) {
  return Array.isArray(f.ownLines) && S.copyCounts === 'this' && (!isDefinitionRecord(f) || S.ownForRecord === f.id);
}
function renderSource(pane, f) {
  const fl = file(f.fileId);
  const to = Math.min(fl.text.length, f.lineEnd + 1);
  // Start at the comment and attribute block right above the function, all
  // of it: its requirement tags can sit anywhere in a long doc comment, and
  // a block cut off at a fixed depth hid tags the Requirements tab lists.
  const from = Math.max(1, f.lineStart - 200);
  let start = f.lineStart;
  while (start > from && /^\s*(\/\/|\/\*|\*|\*\/|#\[)/.test(fl.text[start - 2] || '')) start--;
  // When the block is long, open the pane at the first line that tags one of
  // this function's requirements, so the tags and the signature show together.
  const ids = functionReqIds(f);
  let openAt = null;
  if (f.lineStart - start > 6) {
    for (let ln = start; ln < f.lineStart && openAt == null; ln++) {
      const text = fl.text[ln - 1] || '';
      if (ids.some(id => text.includes(id))) openAt = ln;
    }
    if (openAt == null) openAt = f.lineStart - 6;
  }
  const branchesByLine = new Map();
  for (const b of f.branches) { if (!branchesByLine.has(b.line)) branchesByLine.set(b.line, []); branchesByLine.get(b.line).push(b); }
  const decByLine = new Map(); f.decisions.forEach((d, i) => { if (!decByLine.has(d.line)) decByLine.set(d.line, []); decByLine.get(d.line).push([d, i]); });
  const execByLine = new Map();
  if (hasMeasured() && f.object) for (const ob of fnObjects(f)) for (const b of ob.blocks) for (const i of b.instrs) if (i.line && insFileId(f, i) === f.fileId && i.measured != null) execByLine.set(i.line, Math.max(execByLine.get(i.line) || 0, i.measured));
  // Other compiled copies of this function: say whose counts these are, and
  // let the reader take this copy's own, which is what the object code beside
  // it was projected from.
  // A function that shares its lines with another has counts of its own
  // (`ownLines`, from its own coverage records); the file's are the sum. They
  // are shown whenever it has them, so a line it never ran never reads
  // covered because another function ran it, whether or not that one has
  // object code. The generic definition's own record, which no copy was
  // built from, opens on the sum. The reader can switch either way.
  const copies = otherCopies(f);
  const concrete = copies.length + (isDefinitionRecord(f) ? 0 : 1);
  const switchable = Array.isArray(f.ownLines);
  const own = ownCounts(f);
  const mine = copies.length ? 'this copy' : 'this function';
  // the file's count for a line is a file-wide total: every copy, the
  // definition's record and any other function on the line
  const theirs = copies.length ? `file total (${concrete} copies)` : 'file total';
  const whose = !switchable ? 'executions in the instrumented run' : own ? `executions of ${mine} alone` : `the file's total for each line${copies.length ? `, over all ${concrete} copies and anything else on it` : ', over every function on it'}`;
  const tools = h('div', { class: 'pane-tools' }, h('span', {}, 'Source'),
    switchable ? h('label', { class: 'hint', title: copies.length
      ? `This function has ${concrete} copies, one per set of generic parameters. ${isDefinitionRecord(f) ? 'This is the definition\'s own record, which no copy was built from.' : f.object ? 'The object code shown is this copy\'s.' : 'This copy\'s object code was not matched.'} "File total" is the file's count for each line, over every copy, so a line one copy ran is green though this copy never ran it.`
      : 'Another function shares these source lines, and the file\'s line counts are the sum of both. "This function" shows this one\'s own counts, which its object code was projected from.' },
      'counts: ', h('select', { 'aria-label': 'whose line counts the source shows', onchange: e => {
        S.copyCounts = e.target.value; try { localStorage.setItem('sl-copy', S.copyCounts); } catch { /* private window */ }
        S.ownForRecord = e.target.value === 'this' ? f.id : null;
        pane.innerHTML = ''; renderSource(pane, f);
      } },
      h('option', { value: 'this', selected: own || null }, mine),
      h('option', { value: 'all', selected: !own || null }, theirs))) : null,
    h('span', { class: 'muted hint', style: 'margin-left:auto' }, hasMeasured() ? `count = ${whose} · exec = trace (max over the line's instructions)` : `count = ${whose} · hover a line to locate it in the object code`));
  const body = h('div', { class: 'pane-body' });
  const t = h('table', { class: 'src' + (plainMode() ? ' plain' : '') });
  for (let ln = start; ln <= to; ln++) {
    const { stt, cnt, copyOnly } = copyLine(f, ln, own);
    const tr = h('tr', { class: 'l ' + stt, 'data-line': ln,
      onmouseenter: () => hl('line', ln, true), onmouseleave: () => hl('line', ln, false),
      onclick: () => selectLine(ln) });
    const lnCell = h('td', { class: 'ln' }, ln);
    if (copyOnly) lnCell.title = `${mine[0].toUpperCase() + mine.slice(1)} never ran this line; ${copies.length ? 'another copy' : 'another function on these lines'} did, so the source line is covered and has nothing to resolve. This ${copies.length ? 'copy' : 'function'}'s unrun object code is in the Gaps tab.`;
    else if (stt === 'unc' || stt === 'jus') { lnCell.title = 'Resolve this uncovered line (6.4.4.3)'; lnCell.onclick = e => { e.stopPropagation(); openResolution(lineKey(f.fileId, ln), `Uncovered line ${ln}`, `${fl.display}:${ln}  ${fl.text[ln - 1].trim()}`); }; }
    // Say why it is striped rather than green, in the place it is noticed.
    if (stt === 'part') tr.title = partialWhy(f.fileId, ln, own ? f : null);
    tr.append(lnCell, h('td', { class: 'ct' }, cnt == null ? '' : cnt));
    if (hasMeasured()) tr.append(h('td', { class: 'ex', title: 'executions in the trace' }, execByLine.has(ln) ? execByLine.get(ln) : ''));
    const codeTd = h('td', { class: 'code', html: highlight(fl.text[ln - 1] || '') });
    for (const r of ((f.lineRequirements || {})[ln] || [])) codeTd.append(reqChip(r, { style: 'margin-left:10px;font-size:10px', title: 'requirement tagged on this line' }));
    tr.append(codeTd);
    t.append(tr);
    const brs = branchesByLine.get(ln), decs = decByLine.get(ln);
    if ((brs || decs) && !plainMode()) {
      const ann = h('div', { class: 'ann-row' });
      for (const [d, i] of decs || []) {
        const nOk = d.conditions.filter(c => c.independenceCovered).length, nAll = d.conditions.length;
        // spell the counts out: "T 2 · F 1" is unreadable until someone tells
        // you it is the decision's own outcomes, not a pass/fail
        const why = `This decision: ${nOk} of its ${nAll} conditions proven to affect the outcome on their own.\n`
          + `The decision itself came out true ${d.trueCount}× and false ${d.falseCount}× across the run.\n`
          + `Click for the truth table.`;
        ann.append(h('span', { class: 'bchip dec', title: why, onclick: () => { S.tab = 'mcdc'; location.hash = `#/fn/${f.id}/mcdc`; } },
          'MC/DC', h('span', { class: 'o ' + (d.mcdcCovered ? 'cov' : 'unc') }, `${nOk}/${nAll}`),
          h('span', { class: 'muted' }, `decision T ${d.trueCount} · F ${d.falseCount}`)));
      }
      for (const b of brs || []) {
        // which condition this column belongs to, so the chip can name it
        const cond = f.decisions.flatMap(d => d.conditions.map((c, i) => [d, c, i])).find(([, c]) => c.line === ln && c.col === b.col);
        const cname = cond ? (fl.text[ln - 1] || '').slice(b.col - 1, b.colEnd ? b.colEnd - 1 : undefined).replace(/[\s()]*(&&|\|\|)\s*$/, '').trim() : '';
        const label = cname ? `\`${cname}\`` : `the condition at column ${b.col}`;
        // Keyed and labelled by what the producer established: T/F where the
        // polarity is known, A/B where it is not, so a justification recorded
        // here is the same one the MC/DC pane and the worklist see.
        const [ok0, ok1] = outcomeKeys(b), [ow0, ow1] = outcomeLabels(b);
        const oc = (o, word, n) => { const key = branchKey(f.id, b, o); const cls = n > 0 ? 'cov' : resFor(key) ? 'jus' : 'unc';
          return h('span', { class: 'o ' + cls, title: n > 0 ? `${label} was evaluated ${word} ${n}× in the run` : `${label} was never ${word} — click to record a justification`,
            onclick: n > 0 ? null : e => { e.stopPropagation(); openResolution(key, `Untaken ${word} at ${branchSite(b)}`, `${fl.display}:${ln}  ${fl.text[ln - 1].trim()}`); } }, `${o} ${n}`); };
        ann.append(h('span', { class: 'bchip', title: dirKnown(b) ? `${label} — how often it came out each way when the run reached it` : `${label} — gcov reports a CFG edge rather than the polarity, so these are the two outcomes and neither is named true` }, `${branchSite(b)}`, oc(ok0, ow0, b.trueCount), oc(ok1, ow1, b.falseCount)));
      }
      t.append(h('tr', { class: 'ann' }, h('td', { colspan: hasMeasured() ? 4 : 3 }, ann)));
    }
  }
  body.append(t);
  pane.append(tools, body);
  // Opened from another copy's "ran in" link: go to the line asked about.
  const asked = S.revealAfter && S.revealAfter.fnId === f.id ? S.revealAfter.line : null;
  S.revealAfter = null;
  if (asked != null) setTimeout(() => revealFnLine(asked), 0);
  else if (openAt != null) setTimeout(() => {
    const row = t.querySelector(`tr[data-line="${openAt}"]`);
    if (row && body.isConnected) body.scrollTop = Math.max(0, row.getBoundingClientRect().top - body.getBoundingClientRect().top + body.scrollTop - 2);
  }, 0);
}

// `links` off draws identifiers as text: the trace page's source is read,
// not navigated, and a definition link would leave the page.
function highlight(src, links = true) {
  // Group 6 is a bare identifier. It is matched last, so a keyword, a type, a
  // number, a comment or a string is consumed first and never becomes a link
  // -- `int` in a comment is prose, not a definition.
  const re = /(\/\/.*$|\/\*[\s\S]*?\*\/|\/\*.*$|^\s*\*.*$)|("(?:[^"\\]|\\.)*"|'(?:[^'\\]|\\.)*')|\b(if|else|for|while|do|switch|case|default|return|break|continue|goto|sizeof|struct|union|enum|typedef|static|const|volatile|extern|inline|fn|let|mut|pub|impl|match|loop|use|mod|as|in|unsafe|where|trait|type|Self|self|true|false)\b|\b(u?int(?:8|16|32|64)?_t|void|char|short|int|long|float|double|unsigned|signed|bool|u8|u16|u32|u64|i8|i16|i32|i64|usize|isize|f32|f64|str|String)\b|\b(0x[0-9a-fA-F]+u?|\d+(?:\.\d+)?[uUlLfF]*)\b|\b([A-Za-z_]\w*)\b/g;
  let out = '', last = 0;
  for (const m of src.matchAll(re)) {
    out += esc(src.slice(last, m.index));
    if (m[6]) {
      // an identifier: a link only when the index actually knows it
      out += links ? defLink(m[6]) : esc(m[6]);
    } else {
      const cls = m[1] ? 'c' : m[2] ? 's' : m[3] ? 'k' : m[4] ? 't' : 'n';
      out += `<span class="${cls}">${esc(m[0])}</span>`;
    }
    last = m.index + m[0].length;
  }
  return out + esc(src.slice(last));
}

/// The translation unit a function was compiled into, as a bare file name.
/// The evidence prefixes an internal-linkage function with its unit
/// (`main.c:geom_clamp`); anything else belongs to the file it was found in.
/// A C++ name is never split -- the colons in `flight::scale_by<int>` are
/// namespacing, not a unit prefix.
function tuOf(f) {
  if (!f.name.includes('::')) {
    const i = f.name.lastIndexOf(':');
    if (i > 0) return f.name.slice(0, i);
  }
  return file(f.fileId).display.split('/').pop();
}

/// The translation unit the reader is currently in. Taken from the function
/// itself, not from its file: a header function's *file* is the header, so
/// reading `geom.c:geom_clamp` in inc/geom.h the unit is still `geom.c`.
function currentTu() {
  if (S.fnId != null) return tuOf(fn(S.fnId));
  return S.fileId != null ? file(S.fileId).display.split('/').pop() : null;
}

/// The same function compiled into other translation units: same source
/// range, and a name that differs only in its unit prefix. The name test is
/// what keeps C++ template instantiations out -- `scale_by<int>` and
/// `scale_by<short>` share a header range but are different functions in one
/// unit, not one function in several.
function tuSiblings(f) {
  const bare = n => { const i = n.includes('::') ? -1 : n.lastIndexOf(':'); return i > 0 ? n.slice(i + 1) : n; };
  const mine = bare(f.name);
  // Another unit's copy has the unit in its name (`a.c:fn`, `b.c:fn`), so
  // the same name is no evidence of a second unit: two same-line C++
  // overloads that demangle alike are one unit's two declarations (#22).
  // Where the evidence has columns they must agree as well.
  const sameDecl = g => f.colStart == null || g.colStart == null || (g.colStart === f.colStart && g.colEnd === f.colEnd);
  return file(f.fileId).functionIds.map(fn)
    .filter(g => g.id !== f.id && g.name !== f.name && g.lineStart === f.lineStart && g.lineEnd === f.lineEnd && bare(g.name) === mine && sameDecl(g));
}

/// The analysed functions living at a tag's definition site. A function
/// defined in a header is compiled once per translation unit that includes
/// it, so the evidence holds one entry per TU at the same header lines and
/// the tags index cannot name a single one -- it leaves functionId null.
/// That is not a reason to drop the reader in the file view.
function defFns(t) {
  if (t.fileId == null) return [];
  return file(t.fileId).functionIds.map(fn).filter(f => t.line >= f.lineStart && t.line <= f.lineEnd);
}

/// Which instantiation to open. Prefer one that has object code, so the
/// reader lands on a control-flow graph rather than on the "no object code"
/// note, and among those prefer the one belonging to the file being read.
/// The function header names the siblings, so this choice hides nothing.
function defFn(t) {
  if (t.functionId != null) return t.functionId;
  // highlight() calls defLink for every identifier on every line, so this
  // runs thousands of times per render. Cache it on the tag, keyed by the
  // unit being read, which is the only input that varies between renders.
  const tu = currentTu();
  if (t._defFnTu === tu) return t._defFn;
  const c = defFns(t);
  const mine = f => tu && f.name.startsWith(tu + ':');
  const withObj = c.filter(f => f.object);
  const pick = c.length ? (withObj.find(mine) || withObj[0] || c.find(mine) || c[0]).id : null;
  t._defFnTu = tu;
  t._defFn = pick;
  return pick;
}

/// One identifier, as a jump link when the definition index knows it.
///
/// Three outcomes, which is the whole point of the index carrying both ids:
///   * an analysed function -> the function view, where the CFG is;
///   * a definition in a file the evidence carries -> that file at its line;
///   * a definition in a header the evidence never compiled -> named, but
///     NOT a link: there is no file view to open, and pretending otherwise
///     would send the reader nowhere.
function defLink(name) {
  const tags = S.defs.get(name);
  if (!tags || !tags.length) return esc(name);
  const t = pickDef(tags);
  const where = `${t.file}:${t.line}`;
  // one resolution behind both the title and the click, so they cannot disagree
  if (defFn(t) != null) return `<span class="def" data-def="${esc(name)}" title="${esc(t.kind)} · ${esc(where)} — go to function">${esc(name)}</span>`;
  if (t.fileId != null) return `<span class="def" data-def="${esc(name)}" title="${esc(t.kind)} · ${esc(where)} — go to definition">${esc(name)}</span>`;
  return `<span class="def off" title="${esc(t.kind)} · ${esc(where)} — defined in a header this evidence does not carry">${esc(name)}</span>`;
}

/// Which definition a name means here. A name can be defined more than once
/// -- a `static helper` per translation unit -- so prefer one in the file
/// being read before falling back to the first.
function pickDef(tags) {
  if (tags.length === 1) return tags[0];
  const here = S.fileId != null ? tags.find(t => t.fileId === S.fileId) : null;
  if (here) return here;
  return tags.find(t => defFn(t) != null) || tags[0];
}

/// Where a click on an identifier goes.
function gotoDef(name) {
  const tags = S.defs.get(name);
  if (!tags || !tags.length) return;
  const t = pickDef(tags);
  const id = defFn(t);
  if (id != null) navigate(`#/fn/${id}`);
  else if (t.fileId != null) navigate(`#/file/${t.fileId}/L${t.line}`);
}

/* cross-highlighting: source line <-> CFG blocks <-> object rows */
function hl(kind, id, on) {
  const c = $('#content');
  if (kind === 'line') {
    c.querySelectorAll(`.src tr[data-line="${id}"]`).forEach(e => e.classList.toggle('hl', on));
    c.querySelectorAll(`.obj tr.i[data-line="${id}"]`).forEach(e => e.classList.toggle('hl', on));
    // Both graphs, so the highlight is bidirectional wherever a graph is
    // showing: `.node` is a control-flow block, `.bf-node` a call-graph box.
    // The Calls tab already lit the source from a box; this is the way back.
    c.querySelectorAll(`.node, .bf-node`).forEach(n => { if ((n.dataset.lines || '').split(',').includes(String(id))) n.classList.toggle('hl', on); });
  } else if (kind === 'block') {
    const f = fn(S.fnId); const b = f.object.blocks[id];
    for (const l of b.lines) c.querySelectorAll(`.src tr[data-line="${l}"]`).forEach(e => e.classList.toggle('hl', on));
    c.querySelectorAll(`.obj tr.i[data-block="${id}"]`).forEach(e => e.classList.toggle('hl', on));
    // and the call-graph boxes standing for the block's lines, so a hover
    // anywhere lights the same code in every view that is showing
    const lines = new Set(b.lines.map(String));
    c.querySelectorAll(`.node, .bf-node`).forEach(nd => {
      if ((nd.dataset.lines || '').split(',').some(l => lines.has(l))) nd.classList.toggle('hl', on);
    });
  } else if (kind === 'var') {
    // A variable's declaration and its accesses (#53). Deliberately not
    // `.hl`: that class is a run of consecutive lines owned by markHlRuns(),
    // and these lines are neither consecutive nor interchangeable -- each
    // carries its own position in static instruction order, so each is
    // marked on its own.
    const v = varAccesses(fn(S.fnId), id);
    // Clearing first, unconditionally, is also what makes switching the
    // marks off take effect on whatever is already on screen: the next
    // paint decides nothing, so nothing survives it.
    clearVarMarks(c);
    if (v && varMarksWanted(on)) {
      for (const tr of c.querySelectorAll(`.src tr[data-line="${v.declLine}"]`)) {
        tr.classList.add('vdecl');
        markCode(tr, [h('span', { class: 'vb decl', title: `${v.name} is declared here (DW_AT_decl_line)` }, 'decl')]);
      }
      for (const [line, us] of v.byLine) {
        for (const tr of c.querySelectorAll(`.src tr[data-line="${line}"]`)) {
          tr.classList.add('vuse');
          // Every position on this line, not just one: L46 in the fixture is
          // both `acc`'s 2nd touch and its 3rd, and showing one of them
          // would misreport the sequence the reader is here to check.
          markCode(tr, us.map(u => h('span', { class: 'vb ' + ACCESS_CLS[u.access],
            title: `static access site ${u.order} of ${v.all.length}, in address order and not an execution order: `
              + `${v.name} is ${ACCESS_WORD[u.access] || u.access} here, at ${hex(u.addr)}` },
          h('i', {}, u.order), ACCESS_MARK[u.access] || '?')));
        }
      }
      // The object rows are deliberately not marked here. They and this
      // panel are the same left pane -- only one tab's renderer runs -- so
      // when a variable is being hovered there is no instruction listing on
      // screen to mark, and code that could never run would be a comment
      // claiming a behaviour the viewer does not have.
    }
  }
  markHlRuns(c);
}

/// Append a variable's order badges to a source row's code cell.
function markCode(tr, badges) {
  const code = tr.querySelector('.code');
  if (!code) return;
  let mk = code.querySelector('.vmk');
  if (!mk) { mk = h('span', { class: 'vmk' }); code.append(mk); }
  mk.append(...badges);
}

/// Take every variable mark off, wherever the pointer went.
///
/// Painting always clears first, so moving between two rows without an
/// intervening mouseleave -- which happens whenever the pointer crosses
/// directly from a panel row to one of its own access badges -- cannot
/// leave the previous variable's badges behind next to the new one's.
function clearVarMarks(c) {
  c.querySelectorAll('.src tr.vdecl, .src tr.vuse').forEach(e => e.classList.remove('vdecl', 'vuse'));
  c.querySelectorAll('.src .vmk').forEach(e => e.remove());
}

/// Mark where each highlighted run starts and ends.
///
/// A block usually covers several consecutive source lines, and outlining
/// every row drew a stack of separate boxes with rules between them -- five
/// lines, five rectangles. The run is one region of code, so it should read
/// as one: the sides go on every row, the top only on the first and the
/// bottom only on the last. The CSS does the drawing; this only says which
/// row is which.
///
/// A run is broken by any *source* line that is not highlighted. An
/// annotation row (a branch chip, an MC/DC pill) carries no line of its own,
/// so one sitting between two highlighted lines is inside the run and joins
/// it -- otherwise the box would have a hole where the annotation is.
function markHlRuns(c) {
  for (const tbl of c.querySelectorAll('table.src')) {
    const rows = [...tbl.rows];
    rows.forEach(r => r.classList.remove('hl-top', 'hl-bot', 'hl-in'));
    const lit = rows.map(r => r.classList.contains('hl'));
    const inRun = lit.slice();
    for (let i = 0; i < rows.length; i++) {
      if (inRun[i] || rows[i].hasAttribute('data-line')) continue;
      // a row with no line of its own: part of the run when the run continues
      // past it. Scanning left to right means inRun[i-1] is already settled.
      let j = i;
      while (j < rows.length && !lit[j] && !rows[j].hasAttribute('data-line')) j++;
      if (i > 0 && inRun[i - 1] && j < rows.length && lit[j]) inRun[i] = true;
    }
    for (let i = 0; i < rows.length; i++) {
      if (!inRun[i]) continue;
      if (!lit[i]) rows[i].classList.add('hl-in');
      if (!inRun[i - 1]) rows[i].classList.add('hl-top');
      if (!inRun[i + 1]) rows[i].classList.add('hl-bot');
    }
  }
}
function selectLine(ln) {
  const c = $('#content');
  c.querySelectorAll('.src tr.sel').forEach(e => e.classList.remove('sel'));
  c.querySelectorAll(`.src tr[data-line="${ln}"]`).forEach(e => e.classList.add('sel'));
  const row = c.querySelector(`.obj tr.i[data-line="${ln}"]`); if (row) row.scrollIntoView({ block: 'center' });
  const f = fn(S.fnId);
  if (f.object) { const b = f.object.blocks.find(b => b.lines.includes(ln)); if (b) selectBlock(b.id, false); }
}
function selectBlock(id, scrollSource = true) {
  S.selBlock = id;
  const c = $('#content');
  c.querySelectorAll('.node.sel').forEach(n => n.classList.remove('sel'));
  const n = c.querySelector(`.node[data-id="${id}"]`); if (n) n.classList.add('sel');
  if (scrollSource) {
    const f = fn(S.fnId); const b = f.object.blocks[id];
    c.querySelectorAll('.src tr.sel').forEach(e => e.classList.remove('sel'));
    for (const l of b.lines) c.querySelectorAll(`.src tr[data-line="${l}"]`).forEach(e => e.classList.add('sel'));
    const first = c.querySelector(`.src tr[data-line="${Math.min(...b.lines)}"]`); if (first) first.scrollIntoView({ block: 'center' });
    const row = c.querySelector(`.obj tr.blk[data-block="${id}"]`); if (row) row.scrollIntoView({ block: 'start' });
  }
}

/* ---------------- flow (CFG) ---------------- */
/* Layered (Sugiyama-style) layout: longest-path layering, dummy nodes for
 * edges spanning several layers, barycenter ordering, iterative median
 * x-placement, orthogonal edge routing with rounded corners, back edges in
 * lanes on the right. Deterministic: same input -> same picture. */
function layoutCfg(blocks, dims, opts) {
  const n = blocks.length;
  const { gapX, gapY, dummyW } = opts;
  const succ = blocks.map(b => b.succs.map(e => e.to));
  // back edges via DFS
  const back = new Set(); const state = new Array(n).fill(0);
  const dfs = u => { state[u] = 1; for (const v of succ[u]) { if (state[v] === 1) back.add(`${u}-${v}`); else if (state[v] === 0) dfs(v); } state[u] = 2; };
  dfs(0); for (let i = 0; i < n; i++) if (state[i] === 0) dfs(i);
  const fwd = blocks.map((b, u) => succ[u].filter(v => !back.has(`${u}-${v}`) && v !== u));
  // longest-path layering
  const layer = new Array(n).fill(0);
  const indeg = new Array(n).fill(0); fwd.forEach(l => l.forEach(v => indeg[v]++));
  const q = []; for (let i = 0; i < n; i++) if (indeg[i] === 0) q.push(i);
  const seen = new Set();
  while (q.length) { const u = q.shift(); seen.add(u); for (const v of fwd[u]) { layer[v] = Math.max(layer[v], layer[u] + 1); if (--indeg[v] === 0) q.push(v); } }
  // nodes: real 0..n-1, dummies n..; each has layer, w, h
  const N = []; blocks.forEach((b, i) => N.push({ id: i, real: true, layer: layer[i], w: dims[i].w, h: dims[i].h, up: [], down: [] }));
  const edges = []; // {u, v, kind, label, back, chain:[node ids from u to v]}
  blocks.forEach((b, u) => b.succs.forEach(e => {
    const v = e.to; const isBack = back.has(`${u}-${v}`) || v === u;
    const rec = { u, v, kind: e.kind, label: e.label, back: isBack, self: v === u, chain: [u], e };
    if (!isBack) {
      let prev = u;
      for (let L = layer[u] + 1; L < layer[v]; L++) { const d = { id: N.length, real: false, layer: L, w: dummyW, h: 0, up: [], down: [] }; N.push(d); N[prev].down.push(d.id); d.up.push(prev); rec.chain.push(d.id); prev = d.id; }
      N[prev].down.push(v); N[v].up.push(prev);
    }
    rec.chain.push(v); edges.push(rec);
  }));
  const L = Math.max(...N.map(x => x.layer)) + 1;
  const layers = Array.from({ length: L }, () => []);
  N.forEach(x => layers[x.layer].push(x.id));
  // barycenter ordering
  const pos = new Array(N.length).fill(0);
  const setPos = () => layers.forEach(l => l.forEach((v, i) => pos[v] = i));
  setPos();
  const bary = (ids, fallback) => ids.length ? ids.reduce((a, v) => a + pos[v], 0) / ids.length : fallback;
  for (let it = 0; it < 8; it++) {
    for (let li = 1; li < L; li++) { layers[li].sort((a, b) => bary(N[a].up, pos[a]) - bary(N[b].up, pos[b]) || a - b); setPos(); }
    for (let li = L - 2; li >= 0; li--) { layers[li].sort((a, b) => bary(N[a].down, pos[a]) - bary(N[b].down, pos[b]) || a - b); setPos(); }
  }
  // initial x: pack left-to-right
  const x = new Array(N.length).fill(0);
  layers.forEach(l => { let cx = 0; l.forEach(v => { x[v] = cx; cx += N[v].w + gapX; }); });
  const center = v => x[v] + N[v].w / 2;
  // iterative median placement with overlap resolution
  const place = (li, useUp, useDown) => {
    const l = layers[li];
    const want = l.map(v => { const nb = [...(useUp ? N[v].up : []), ...(useDown ? N[v].down : [])]; if (!nb.length) return center(v); const cs = nb.map(center).sort((a, b) => a - b); return cs[Math.floor((cs.length - 1) / 2)] * 0.5 + cs[Math.ceil((cs.length - 1) / 2)] * 0.5; });
    // left-to-right: honour min spacing
    let prevRight = -Infinity;
    l.forEach((v, i) => { x[v] = Math.max(want[i] - N[v].w / 2, prevRight + gapX); prevRight = x[v] + N[v].w; });
    // right-to-left: pull back nodes pushed past their wish when there is room
    let nextLeft = Infinity;
    for (let i = l.length - 1; i >= 0; i--) { const v = l[i]; const wish = want[i] - N[v].w / 2; if (x[v] > wish) x[v] = Math.max(wish, Math.min(x[v], nextLeft - gapX - N[v].w)); nextLeft = x[v]; }
  };
  for (let it = 0; it < 6; it++) {
    for (let li = 1; li < L; li++) place(li, true, false);
    for (let li = L - 2; li >= 0; li--) place(li, false, true);
    for (let li = 0; li < L; li++) place(li, true, true);
  }
  // normalise: shift so min x = 0
  const minX = Math.min(...x); N.forEach(v => x[v.id] -= minX);
  const maxRight = Math.max(...N.map(v => x[v.id] + v.w));
  // y per layer
  const layerH = layers.map(l => Math.max(...l.map(v => N[v].h)));
  const y = []; let cy = 0;
  for (let li = 0; li < L; li++) { y[li] = cy; cy += layerH[li] + gapY; }
  const totalH = cy - gapY;
  N.forEach(v => { v.x = x[v.id]; v.y = y[v.layer] + (v.real ? 0 : layerH[v.layer] / 2); });
  return { N, edges, layers, layerH, layerY: y, totalW: maxRight, totalH, back };
}

/* axis-aligned polyline -> path with rounded corners */
function roundedPath(pts, r = 8) {
  if (pts.length < 2) return '';
  let d = `M${pts[0][0]} ${pts[0][1]}`;
  for (let i = 1; i < pts.length - 1; i++) {
    const [px, py] = pts[i - 1], [cx, cy] = pts[i], [nx, ny] = pts[i + 1];
    const l1 = Math.hypot(cx - px, cy - py), l2 = Math.hypot(nx - cx, ny - cy);
    const rr = Math.min(r, l1 / 2, l2 / 2);
    if (rr < 1) { d += ` L${cx} ${cy}`; continue; }
    const ax = cx - (cx - px) / l1 * rr, ay = cy - (cy - py) / l1 * rr;
    const bx = cx + (nx - cx) / l2 * rr, by = cy + (ny - cy) / l2 * rr;
    d += ` L${ax} ${ay} Q${cx} ${cy} ${bx} ${by}`;
  }
  const [ex, ey] = pts[pts.length - 1];
  return d + ` L${ex} ${ey}`;
}

function renderFlow(body, f) {
  const blocks = f.object.blocks;
  const fl = file(f.fileId);
  const W = S.showInstr ? 250 : 230, PAD = 28;
  // A block's source lines in the order its instructions execute, not sorted:
  // the line of the block's terminating branch (usually the `if` or the `}`
  // the jump belongs to) would otherwise sort to the front and make every
  // block look like the condition. That trailing line is dimmed and marked.
  const blockLines = b => {
    const n = b.instrs.length;
    const last = b.instrs[n - 1];
    const termIsBranch = last && last.flags.some(f => ['branch', 'condBranch', 'indirectBranch', 'return'].includes(f));
    const real = new Set(), order = [];
    b.instrs.forEach((i, k) => {
      if (!i.line) return;
      if (!order.includes(i.line)) order.push(i.line);
      if (!(termIsBranch && k === n - 1)) real.add(i.line);
    });
    return order.map(line => ({ line, term: !real.has(line) }));
  };
  // Which source condition is each conditional block testing? A decision like
  //   if ((gear_down && speed_ok) || wow)
  // compiles to one conditional block per condition, and llvm-cov emits one
  // branch region (with columns) per condition. When the two counts agree the
  // blocks can be named after the condition they test, instead of every block
  // repeating the whole `if` line -- which is what made the graph unreadable.
  // Only an exact count match is attributed; anything else falls back to the
  // plain line text rather than guessing.
  const condOf = (() => {
    const m = new Map(), byLine = new Map();
    blocks.forEach((b, i) => {
      const last = b.instrs[b.instrs.length - 1];
      if (!last || !last.flags.includes('condBranch') || !last.line) return;
      if (!byLine.has(last.line)) byLine.set(last.line, []);
      byLine.get(last.line).push(i);
    });
    for (const [line, idxs] of byLine) {
      const brs = (f.branches || []).filter(x => x.line === line).sort((a, b) => a.col - b.col);
      if (brs.length !== idxs.length) continue;
      idxs.forEach((bi, k) => m.set(bi, { br: brs[k], k, n: brs.length, line }));
    }
    return m;
  })();
  const srcSpan = br => (br.line === br.lineEnd
    ? (fl.text[br.line - 1] || '').slice(br.col - 1, br.colEnd - 1)
    : (fl.text[br.line - 1] || '').slice(br.col - 1) + ' …').trim();
  // A block that is nothing but an unconditional jump: control-flow plumbing
  // the compiler emits for short-circuit paths. Real, so it stays in the
  // graph and keeps its number, but drawn as a connector so the eye skips it.
  const isHop = b => b.instrs.length === 1 && b.instrs[0].flags.includes('branch') && !b.instrs[0].flags.includes('condBranch');
  const branchText = b => {
    const last = b.instrs[b.instrs.length - 1];
    if (!last || !last.flags.includes('condBranch')) return null;
    const prev = b.instrs[b.instrs.length - 2];
    const cmp = prev && /^(cmp|cmn|tst|ccmp|test|subs|adds|ands|fcmp)/.test(prev.mnemonic) ? `${prev.mnemonic} ${prev.operands} · ` : '';
    return `${cmp}${last.mnemonic} ${last.operands.replace(/0x[0-9a-f]+\s*<[^>]*>|0x[0-9a-f]+/g, '').replace(/,\s*$/, '').trim()}`.trim();
  };
  // Lines to print in a node. When the block ends in a conditional branch and
  // a ⑂ row is drawn for it, that row already speaks for the branch's line --
  // and the line number is in the header -- so printing the line text again is
  // pure repetition. It was why a switch showed `switch (phase) {` in ten
  // consecutive blocks, and a short-circuit `if` in six.
  const shownLines = (b, i) => {
    const ol = blockLines(b), last = b.instrs[b.instrs.length - 1];
    const drop = last && last.flags.includes('condBranch') && branchText(b) ? last.line : null;
    return drop ? ol.filter(x => x.line !== drop) : ol;
  };
  const dims = blocks.map((b, i) => {
    if (!S.showInstr && isHop(b)) return { w: W, h: 26 };
    const rows = S.showInstr ? Math.min(b.instrs.length, 10) : Math.min(shownLines(b, i).length, 5) + Math.min((b.inferredLines || []).length, 3);
    return { w: W, h: 30 + Math.max(1, rows) * 15 + 8 + (!S.showInstr && branchText(b) ? 15 : 0) };
  });
  const lay = layoutCfg(blocks, dims, { gapX: 36, gapY: 64, dummyW: 14 });
  const { N, edges, layerY, layerH } = lay;
  const backEdges = edges.filter(e => e.back && !e.self);
  const laneW = 16;
  const totalW = lay.totalW + PAD * 2 + (backEdges.length ? 24 + backEdges.length * laneW : 24);
  const totalH = lay.totalH + PAD * 2;
  if (S.zoom === 'fit') S.zoom = Math.max(0.5, Math.min(1, (body.clientWidth - 8) / totalW));
  const svg = h('svg:svg', { width: totalW * S.zoom, height: totalH * S.zoom, viewBox: `0 0 ${totalW * S.zoom} ${totalH * S.zoom}` });
  const defs = h('svg:defs');
  for (const c of ['cov', 'unc', 'unk', 'jus', 'tr', 'fl']) defs.append(h('svg:marker', { id: 'arr-' + c, viewBox: '0 0 10 10', refX: 9, refY: 5, markerWidth: 7, markerHeight: 7, orient: 'auto' }, h('svg:path', { d: 'M0 0L10 5L0 10z', fill: `var(--${c === 'tr' ? 'accent' : c === 'fl' ? 'jus' : c})` })));
  svg.append(defs);
  const g = h('svg:g', { transform: `scale(${S.zoom})` });
  svg.append(g);
  const nx = v => N[v].x + PAD, ny = v => N[v].y + PAD;

  // ports: outgoing at 30% / 70% of the width for conditional branches, centre otherwise;
  // incoming spread across the target's top edge in order of source x.
  const inc = new Map();
  for (const e of edges) { if (!inc.has(e.v)) inc.set(e.v, []); inc.get(e.v).push(e); }
  for (const [v, list] of inc) {
    list.sort((a, b) => (a.back ? 1e9 : nx(a.chain[a.chain.length - 2] ?? a.u)) - (b.back ? 1e9 : nx(b.chain[b.chain.length - 2] ?? b.u)));
    const k = list.length; list.forEach((e, i) => { e.inX = nx(v) + N[v].w * (i + 1) / (k + 1); });
  }
  // exit ports: for a conditional block the edge heading further left leaves
  // from the left port, so the two exits do not cross under the block.
  const nextX = e => e.self ? nx(e.u) + N[e.u].w : e.back ? Infinity : (e.chain.length > 2 ? N[e.chain[1]].x + PAD + N[e.chain[1]].w / 2 : e.inX);
  const portOf = new Map();
  for (const u of blocks.keys()) {
    const outs = edges.filter(e => e.u === u && !e.self);
    if (outs.length === 2 && blocks[u].succs.some(s => s.kind === 'taken')) {
      const [a, b] = outs; const aLeft = nextX(a) <= nextX(b);
      portOf.set(a, aLeft ? 0.3 : 0.7); portOf.set(b, aLeft ? 0.7 : 0.3);
    } else outs.forEach(e => portOf.set(e, 0.5));
  }
  const outX = (u, e) => nx(u) + N[u].w * (portOf.get(e) ?? 0.5);
  const edgeCls = e => { const st = edgeStatus(f, blocks[e.u], e.e); return plainMode() ? 'plain' : (st === 'jus' ? 'jus' : st); };
  const dirOf = e => { const cond = blocks[e.u].succs.length === 2 && blocks[e.u].succs.some(s => s.kind === 'taken'); return cond ? (e.kind === 'taken' ? 'tr' : 'fl') : ''; };
  const labelPill = (txt, x, y, cls, dir, anchor) => {
    const w = txt.length * 6.3 + 10;
    const lx = anchor === 'end' ? x - w : anchor === 'middle' ? x - w / 2 : x;
    const grp = h('svg:g', { class: 'elabel' });
    grp.append(h('svg:rect', { x: lx, y: y - 10, width: w, height: 15, rx: 4, class: 'elabel-bg' }));
    grp.append(h('svg:text', { class: `edge-label ${cls} ${dir}`, x: lx + 5, y: y + 1 }, txt));
    return grp;
  };

  // edges
  // horizontal routing rows in the gap below each layer: one row per edge so
  // parallel segments never overlap
  const rowsUsed = new Array(layerY.length).fill(0);
  const gapMid = li => { const k = rowsUsed[li]++; return layerY[li] + layerH[li] + PAD + 18 + (k % 6) * 7; };
  let lane = 0;
  for (const e of edges) {
    const cls = edgeCls(e), dir = dirOf(e);
    const marker = cls === 'plain' ? (dir || 'unk') : cls;
    let pts;
    if (e.self) {
      const u = e.u; const x1 = nx(u) + N[u].w, y0 = ny(u) + 14, y1 = ny(u) + N[u].h - 12;
      pts = [[x1, y1], [x1 + 22, y1], [x1 + 22, y0], [x1 + 1, y0]];
    } else if (e.back) {
      const u = e.u, v = e.v; const lx = PAD + lay.totalW + 24 + lane * laneW; lane++;
      const sx = outX(u, e), sy = ny(u) + N[u].h;
      const ty = ny(v) - 14 - (lane % 3) * 4;
      pts = [[sx, sy], [sx, sy + 14], [lx, sy + 14], [lx, ty], [e.inX, ty], [e.inX, ny(v)]];
    } else {
      pts = [];
      const u = e.u; let cx = outX(u, e); pts.push([cx, ny(u) + N[u].h]);
      // walk the chain: after each hop, route horizontally in the gap below the current layer
      for (let i = 1; i < e.chain.length; i++) {
        const prev = e.chain[i - 1], cur = e.chain[i];
        const targetX = i === e.chain.length - 1 ? e.inX : N[cur].x + PAD + N[cur].w / 2;
        const rowY = gapMid(N[prev].layer);
        if (Math.abs(targetX - cx) > 0.5) { pts.push([cx, rowY]); pts.push([targetX, rowY]); cx = targetX; }
        if (i === e.chain.length - 1) pts.push([cx, ny(cur)]);
      }
    }
    g.append(h('svg:path', { class: `edge ${cls} ${dir}${e.back ? ' back' : ''}`, d: roundedPath(pts), 'marker-end': `url(#arr-${marker})` }));
    const cond = dir !== '';
    if (cond || e.back) {
      const cnt = measuredMode() && e.e.measured != null ? ` ×${e.e.measured}` : '';
      const txt = (cond ? (e.label || (e.kind === 'taken' ? 'taken' : 'not taken')) + (e.back ? ' ↺' : '') : '↺') + cnt;
      if (e.self) g.append(labelPill(txt, pts[1][0] + 4, (pts[0][1] + pts[2][1]) / 2, cls, dir, 'start'));
      else if (e.back) g.append(labelPill(txt, pts[2][0] - 4, pts[1][1] + 1, cls, dir, 'end'));
      else { const left = (portOf.get(e) ?? 0.5) < 0.5; g.append(labelPill(txt, pts[0][0] + (left ? -4 : 4), pts[0][1] + 16, cls, dir, left ? 'end' : 'start')); }
    }
  }
  // nodes
  blocks.forEach((b, i) => {
    const p = { x: nx(i), y: ny(i), w: N[i].w, h: N[i].h }; const st = plainMode() ? 'plain' : blockStatus(f, b);
    const node = h('svg:g', { class: `node ${st}${S.selBlock === i ? ' sel' : ''}`, 'data-id': i, 'data-lines': b.lines.join(','), transform: `translate(${p.x},${p.y})`,
      onclick: () => selectBlock(i), onmouseenter: () => hl('block', i, true), onmouseleave: () => hl('block', i, false) });
    node.append(h('svg:rect', { class: 'box', width: p.w, height: p.h }));
    if (b.note || b.diverges) node.append(h('svg:title', {}, [b.note, b.diverges].filter(Boolean).join('\n')));
    node.append(h('svg:rect', { class: 'hdr', x: 1, y: 1, width: p.w - 2, height: 21, rx: 6 }));
    node.append(h('svg:text', { class: 'hd', x: 8, y: 15 }, `B${i} · ${hex(b.address)}`));
    if (b.note) node.append(h('svg:text', { class: 'kind', x: p.w - (b.kind !== 'normal' ? 44 : 8), y: 15, 'text-anchor': 'end', fill: 'var(--jus)' }, 'INFERRED'));
    if ((f.object.unreachableBlocks || []).includes(i)) node.append(h('svg:text', { class: 'kind', x: p.w - (b.kind !== 'normal' ? 44 : 8), y: 15, 'text-anchor': 'end', fill: 'var(--unc)' }, 'UNREACHABLE'));
    if (b.kind !== 'normal') node.append(h('svg:text', { class: 'kind', x: p.w - 8, y: 15, 'text-anchor': 'end' }, b.kind.toUpperCase()));
    else if (b.lines.length) { const lo = Math.min(...b.lines), hi = Math.max(...b.lines); node.append(h('svg:text', { class: 'hd', x: p.w - 8, y: 15, 'text-anchor': 'end' }, lo === hi ? `L${lo}` : `L${lo}–${hi}`)); }
    let yy = 36;
    if (!S.showInstr && isHop(b)) {
      node.classList.add('hop');
      node.append(h('svg:title', {}, `jump only: ${b.instrs[0].mnemonic} ${b.instrs[0].operands}\nThe compiler emits these to join short-circuit paths. It executes, but decides nothing.`));
    } else if (S.showInstr) {
      for (const ins of b.instrs.slice(0, 10)) { node.append(h('svg:text', { x: 8, y: yy, fill: instrStatus(f, ins) === 'unc' ? 'var(--unc)' : null }, trunc(`${ins.mnemonic} ${ins.operands}`, 34))); yy += 15; }
      if (b.instrs.length > 10) node.append(h('svg:text', { class: 'dim', x: 8, y: yy }, `… +${b.instrs.length - 10} more`));
    } else if (b.lines.length || (b.inferredLines || []).length) {
      for (const l of (b.inferredLines || []).slice(0, 3)) { node.append(h('svg:text', { class: 'dim', x: 8, y: yy, fill: lineStatus(f.fileId, l) === 'unc' ? 'var(--unc)' : null }, trunc(`≈${l}  ${(fl.text[l - 1] || '').trim()}`, 34))); yy += 15; }
      const ol = shownLines(b, i);
      for (const { line: l, term } of ol.slice(0, 5)) { node.append(h('svg:text', { class: term ? 'dim' : '', x: 8, y: yy, fill: !term && lineStatus(f.fileId, l) === 'unc' ? 'var(--unc)' : null }, trunc(`${term ? '↳' : ' '}${l}  ${(fl.text[l - 1] || '').trim()}`, 34))); yy += 15; }
      if (ol.length > 5) { node.append(h('svg:text', { class: 'dim', x: 8, y: yy }, `… +${ol.length - 5} lines`)); yy += 15; }
      const bt = branchText(b), cnd = condOf.get(i);
      if (cnd) {
        // what this block decides, in source terms, then how it does it
        const nth = cnd.n > 1 ? `  ${cnd.k + 1}/${cnd.n}` : '';
        const t = h('svg:text', { class: 'br', x: 8, y: yy }, '⑂ ');
        t.append(h('svg:tspan', { class: 'cnd' }, trunc(srcSpan(cnd.br), 22)));
        if (nth) t.append(h('svg:tspan', { class: 'dim' }, nth));
        if (bt) t.append(h('svg:tspan', { class: 'dim' }, '  · ' + trunc(bt, 18)));
        t.append(h('svg:title', {}, `condition ${cnd.k + 1} of ${cnd.n} on line ${cnd.line}: ${srcSpan(cnd.br)}\nmachine test: ${bt || '—'}\ntrue ${cnd.br.trueCount}× · false ${cnd.br.falseCount}× in the instrumented run`));
        node.append(t);
      } else if (bt) node.append(h('svg:text', { class: 'br', x: 8, y: yy }, '⑂ ' + trunc(bt, 34)));
      const breq = [...new Set(b.lines.flatMap(l => (f.lineRequirements || {})[l] || []))];
      if (breq.length) node.append(h('svg:text', { class: 'kind', x: p.w - 8, y: p.h - 6, 'text-anchor': 'end', fill: 'var(--accent)' }, trunc(breq.join(' '), 28)));
    } else node.append(h('svg:text', { class: 'dim', x: 8, y: yy }, `${b.instrs.length} instr · no source line`));
    g.append(node);
  });
  const wrap = h('div', { class: 'graph-wrap' }, svg);
  enablePan(wrap);
  setTimeout(() => { wrap.scrollLeft = Math.max(0, nx(0) * S.zoom - wrap.clientWidth / 2 + (N[0].w * S.zoom) / 2); }, 0);
  body.append(h('div', { class: 'graph-bar' },
    h('div', { class: 'gtools' },
      h('button', { class: 'ghost', title: 'zoom in', onclick: () => { S.zoom = Math.min(2, S.zoom * 1.2); rerenderLeft(); } }, '+'),
      h('button', { class: 'ghost', title: 'zoom out', onclick: () => { S.zoom = Math.max(0.4, S.zoom / 1.2); rerenderLeft(); } }, '−'),
      h('button', { class: 'ghost', title: 'actual size', onclick: () => { S.zoom = 1; rerenderLeft(); } }, '1:1'),
      h('button', { class: 'ghost', title: 'fit width', onclick: () => { S.zoom = 'fit'; rerenderLeft(); } }, '⤢'),
      h('span', { class: 'sep' }),
      h('button', { class: 'ghost', style: 'width:auto;padding:0 8px', title: 'show instructions instead of source lines', onclick: () => { S.showInstr = !S.showInstr; rerenderLeft(); } }, S.showInstr ? 'source' : 'asm')),
    h('div', { class: 'legend' }, h('span', {}, h('i', { style: 'background:var(--accent)' }), 'condition holds'), h('span', {}, h('i', { style: 'background:var(--jus)' }), 'condition fails (fall-through)'), plainMode() ? h('span', { class: 'muted', title: '⑂ names the source condition a block tests, then the machine test it uses. Dashed blocks contain only a jump. Edge labels are the machine condition, which is often the inverse of the source `if`.' }, '· ⑂ = condition tested · dashed = jump only · edge labels are the machine condition') : [h('span', {}, h('i', { style: 'background:var(--cov)' }), measuredMode() ? 'executed' : 'projected covered'), h('span', {}, h('i', { style: 'background:var(--unc)' }), measuredMode() ? 'not executed' : 'uncovered'), h('span', {}, h('i', { style: 'background:var(--jus)' }), 'justified'), h('span', {}, h('i', { style: 'background:var(--unk)' }), 'unknown')])), wrap);
}
const trunc = (s, n) => s.length > n ? s.slice(0, n - 1) + '…' : s;
function rerenderLeft() { const pane = $('#content .pane'); pane.innerHTML = ''; renderLeft(pane, fn(S.fnId)); }
// One pair of window listeners for the app's whole lifetime, not one per
// graph render (#72). Every zoom, fit-width and tab switch used to call
// enablePan again on a fresh wrapper without ever removing the previous
// pair, so each redraw left its mousemove/mouseup handlers on window
// forever -- still cheap to run individually, but retaining the detached
// graph and everything under it, and accumulating without bound over a long
// review session. A single mutable "who is being dragged right now" makes
// a second registration unnecessary: enablePan only ever adds one
// mousedown listener to its own wrapper, which is freed exactly when the
// wrapper itself is, the same as any other DOM listener.
let panState = null;
// Guarded, not assumed: this file also loads inside the node --test vm
// harness, which has no `window` at module scope (only inside a function
// the tests never call). A single top-level ReferenceError there fails
// every test in the file before any of them runs.
if (typeof window !== 'undefined') {
  window.addEventListener('mousemove', e => {
    if (!panState) return;
    const { wrap, x, y, sl, st } = panState;
    wrap.scrollLeft = sl - (e.clientX - x);
    wrap.scrollTop = st - (e.clientY - y);
  });
  window.addEventListener('mouseup', () => {
    // Setting properties on an already-detached wrapper (the graph was
    // replaced mid-drag) is a harmless no-op, not an error -- this is what
    // "terminate a drag safely if its graph is removed" comes down to:
    // there is nothing to clean up beyond dropping the reference.
    if (panState) panState.wrap.classList.remove('dragging');
    panState = null;
  });
}
function enablePan(wrap) {
  wrap.addEventListener('mousedown', e => {
    if (e.target.closest('.node, .bf-node')) return;
    panState = { wrap, x: e.clientX, y: e.clientY, sl: wrap.scrollLeft, st: wrap.scrollTop };
    wrap.classList.add('dragging');
  });
}

/* ---------------- changes: the commits and tickets that touched this function ---------------- */
// A banner when the history in the evidence no longer matches the repository
// or the files on disk, with the exact command that brings it up to date.
/* Whether the change history is still current. It used to be fetched once
   with every failure swallowed, so a 503 from a busy server left S.fresh
   empty and the stale-history warning simply did not appear -- the unsafe
   direction for evidence (review of #67). A refusal for load, or a failed
   connection, is retried after the Retry-After it names, up to `tries`
   attempts in all; if there is still no answer, the page says freshness is
   unknown rather than saying nothing. */
async function loadFreshness(name, gen, tries = 3) {
  for (let attempt = 1; ; attempt++) {
    let r = null;
    try { r = await authFetch('/api/freshness' + vqOf(name)); } catch (e) { r = null; }
    if (gen !== variantGen) return;
    if (r && r.ok) {
      let f = null;
      try { f = await r.json(); } catch (e) { f = null; }
      if (gen !== variantGen) return;
      if (f) {
        S.fresh = f;
        if (f.stale) { renderTop(); if (!S.traceOpen && (S.fnId == null || S.tab === 'changes')) route(); }
        return;
      }
    }
    if (r && r.status === 401) return; // the token page has taken over
    const retryable = !r || r.status === 503;
    if (!retryable || attempt >= tries) break;
    const secs = r ? parseInt(r.headers.get('retry-after'), 10) : NaN;
    await new Promise(res => setTimeout(res, Math.min(30, Number.isFinite(secs) && secs >= 0 ? secs : 2) * 1000));
    if (gen !== variantGen) return;
  }
  S.fresh = { unknown: true, reasons: ['butterfly could not check whether the change history is still current: the server was busy or the check failed. Reload to try again.'] };
  renderTop();
  if (!S.traceOpen && (S.fnId == null || S.tab === 'changes')) route();
}

function freshnessBanner(container) {
  const f = S.fresh;
  if (f && f.unknown) {
    container.append(h('div', { class: 'note', style: 'color:var(--unc);border-left:3px solid var(--unc);padding-left:10px;margin:6px 0 10px' },
      h('b', {}, 'Change history freshness is unknown. '), f.reasons.join(' ')));
    return;
  }
  if (!f || !f.stale) return;
  const heading = !S.ev.changes && f.requirementsStale && f.requirementsStale.length ? 'Requirements are stale. ' : 'Change history is stale. ';
  container.append(h('div', { class: 'note', style: 'color:var(--unc);border-left:3px solid var(--unc);padding-left:10px;margin:6px 0 10px' },
    h('b', {}, heading), f.reasons.join(' '), ' ',
    f.rerun ? h('span', {}, 'Re-run: ', h('code', {}, f.rerun), ' then reload.') : null));
}

function renderChanges(body, f) {
  const c = S.ev.changes;
  const wrap = h('div', { class: 'mcdc' });
  if (!c) {
    wrap.append(h('div', { class: 'empty', style: 'text-align:left;max-width:56em' }, 'No change history in this evidence. Run ', h('code', {}, `butterfly changes <evidence.json> --since <certified baseline>`), ' and reload: every function then lists the commits and tickets that touched it, and what must be re-verified.'));
    body.append(wrap); return;
  }
  freshnessBanner(wrap);
  const ids = f.commits || [];
  const origin = f.origin ? c.commits.find(x => x.sha === f.origin) : null;
  wrap.append(h('div', { class: 'sub-h' }, `${ids.length} commit${ids.length === 1 ? '' : 's'} touched this function${c.since ? ' since ' + c.since : ' (whole history)'}` +
    (f.origin ? ` · introduced in ${f.origin.slice(0, 7)}${origin ? ' (' + origin.date.slice(0, 10) + ')' : c.since ? ' (before ' + c.since + ')' : ''}` : '')));
  if (!ids.length) {
    wrap.append(h('div', { class: 'muted', style: 'padding:8px 0 14px' }, c.since ? `Not touched between ${c.since} and HEAD.` : 'No commit touched these lines.'));
  } else {
    const t = h('table', { class: 'tt' }, h('tr', {}, h('th', {}, 'date'), h('th', {}, 'ticket'), h('th', {}, 'commit'), h('th', {}, 'author'), h('th', {}, 'subject'), h('th', {}, 'this function')));
    for (const i of ids) {
      const cm = c.commits[i];
      const role = f.origin === cm.sha ? 'added' : 'modified';
      t.append(h('tr', {},
        h('td', { class: 'muted', style: 'white-space:nowrap' }, cm.date.slice(0, 10)),
        h('td', {}, cm.tickets.length ? cm.tickets.map(ti => h('b', { style: 'margin-right:6px' }, c.tickets[ti].id)) : h('span', { class: 'bad', title: 'change outside change control' }, 'no ticket')),
        h('td', { class: 'muted', style: 'white-space:nowrap', title: cm.sha }, cm.short.slice(0, 7)),
        h('td', { class: 'muted' }, cm.author),
        h('td', {}, cm.subject),
        h('td', { class: role === 'added' ? 'ok' : '' }, role)));
    }
    wrap.append(t);
  }
  // what the changes oblige for this function
  const im = c.impact;
  if (!im) {
    wrap.append(h('div', { class: 'note', style: 'margin-top:10px' }, 'Obligations not computed: run ', h('code', {}, 'butterfly impact <evidence.json> --write'), ' and reload.'));
  } else {
    const mine = im.obligations.filter(o => o.functionId === f.id);
    wrap.append(h('div', { class: 'sub-h', style: 'margin-top:12px' }, `Re-verification obligations for this function (${mine.length})`));
    if (!mine.length) wrap.append(h('div', { class: 'muted', style: 'padding:6px 0' }, ids.length ? 'None: covered, tagged, ticketed, nothing stale.' : 'None: not changed in the reported range.'));
    else {
      const ot = h('table', { class: 'tt' }, h('tr', {}, h('th', {}, 'severity'), h('th', {}, 'kind'), h('th', {}, 'target / key / requirement'), h('th', {}, 'detail')));
      for (const ob of mine) {
        const tgt = ob.targetFunction != null ? fn(ob.targetFunction) : null;
        ot.append(h('tr', {},
          h('td', {}, h('span', { class: 'k ' + (ob.severity === 'blocker' ? 'bad' : ob.severity === 'major' ? 'jus' : 'muted'), style: 'font-weight:600' }, ob.severity)),
          h('td', {}, h('code', {}, ob.kind)),
          h('td', {}, tgt ? h('a', { class: 'lnk', onclick: () => navigate(`#/fn/${tgt.id}`) }, tgt.name) : ob.requirement ? h('span', { class: 'req' }, ob.requirement) : h('code', {}, ob.key || ob.file || '')),
          h('td', { class: 'muted', style: 'font-size:11px' }, ob.detail)));
      }
      wrap.append(ot);
    }
  }
  body.append(wrap);
}

/* ---------------- calls (callers & callees) ---------------- */
// ---- the expandable call graph (#100) ----

// How certain a path is. Weakest wins: a chain through two call
// instructions and one address-formed candidate establishes a hypothesis,
// not a reachability fact, and the reader has to be able to see which hop
// made it one (#100).
const CONF_RANK = { fact: 3, run: 2, hypothesis: 1 };
const weaker = (a, b) => (CONF_RANK[a] <= CONF_RANK[b] ? a : b);

/// The neighbours of one function in one direction, already classified by
/// what the evidence actually establishes about each edge.
///
/// Downstream edges come from the disassembly: `callees` is one entry per
/// call instruction target. Inlined and folded entries are facts about the
/// *absence* of a call instruction, so neither is expandable — an inlined
/// body's own calls already appear as this function's calls, and expanding
/// it would show one instruction as two independent facts.
function callNeighbours(f, dir) {
  const out = [];
  if (dir > 0) {
    for (const e of f.callees || []) {
      out.push({ name: e.symbol, fnId: e.functionId, kind: 'direct', conf: 'fact', sites: e.sites || [] });
    }
    for (const i of f.inlined || []) {
      out.push({ name: i.name, fnId: i.functionId, kind: 'inlined', conf: 'fact', openable: false,
        note: 'inlined here — its calls appear as this function\'s calls' });
    }
    for (const c of f.foldedCalls || []) {
      out.push({ name: c.name, fnId: c.functionId, kind: 'folded', conf: 'fact', openable: false,
        note: 'written in the source, no call instruction in the object code' });
    }
    (f.indirectCalls || []).forEach((ic, n) => {
      // A site whose targets are all unknown is missing evidence, not a
      // leaf: it must stay on the graph as the site itself, the way the
      // one-hop view kept it, or a dispatcher with unresolved calls reads
      // as calling nothing at all (review of #101).
      // Its identity is the owning function and the site, not the label:
      // every function numbers its sites from one, and two dispatchers'
      // unknown calls are not one shared target (review of #101).
      if (!(ic.measured || []).length && !(ic.candidates || []).length) {
        out.push({ name: `⇢ indirect call #${n + 1}`, fnId: null, key: `site:${f.id}:${n}`, kind: 'indirect-site', conf: 'hypothesis',
          openable: false, note: `at L${ic.line ?? '?'} · targets unknown — needs analysis` });
      }
      for (const m of ic.measured || []) {
        out.push({ name: m.name, fnId: m.functionId, kind: 'indirect-measured', conf: 'run', via: n + 1,
          note: 'resolved by the trace in this evidence' });
      }
      for (const c of ic.candidates || []) {
        if ((ic.measured || []).some(m => m.symbolId === c.symbolId)) continue;
        out.push({ name: c.name, fnId: c.functionId, kind: 'indirect-candidate', conf: 'hypothesis', via: n + 1,
          note: 'a candidate target, not an observed call' });
      }
    });
  } else {
    for (const e of f.callers || []) {
      out.push({ name: e.symbol, fnId: e.functionId, kind: 'direct', conf: 'fact', sites: e.sites || [] });
    }
    for (const p of f.pointerCallers || []) {
      out.push({ name: p.name, fnId: p.functionId, kind: 'pointer-caller',
        conf: p.kind === 'trace' ? 'run' : 'hypothesis',
        note: p.kind === 'trace' ? 'called through a pointer, seen in the trace' : 'takes this function\'s address — a possible caller' });
    }
  }
  return out;
}

/// The expandable call graph around one function.
///
/// Pure: evidence in, nodes and edges out. No DOM and no module state, so
/// the parts that are easy to get wrong — cycles, confidence along a path,
/// the node budget — are testable without a browser.
///
/// `expanded` is the set of node ids the reader has opened. Direction is
/// part of a node's identity: the same function can sit both upstream and
/// downstream of the focus, and those are two different statements about it.
///
/// Expansion only ever grows away from the focus. A caller's own callers are
/// upstream; its callees are not drawn, because they lead back across the
/// graph and say nothing about what reaches the focus.
function callGraphModel(ev, focusId, expanded, opts) {
  expanded = expanded || new Set();
  opts = opts || {};
  const maxNodes = opts.maxNodes || 140;
  const perNode = opts.perNode || 12;
  // Per-node reveals: extra neighbours the reader asked for past the cap.
  // The cap bounds one expansion; it must not permanently remove call
  // relationships from the view (review of #101).
  const more = opts.more || new Map();
  const focus = (ev.functions || [])[focusId];
  if (!focus) return { nodes: [], edges: [], truncated: false, budget: maxNodes };

  // How definite a call kind is, independent of the path that found it. A
  // node reached both as an inlined occurrence and as a direct call is a
  // real function with a real call instruction somewhere -- the inlined
  // status belongs to that one occurrence, never to the function.
  const KIND_RANK = { self: 9, direct: 6, 'indirect-measured': 5, 'indirect-candidate': 4, 'pointer-caller': 3, inlined: 2, folded: 1, 'indirect-site': 0 };

  const nodes = new Map();
  // Edges dedupe by identity, keeping the strongest confidence seen: a
  // reconciliation pass may walk the same edge again with a better path.
  const edgeMap = new Map();
  let truncated = false;

  // External symbols dedupe by name -- one memcpy is one memcpy -- but a
  // neighbour that carries its own key (an unresolved site) is only itself.
  const nodeId = (dir, nb) => (nb.key != null ? `${dir}:${nb.key}` : nb.fnId == null ? `${dir}:ext:${nb.name}` : `${dir}:${nb.fnId}`);
  const addEdge = (from, to, kind, conf, cycle, dir, via) => {
    const key = `${from}|${to}|${kind}|${via ?? ''}`;
    const prev = edgeMap.get(key);
    if (!prev || CONF_RANK[conf] > CONF_RANK[prev.conf]) edgeMap.set(key, { from, to, kind, conf, cycle, dir });
  };

  nodes.set('focus', {
    id: 'focus', fnId: focusId, name: focus.name, dir: 0, depth: 0,
    kind: 'self', conf: 'fact', openable: false, expandable: false, hidden: 0, cycle: false,
  });

  // Breadth first, so a node reached by two paths keeps the shorter one and
  // the budget is spent near the focus rather than down one deep branch.
  // A node is re-enqueued when a later path improves it -- a stronger
  // confidence, or openability it did not have -- so the state everything
  // downstream inherited is recomputed rather than frozen by whichever
  // occurrence enumeration happened to produce first (review of #101).
  // Termination: both upgrades are monotone and bounded, so each node is
  // revisited at most a handful of times.
  const enqueued = new Map(); // id -> best conf it was queued with
  const queue = [{ id: 'focus', fnId: focusId, dir: 0, depth: 0, conf: 'fact', chain: [focusId] }];
  enqueued.set('focus', 'fact');

  while (queue.length) {
    const cur = queue.shift();
    const dirs = cur.depth === 0 ? [-1, 1] : [cur.dir];
    for (const dir of dirs) {
      if (cur.depth > 0 && !expanded.has(cur.id)) continue;
      if (cur.fnId == null) continue;
      const f = ev.functions[cur.fnId];
      if (!f) continue;

      const all = callNeighbours(f, dir);
      const limit = perNode + (more.get(cur.id + ':' + dir) || 0);
      const shown = all.slice(0, limit);
      const parent = nodes.get(cur.id);
      // Recomputed per visit, per direction: assignment let one direction
      // overwrite the other on the focus, and accumulation across revisits
      // would double-count on every reconciliation pass.
      if (parent) parent['hidden' + (dir > 0 ? 'Down' : 'Up')] = all.length - shown.length;

      for (const nb of shown) {
        const conf = weaker(cur.conf, nb.conf);
        const id = nodeId(dir, nb);
        const isCycle = nb.fnId != null && cur.chain.includes(nb.fnId);
        const nbOpen = nb.openable !== false && nb.fnId != null;

        let node = nodes.get(id);
        if (!node) {
          if (nodes.size >= maxNodes) { truncated = true; continue; }
          const external = nb.fnId == null;
          const target = external ? null : ev.functions[nb.fnId];
          const outward = external || !target ? [] : callNeighbours(target, dir);
          node = {
            id, fnId: nb.fnId, name: nb.name, dir, depth: cur.depth + 1,
            kind: nb.kind, conf, note: nb.note || null, via: nb.via,
            external,
            cycle: isCycle,
            openable: nbOpen,
            expandable: nbOpen && !isCycle && outward.length > 0,
            outward: outward.length,
            hiddenUp: 0, hiddenDown: 0,
          };
          nodes.set(id, node);
          if (!isCycle && nbOpen) {
            queue.push({ id, fnId: nb.fnId, dir, depth: cur.depth + 1, conf, chain: cur.chain.concat([nb.fnId]) });
            enqueued.set(id, conf);
          }
        } else {
          // Reconcile: this occurrence may establish more than the first
          // one did. An inlined first occurrence must not make a function
          // later reached by a real call permanently non-expandable, and a
          // candidate-first path must not leave a directly-called function
          // marked hypothetical (review of #101).
          //
          // Once a node is openable its confidence is that of the best call
          // path to it, and only a call path can change it. A folded or
          // inlined occurrence is a fact about the absence of a call; it
          // establishes no route to the out-of-line body, so its certainty
          // must not be lent to a candidate path that does reach it. Its own
          // edge still says what it is (review of #101).
          let improved = false;
          if ((KIND_RANK[nb.kind] ?? 0) > (KIND_RANK[node.kind] ?? 0)) { node.kind = nb.kind; node.note = nb.note || null; node.via = nb.via; }
          if (nbOpen && !node.openable) {
            node.openable = true;
            node.conf = conf;
            const target = ev.functions[nb.fnId];
            const outward = target ? callNeighbours(target, dir) : [];
            node.outward = outward.length;
            node.expandable = !node.cycle && outward.length > 0;
            improved = true;
          } else if ((nbOpen || !node.openable) && CONF_RANK[conf] > CONF_RANK[node.conf]) {
            node.conf = conf;
            improved = nbOpen;
          }
          if (improved && !isCycle && node.openable) {
            const best = enqueued.get(id);
            if (best == null || CONF_RANK[node.conf] > CONF_RANK[best]) {
              queue.push({ id, fnId: nb.fnId, dir, depth: node.depth, conf: node.conf, chain: cur.chain.concat([nb.fnId]) });
              enqueued.set(id, node.conf);
            }
          }
        }
        addEdge(dir > 0 ? cur.id : id, dir > 0 ? id : cur.id, nb.kind, conf, isCycle, dir, nb.via);
      }
    }
  }

  const out = [...nodes.values()].map(n => ({ ...n, hidden: (n.hiddenUp || 0) + (n.hiddenDown || 0) }));
  return { nodes: out, edges: [...edgeMap.values()], truncated, budget: maxNodes };
}

/// Place the call graph's nodes: depth on x, packed on y.
///
/// Pure, like the model: nodes and edges in, coordinates out. Hand-rolled
/// rather than delegated to a layout library because the viewer serves
/// `script-src 'self'` with no `unsafe-eval` (crates/view/src/lib.rs), so
/// nothing can be fetched from a CDN — and after the model has broken cycles
/// the structure is layered enough that a full Sugiyama pass would be more
/// machinery than the picture needs.
///
/// Callers sit at negative depth and callees at positive, so the focus stays
/// in the middle and the reader's left-to-right intuition — what reaches
/// this, then this, then what it reaches — survives expansion.
function callGraphLayout(graph, opts) {
  opts = opts || {};
  const NW = opts.nodeWidth || 180;
  const NH = opts.nodeHeight || 34;
  const XGAP = opts.xGap || 90;
  const YGAP = opts.yGap || 12;
  const PAD = opts.pad || 20;

  const nodes = graph.nodes.map(n => ({ ...n }));
  if (!nodes.length) return { nodes: [], edges: [], width: 0, height: 0 };

  // Signed depth: a caller three hops upstream is at -3.
  for (const n of nodes) n.x0 = n.dir === 0 ? 0 : n.dir * n.depth;

  // Group by column, keeping the order the model produced. That order is
  // breadth-first from the focus, so siblings stay together and a node's
  // children sit near it without any crossing-minimisation pass.
  const byCol = new Map();
  for (const n of nodes) {
    if (!byCol.has(n.x0)) byCol.set(n.x0, []);
    byCol.get(n.x0).push(n);
  }

  // Order children under their parent: walk outward from the focus so each
  // column is laid out after the one that feeds it.
  const parentOf = new Map();
  for (const e of graph.edges) {
    // the edge's far end, relative to the focus, is the child
    const a = nodes.find(n => n.id === e.from);
    const b = nodes.find(n => n.id === e.to);
    if (!a || !b) continue;
    const child = Math.abs(a.x0) > Math.abs(b.x0) ? a : b;
    const parent = child === a ? b : a;
    if (child !== parent && !parentOf.has(child.id)) parentOf.set(child.id, parent.id);
  }

  const cols = [...byCol.keys()].sort((p, q) => Math.abs(p) - Math.abs(q));
  const centreOf = new Map();
  for (const c of cols) {
    const col = byCol.get(c);
    if (c !== 0) {
      // stable sort by the parent's placed centre, so edges run mostly
      // straight instead of crossing the column
      col.sort((a, b) => (centreOf.get(parentOf.get(a.id)) ?? 0) - (centreOf.get(parentOf.get(b.id)) ?? 0));
    }
    const total = col.length * NH + Math.max(0, col.length - 1) * YGAP;
    col.forEach((n, i) => {
      n.w = NW;
      n.h = NH;
      n.y = -total / 2 + i * (NH + YGAP);
      n.x = c * (NW + XGAP);
      centreOf.set(n.id, n.y + NH / 2);
    });
  }

  // Shift everything positive and pad, so the caller can use the numbers
  // directly as an SVG viewBox without a transform of its own.
  const minX = Math.min(...nodes.map(n => n.x));
  const minY = Math.min(...nodes.map(n => n.y));
  for (const n of nodes) {
    n.x += PAD - minX;
    n.y += PAD - minY;
  }
  const width = Math.max(...nodes.map(n => n.x + n.w)) + PAD;
  const height = Math.max(...nodes.map(n => n.y + n.h)) + PAD;

  const at = new Map(nodes.map(n => [n.id, n]));
  const edges = graph.edges.map(e => {
    const a = at.get(e.from);
    const b = at.get(e.to);
    if (!a || !b) return null;
    // A cycle edge back to a node in the same column would be a zero-length
    // line; give it a visible loop instead.
    const selfish = a.id === b.id;
    return {
      ...e,
      x1: a.x + a.w, y1: a.y + a.h / 2,
      x2: b.x, y2: b.y + b.h / 2,
      selfish,
    };
  }).filter(Boolean);

  return { nodes, edges, width, height };
}

/// Which functions the reader has opened, and for which focus.
///
/// Kept beside the graph rather than in the URL: expansion is a way of
/// reading, not a place, and a link someone shares should open the function
/// rather than a particular shape of somebody else's exploration.
let callsOpen = { fnId: null, set: new Set(), more: new Map() };

function callsState(fnId) {
  if (callsOpen.fnId !== fnId) callsOpen = { fnId, set: new Set(), more: new Map() };
  return callsOpen;
}

/// The class that carries an edge's standing into the stylesheet. Kind first,
/// because what an edge *is* matters more to a reviewer than whether the
/// test run happened to take it.
const callNodeClass = n => {
  const byKind = {
    'direct': '',
    'inlined': 'inl',
    'folded': 'fold',
    'indirect-measured': 'ptr-meas',
    'indirect-candidate': 'ptr-cand ptr',
    'pointer-caller': 'ptr',
    'indirect-site': 'ptr',
    'self': 'self',
  }[n.kind] ?? '';
  return [byKind, n.external ? 'ext' : '', n.cycle ? 'cyc' : '', n.conf === 'hypothesis' ? 'guess' : ''].filter(Boolean).join(' ');
};

/// One line under the name, saying what this node is and how it is known.
function callNodeSub(n) {
  if (n.kind === 'self') {
    const f = fn(n.fnId);
    return `${unrecorded(f) ? 'no coverage record' : `${f.count} calls`} · v(G) ${f.complexity?.cyclomaticObject ?? '—'}`;
  }
  if (n.cycle) return 'already shown — recursion';
  if (n.kind === 'inlined') return 'inlined — its calls are this function\'s';
  if (n.kind === 'folded') return 'folded away — no call instruction';
  if (n.kind === 'indirect-site') return n.note || 'targets unknown — needs analysis';
  // The STATEMENT first, the reference to it second. These labels are longer
  // than the node is wide, so one of the two halves is dropped when it is
  // drawn (`fitSub` below); with the pointer first, what survived on the node
  // was "via pointer #1 · candidate, no…" -- the reference kept and the one
  // sentence that stops a hypothesis reading as a fact cut off mid-word
  // (#214). Ordered this way the sentence is what survives, and the node's
  // <title> still carries the whole of it.
  if (n.kind === 'indirect-measured') return `seen in the trace · via pointer #${n.via}`;
  if (n.kind === 'indirect-candidate') return `candidate, not observed · via pointer #${n.via}`;
  if (n.kind === 'pointer-caller') return n.conf === 'run' ? 'called through a pointer, in the trace' : 'takes this address — possible caller';
  if (n.external) return 'outside the covered source set';
  const f = n.fnId != null ? fn(n.fnId) : null;
  return f ? (unrecorded(f) ? 'no coverage record' : `called ${f.count}×`) : '';
}

// How much of a node's two text rows actually fits inside it.
//
// The budgets were `n.w / 8` and `n.w / 6`, which were wrong twice over: they
// counted the whole node, though the text starts 10px in and the box ends
// 10px before its own border, and they ignored the controls that sit on the
// SAME baseline -- `→` and `+N more…` on the sub row, `+N`/`−` on the name
// row. So the labels both overran the node's border and were cut off
// mid-word: "via pointer #1 · candidate, no…" drew to x=196.6 on a 190-wide
// box, and the external node's "outside the covered source set" to x=190.6
// (measured in ui/browser/checks/calls.cjs, which pins both).
//
// The advances are of the monospace the two classes set, 11.5px for the name
// and 10px for the sub. They are measured, not assumed, and the browser
// check re-measures them on the host it runs on, so a font that renders
// wider here fails there rather than silently clipping.
const NAME_ADVANCE = 6.92, SUB_ADVANCE = 6.02, NODE_PAD = 10;
/// Width in pixels the control on a row takes from the text beside it.
const CTL = { more: 17, go: 14, capped: 56 };
const nameBudget = n => Math.max(6, Math.floor(
  (n.w - 2 * NODE_PAD - (n.expandable ? CTL.more : 0) - (n.hidden > 0 && n.openable ? CTL.go : 0)) / NAME_ADVANCE));
const subBudget = n => Math.max(6, Math.floor(
  (n.w - 2 * NODE_PAD - (n.hidden > 0 ? CTL.capped : (n.openable && n.fnId != null && n.kind !== 'self') ? CTL.go : 0)) / SUB_ADVANCE));
/// Fit a `·`-separated sub-label by dropping whole trailing segments, so what
/// is drawn on the node is a complete statement rather than a cut-off one.
/// Only when even the first segment does not fit is it cut by characters.
const fitSub = (s, budget) => {
  if (s.length <= budget) return s;
  const parts = s.split(' · ');
  for (let k = parts.length - 1; k >= 1; k--) {
    const cut = `${parts.slice(0, k).join(' · ')} …`;
    if (cut.length <= budget) return cut;
  }
  return trunc(s, budget);
};

function renderCalls(body, f) {
  const state = callsState(f.id);
  const expanded = state.set;
  const graph = callGraphModel(S.ev, f.id, expanded, { more: state.more });
  // 210, not 190: at 190 the correct budget above leaves the sub row 25
  // characters, which "candidate, not observed …" fills exactly and the
  // external node's "outside the covered source set" does not fit at all --
  // so the node has to carry a little more width for these labels to be
  // readable as the statements they are (#214).
  const laid = callGraphLayout(graph, { nodeWidth: 210, nodeHeight: 38 });

  const svg = h('svg:svg', { width: laid.width, height: laid.height, viewBox: `0 0 ${laid.width} ${laid.height}` });
  const defs = h('svg:defs');
  for (const c of ['cov', 'unc', 'unk']) {
    defs.append(h('svg:marker', { id: 'bfarr-' + c, viewBox: '0 0 10 10', refX: 9, refY: 5, markerWidth: 7, markerHeight: 7, orient: 'auto' },
      h('svg:path', { d: 'M0 0L10 5L0 10z', fill: `var(--${c})` })));
  }
  svg.append(defs);

  const edgeCls = e => (e.conf === 'hypothesis' ? 'ptr' : e.conf === 'run' ? 'ptr-meas' : plainMode() ? 'unk' : 'cov');
  for (const e of laid.edges) {
    if (e.selfish) {
      // a loop above the node, so recursion is visible rather than a
      // zero-length line hidden under the box
      const n = laid.nodes.find(x => x.id === e.from);
      svg.append(h('svg:path', { class: 'edge ' + edgeCls(e),
        d: `M${n.x + n.w * 0.35} ${n.y} C ${n.x + n.w * 0.2} ${n.y - 26}, ${n.x + n.w * 0.8} ${n.y - 26}, ${n.x + n.w * 0.65} ${n.y}` }));
      continue;
    }
    svg.append(h('svg:path', { class: 'edge ' + edgeCls(e),
      d: `M${e.x1} ${e.y1} C ${(e.x1 + e.x2) / 2} ${e.y1}, ${(e.x1 + e.x2) / 2} ${e.y2}, ${e.x2} ${e.y2}`,
      'marker-end': `url(#bfarr-${edgeCls(e) === 'ptr-meas' ? 'cov' : edgeCls(e) === 'ptr' ? 'unk' : edgeCls(e)})` }));
  }

  const redraw = () => { body.replaceChildren(); renderCalls(body, f); };

  for (const n of laid.nodes) {
    const cls = ['bf-node', callNodeClass(n), n.expandable ? 'can-open' : '', expanded.has(n.id) ? 'is-open' : ''].filter(Boolean).join(' ');
    const g = h('svg:g', { class: cls, transform: `translate(${n.x},${n.y})` });
    g.append(h('svg:rect', { width: n.w, height: n.h }));
    g.append(h('svg:title', {}, `${n.name}\n${callNodeSub(n)}`));
    g.append(h('svg:text', { x: NODE_PAD, y: 16 }, trunc(n.name, nameBudget(n))));
    g.append(h('svg:text', { class: 'sub', x: NODE_PAD, y: 29 }, fitSub(callNodeSub(n), subBudget(n))));

    // Expanding is the node's own gesture: one click, no waiting to find out
    // whether a second is coming.
    if (n.expandable) {
      const open = expanded.has(n.id);
      g.setAttribute('tabindex', '0');
      g.setAttribute('role', 'button');
      g.setAttribute('aria-expanded', open ? 'true' : 'false');
      g.setAttribute('aria-label', `${n.name}, ${open ? 'collapse' : `expand ${n.outward} more`}`);
      const toggle = () => { open ? expanded.delete(n.id) : expanded.add(n.id); redraw(); };
      g.addEventListener('click', toggle);
      g.addEventListener('keydown', e => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); toggle(); } });
      g.append(h('svg:text', { class: 'more', x: n.w - 10, y: 16, 'text-anchor': 'end' }, open ? '−' : `+${n.outward}`));
    }

    // Neighbours this node has but the graph did not draw. Without saying
    // so, a capped node is indistinguishable from a fully drawn one, and the
    // reader would take an incomplete picture for the whole of it.
    if (n.hidden > 0) {
      // A control, not a caption: the cap bounds one expansion, it must not
      // permanently remove call relationships from the view (review of
      // #101). Clicking raises this node's own limit, in the direction(s)
      // actually capped, within the overall budget.
      const reveal = () => {
        if (n.hiddenUp > 0) state.more.set(n.id + ':-1', (state.more.get(n.id + ':-1') || 0) + 12);
        if (n.hiddenDown > 0) state.more.set(n.id + ':1', (state.more.get(n.id + ':1') || 0) + 12);
        redraw();
      };
      const more = h('svg:text', { class: 'capped', x: n.w - 10, y: n.h - 8, 'text-anchor': 'end',
        role: 'button', tabindex: '0', onclick: ev => { ev.stopPropagation(); reveal(); } }, `+${n.hidden} more…`);
      more.addEventListener('keydown', ev => { if (ev.key === 'Enter' || ev.key === ' ') { ev.preventDefault(); ev.stopPropagation(); reveal(); } });
      more.append(h('svg:title', {}, `show more of the ${n.hidden} neighbour(s) not drawn`));
      g.append(more);
    }

    // Opening in the source pane is a separate control, so the graph is
    // never lost by a click meant to look deeper.
    if (n.openable && n.fnId != null && n.kind !== 'self') {
      const go = h('svg:text', { class: 'go', x: n.w - 10, y: n.hidden > 0 ? 16 : n.h - 8, 'text-anchor': 'end',
        onclick: ev => { ev.stopPropagation(); navigate(`#/fn/${n.fnId}`); } }, '→');
      go.append(h('svg:title', {}, `open ${n.name}`));
      g.append(go);
    }
    svg.append(g);
  }

  const wrap = h('div', { class: 'graph-wrap' }, svg);
  enablePan(wrap);

  const up = graph.nodes.filter(n => n.dir < 0).length;
  const down = graph.nodes.filter(n => n.dir > 0).length;
  const guesses = graph.nodes.filter(n => n.conf === 'hypothesis').length;
  body.append(h('div', { class: 'graph-bar' },
    h('span', { class: 'muted' }, `${up} upstream · ${down} downstream${expanded.size ? ` · ${expanded.size} expanded` : ''}`),
    graph.truncated ? h('span', { class: 'warn-tag' }, `stopped at ${graph.budget} nodes`) : null,
    guesses ? h('span', {}, h('i', { style: 'display:inline-block;width:10px;height:2px;border-top:2px dashed var(--jus);vertical-align:middle;margin-right:4px' }),
      h('span', { class: 'muted' }, `${guesses} reached only through a candidate — a hypothesis, not a measured path`)) : null,
    h('span', { class: 'muted' }, 'click a node to expand · → opens it')), wrap);
}

/* ---------------- object code ---------------- */
function renderObject(body, f) {
  const o = f.object; const fl = file(f.fileId);
  const t = h('table', { class: 'obj' + (plainMode() ? ' plain' : '') });
  const cols0 = hasMeasured() ? 5 : 4;
  const appendBody = ob => {
  const gapById = new Map(ob.gaps.map(g => [g.id, g]));
  // Object-code MC/DC points of this body's compiled copy (§9.3): each
  // opens its decision and copy in the MC/DC tab.
  const omAt = omPointsAt(ob);
  // A body of the same symbol that is not the flight ELF's says why it has
  // no marks, rather than looking untraced.
  const omo = S.ev.objectMcdc;
  if (omo && !omBodyIsFlight(ob) && omo.decisions.some(d => d.copies.some(cp => cp.symbol === ob.symbol))) {
    t.append(h('tr', { class: 'blk om-other' }, h('td', { colspan: cols0 }, ob.objectSha256
      ? `Object-code MC/DC was measured on the flight ELF ${omo.campaign.elfSha256.slice(0, 12)}…; this body is from another object (${ob.objectSha256.slice(0, 12)}…), so none of its instructions is marked.`
      : `Object-code MC/DC was measured on the flight ELF ${omo.campaign.elfSha256.slice(0, 12)}…; this body records no object identity (evidence written before it was recorded), so none of its instructions is marked.`)));
  }
  // block ids are per body: only the function's own body's rows answer to
  // the Flow graph's block selection
  const blockId = b => ob === o ? b.id : null;
  for (const b of ob.blocks) {
    const st = blockStatus(f, b);
    t.append(h('tr', { class: 'blk', 'data-block': blockId(b) }, h('td', { colspan: hasMeasured() ? 5 : 4 },
      h('b', {}, `B${b.id}`), ` · ${hex(b.address)} · ${b.kind} · ${b.instrs.length} instr · `,
      h('span', { style: `color:var(--${st === 'jus' ? 'jus' : st})` }, blockStatusLabel(st)),
      b.succs.length ? ` · → ${b.succs.map(e => `B${e.to}${e.kind === 'taken' ? '(T)' : e.kind === 'fallthrough' ? '(F)' : ''}`).join(', ')}` : ' · exit',
      b.note ? h('span', { class: 'infer', title: b.note }, ' · inferred ⓘ') : null,
      b.diverges ? h('span', { class: 'infer', title: b.diverges }, ' · does not return ⓘ') : null)));
    for (const l of (b.inferredLines || [])) {
      t.append(h('tr', { class: 'srcl inf ' + lineStatus(f.fileId, l), 'data-line': l, onclick: () => selectLine(l), onmouseenter: () => hl('line', l, true), onmouseleave: () => hl('line', l, false), title: 'no instruction is attributed to this line; assigned to this block by branch-outcome inference' },
        h('td', { colspan: cols0 }, h('span', { class: 'sln' }, `≈ L${l}`), plainMode() ? null : h('span', { class: 'scnt' }, `${lineCount(f.fileId, l) ?? 0}×`), h('span', { class: 'scode', html: highlight((fl.text[l - 1] || '').trim()) }), h('span', { class: 'muted', style: 'margin-left:8px;font-size:11px' }, 'inferred — no instruction attributed'))));
    }
    let curLine; let curInl = null;
    for (const ins of b.instrs) {
      const st = instrStatus(f, ins); const ctl = ins.flags.length > 0;
      const gaps = ins.gapIds.map(id => gapById.get(id)).filter(Boolean);
      // inlined-callee boundary marker
      if ((ins.inlined ?? null) !== (curInl ?? null)) {
        curInl = ins.inlined ?? null;
        if (curInl != null) { const inl = f.inlined[curInl]; t.append(h('tr', { class: 'inlmark' }, h('td', { colspan: cols0 }, '⤷ inlined ', h('code', {}, inl.name), inl.callLine ? ` (called at L${inl.callLine})` : '', inl.functionId != null ? h('a', { class: 'lnk', style: 'margin-left:8px', onclick: () => navigate(`#/fn/${inl.functionId}`) }, 'open') : null))); }
        else t.append(h('tr', { class: 'inlmark end' }, h('td', { colspan: cols0 }, '⤶ back in ', h('code', {}, f.name))));
      }
      // interleave the source line the following instructions implement.
      // The line is a line OF A FILE: code inlined from a header carries its
      // own fileId, and its status, count, text and tags are that file's,
      // not the function's own file's at the same number (#317). Two files'
      // line 12 in a row are two source rows, not one.
      const fid = insFileId(f, ins);
      const ownFile = fid === f.fileId;
      const srcFile = ownFile ? fl : file(fid);
      const lineKeyOf = ins.line == null ? 'none' : `${fid}:${ins.line}`;
      if (lineKeyOf !== curLine) {
        curLine = lineKeyOf;
        const cols = hasMeasured() ? 5 : 4;
        if (ins.line) {
          const ls = lineStatus(fid, ins.line); const cnt = lineCount(fid, ins.line);
          const ltags = insLineTags(f, ins);
          t.append(h('tr', { class: 'srcl ' + ls, 'data-line': ownFile ? ins.line : '', onclick: ownFile ? () => selectLine(ins.line) : null, onmouseenter: ownFile ? () => hl('line', ins.line, true) : null, onmouseleave: ownFile ? () => hl('line', ins.line, false) : null },
            h('td', { colspan: cols }, h('span', { class: 'sln' }, `${srcFile !== fl ? srcFile.display + ':' : ''}L${ins.line}`), plainMode() || cnt == null ? null : h('span', { class: 'scnt' }, `${cnt}×`), h('span', { class: 'scode', html: highlight((srcFile.text[ins.line - 1] || '').trim()) }), ltags.map(r => h('span', { class: 'req', style: 'margin-left:8px', title: 'requirement tagged on this line: the instructions below implement it' }, r)))));
        } else {
          t.append(h('tr', { class: 'srcl none' }, h('td', { colspan: cols }, h('span', { class: 'sln' }, ins.line === 0 ? 'L0' : '—'), h('span', { class: 'scode muted' }, ins.line === 0 ? 'compiler-generated (line 0)' : 'no source line'))));
        }
      }
      const tr = h('tr', { class: 'i ' + st, 'data-line': ownFile && ins.line ? ins.line : '', 'data-block': blockId(b), title: ins.line ? `${srcFile.display}:${ins.line}  ${(srcFile.text[ins.line - 1] || '').trim()}` : 'no source line',
        onmouseenter: ownFile && ins.line ? () => hl('line', ins.line, true) : null, onmouseleave: ownFile && ins.line ? () => hl('line', ins.line, false) : null, onclick: ownFile && ins.line ? () => selectLine(ins.line) : null });
      // requirement(s) this instruction implements: its own source line's tag
      // (of the file the line is in), else the inlined callee's, else the
      // function's; compiler-generated code gets none
      const generated = ins.origin && !ins.origin.startsWith('inlined:');
      const lineTags = insLineTags(f, ins);
      let ireqs = [];
      if (!generated) {
        if (lineTags.length) ireqs = lineTags;
        else if (ins.inlined != null && f.inlined[ins.inlined] && f.inlined[ins.inlined].functionId != null) ireqs = fn(f.inlined[ins.inlined].functionId).requirements;
        else ireqs = f.requirements;
      }
      tr.append(h('td', { class: 'a' }, ins.addr.toString(16)), h('td', { class: 'm' + (ctl ? ' ctl' : '') }, ins.mnemonic), h('td', { class: 'op' }, ins.operands,
        ins.origin ? h('span', { class: 'org ' + (generated ? 'gen' : 'inl'), title: generated ? 'compiler-generated: not directly traceable to a source statement of this function (6.4.4.2.b)' : 'attributed to an inlined callee' }, generated ? '⚙ ' + ins.origin : '⤷ ' + ins.origin.slice(8)) : null,
        ireqs.map(r => h('span', { class: 'org rq', title: 'implements requirement ' + r + (lineTags.includes(r) ? ' (tagged on this line)' : ' (function-level tag)') }, r)),
        (omAt.get(ins.addr) || []).map(({ d, cp, p }) => h('span', { class: 'org om-mark', 'data-om': d.id, title: `object-code MC/DC: ${p.role}${p.condition != null ? ` of condition C${p.condition + 1}` : ''} of decision ${d.id} (${d.text}), copy ${cp.id} — open it in the MC/DC tab`,
          onclick: e => { e.stopPropagation(); omOpen(d, cp); } }, `◆ ${d.id} ${p.condition != null ? 'C' + (p.condition + 1) : p.role}`))));
      if (hasMeasured()) tr.append(h('td', { class: 'x', title: 'executions in the trace' }, ins.measured == null ? '·' : ins.measured));
      tr.append(
        h('td', { class: 'g' }, gaps.map(g => h('span', { class: 'gapmark' + (resFor(g.key) ? ' res' : ''), title: `${slug(g.kind)}: ${g.description}`, onclick: e => { e.stopPropagation(); S.focusGap = g.key; setTab('gaps'); } }, '▲'))));
      t.append(tr);
    }
  }
  };
  appendBody(o);
  // The constructor/destructor variants (#266): the same rows, under a header
  // that says what each is and why its status is not read from line counts.
  for (const v of (f.variants || [])) {
    const why = f.count === 0 ? 'the body never ran, so neither did this variant: projected uncovered'
      : 'no coverage counter of its own: whether it ran is not established, so its instructions are projected unknown, not covered';
    t.append(h('tr', { class: 'blk' }, h('td', { colspan: cols0 },
      h('b', {}, `${v.variant} · ${VARIANT_ROLE[v.variant] || 'constructor/destructor variant'}`), ` · ${v.symbol} @ ${hex(v.address)} (${v.size} B) · ${v.instrTotal} instr · `,
      h('span', { style: `color:var(--${f.count === 0 ? 'unc' : 'jus'})` }, why),
      hasMeasured() ? h('span', {}, ` · ${v.instrMeasuredCovered ?? 0} executed in trace`) : null)));
    appendBody(v);
  }
  // source lines of the function that own no instruction at all
  const owned = new Set(); for (const bb of o.blocks) { for (const i of bb.instrs) if (i.line && insFileId(f, i) === f.fileId) owned.add(i.line); for (const l of (bb.inferredLines || [])) owned.add(l); }
  const orphan = []; for (let l = f.lineStart; l <= f.lineEnd; l++) { if (owned.has(l)) continue; const c = lineCount(f.fileId, l); if (c == null) continue; const txt = (fl.text[l - 1] || '').trim(); if (!txt || txt === '}' || txt === '{') continue; orphan.push([l, c]); }
  if (orphan.length) {
    t.append(h('tr', { class: 'blk' }, h('td', { colspan: cols0 }, h('b', {}, 'Source lines with no object code'), ' · merged, predicated or optimised away — their coverage exists only at source level')));
    for (const [l, c] of orphan) t.append(h('tr', { class: 'srcl orphan ' + lineStatus(f.fileId, l), 'data-line': l, onclick: () => selectLine(l), onmouseenter: () => hl('line', l, true), onmouseleave: () => hl('line', l, false) },
      h('td', { colspan: cols0 }, h('span', { class: 'sln' }, `L${l}`), plainMode() ? null : h('span', { class: 'scnt' }, `${c}×`), h('span', { class: 'scode', html: highlight((fl.text[l - 1] || '').trim()) }))));
  }
  const reqBar = f.requirements.length ? h('div', { class: 'pane-tools', style: 'gap:6px' }, h('span', { class: 'muted' }, 'implements'), f.requirements.map(r => h('span', { class: 'req' }, r)), h('span', { class: 'muted', style: 'margin-left:6px' }, '— every instruction below is object code for these requirements; line tags narrow it further')) : null;
  if (reqBar) body.append(reqBar);
  const tot = objTotals(f);
  body.append(h('div', { class: 'pane-tools' }, h('span', {}, `${tot.instrTotal} instructions · `), h('span', { style: 'color:var(--cov)' }, `${tot.instrProjectedCovered} projected covered`), h('span', {}, '·'), h('span', { style: 'color:var(--unc)' }, `${tot.instrProjectedUncovered} uncovered`), h('span', {}, '·'), h('span', {}, `${tot.instrUnknown} unknown`), hasMeasured() ? h('span', { style: 'color:var(--accent-2)' }, `· ${tot.instrMeasuredCovered} executed in trace`) : null, h('span', { style: 'color:var(--jus)', title: Object.entries(tot.compilerGenerated).map(([k, v]) => `${k}: ${v}`).join('\n') }, `· ⚙ ${Object.values(tot.compilerGenerated).reduce((a, b) => a + b, 0)} compiler-generated`), h('span', { style: 'margin-left:auto' }, '▲ = gap finding')), t);
}

/* ---------------- gaps ---------------- */
function renderGaps(body, f) {
  const gaps = fnGaps(f); const fl = file(f.fileId);
  const wrap = h('div', { class: 'gaps' });
  const ds = f.object ? objTotals(f).disagreements : [];
  if (hasMeasured() && ds.length) {
    const byKind = {}; for (const d of ds) byKind[d.kind] = (byKind[d.kind] || 0) + 1;
    const lbl = { projectedNotExecuted: ['pne', 'projected covered, not in trace'], executedNotProjected: ['enp', 'in trace, projected uncovered'], executedUnknown: ['eu', 'in trace, no projection'] };
    const box = h('div', { class: 'dec' }, h('div', { class: 'dec-head' }, h('span', {}, h('b', {}, 'Projection vs trace')), Object.entries(byKind).map(([k, n]) => h('span', { class: 'chip' }, h('span', { class: 'k ' + lbl[k][0], style: 'font-size:10px' }, lbl[k][1]), h('b', {}, n)))),
      h('div', { class: 'note', style: 'margin:8px 10px' }, S.ev.measured.caveats[S.ev.measured.caveats.length - 1]));
    // one row per (kind, source line): instruction count, address range, max executions
    const groups = new Map();
    for (const d of ds) { const k = `${d.kind}:${d.line ?? 'none'}`; if (!groups.has(k)) groups.set(k, { kind: d.kind, line: d.line, n: 0, lo: d.addr, hi: d.addr, max: 0 }); const g = groups.get(k); g.n++; g.lo = Math.min(g.lo, d.addr); g.hi = Math.max(g.hi, d.addr); g.max = Math.max(g.max, d.measured); }
    const rows = [...groups.values()].sort((a, b) => a.kind.localeCompare(b.kind) || (a.line ?? 0) - (b.line ?? 0));
    const list = h('div');
    for (const g of rows.slice(0, 80)) list.append(h('div', { class: 'dis' }, h('span', { class: 'k ' + lbl[g.kind][0] }, lbl[g.kind][1]), h('span', {}, h('a', { class: 'lnk', onclick: () => { S.tab = 'object'; location.hash = `#/fn/${f.id}/object`; } }, g.lo === g.hi ? hex(g.lo) : `${hex(g.lo)}–${hex(g.hi)}`), ` · ${g.n} instr`, g.line ? [' · ', h('a', { class: 'lnk', onclick: () => selectLine(g.line) }, `L${g.line}`), ' ', h('span', { class: 'muted' }, (fl.text[g.line - 1] || '').trim().slice(0, 50))] : [' · ', h('span', { class: 'muted' }, 'no source line')]), h('span', { class: 'muted' }, g.max ? `${g.max}×` : '0×')));
    if (rows.length > 80) list.append(h('div', { class: 'muted', style: 'padding:6px 10px' }, `… ${rows.length - 80} more lines`));
    box.append(list); wrap.append(box);
  }
  if (!gaps.length) { wrap.append(h('div', { class: 'empty' }, 'No object-code gaps: every instruction maps to an instrumented source line and every source decision has a matching object-level branch.')); body.append(wrap); return; }
  const byKind = {}; for (const g of gaps) byKind[slug(g.kind)] = (byKind[slug(g.kind)] || 0) + 1;
  const unresolved = gaps.filter(g => !resFor(g.key)).length;
  const byClass = {}; for (const g of gaps) if (slug(g.kind) === 'helper-call') byClass[g.class || 'unknown'] = (byClass[g.class || 'unknown'] || 0) + 1;
  wrap.append(h('div', { class: 'gap-sum' }, h('span', { class: 'chip' }, h('b', {}, unresolved), ' unresolved of ', h('b', {}, gaps.length)), Object.entries(byKind).map(([k, n]) => h('span', { class: 'chip' }, h('span', { class: 'kind ' + k }, k), h('b', {}, n))), Object.entries(byClass).map(([k, n]) => h('span', { class: 'chip', title: 'helper-call class' }, h('span', { class: 'kind cls-' + k }, k), h('b', {}, n)))));
  const order = ['no-coverage-record', 'uncounted-variant', 'folded-call', 'shared-line', 'predicated-decision', 'extra-object-branch', 'no-source-line', 'line-zero', 'indirect-branch', 'helper-call', 'not-instrumented'];
  const sorted = [...gaps].sort((a, b) => order.indexOf(slug(a.kind)) - order.indexOf(slug(b.kind)) || a.addrStart - b.addrStart);
  // Group helper calls by callee so 70 memcpy call sites read as one finding.
  const groups = new Map();
  const items = [];
  const classOrder = ['runtime-check', 'arith-helper', 'memory-helper', 'project-uncovered', 'core-lib', 'libc', 'unknown'];
  for (const g of sorted) {
    if (slug(g.kind) === 'helper-call') {
      const callee = (g.description.match(/`([^`]+)`/) || [])[1] || g.description;
      if (!groups.has(callee)) { groups.set(callee, []); items.push({ group: callee, gaps: groups.get(callee), cls: g.class || 'unknown' }); }
      groups.get(callee).push(g);
    } else items.push({ gap: g });
  }
  items.sort((a, b) => (a.group ? 1 : 0) - (b.group ? 1 : 0) || (a.group && b.group ? classOrder.indexOf(a.cls) - classOrder.indexOf(b.cls) || a.group.localeCompare(b.group) : 0));
  for (const it of items) {
    if (it.group) {
      const gs = it.gaps; const unres = gs.filter(g => !resFor(g.key)).length;
      const CLS = {
        'runtime-check': 'compiler/runtime check — defensive structure, not dead code (glossary); justify by analysis',
        'arith-helper': 'compiler-rt / libgcc arithmetic helper — compiler-generated code sequence (6.4.4.2.b)',
        'memory-helper': 'memory helper (memcpy/memset family) — compiler-generated call',
        'core-lib': 'language core/std library — needs its own verification credit or a qualified library',
        'libc': 'C library — outside the airborne software, or needs library verification credit',
        'project-uncovered': 'project code with no coverage evidence in this export — the coverage run did not instantiate it',
        'unknown': 'unclassified callee',
      };
      const el = h('div', { class: 'gap' + (unres ? '' : ' resolved') },
        h('span', {}, h('span', { class: 'kind helper-call' }, 'helper-call'), h('br'), h('span', { class: 'kind cls-' + it.cls, style: 'margin-top:4px;display:inline-block' }, it.cls)),
        h('div', { class: 'desc' }, `${gs.length} call site${gs.length > 1 ? 's' : ''} to `, h('code', {}, it.group), ' — ', CLS[it.cls] || CLS.unknown, '.'),
        h('div', { class: 'where' }, gs.slice(0, 12).map((g, i) => [i ? ' · ' : null, h('a', { onclick: () => g.line && selectLine(g.line) }, g.line ? `L${g.line}` : hex(g.addrStart))]), gs.length > 12 ? ` · +${gs.length - 12} more` : null),
        unres < gs.length ? h('div', { class: 'res' }, `${gs.length - unres} of ${gs.length} sites resolved`) : null,
        h('div', { class: 'act' }, h('button', { class: 'ghost', title: 'apply one resolution to every call site of this callee', onclick: () => openResolution(gs.map(g => g.key), `helper-call ×${gs.length} to ${it.group} in ${f.name}`, gs[0].description) }, unres ? 'Resolve all' : 'Edit all')));
      wrap.append(el);
      continue;
    }
    const g = it.gap;
    const r = resFor(g.key); const k = slug(g.kind);
    const el = h('div', { class: 'gap' + (r ? ' resolved' : '') + (S.focusGap === g.key ? ' focus' : ''), 'data-gap': g.key },
      h('span', { class: 'kind ' + k }, k),
      h('div', { class: 'desc' }, g.description),
      h('div', { class: 'where' },
        g.addrStart ? h('a', { onclick: () => { S.tab = 'object'; location.hash = `#/fn/${f.id}/object`; setTimeout(() => { const row = $(`#content .obj tr.i[data-line]`); const t = [...document.querySelectorAll('#content .obj tr.i')].find(tr => parseInt(tr.firstChild.textContent, 16) === g.addrStart); if (t) { t.scrollIntoView({ block: 'center' }); t.classList.add('hl'); } }, 50); } }, g.addrStart === g.addrEnd ? hex(g.addrStart) : `${hex(g.addrStart)}–${hex(g.addrEnd)}`) : null,
        g.line ? [' · ', h('a', { onclick: () => selectLine(g.line) }, `L${g.line}`), ' ', h('span', { class: 'muted' }, (fl.text[g.line - 1] || '').trim().slice(0, 60))] : null),
      r ? h('div', { class: 'res' }, h('b', {}, r.category.toUpperCase()), ' ', CATS[r.category] ? CATS[r.category].split(' — ')[1] : '', ' — ', r.justification, h('span', { class: 'muted' }, ` (${r.author}, ${r.date})`)) : null,
      h('div', { class: 'act' }, h('button', { class: 'ghost', onclick: () => openResolution(g.key, `${k} in ${f.name}`, g.description) }, r ? 'Edit' : 'Resolve')));
    wrap.append(el);
  }
  body.append(wrap);
  if (S.focusGap != null) setTimeout(() => { const e = [...wrap.querySelectorAll('[data-gap]')].find(x => x.dataset.gap === S.focusGap); if (e) e.scrollIntoView({ block: 'center' }); }, 30);
}

/* ---------------- MC/DC ---------------- */
/// MC/DC in a sentence, per condition.
///
/// The truth table is the evidence, but it is not the explanation: a reader
/// looking at "C2 · true 1 · false 0 · ✗ no pair" still has to work out what
/// an independence pair is, which two records proved the other conditions,
/// and what test would close the one that failed. Say it instead.
///
/// Phrased in **condition vectors** unless the evidence can do better.
/// `Decision::vectors` holds LLVM's condition vectors: one test can produce
/// several (a decision inside a loop), several tests can collapse into one,
/// records are deduplicated across merged instantiations, and some may carry
/// `executed: false`. So the evidence cannot say how many tests ran, and this
/// text must not imply that it can (review of #32).
///
/// What it *can* say, when per-test exports were ingested, is which tests
/// produced a given vector -- `TestVector.tests` (#48). Where both vectors of
/// a pair carry that, the sentence names the tests a reviewer would re-run
/// instead of two numbers they would then have to look up. Where either does
/// not, the vector wording above stands unchanged: an empty `tests` means
/// "could not be determined", never "no test did this", and inventing a name
/// for it would be the confident sentence the evidence does not support.
// The tests that produced one vector, named. `undefined` when the evidence
// cannot say -- no per-test exports were ingested, or none of them reproduced
// this vector -- which is not the same as "no test did", and the caller must
// fall back to the vector number rather than guess (#48).
//
// Only a test whose export is bound to its execution is named: an export that
// carries only a name may be another test's, and the pair would then be said
// to be proven by a test that never reached the condition (review of 8d0f205,
// P1-03). Evidence written before ingest withheld those is filtered here too.
function vectorTestNames(v) {
  const ids = (v && v.tests) || [];
  if (!ids.length || !S.ev.tests || !S.ev.tests.length) return undefined;
  const names = ids.map(id => S.ev.tests[id]).filter(r => r && tLinked(r)).map(r => r.name);
  return names.length ? names : undefined;
}
// Several tests producing the same vector is ordinary, and either one proves
// the pair: say so rather than picking one and implying it is the only.
//
// Parenthesised, because the alternatives sit inside a sentence that already
// joins the two halves of the pair with "and": a flat "t_a or t_b and t_c"
// does not say whether the "or" or the "and" binds tighter, and this sentence
// is the evidence a reviewer acts on.
const namesPhrase = ns => (ns.length === 1 ? ns[0] : `${ns[0]} (or ${ns.slice(1).join(', ')})`);

function mcdcStory(d, i, condName) {
  const c = d.conditions[i];
  const name = condName || `C${i + 1}`;
  const val = (v, k) => v.values[k];
  if (c.independenceCovered && c.pair) {
    const [a, b] = c.pair;
    const va = d.vectors[a - 1], vb = d.vectors[b - 1];
    if (va && vb) {
      // read the pair in the direction the condition actually moved
      const [lo, hi] = val(va, i) === false ? [[a, va], [b, vb]] : [[b, vb], [a, va]];
      const moved = `they differ only in ${name}, which goes false → true, and the decision follows (${lo[1].result ? 'true' : 'false'} → ${hi[1].result ? 'true' : 'false'}).`;
      // Both halves must be attributable, or the sentence would name one
      // test and a bare number for the other -- worse than two numbers.
      const [loT, hiT] = [vectorTestNames(lo[1]), vectorTestNames(hi[1])];
      if (loT && hiT) {
        return { ok: true, text: `Proven by ${namesPhrase(loT)} and ${namesPhrase(hiT)} (condition vectors ${lo[0]} and ${hi[0]}): ${moved}` };
      }
      return { ok: true, text: `Proven by condition vectors ${lo[0]} and ${hi[0]}: ${moved}` };
    }
    return { ok: true, text: `Proven by condition vectors ${a} and ${b}.` };
  }
  if (c.independenceCovered) return { ok: true, text: 'Proven.' };

  // why not, from the counts and the vectors alone
  const seen = c.trueCount + c.falseCount;
  if (seen === 0) {
    return { ok: false, text: `Never evaluated: every recorded vector short-circuited before reaching ${name}. Nothing can be concluded about it until a test reaches it.` };
  }
  if (c.falseCount === 0) {
    return { ok: false, text: `Not proven. ${name} was evaluated ${c.trueCount}× and was true every time, so no test shows what a false ${name} does. Add a test that reaches ${name} with it false.` };
  }
  if (c.trueCount === 0) {
    return { ok: false, text: `Not proven. ${name} was evaluated ${c.falseCount}× and was false every time, so no test shows what a true ${name} does. Add a test that reaches ${name} with it true.` };
  }
  return { ok: false, text: `Not proven. ${name} was seen both true and false, but in every pair of recorded vectors another condition changed as well, so the outcome can never be attributed to ${name} alone. Add a test that flips ${name} while the others stay as they are.` };
}

/* ---------------- object-code MC/DC (object-mcdc-cli-and-viewer.md §5, §9) ---------------- */
// Measured from a QEMU trace of the flight ELF, kept in `evidence.objectMcdc`
// apart from the functions' LLVM decisions, which it is never added to.
// The fraction shown is the stored one; the viewer re-derives it and shows
// a disagreement as an error, never as a number (§5). The words follow
// `butterfly_ingest::gate::DecidingView`, so the report, `check` and this
// page say the same thing about the same evidence.
const OM_FORMS = ['unique-cause', 'masking'];
const OM_FLIGHT_LABEL = 'Source-level MC/DC measured on flight object code (emulator)';
// One rounding rule with `gate::pct_text` (review of d437262): tenths of a
// percent, half rounded up, computed in integers so a tie (1/16 = 6.25%)
// cannot round one way in Rust and the other in the browser. The gate
// itself judges the exact ratio, never this string.
function omPct(n, d) {
  if (!d) return '—';
  const tenths = Math.floor((2000 * n + d) / (2 * d));
  const whole = Math.floor(tenths / 10), frac = tenths % 10;
  return (frac ? `${whole}.${frac}` : `${whole}`) + '%';
}
// As the gate's `meets`: a floor of 100 is a count, not a float.
function omMeets(n, d, min) { return min >= 100 ? n === d : (d === 0 ? 0 : 100 * n / d) >= min; }

/// The deciding fraction of `ev` (§5): judged against `overrideMin` (from
/// `serve --min-mcdc`) when given, else against the saved policy's
/// threshold. Null for evidence with no saved policy and no threshold: such
/// evidence is shown exactly as before.
function omDeciding(ev, overrideMin) {
  const p = ev.mcdcPolicy;
  if (!p && overrideMin == null) return null;
  let threshold = null, thresholdFrom = null;
  if (overrideMin != null) { threshold = overrideMin; thresholdFrom = '--min-mcdc'; }
  else if (p && p.threshold != null) { threshold = p.threshold; thresholdFrom = 'butterfly.toml'; }
  let v;
  if (p && p.source === 'object-trace') {
    const o = ev.objectMcdc;
    v = o ? { source: 'object-trace', form: o.policy.form, numerator: o.deciding.numerator, denominator: o.deciding.denominator, conditionallyWitnessed: o.deciding.conditionallyWitnessed, declared: o.decisions.length, unknown: o.deciding.unknown || null }
      : { source: 'object-trace', form: p.form, numerator: 0, denominator: 0, conditionallyWitnessed: 0, declared: 0, unknown: 'the saved policy selects object-trace, and this evidence holds no object-trace MC/DC; it never falls back to LLVM' };
  } else {
    let ok = 0, total = 0;
    for (const f of ev.functions) for (const d of f.decisions) for (const c of d.conditions) {
      total++;
      if (c.independenceCovered || (S.res && resFor(condKey(f.id, d, c.index)))) ok++;
    }
    const unplaced = ev.summary.decisionsUnplaced || 0;
    v = { source: 'llvm', form: null, numerator: ok, denominator: total, conditionallyWitnessed: 0, declared: null,
      unknown: unplaced ? `${unplaced} MC/DC decision record(s) could not be placed and are unproven` : total === 0 ? 'the evidence carries no MC/DC records' : null };
  }
  v.threshold = threshold; v.thresholdFrom = thresholdFrom;
  v.passed = threshold == null ? null : (!v.unknown && omMeets(v.numerator, v.denominator, threshold));
  return v;
}
function omFraction(v) { return v.unknown ? 'not attested' : `${v.numerator}/${v.denominator} (${omPct(v.numerator, v.denominator)})`; }
function omScope(v) {
  return v.form != null && v.declared != null
    ? `object-trace MC/DC (${v.form}): conditions of ${v.declared} declared decision${v.declared === 1 ? '' : 's'}, not reconciled against the build`
    : 'LLVM MC/DC: conditions proven or justified';
}
function omVerdict(v) { return v.threshold != null && v.passed != null ? `, ${v.passed ? 'passed' : 'failed'} against ${v.threshold}% (${v.thresholdFrom})` : ''; }
function omText(v) {
  let s = `${omFraction(v)}${omVerdict(v)} · ${omScope(v)}`;
  if (v.unknown) s += `; no fraction can be attested: ${v.unknown}`;
  if (v.conditionallyWitnessed > 0) s += `; ${v.conditionallyWitnessed} more conditionally witnessed, resting on an exclusion, not counted`;
  return s;
}

/// Each condition's result as `ObjectMcdc::derive` gives it: proven only
/// when every copy has a pair and no exclusion was relied on; conditionally
/// witnessed when every copy has one and an exclusion was; otherwise, and
/// always for a refused, copy-less or unapproved decision, unproven.
function omDerive(o, d, form, c) {
  const approved = !!(o.configuration && o.configuration.approval);
  const all = d.copies.length > 0 && d.copies.every(cp => cp.witnesses.some(w => w.form === form && w.condition === c && w.pair));
  if (d.refused || !approved || o.refusedInput || !all) return 'unproven';
  return d.reliedOn.length ? 'conditionallyWitnessed' : 'proven';
}
function omResult(d, form, c) { const r = d.results.find(x => x.form === form && x.condition === c); return r ? r.result : 'unproven'; }

/// Null when the stored results and fraction are what the witnesses give;
/// otherwise what disagrees. Shown as an error in place of any number.
function omRecheck(o) {
  if (!o) return null;
  const counts = { proven: 0, conditionallyWitnessed: 0 };
  let denominator = 0;
  for (const d of o.decisions) {
    const n = d.conditions.length;
    denominator += n;
    // ObjectMcdc::check compares the complete result vector with derive():
    // one row per condition, in increasing index order within each form.
    if (!Array.isArray(d.results) || d.results.length !== OM_FORMS.length * n) {
      return `decision ${d.id}: expected one result per condition under each MC/DC form`;
    }
    let i = 0;
    for (const form of OM_FORMS) {
      for (let c = 0; c < n; c++) {
        const row = d.results[i++];
        if (row?.form !== form || row.condition !== c) {
          return `decision ${d.id}: expected the result for condition ${c + 1} under ${form} here`;
        }
        const derived = omDerive(o, d, form, c);
        if (row.result !== derived) {
          return `decision ${d.id}: condition ${c + 1} under ${form} is stored as ${row.result}, but its witnesses give ${derived}`;
        }
        if (form === o.policy.form && derived !== 'unproven') counts[derived]++;
      }
    }
  }
  const unknown = !!(o.refusedInput || !o.decisions.length);
  const got = o.deciding;
  if (!got || got.numerator !== counts.proven || got.denominator !== denominator ||
      got.conditionallyWitnessed !== counts.conditionallyWitnessed || !!got.unknown !== unknown) {
    return 'the stored deciding fraction disagrees with the declared conditions and their witnesses';
  }
  return null;
}
/// The object-trace section re-derived, whatever the policy (review of
/// d437262): null when it agrees with itself, else what disagrees. While it
/// disagrees no object count, result or verdict is shown anywhere. Cached
/// per evidence document: it reads nothing a review can change.
const omCheckCache = new WeakMap();
function omError() {
  const o = S.ev && S.ev.objectMcdc;
  if (!o) return null;
  if (!omCheckCache.has(o)) omCheckCache.set(o, omRecheck(o));
  return omCheckCache.get(o);
}
/// The deciding view for this page, or `{ error }` when the object-trace
/// section it would read does not re-derive. The LLVM fraction is computed
/// afresh: a review saved here changes it at once.
function omView() {
  if (omObjectDecides() && omError()) return { error: omError() };
  return omDeciding(S.ev, S.minMcdc);
}
const omObjectDecides = () => !!(S.ev.mcdcPolicy && S.ev.mcdcPolicy.source === 'object-trace');
function omCls(v) { return v.error ? 'unc' : v.passed == null ? '' : v.passed ? 'cov' : 'unc'; }

/// The function decision `d` is anchored to, or null. A functionId this
/// evidence does not hold is no anchor (review of b6f2e7b): validation
/// refuses one, and the viewer does not depend on it to stay up.
function omFn(d) { return d.functionId != null ? fn(d.functionId) || null : null; }
/// A function's object-trace decisions: those anchored to it. Indexed once
/// per evidence document, not filtered per function.
const omByFnCache = new WeakMap();
function omDecisionsOf(f) {
  const o = S.ev.objectMcdc;
  if (!o) return [];
  if (!omByFnCache.has(o)) {
    const m = new Map();
    for (const d of o.decisions) if (omFn(d)) { if (!m.has(d.functionId)) m.set(d.functionId, []); m.get(d.functionId).push(d); }
    omByFnCache.set(o, m);
  }
  return omByFnCache.get(o).get(f.id) || [];
}
/// Proven and conditionally witnessed conditions of `ds` under the policy
/// form: the function's share of the deciding fraction.
function omCounts(ds) {
  const form = S.ev.objectMcdc.policy.form;
  let n = 0, p = 0, cw = 0;
  for (const d of ds) for (const c of d.conditions) { n++; const r = omResult(d, form, c.index); if (r === 'proven') p++; else if (r === 'conditionallyWitnessed') cw++; }
  return { n, p, cw };
}
/// The object-code points to mark in body `ob`, by address. Only a body
/// read from the campaign's flight ELF is marked (review of d437262): with
/// several objects, another object's body can hold the same symbol at the
/// same address, and marking it would put the flight's measurement on code
/// that was never traced. A body that records no object is not marked.
function omBodyIsFlight(ob) { const o = S.ev.objectMcdc; return !!(o && ob && ob.objectSha256 && ob.objectSha256 === o.campaign.elfSha256); }
function omPointsAt(ob) {
  const out = new Map(); const o = S.ev.objectMcdc;
  if (!o || !ob || !omBodyIsFlight(ob) || omError()) return out;
  for (const d of o.decisions) for (const cp of d.copies) if (cp.symbol === ob.symbol) for (const p of cp.points) {
    if (!out.has(p.addr)) out.set(p.addr, []);
    out.get(p.addr).push({ d, cp, p });
  }
  return out;
}
function omOpen(d, cp) {
  S.omFocus = { decision: d.id, copy: cp ? cp.id : null };
  if (omFn(d)) navigate(`#/fn/${d.functionId}/mcdc`);
  else navigate('#/overview');
}

const OM_RESULT_WORDS = { proven: 'proven', conditionallyWitnessed: 'conditionally witnessed — not counted', unproven: 'unproven' };
const OM_RESULT_CLS = { proven: 'ok', conditionallyWitnessed: 'cw', unproven: 'bad' };
function omValue(v) {
  if (v === 'notEvaluated') return '—';
  if (v && v.observed != null) return v.observed ? 'T' : 'F';
  if (v && v.fixed != null) return (v.fixed ? 'T' : 'F') + ' (fixed)';
  return '?';
}
const omRef = r => `${r.runId} · records ${r.records[0]}–${r.records[1]}`;
const omSameRef = (a, b) => a.runId === b.runId && a.copy === b.copy && a.records[0] === b.records[0] && a.records[1] === b.records[1];
function omCheck(c) {
  if (c.state === 'passed') return h('span', { class: 'ok', title: `passed ${c.count} time(s)` }, `passed ×${c.count}`);
  return h('span', { class: c.state === 'failed' ? 'bad' : 'muted', title: c.reason || '' }, `${c.state}: ${c.reason || ''}`);
}

/// One declared decision: its state, each condition's result per form with
/// every copy's witnesses, the selected copy's points and per-start checks,
/// and the evaluations (§9.1, §9.2).
function omDecisionBox(o, d) {
  const box = h('div', { class: 'dec om-dec', 'data-om': d.id });
  const flight = !o.refusedInput;
  const form = o.policy.form;
  const counts = omCounts([d]);
  const head = h('div', { class: 'dec-head' },
    h('span', {}, 'Decision ', h('b', { class: 'mono' }, d.id)),
    h('code', {}, d.text),
    h('span', { class: 'muted' }, `${d.file}:${d.conditions[0] ? d.conditions[0].line : '?'}`));
  if (d.refused) head.append(h('span', { class: 'st bad om-state', 'data-state': 'refused' }, `refused at mapping (${d.refused.code})`));
  else if (o.refusedInput) head.append(h('span', { class: 'st bad om-state', 'data-state': 'input-refused' }, 'unproven: the object-trace input was refused'));
  else {
    // append() would print a null; h() is what drops one.
    head.append(h('span', { class: 'st ' + (counts.p === counts.n ? 'ok' : 'bad') }, `${counts.p}/${counts.n} proven under ${form}`));
    if (counts.cw) head.append(h('span', { class: 'st cw' }, `+${counts.cw} conditionally witnessed, not counted`));
  }
  box.append(head);
  box.append(h('p', { class: flight ? 'om-label' : 'om-label bad' }, flight ? `${OM_FLIGHT_LABEL}. Executed under QEMU, an emulator, not the target computer.` : `Not a flight-object result: the object-trace input was refused (${o.refusedInput}).`));
  if (d.refused) box.append(h('p', { class: 'bad' }, `${d.refused.code}: ${d.refused.detail}`));
  if (!omFn(d)) box.append(h('p', { class: 'muted' }, `Not anchored to a function: ${d.anchor || 'no one function holds all its copies'}.`));
  if (d.reliedOn.length) {
    const ex = new Map(o.exclusions.map(x => [x.identity, x]));
    box.append(h('div', { class: 'om-excl' }, h('b', {}, 'Rests on exclusion(s): '), 'every witnessed condition is conditionally witnessed and is not counted.',
      h('ul', {}, d.reliedOn.map(id => { const x = ex.get(id); return h('li', {}, x ? `${hex(x.addr)}–${hex(x.addr + x.len)} (${x.len} B): ${x.reason} · evidence ${x.evidence} · author ${x.author} · reviewer ${x.reviewer} · ${x.date}` : id); }))));
  }
  // The selected copy: the one the Object tab opened, else the first.
  const focus = S.omFocus && S.omFocus.decision === d.id ? S.omFocus.copy : null;
  let sel = d.copies.find(c => c.id === focus) || d.copies[0] || null;
  const detail = h('div', {});
  const draw = () => {
    detail.replaceChildren();
    // Conditions per form, with the selected copy's pair (and how many of
    // the copies have one).
    const ct = h('table', { class: 'tt om-conds' }, h('tr', {}, h('th', {}, '#'), h('th', {}, 'where'), OM_FORMS.map(fm => h('th', {}, fm, fm === form ? ' (deciding)' : ''))));
    for (const c of d.conditions) {
      ct.append(h('tr', {}, h('td', {}, `C${c.index + 1}`), h('td', { class: 'mono' }, `${c.line}:${c.cols[0]}–${c.cols[1]}`),
        OM_FORMS.map(fm => {
          const r = omResult(d, fm, c.index);
          const w = sel && sel.witnesses.find(x => x.form === fm && x.condition === c.index);
          const have = d.copies.filter(cp => cp.witnesses.some(x => x.form === fm && x.condition === c.index && x.pair)).length;
          return h('td', { class: 'om-res ' + OM_RESULT_CLS[r], 'data-form': fm, 'data-cond': c.index },
            h('span', {}, OM_RESULT_WORDS[r]),
            h('div', { class: 'muted' }, `${have}/${d.copies.length} cop${d.copies.length === 1 ? 'y has' : 'ies have'} a pair`),
            sel ? h('div', { class: 'mono om-pair', onmouseenter: () => w && w.pair && omHl(detail, w.pair, true), onmouseleave: () => w && w.pair && omHl(detail, w.pair, false) },
              w && w.pair ? `${sel.id}: ${omRef(w.pair[0])} & ${omRef(w.pair[1])}` : `${sel.id}: no pair`) : null);
        })));
    }
    detail.append(h('div', { class: 'sub-h' }, 'Conditions'), ct);
    if (!sel) { detail.append(h('div', { class: 'empty' }, d.refused ? 'Refused at mapping: no compiled copy was traced.' : 'No compiled copy.')); return; }
    detail.append(h('div', { class: 'sub-h' }, `Copy ${sel.id} (symbol ${sel.symbol}) — points`),
      h('div', { class: 'mono om-points' }, sel.points.map(p => `${hex(p.addr)} ${p.role}${p.condition != null ? ' C' + (p.condition + 1) : ''}`).join(' · ')));
    const bt = h('table', { class: 'tt om-boots' }, h('tr', {}, ['start', 'ran', 'complete', 'incomplete', '1 outcome', '2 operands', '3 path', '4 template', '5 entry'].map(t => h('th', {}, t))));
    for (const b of sel.boots) {
      const state = b.contradicted ? 'contradicted' : b.executed ? 'ran' : 'never-ran';
      bt.append(h('tr', { 'data-state': state }, h('td', { class: 'mono' }, b.runId),
        h('td', { class: b.contradicted ? 'bad' : b.executed ? '' : 'muted' }, b.contradicted ? `contradicted: ${b.contradicted}` : b.executed ? 'yes' : 'never executed in this start'),
        h('td', {}, b.complete), h('td', { class: b.incomplete ? 'jus' : '' }, b.incomplete ? `${b.incomplete} incomplete` : '0'),
        ['outcome', 'operands', 'path', 'template', 'entry'].map(k => h('td', {}, omCheck(b.checks[k])))));
    }
    detail.append(h('div', { class: 'sub-h' }, 'Per start: execution and the five checks'), bt);
    const evs = d.evaluations.filter(e => e.id.copy === sel.id);
    const et = h('table', { class: 'tt om-evals' }, h('tr', {}, h('th', {}, 'evaluation'), d.conditions.map(c => h('th', {}, `C${c.index + 1}`)), h('th', {}, 'outcome'), h('th', {}, 'test'), h('th', {}, 'ordinal'), h('th', {}, 'start'), h('th', {}, 'eligible')));
    for (const e of evs) {
      et.append(h('tr', { 'data-ref': JSON.stringify(e.id) }, h('td', { class: 'mono' }, `${e.id.records[0]}–${e.id.records[1]}`),
        e.values.map(x => { const t = omValue(x); return h('td', { class: t === '—' ? 'D' : t[0] }, t); }),
        h('td', { class: e.outcome ? 'T' : 'F' }, e.outcome ? 'T' : 'F'), h('td', { class: 'mono' }, e.test), h('td', {}, e.ordinal), h('td', { class: 'mono' }, e.id.runId),
        h('td', { class: e.eligible ? 'ok' : 'bad' }, e.eligible ? 'yes' : `no: ${e.reason || ''}`)));
    }
    if (!evs.length) et.append(h('tr', {}, h('td', { colspan: d.conditions.length + 6, class: 'D' }, 'no complete evaluation of this copy')));
    detail.append(h('div', { class: 'sub-h' }, `Evaluations of ${sel.id} (${evs.length})`), et);
  };
  if (d.copies.length > 1) {
    const seg = h('div', { class: 'seg om-copies', title: 'the compiled copy whose points, checks and evaluations are shown' });
    // By copy identity, never by symbol: two copies may share one (review
    // of d437262), and the button's text must not decide which is selected.
    const buttons = d.copies.map(cp => h('button', { class: cp === sel ? 'on' : '', 'data-copy': cp.id, title: `symbol ${cp.symbol}`, onclick: () => { sel = cp; buttons.forEach((b, k) => { b.className = d.copies[k] === sel ? 'on' : ''; }); draw(); } }, cp.id));
    seg.append(...buttons);
    box.append(seg);
  }
  draw();
  box.append(detail);
  return box;
}
function omHl(root, pair, on) {
  for (const tr of root.querySelectorAll ? root.querySelectorAll('tr[data-ref]') : []) {
    const r = JSON.parse(tr.dataset.ref || tr.getAttribute('data-ref'));
    if (pair.some(p => omSameRef(p, r))) tr.classList.toggle('pair', on);
  }
}

/// The MC/DC tab's "Object code, measured" section (§9.1).
function renderObjectMcdc(wrap, f) {
  const ds = omDecisionsOf(f);
  if (!ds.length) return;
  const o = S.ev.objectMcdc;
  wrap.append(h('div', { class: 'sub-h om-h' }, 'Object code, measured', h('span', { class: 'muted' }, omObjectDecides() ? ' — decides MC/DC under the saved policy' : ' — informational: the saved policy selects LLVM')));
  // Under either policy: evidence that does not re-derive shows no result,
  // count or verdict, only why (review of d437262).
  const err = omError();
  if (err) { wrap.append(omErrorBox(err)); return; }
  for (const d of ds) wrap.append(omDecisionBox(o, d));
  omScrollToFocus(wrap);
}
function omErrorBox(err) {
  return h('div', { class: 'om-error bad' }, `The object-code MC/DC in this evidence does not re-derive: ${err}. No object-code result, count or verdict is shown.${omObjectDecides() ? '' : ' The LLVM MC/DC, which decides under the saved policy, is unaffected.'}`);
}
/// Bring the decision the Object tab opened into view, once: the focus is
/// spent by the render that shows it (review of b6f2e7b), so a later
/// re-render (a threshold change, another view) neither scrolls back to it
/// nor re-selects its copy.
function omScrollToFocus(root) {
  const f = S.omFocus; if (!f) return;
  S.omFocus = null;
  setTimeout(() => {
    const el = [...(root.querySelectorAll ? root.querySelectorAll('.om-dec') : [])].find(x => x.dataset.om === f.decision);
    if (el && el.scrollIntoView) el.scrollIntoView({ block: 'start' });
  }, 0);
}

/// The overview's campaign panel: the deciding line, the categories of
/// §9.4 per form, and every declared decision, anchored or not (§9.3, 9.4).
function renderObjectMcdcOverview(o) {
  const om = S.ev.objectMcdc;
  if (!om && !omObjectDecides()) return;
  const v = omView();
  o.append(h('h2', {}, 'Object-code MC/DC, measured under QEMU'));
  const err = omError();
  if (err) { o.append(omErrorBox(err)); return; }
  if (v && v.source === 'object-trace') o.append(h('p', { class: 'om-deciding ' + omCls(v) }, h('b', {}, 'Deciding: '), omText(v)));
  if (!om) { o.append(h('p', { class: 'bad' }, 'The saved [mcdc] policy selects object-trace, and this evidence holds no object-trace MC/DC: no fraction is attested, and LLVM’s is not used in its place.')); return; }
  if (!omObjectDecides()) {
    const d = om.deciding;
    o.append(h('p', { class: 'muted' }, `Informational: ${d.unknown ? 'not attested' : `${d.numerator}/${d.denominator} (${omPct(d.numerator, d.denominator)})`} under ${om.policy.form}; the saved policy selects ${om.policy.source}, so this fraction does not decide.`));
  }
  o.append(h('p', { class: om.refusedInput ? 'bad' : 'om-label' }, om.refusedInput ? `The object-trace input was refused: ${om.refusedInput}. No decision is credited.` : `${OM_FLIGHT_LABEL}: the flight ELF ${om.campaign.elfSha256.slice(0, 12)}… is this evidence's object. Executed under QEMU, an emulator, not the target computer.`));
  const cf = om.configuration;
  if (cf && !cf.approval) o.append(h('p', { class: 'bad' }, 'The recorded QEMU and plugin configuration matches no approval entry: no condition is credited.'));
  // Categories, per form.
  const per = OM_FORMS.map(fm => omCategories(om, fm));
  const t = h('table', { class: 'tbl om-cats' }, h('tr', {}, h('th', {}, 'category'), OM_FORMS.map(fm => h('th', {}, fm, fm === om.policy.form ? ' (deciding form)' : '')), h('th', {}, 'note')));
  per[0].forEach((c, i) => t.append(h('tr', {}, h('td', {}, c.name), per.map(col => col[i].count == null ? h('td', { class: 'muted' }, 'not available') : h('td', {}, col[i].count)), h('td', { class: 'muted' }, c.note))));
  o.append(t);
  // Every declared decision; the unanchored ones open here.
  const list = h('table', { class: 'tbl om-list', style: 'margin-top:8px' }, h('tr', {}, h('th', {}, 'decision'), h('th', {}, 'where'), h('th', {}, 'state'), h('th', {}, 'function')));
  for (const d of om.decisions) {
    const c = omCounts([d]);
    const state = d.refused ? `refused (${d.refused.code})` : om.refusedInput ? 'input refused' : `${c.p}/${c.n} proven${c.cw ? ` · +${c.cw} conditionally witnessed` : ''}`;
    list.append(h('tr', { 'data-om': d.id }, h('td', { class: 'mono' }, d.id, ' ', h('code', {}, d.text)), h('td', { class: 'mono' }, `${d.file}:${d.conditions[0] ? d.conditions[0].line : '?'}`),
      h('td', { class: d.refused || om.refusedInput ? 'bad' : c.p === c.n ? 'ok' : c.cw ? 'cw' : 'bad' }, state),
      h('td', {}, omFn(d) ? h('a', { class: 'lnk', onclick: () => omOpen(d, null) }, omFn(d).name) : h('span', { class: 'muted' }, `not anchored: ${d.anchor || ''}`))));
  }
  o.append(list);
  for (const d of om.decisions.filter(d => !omFn(d))) o.append(omDecisionBox(om, d));
  omScrollToFocus(o);
}

/// BF-OMCDC-071's categories as `ObjectMcdc::categories` gives them (§9.4).
function omCategories(o, form) {
  const n = o.decisions.length;
  const code = c => o.decisions.filter(d => d.refused && d.refused.code === c).length;
  const accepted = o.refusedInput ? [] : o.decisions.filter(d => !d.refused);
  const byReason = {};
  for (const d of o.decisions) if (d.refused) byReason[d.refused.code] = (byReason[d.refused.code] || 0) + 1;
  const reasons = Object.keys(byReason).sort();
  const refusedNote = o.refusedInput ? `every declared decision: the object-trace input was refused (${o.refusedInput})` : reasons.length ? reasons.map(c => `${c} ${byReason[c]}`).join(' · ') : 'none';
  const neverRan = accepted.filter(d => !d.copies.some(c => c.boots.some(b => b.executed))).length;
  const results = r => o.decisions.reduce((k, d) => k + d.results.filter(x => x.form === form && x.result === r).length, 0);
  return [
    { name: 'inventoried', count: n, note: 'declared in the decision file, not reconciled against the build' },
    { name: 'accepted', count: accepted.length, note: 'mapped and bound to the campaign' },
    { name: 'refused', count: o.refusedInput ? n : reasons.reduce((k, c) => k + byReason[c], 0), note: refusedNote },
    { name: 'absent', count: null, note: 'not available in this milestone: mapping does not tell code absent from the flight ELF apart from code it cannot observe, and refuses both as not-branch-observable' },
    { name: 'not traced', count: neverRan + code('not-traced'), note: 'accepted, but no compiled copy ran in any test\'s start' },
    { name: 'outcome-check-dependent', count: null, note: 'not available in this milestone: a compare this version cannot model is refused (slice-unknown, copy-unattributed), not marked outcome-check-dependent' },
    { name: 'conditions proven', count: results('proven'), note: 'counted in the deciding form\'s fraction' },
    { name: 'conditions conditionally witnessed', count: results('conditionallyWitnessed'), note: 'every copy has a pair, but the inventory rests on an exclusion: shown, never counted' },
    { name: 'conditions unproven', count: results('unproven'), note: 'no valid pair in every compiled copy, or the decision or input refused' },
    { name: 'justified', count: 0, note: '0 by policy: the saved policy allows no justification categories (justifications = [])' },
    { name: 'not analysed', count: null, note: 'not available in this milestone: there is no compiler-side inventory to compare the declared set with' },
    { name: 'not flight code', count: null, note: 'not available in this milestone' },
  ];
}

function renderMcdc(body, f) {
  const fl = file(f.fileId); const wrap = h('div', { class: 'mcdc' });
  // For a Rust function the object-code section is the tab (§9.1); it goes
  // first, and LLVM's records, when there are any, follow it.
  renderObjectMcdc(wrap, f);
  if (!f.decisions.length && !f.branches.length) { if (!omDecisionsOf(f).length) wrap.append(h('div', { class: 'empty' }, 'No decisions in this function.')); body.append(wrap); return; }
  if (omDecisionsOf(f).length && f.decisions.length) wrap.append(h('div', { class: 'sub-h om-h' }, 'Source regions (LLVM)', h('span', { class: 'muted' }, omObjectDecides() ? ' — informational: the saved policy decides on the object trace' : '')));
  const srcText = (l1, c1, l2, c2) => { if (l1 === l2) return (fl.text[l1 - 1] || '').slice(c1 - 1, c2 - 1); return (fl.text[l1 - 1] || '').slice(c1 - 1) + ' … ' + (fl.text[l2 - 1] || '').slice(0, c2 - 1); };
  f.decisions.forEach((d, di) => {
    const ok = d.mcdcCovered; const n = d.conditions.length;
    const covered = d.conditions.filter(c => c.independenceCovered).length;
    const allJustified = d.conditions.every(c => c.independenceCovered || resFor(condKey(f.id, d, c.index)));
    const box = h('div', { class: 'dec' });
    box.append(h('div', { class: 'dec-head' }, h('span', {}, `Decision `, h('a', { onclick: () => selectLine(d.line) }, `L${d.line}:${d.col}`)), h('code', {}, srcText(d.line, d.col, d.lineEnd, d.colEnd)),
      h('span', { class: 'muted' }, `true ${d.trueCount}× · false ${d.falseCount}×`),
      h('span', { class: 'st ' + (ok ? 'ok' : allJustified ? 'jus' : 'bad') }, ok ? `MC/DC achieved (${n}/${n})` : allJustified ? `${covered}/${n} + justified` : `MC/DC not achieved (${covered}/${n})`)));
    // conditions
    const ct = h('table', { class: 'tt' }, h('tr', {}, h('th', {}, '#'), h('th', {}, 'condition'), h('th', {}, 'true'), h('th', {}, 'false'), h('th', { title: 'the two condition vectors that prove this condition changes the outcome on its own' }, 'pair'), h('th', {}, '')));
    const condSrc = (c, i) => {
      const next = d.conditions[i + 1];
      const end = next && next.line === c.line ? next.col : (c.line === d.lineEnd ? d.colEnd : (fl.text[c.line - 1] || '').length + 1);
      let t = (fl.text[c.line - 1] || '').slice(c.col - 1, end - 1).replace(/[\s(]*(&&|\|\|)\s*$/, '').replace(/^\s*(&&|\|\|)\s*/, '').trim();
      // the slice runs to the next condition, so an operand that closes a
      // group keeps the bracket -- `speed_ok)`. Drop only unbalanced ones.
      const bal = str => [...str].reduce((n, ch) => n + (ch === '(' ? 1 : ch === ')' ? -1 : 0), 0);
      while (t.endsWith(')') && bal(t) < 0) t = t.slice(0, -1).trim();
      while (t.startsWith('(') && bal(t) > 0) t = t.slice(1).trim();
      return t;
    };
    d.conditions.forEach((c, i) => {
      const key = condKey(f.id, d, i); const r = resFor(key);
      ct.append(h('tr', { onmouseenter: () => c.pair && hlPair(box, c.pair, true), onmouseleave: () => c.pair && hlPair(box, c.pair, false) },
        h('td', {}, `C${i + 1}`), h('td', {}, h('code', {}, condSrc(c, i) || `(${c.line}:${c.col})`)),
        h('td', { class: c.trueCount ? 'ok' : 'bad' }, c.trueCount), h('td', { class: c.falseCount ? 'ok' : 'bad' }, c.falseCount),
        // kept short on purpose: the sentence below carries the reason, and
        // this column used to wrap one word per line and run off the panel
        h('td', { class: c.independenceCovered ? 'ok' : r ? '' : 'bad', title: c.independenceCovered ? 'the two condition vectors that prove this condition' : r ? `${r.category.toUpperCase()} — ${r.justification}` : 'no pair of recorded vectors isolates this condition' },
          c.independenceCovered ? (c.pair ? h('span', { class: 'pairbtn' }, `✓ ${c.pair[0]} & ${c.pair[1]}`) : '✓ yes') : r ? h('span', { style: 'color:var(--jus)' }, 'justified') : '✗ none'),
        h('td', {}, c.independenceCovered ? null : h('button', { class: 'ghost', style: 'padding:2px 8px', onclick: () => openResolution(key, `Condition C${i + 1} of decision at L${d.line}`, `${fl.display}:${c.line}:${c.col}  ${condSrc(c, i)}`) }, r ? 'Edit' : 'Resolve'))));
    });
    // what the tests actually prove, in words
    const story = h('div', { class: 'mcdc-story' });
    story.append(h('div', { class: 'sub-h' }, 'What the evidence proves'));
    // Only executed records are evidence of anything, and they are condition
    // vectors, not test cases: one test can produce several and several can
    // collapse into one, so nothing here may be stated as a count of tests.
    const execN = d.vectors.filter(v => v.executed !== false).length;
    const need = n + 1;
    const shortfall = execN < need
      ? `MC/DC needs at least ${need} distinct condition vectors for ${n} conditions, and ${execN} ${execN === 1 ? 'was' : 'were'} recorded as executed, so it cannot be met by this evidence however the inputs were chosen.`
      : `${execN} executed condition vectors are recorded, enough in principle for ${n} conditions; the gap is which combinations they cover.`;
    story.append(h('p', { class: 'lede' },
      ok ? `All ${n} conditions are proven: every one has a pair of condition vectors that changes it alone and changes the decision with it.`
         : `${covered} of ${n} conditions proven. ${shortfall}`,
      d.vectors.length !== execN
        ? h('span', { class: 'muted' }, ` (${d.vectors.length - execN} further vector${d.vectors.length - execN === 1 ? '' : 's'} recorded but not executed, and not counted here.)`)
        : null));
    story.append(h('p', { class: 'caveat' },
      'These are LLVM condition vectors, not test cases: one test can produce several, several can collapse into one, and they are deduplicated across merged instantiations. The evidence carries no test identity, so it cannot say how many tests ran.'));
    const ul = h('ul', {});
    d.conditions.forEach((c, i) => {
      const st = mcdcStory(d, i, condSrc(c, i) || `C${i + 1}`);
      const res = resFor(condKey(f.id, d, i));
      ul.append(h('li', { class: st.ok ? 'ok' : res ? 'jus' : 'bad' },
        h('code', {}, condSrc(c, i) || `C${i + 1}`), ' — ',
        st.ok || !res ? st.text : `Not proven, but justified as ${res.category.toUpperCase()}: ${res.justification}`));
    });
    story.append(ul);
    const leftCol = h('div', {}, h('div', { class: 'sub-h' }, 'Conditions'), ct);
    // vectors
    const vt = h('table', { class: 'tt' }, h('tr', {}, h('th', {}, 'vector'), d.conditions.map((_, i) => h('th', {}, `C${i + 1}`)), h('th', {}, 'result')));
    d.vectors.forEach((v, vi) => vt.append(h('tr', { 'data-vec': vi + 1 }, h('td', {}, vi + 1), v.values.map(x => h('td', { class: x == null ? 'D' : x ? 'T' : 'F' }, x == null ? '—' : x ? 'T' : 'F')), h('td', { class: v.result ? 'T' : 'F' }, v.result ? 'T' : 'F'))));
    if (!d.vectors.length) vt.append(h('tr', {}, h('td', { colspan: n + 2, class: 'D' }, 'no test vectors executed')));
    box.append(h('div', { class: 'side' }, leftCol, h('div', {}, h('div', { class: 'sub-h' }, `Condition vectors (${d.vectors.length}) — “—” = not evaluated (short-circuited)`), vt)));
    box.append(story);
    wrap.append(box);
  });
  // plain branches not part of a decision record
  const inDec = new Set(f.decisions.flatMap(d => d.conditions.map(c => `${c.line}:${c.col}`)));
  const plain = f.branches.filter(b => !inDec.has(`${b.line}:${b.col}`));
  if (plain.length) {
    const box = h('div', { class: 'dec' }, h('div', { class: 'dec-head' }, h('span', {}, 'Branch regions without MC/DC records'), h('span', { class: 'muted' }, 'loops, switch cases, single-condition decisions')));
    // Column names follow the first branch: a file is one producer's output,
    // so they do not mix within a function.
    const [w0, w1] = outcomeLabels(plain[0] || {});
    const t = h('table', { class: 'tt' }, h('tr', {}, h('th', {}, 'where'), h('th', {}, 'source'), h('th', {}, w0), h('th', {}, w1),
      h('th', {}, dirKnown(plain[0] || {}) ? '' : h('span', { class: 'muted', title: 'gcov reports a CFG edge, not the polarity of the condition, so butterfly does not say which outcome is the true one' }, 'direction not stated'))));
    for (const b of plain) {
      const [o0, o1] = outcomeKeys(b), [l0, l1] = outcomeLabels(b);
      const kT = branchKey(f.id, b, o0), kF = branchKey(f.id, b, o1);
      t.append(h('tr', {}, h('td', {}, h('a', { onclick: () => selectLine(b.line) }, `L${branchSite(b)}`)), h('td', {}, h('code', {}, srcText(b.line, b.col, b.lineEnd, b.colEnd).trim() || (fl.text[b.line - 1] || '').trim())),
        h('td', { class: b.trueCount ? 'ok' : resFor(kT) ? '' : 'bad' }, b.trueCount, !b.trueCount && resFor(kT) ? ' (justified)' : ''), h('td', { class: b.falseCount ? 'ok' : resFor(kF) ? '' : 'bad' }, b.falseCount, !b.falseCount && resFor(kF) ? ' (justified)' : ''),
        h('td', {}, [!b.trueCount && h('button', { class: 'ghost', style: 'padding:2px 8px', onclick: () => openResolution(kT, `Untaken ${l0} at L${b.line}:${b.col}`, (fl.text[b.line - 1] || '').trim()) }, `${l0}…`), !b.falseCount && h('button', { class: 'ghost', style: 'padding:2px 8px;margin-left:4px', onclick: () => openResolution(kF, `Untaken ${l1} at L${b.line}:${b.col}`, (fl.text[b.line - 1] || '').trim()) }, `${l1}…`)])));
    }
    box.append(t); wrap.append(box);
  }
  body.append(wrap);
}
function hlPair(box, pair, on) { for (const p of pair) { const r = box.querySelector(`tr[data-vec="${p}"]`); if (r) r.classList.toggle('pair', on); } }

/* ---------------- stack ---------------- */
const fmtB = n => n == null ? '∞' : n >= 1024 ? `${(n / 1024).toFixed(1)} KiB` : `${n} B`;
const srcLabel = { stackSizesSection: '.stack_sizes section (compiler-reported)', stackUsageFile: '.su file (compiler-reported)', prologue: 'estimated from the function prologue', unknown: 'unknown' };
function renderStack(body, f) {
  const wrap = h('div', { class: 'stack' });
  if (f.symbolId == null) { wrap.append(h('div', { class: 'empty' }, 'No symbol for this function in the image.')); body.append(wrap); return; }
  const s = sym(f.symbolId); const st = s.stack;
  wrap.append(h('div', { class: 'stat-line' },
    h('span', {}, 'own frame ', h('b', {}, fmtB(s.frame.bytes)), s.frame.dynamic ? h('span', { class: 'bad' }, ' dynamic') : null),
    h('span', {}, 'worst case ', h('b', { class: st.bounded ? 'ok' : 'warn' }, fmtB(st.worstCase)), ' via ', h('b', {}, st.depth), ' frames'),
    h('span', { class: st.bounded ? 'ok' : 'warn' }, st.bounded ? '✓ bounded (direct calls only)' : `⚠ ${st.reason || 'not bounded'}`)),
    h('div', { class: 'note' }, `Frame size ${srcLabel[s.frame.source] || s.frame.source}. Worst case = own frame + deepest chain of direct calls resolved from the object code; indirect calls, recursion, dynamic frames (alloca / VLA), frames of undetermined size, call chains deeper than the analysable depth and totals that overflow are reported, not bounded. Interrupts and alternate stacks are outside this figure entirely. Compiler-reported frames (-fstack-usage / -fstack-size-section / -Zemit-stack-sizes) replace the estimate when present.`));
  // path
  const list = h('div');
  list.append(h('div', { class: 'row hdr' }, h('span', {}, '#'), h('span', {}, 'deepest chain'), h('span', { class: 'b' }, 'frame'), h('span', { class: 'cum' }, 'cumulative'), h('span', {})));
  let cum = 0; const total = st.worstCase || 1;
  st.path.forEach((id, i) => {
    const p = sym(id); cum += p.frame.bytes;
    list.append(h('div', { class: 'row' }, h('span', { class: 'd' }, i), h('span', { class: 'n', title: p.name }, p.functionId != null ? h('a', { onclick: () => navigate(`#/fn/${p.functionId}/stack`) }, p.name) : h('span', { class: 'muted' }, p.name), p.frame.dynamic ? h('span', { class: 'badge red', style: 'margin-left:6px' }, 'dyn') : null, p.indirectCalls ? h('span', { class: 'badge amber', style: 'margin-left:6px' }, `${p.indirectCalls} indirect`) : null),
      h('span', { class: 'b' }, fmtB(p.frame.bytes)), h('span', { class: 'cum' }, fmtB(cum)), h('div', { class: 'bar' }, h('i', { style: `width:${Math.min(100, 100 * cum / total)}%` }))));
  });
  wrap.append(h('div', { class: 'sub-h' }, 'Deepest call chain'), list);
  // direct callees ranked
  if (s.callees.length) {
    const cl = h('div'); cl.append(h('div', { class: 'row hdr' }, h('span', {}), h('span', {}, 'direct callee'), h('span', { class: 'b' }, 'frame'), h('span', { class: 'cum' }, 'its worst'), h('span', {})));
    const cs = s.callees.map(sym).sort((a, b) => (b.stack.worstCase ?? 1e12) - (a.stack.worstCase ?? 1e12));
    for (const c of cs) cl.append(h('div', { class: 'row' }, h('span', {}), h('span', { class: 'n', title: c.name }, c.functionId != null ? h('a', { onclick: () => navigate(`#/fn/${c.functionId}/stack`) }, c.name) : h('span', { class: 'muted' }, c.name)), h('span', { class: 'b' }, fmtB(c.frame.bytes)), h('span', { class: 'cum' }, fmtB(c.stack.worstCase)), h('span', { class: c.stack.bounded ? 'muted' : 'warn', style: 'font-size:11px' }, c.stack.bounded ? '' : c.stack.reason)));
    wrap.append(h('div', { class: 'sub-h' }, `Direct callees (${s.callees.length})${s.indirectCalls ? ` · ${s.indirectCalls} indirect call(s) not included` : ''}`), cl);
  }
  body.append(wrap);
}

/* ---------------- data coupling ---------------- */
const glob = id => S.ev.globals[id];
function accessorList(ids, isFn) { return ids.map((id, i) => [i ? ', ' : null, isFn ? h('a', { class: 'lnk', onclick: () => navigate(`#/fn/${id}/data`) }, fn(id).name) : (sym(id).functionId != null ? h('a', { class: 'lnk', onclick: () => navigate(`#/fn/${sym(id).functionId}/data`) }, sym(id).name) : h('span', { class: 'muted' }, sym(id).name))]); }
function renderData(body, f) {
  const refs = f.dataRefs || []; const fl = file(f.fileId);
  const wrap = h('div', { class: 'stack' });
  if (!refs.length) { wrap.append(h('div', { class: 'empty' }, 'No global data referenced from this function\'s object code (or references go through pointers passed in registers, which the scan cannot attribute).')); body.append(wrap); return; }
  wrap.append(h('div', { class: 'note' }, 'Data coupling (6.4.4.2.c): global data this function reads (R), writes (W) or takes the address of (&), found from address-forming instruction sequences in the object code. Other accessors are listed so the coupling between components is visible.'));
  const t = h('table', { class: 'mat' }, h('tr', {}, h('th', {}, 'global'), h('th', {}, 'section'), h('th', {}, 'size'), h('th', {}, 'this function'), h('th', {}, 'lines'), h('th', {}, 'other readers'), h('th', {}, 'other writers')));
  for (const r of refs) {
    const g = glob(r.globalId);
    const others = ids => ids.filter(id => id !== f.symbolId);
    t.append(h('tr', {}, h('td', { class: 'mono' }, g.name), h('td', { class: 'mono muted' }, g.section), h('td', {}, fmtB(g.size)),
      h('td', {}, r.reads ? h('span', { class: 'rw r' }, `R${r.reads}`) : null, r.writes ? h('span', { class: 'rw w' }, `W${r.writes}`) : null, r.addrTaken ? h('span', { class: 'rw a' }, `&${r.addrTaken}`) : null),
      h('td', {}, r.lines.map((l, i) => [i ? ' ' : null, h('a', { class: 'lnk', onclick: () => selectLine(l) }, `L${l}`)])),
      h('td', {}, accessorList(others(g.readerSymbols), false)), h('td', {}, accessorList(others(g.writerSymbols), false))));
  }
  wrap.append(t); body.append(wrap);
}

/* ---------------- variables (#53) ---------------- */
/// The declaration line and every access, numbered in **static instruction
/// order**: the order the instructions that touch the variable appear in the
/// image, which is address order.
///
/// It is *not* an execution order and must never be described as one.
/// `objectcode.rs` sorts a function's instructions by address and
/// `vars::attribute` scans that list once; nothing here walks a control-flow
/// path and nothing records a trace. So a site inside a loop is listed once
/// however many times it runs, a site inside a branch is listed whether or
/// not it ever executes, and two positions on the same line say which
/// instruction comes first in the image -- not which ran first, nor that
/// either ran at all (review of #53).
///
/// Pure on purpose: a function record and a variable index in, plain data
/// out, so the ordering can be tested without a DOM (ui/vars.test.cjs) and
/// the rendering below stays thin.
///
/// The numbering is still the feature, because a set of lines cannot carry
/// it: in the C fixture `acc` is written *and* read on L46, and `i` runs 45,
/// 45, 46, 45, 45 -- a loop, so the lines are not even monotonic. What it
/// answers is "where in the object code are the touches", which is a
/// question a set of highlighted lines cannot answer at all.
function varAccesses(f, vi) {
  const v = ((f && f.variables) || [])[vi];
  if (!v) return null;
  // 1-based: the reader is being told "this is the 3rd touch", not an index.
  const all = (v.accesses || []).map((a, i) => ({ order: i + 1, line: a.line == null ? null : a.line, access: a.access, addr: a.addr }));
  // An access the line table could not place keeps its position in the
  // ordering and is counted separately. Renumbering around it would claim
  // the variable is touched fewer times than the object code touches it.
  const uses = all.filter(u => u.line != null);
  const byLine = new Map();
  for (const u of uses) { if (!byLine.has(u.line)) byLine.set(u.line, []); byLine.get(u.line).push(u); }
  return {
    name: v.name, kind: v.kind, typeName: v.typeName || null, declLine: v.declLine,
    all, uses, byLine, unlined: all.length - uses.length, unattributed: v.unattributed || null,
  };
}

const ACCESS_WORD = { read: 'read', write: 'written', address: 'address taken' };
const ACCESS_MARK = { read: 'R', write: 'W', address: '&' };
const ACCESS_CLS = { read: 'r', write: 'w', address: 'a' };

function renderVariables(body, f) {
  const vars = f.variables || [];
  // A fresh render replaces every row, so whatever the old ones were under
  // is no longer true -- including after the Variable marks button is
  // clicked, which re-renders from inside a row that still has focus.
  S.varMark = { hover: null, focus: null };
  const wrap = h('div', { class: 'stack' });
  if (!vars.length) {
    // Never "this function has no variables": the attribution only runs on
    // AArch64 frame slots, so on any other target or above -O0 every
    // function lands here. Saying what was not attempted is the honest
    // reading; saying "none" would invert it.
    wrap.append(h('div', { class: 'empty', style: 'text-align:left;max-width:52em' },
      h('div', {}, h('b', {}, 'No parameters or locals were attributed for this function.'), h('br'),
        'This is not a claim that it has none. Variables are read from the compiler\'s own ',
        h('code', {}, 'DW_AT_location'), ' and matched against the disassembly, which currently resolves ',
        'frame slots on AArch64. On another architecture, or above ', h('code', {}, '-O0'),
        ' where the optimiser keeps variables in registers or moves them across PC ranges, nothing is attributed and nothing is guessed.')));
    body.append(wrap);
    return;
  }
  wrap.append(h('div', { class: 'note' },
    'Parameters and locals from DWARF, and every instruction that touches them, in ', h('b', {}, 'static instruction order'),
    ' — the order those instructions appear in the image, by address — never from reading the source text. ',
    // Said here because this is where the numbers are read. The evidence is
    // a single pass over an address-sorted instruction list: it records
    // where the touches are, not when they happen, and a reader who takes
    // "2 R" before "3 W" as proof of a read-before-write has been misled by
    // this panel rather than by the data (review of #53).
    h('b', {}, 'It is not an execution order.'),
    ' Nothing here traces a run: a site inside a loop is listed once however many times it repeats, a site inside a branch is listed whether or not it is ever reached, and two positions on one line say which instruction comes first in the image — not which ran first, nor that either ran at all. ',
    // Which state the marks are in is said here, not left to be discovered.
    // Someone who switched them off a week ago and is now hovering to no
    // effect reads the reason on the line that promised the hover, instead
    // of concluding the accesses below are not real.
    S.varMarks
      ? 'Hover a variable, or one of its accesses, to mark its declaration and each line it touches in the source pane, numbered in that same static order. '
      : h('span', {}, 'Marking in the source pane is ', h('b', {}, 'off'), ' — the ', h('b', {}, 'Variable marks'),
        ' button above the source turns it back on. Nothing below depends on it: every access is listed either way. '),
    'Globals are in the Data tab: their references carry no order, so they cannot be shown this way.'));
  const t = h('table', { class: 'mat vars' },
    h('tr', {}, h('th', {}, 'variable'), h('th', {}, 'kind'), h('th', {}, 'type'), h('th', {}, 'declared'), h('th', {}, 'accesses, in static instruction order (by address)')));
  vars.forEach((v, vi) => {
    const a = varAccesses(f, vi);
    const accCell = h('td', {});
    if (!a.all.length) {
      // The distinction the model file is explicit about: a reason means
      // "we could not tell", and its absence means the variable really is
      // never touched. Those must not read the same.
      accCell.append(a.unattributed
        ? h('span', { class: 'muted' }, 'not attributed — ', a.unattributed)
        : h('span', { class: 'muted' }, 'no instruction in this function touches it'));
    } else {
      for (const u of a.all) {
        accCell.append(h('span', {
          class: 'vb ' + ACCESS_CLS[u.access] + (u.line == null ? ' noline' : ''),
          // "site", and the order named as what it is: the badge is the one
          // place a reader hovers to find out what the number means.
          title: `static access site ${u.order} of ${a.all.length}, in address order and not an execution order: `
            + `${v.name} is ${ACCESS_WORD[u.access] || u.access} at ${hex(u.addr)}`
            + (u.line == null ? ', on an instruction the line table places on no source line' : `, on line ${u.line}`),
          // No hover handlers of their own: a badge is inside the row, so
          // the row's own mouseenter has already lit this variable, and a
          // mouseleave here fired for a move *within* the row (review of #53).
        }, h('i', {}, u.order), ACCESS_MARK[u.access] || '?', u.line == null ? '—' : 'L' + u.line));
      }
    }
    const tr = h('tr', {
      class: 'frow', tabindex: '0',
      // Hover and focus are two independent inputs to one question, so each
      // event records only what it knows and the answer is recomputed from
      // both. The marks then survive everything that happens inside the row
      // -- crossing onto one of its own badges, or the pointer leaving a row
      // the keyboard is still focused in.
      onmouseenter: () => { S.varMark.hover = vi; paintVarMarks(); },
      onmouseleave: () => { if (S.varMark.hover === vi) S.varMark.hover = null; paintVarMarks(); },
      onfocus: () => { S.varMark.focus = vi; paintVarMarks(); },
      onblur: () => { if (S.varMark.focus === vi) S.varMark.focus = null; paintVarMarks(); },
    },
      h('td', { class: 'mono' }, v.name),
      h('td', { class: 'muted' }, v.kind),
      // A type the debug info did not name is said to be unnamed, not blank.
      h('td', { class: 'mono muted' }, a.typeName || h('span', { title: 'the debug info records no type name for this variable' }, '—')),
      h('td', {}, h('a', { class: 'lnk', onclick: () => selectLine(a.declLine) }, 'L' + a.declLine)),
      accCell);
    t.append(tr);
    // Carried whenever it is present, not only when the list is empty:
    // `main`'s arrays in the fixture have accesses *and* a reason, because
    // what is missing is everything reached through the pointer.
    if (a.unattributed && a.all.length) {
      t.append(h('tr', { class: 'vnote' }, h('td', {}), h('td', { colspan: 4 },
        h('span', { class: 'badge amber' }, 'incomplete'), ' ', a.unattributed)));
    }
    if (a.unlined) {
      t.append(h('tr', { class: 'vnote' }, h('td', {}), h('td', { colspan: 4 },
        h('span', { class: 'muted' }, `${a.unlined} of these ${a.all.length} accesses are on instructions the line table places on no source line, so they are counted in the order above but cannot be marked in the source.`))));
    }
  });
  wrap.append(t);
  body.append(wrap);
}

/* ---------------- resolutions ---------------- */
// This server may refuse writes (butterfly serve --read-only, or any
// non-loopback listener without --token). Say so in the dialog rather than
// offering a Save that comes back 403.
function readOnly() { return !!(S.access && S.access.readOnly); }
function readOnlyNotice() {
  return readOnly()
    ? h('div', { class: 'hint', style: 'color:var(--jus)' }, 'This server is serving read-only, so review decisions cannot be recorded here. Open the evidence on a loopback viewer, or ask the operator to restart butterfly with a token (--token-file).')
    : null;
}
function openResolution(key, title, ctx) {
  const target = { variant: S.variant, gen: variantGen };
  const keys = Array.isArray(key) ? key : [key];
  key = keys[0];
  const existing = resFor(key) || {};
  const m = $('#modal'); m.innerHTML = ''; m.classList.remove('hidden');
  const sel = h('select', {}, Object.entries(CATS).map(([k, v]) => h('option', { value: k, selected: existing.category === k }, `${k.toUpperCase()} · ${v}`)));
  const ta = h('textarea', { placeholder: 'Why is this acceptable? Reference the analysis, test case, PSAC section or change request.' }, existing.justification || '');
  const author = h('input', { value: existing.author || localStorage.getItem('sl-author') || '', placeholder: 'reviewer' });
  const date = h('input', { value: existing.date || new Date().toISOString().slice(0, 10) });
  const dlg = h('div', { class: 'dialog' },
    h('h3', {}, readOnly() ? 'Resolution' : existing.key ? 'Edit resolution' : 'Resolve coverage gap'), h('div', { class: 'ctx' }, title, h('br'), ctx, h('br'), h('span', { class: 'muted' }, keys.length > 1 ? `${keys.length} keys` : 'key: ' + key)),
    h('label', {}, 'DO-178C 6.4.4.3 category'), sel,
    h('label', {}, 'Justification'), ta,
    h('div', { class: 'row' }, h('div', {}, h('label', {}, 'Reviewer'), author), h('div', {}, h('label', {}, 'Date'), date)),
    h('div', { class: 'hint' }, 'Stored in the resolutions sidecar, never in the evidence file. Keep the sidecar under configuration management with the evidence it annotates.'),
    readOnlyNotice(),
    h('div', { class: 'actions' },
      existing.key && !readOnly() ? h('button', { class: 'ghost danger', onclick: async () => {
        let ok = true;
        for (const k of keys) {
          if (variantGen !== target.gen || S.variant !== target.variant) { closeModal(); return; }
          if (!await api('/api/resolutions/delete', { key: k }, k === keys[keys.length - 1], target)) { ok = false; break; }
        }
        if (ok) closeModal();
      } }, 'Remove') : null,
      h('button', { class: 'ghost', onclick: closeModal }, readOnly() ? 'Close' : 'Cancel'),
      readOnly() ? null : h('button', { class: 'primary', onclick: async () => {
        if (!ta.value.trim()) { ta.focus(); return; }
        localStorage.setItem('sl-author', author.value);
        // close only when every key persisted; a partial failure keeps the draft
        let ok = true;
        for (const k of keys) {
          if (variantGen !== target.gen || S.variant !== target.variant) { closeModal(); return; }
          if (!await api('/api/resolutions', { key: k, category: sel.value, justification: ta.value.trim(), author: author.value, date: date.value }, k === keys[keys.length - 1], target)) { ok = false; break; }
        }
        if (ok) closeModal();
      } }, 'Save')));
  m.append(dlg); m.onclick = e => { if (e.target === m) closeModal(); };
  ta.focus();
}
function openReview(f) {
  const target = { variant: S.variant, gen: variantGen };
  // A key another function shares cannot be written, and a review under it
  // is credited to neither: say so rather than offer a form the server
  // refuses (#22).
  if (!s2oCredited(f)) {
    const m = $('#modal'); m.innerHTML = ''; m.classList.remove('hidden');
    m.append(h('div', { class: 'dialog' }, h('h3', {}, 'Source-to-object review'),
      h('div', { class: 'ctx' }, f.name, h('br'), h('span', { class: 'muted' }, 'key: ' + s2oKey(f))),
      h('p', {}, 'The evidence cannot tell this function apart from another of the same name: no compiled symbol distinguishes them, and they share their file, line and column (or the evidence has no columns). A review could not say which one it is about, so none can be recorded for it. Re-ingest with a Butterfly that records symbols and columns.'),
      h('div', { class: 'actions' }, h('button', { class: 'ghost', onclick: closeModal }, 'Close'))));
    m.onclick = e => { if (e.target === m) closeModal(); };
    return;
  }
  // the review records the object code it is of; without any there is
  // nothing to review against, and the server refuses it
  if (!f.objectFingerprint) {
    const m = $('#modal'); m.innerHTML = ''; m.classList.remove('hidden');
    m.append(h('div', { class: 'dialog' }, h('h3', {}, 'Source-to-object review'),
      h('div', { class: 'ctx' }, f.name),
      h('p', {}, f.object ? 'This evidence was made before Butterfly recorded each function’s object-code fingerprint, which a review is checked against. Re-ingest with this Butterfly to review it.' : 'This evidence records no object code for this function, so there is nothing to review it against. Ingest with its executable (--object) to review it.'),
      h('div', { class: 'actions' }, h('button', { class: 'ghost', onclick: closeModal }, 'Close'))));
    m.onclick = e => { if (e.target === m) closeModal(); };
    return;
  }
  const key = s2oKey(f); const existing = resFor(key) || {}; const shown = f.objectFingerprint;
  // A review whose object code is no longer the code compiled credits
  // nothing: its notes are shown to start from, but its reviewer and date
  // are not carried onto a review of other code (#23 review).
  // Only a review of other object code is stale; one saved without a
  // fingerprint, or under a key another function shares, is not.
  const stale = !!existing.object && s2oCredited(f) && existing.object !== f.objectFingerprint;
  const m = $('#modal'); m.innerHTML = ''; m.classList.remove('hidden');
  const sel = h('select', {}, Object.entries(S2O).map(([k, v]) => h('option', { value: k, selected: existing.category === k }, `${k} · ${v}`)));
  const ta = h('textarea', { placeholder: 'What was compared, which constructs/gaps were examined, and the conclusion. Reference the object listing addresses where useful.' }, existing.justification || '');
  const author = h('input', { value: (stale ? '' : existing.author) || localStorage.getItem('sl-author') || '', placeholder: 'reviewer' });
  const date = h('input', { value: (stale ? '' : existing.date) || new Date().toISOString().slice(0, 10) });
  const o = f.object; const unresolved = unresolvedGaps(f);
  const cons = Object.entries(f.constructs || {}).map(([k, v]) => `${k}×${v}`).join(', ');
  const dlg = h('div', { class: 'dialog' },
    h('h3', {}, readOnly() ? 'Source-to-object review' : existing.key ? 'Edit source-to-object review' : 'Source-to-object traceability review'),
    h('div', { class: 'ctx' }, f.name, h('br'), o ? `${o.instrTotal} instructions · ${fnGaps(f).length} gap(s), ${unresolved} unresolved · constructs: ${cons || 'none'}` : 'no object code', h('br'), h('span', { class: 'muted' }, 'key: ' + key)),
    stale ? h('div', { class: 'hint', style: 'color:var(--jus)' }, 'This review no longer credits the function: the code it was of has changed since. Its notes are shown to start from; saving records a new review of the object code compiled now.') : null,
    unresolved ? h('div', { class: 'hint', style: 'color:var(--jus)' }, `${unresolved} gap(s) are still unresolved — "analysed" normally requires every gap to carry a resolution.`) : null,
    h('label', {}, 'Verdict (CAST-12 / DO-178C 6.4.4.2.b)'), sel,
    h('label', {}, 'Analysis notes'), ta,
    h('div', { class: 'row' }, h('div', {}, h('label', {}, 'Reviewer'), author), h('div', {}, h('label', {}, 'Date'), date)),
    h('div', { class: 'hint' }, 'Stored in the resolutions sidecar under the function\u2019s symbol, file and source text, with the object code reviewed: it credits the function only while that code is what is compiled, so a change of compiler, options or source asks for it again (4.4.2.c).'),
    readOnlyNotice(),
    h('div', { class: 'actions' },
      existing.key && !readOnly() ? h('button', { class: 'ghost danger', onclick: async () => {
        if (variantGen !== target.gen || S.variant !== target.variant) { closeModal(); return; }
        if (await api('/api/resolutions/delete', { key }, true, target)) closeModal();
      } }, 'Remove') : null,
      h('button', { class: 'ghost', onclick: closeModal }, readOnly() ? 'Close' : 'Cancel'),
      readOnly() ? null : h('button', { class: 'primary', onclick: async () => {
        if (!ta.value.trim()) { ta.focus(); return; }
        if (variantGen !== target.gen || S.variant !== target.variant) { closeModal(); return; }
        localStorage.setItem('sl-author', author.value);
        // close only if it actually persisted, or a failed save loses the draft
        // `object` is the listing this form showed: the server refuses the
        // save if what it holds now is other code (#23 review)
        if (await api('/api/resolutions', { key, category: sel.value, justification: ta.value.trim(), author: author.value, date: date.value, object: shown }, true, target)) closeModal();
      } }, 'Save')));
  m.append(dlg); m.onclick = e => { if (e.target === m) closeModal(); };
  ta.focus();
}
function closeModal() { const m = $('#modal'); if (m) m.classList.add('hidden'); }
// Returns true only when the write was persisted. Callers must close the
// dialog on true alone, so a failed save keeps the draft open to retry
// (BF-QA-02). A dropped connection is a failure too, not a silent success.
async function api(url, body, rerender = true, target = null) {
  const targetVariant = target ? target.variant : S.variant;
  const targetGen = target ? target.gen : variantGen;
  let r;
  try {
    r = await authFetch(url + vqOf(targetVariant), { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(body) });
  } catch (e) {
    console.error('butterfly api', e);
    alert('butterfly could not reach the server to save that. Your draft is kept — check the connection and try again.');
    return false;
  }
  if (!r.ok) {
    const text = await r.text().catch(() => '');
    console.error('butterfly api', text);
    // a refused or failed write must not look like a saved one
    alert(r.status === 401 || r.status === 403 ? text : 'butterfly could not save that resolution:\n\n' + text);
    return false;
  }
  const res = await r.json();
  // If a variant switch committed while this write was in flight, do not
  // overwrite the newly active variant's resolutions or redraw its view.
  if (variantGen !== targetGen || S.variant !== targetVariant) return true;
  S.res = new Map((res.entries || []).map(e => [e.key, e]));
  if (rerender) {
    renderTop();
    renderSidebar();
    route();
    if (S.ev && S.ev.changes) loadFreshness(targetVariant, targetGen);
  }
  return true;
}

/* ---------------- trace (T3) ---------------- */
// The trace page (#/trace): the trace data of the sidecar `serve --trace`
// was given, read from the requirements or from the code. Read-only: it
// shows what /api/trace answers, and changes no record.
//
// The server checks the sidecar's currency each time the page asks, as
// `trace export` does. A current sidecar comes with the check run afresh
// (`report`) and the joins the server made of it (`view`: rows and
// functions that name the report's records, links, executions and
// obligation rows by index). A stale or unreadable one comes with its
// reasons only, and the page shows no number and no verdict from it (trace
// design §9.3). Every outcome drawn is an obligation row's: the page
// decides nothing, and counts only what the view grouped.
//
// Routes: #/trace, #/trace/req[/<requirement ID>], #/trace/code[/<function id>].

// worst first: the order a summary is read in
const T_OUTCOMES = ['gap', 'notChecked', 'declared', 'notApplicable', 'satisfied'];
const T_WORD = { satisfied: 'satisfied', declared: 'declared', gap: 'gap', notChecked: 'not checked', notApplicable: 'not applicable' };
const T_PLURAL = { ...T_WORD, gap: 'gaps' };
// Outcome classes carry an `o-` prefix: `.gap` is already the Gaps tab's card.
const T_CLS = { satisfied: 'o-ok', declared: 'o-decl', gap: 'o-gap', notChecked: 'o-nc', notApplicable: 'o-na' };
const T_KIND = { system: 'SYS', 'high-level': 'HLR', 'low-level': 'LLR', 'test-case': 'TC', 'test-procedure': 'TP' };
let traceGen = 0;

// The route's mode and selection, or null when the hash is not the trace
// page's. A requirement ID is any text, so it travels percent-encoded.
function traceRoute(hash) {
  const m = String(hash || '').match(/^#\/trace(?:\/(req|code)(?:\/(.*))?)?$/);
  if (!m) return null;
  let sel = null;
  if (m[2]) { try { sel = decodeURIComponent(m[2]); } catch (e) { sel = m[2]; } }
  return { mode: m[1] || 'req', sel };
}
const traceHash = (mode, sel) => `#/trace/${mode}` + (sel != null && sel !== '' ? '/' + encodeURIComponent(sel) : '');

// The lists the trace JSON leaves out when they are empty (serde
// `skip_serializing_if` in crates/trace: check.rs Report, records.rs Record,
// view.rs FnTrace), put back as empty lists, so that no reader of an answer
// has to remember which ones can be missing.
const T_OMITTED = {
  report: ['edges', 'runs', 'executions', 'waivers', 'findings'],
  record: ['verificationMethod', 'parents', 'verifies', 'implements', 'executes', 'codeClaims', 'testClaims'],
  fn: ['ambiguous', 'edges', 'requirements', 'obligations'],
};
function traceFill(d) {
  const r = d.report, v = d.view;
  for (const k of T_OMITTED.report) if (!Array.isArray(r[k])) r[k] = [];
  for (const x of r.records) for (const k of T_OMITTED.record) if (!Array.isArray(x[k])) x[k] = [];
  for (const f of v.functions) for (const k of T_OMITTED.fn) if (!Array.isArray(f[k])) f[k] = [];
  return d;
}
// Lookups over one current answer, made once per answer.
function traceIndex(d) {
  traceFill(d);
  const r = d.report, v = d.view;
  const rec = new Map(r.records.map((x, i) => [x.id, i]));
  const row = new Map(v.rows.map((x, i) => [x.id, i]));
  const fnOf = new Map(v.functions.map((x, i) => [x.functionId, i]));
  const byItem = new Map();
  r.obligations.forEach((o, i) => { if (!byItem.has(o.item)) byItem.set(o.item, []); byItem.get(o.item).push(i); });
  const findings = new Map();
  (r.findings || []).forEach((f, i) => { if (f.id) { if (!findings.has(f.id)) findings.set(f.id, []); findings.get(f.id).push(i); } });
  return { d, r, v, rec, row, fnOf, byItem, findings };
}

const tTotal = c => c.satisfied + c.declared + c.gap + c.notChecked + c.notApplicable;
// The words for a set of counts, worst first: what a badge says, and the
// class that colours it. A count of what does not apply never reads as a
// pass, and neither does one of what was not checked.
function tSummary(c) {
  const n = tTotal(c);
  if (!n) return { text: 'no obligation', cls: 'o-na' };
  if (c.gap) return { text: `${c.gap} ${c.gap === 1 ? 'gap' : 'gaps'}`, cls: 'o-gap' };
  if (c.notChecked) return { text: `${c.notChecked} not checked`, cls: 'o-nc' };
  const applicable = n - c.notApplicable;
  if (!applicable) return { text: `${c.notApplicable} not applicable`, cls: 'o-na' };
  if (c.declared) return { text: `${c.satisfied} of ${applicable} · ${c.declared} declared`, cls: 'o-decl' };
  return { text: `${c.satisfied} of ${applicable}`, cls: 'o-ok' };
}
// Every outcome present, worst first, as "2 gaps · 9 satisfied".
const tBreakdown = c => T_OUTCOMES.filter(k => c[k]).map(k => `${c[k]} ${c[k] === 1 ? T_WORD[k] : T_PLURAL[k]}`).join(' · ');
// A stacked bar of the counts, in the order satisfied → declared → gap →
// not checked → not applicable, each segment its share.
function tBar(c) {
  const n = tTotal(c);
  const bar = h('div', { class: 't-bar', title: tBreakdown(c) || 'no obligation' });
  if (!n) return bar;
  for (const k of ['satisfied', 'declared', 'gap', 'notChecked', 'notApplicable']) if (c[k]) bar.append(h('i', { class: T_CLS[k], style: `width:${(100 * c[k] / n).toFixed(3)}%` }));
  return bar;
}

// Ask the server for the trace of the variant on screen. A late answer --
// one overtaken by a newer request or by a variant switch -- is dropped.
async function traceLoad() {
  const want = S.variant;
  const gen = ++traceGen;
  S.trace = { variant: want, loading: true };
  drawTrace();
  let data = null, error = null;
  try { data = await authJson('/api/trace' + vq()); } catch (e) { error = e; }
  // a newer request, or another variant, has taken over
  if (gen !== traceGen || S.variant !== want) return;
  if (error && error.needsToken) return;
  S.trace = { variant: want, data, error, idx: data && data.state === 'current' ? traceIndex(data) : null, at: new Date() };
  drawTrace();
}

// Entering the page asks the server again: a trace is shown as current only
// as of the moment it was checked. Moving within the page does not.
function renderTrace() {
  const entering = !S.traceOpen;
  S.traceOpen = true;
  if (typeof document !== 'undefined' && document.body) document.body.classList.add('trace-mode');
  if (entering || !S.trace || S.trace.variant !== S.variant) traceLoad();
  else drawTrace();
}
function leaveTrace() {
  if (!S.traceOpen) return;
  S.traceOpen = false;
  // entering again starts at the top
  S.traceDrawn = null;
  S.traceTop = null;
  S.traceLens = null;
  if (typeof document !== 'undefined' && document.body) document.body.classList.remove('trace-mode');
  const bar = $('#modebar');
  if (bar) { bar.innerHTML = ''; bar.classList.add('hidden'); }
  renderTop();
  renderCaveat();
}

// Drawn from a fetch as well as from route(), so it keeps route()'s promise:
// a page that fails to draw says so, rather than stay blank.
function drawTrace() {
  try { drawTraceInner(); } catch (e) {
    console.error(e);
    const content = $('#content');
    if (content) content.innerHTML = `<div class="empty" style="color:var(--unc);text-align:left"><b>The trace page failed to render</b><pre style="white-space:pre-wrap">${esc(e.stack || e)}</pre></div>`;
  }
}
function drawTraceInner() {
  const r = traceRoute(location.hash);
  const content = $('#content');
  if (!r || !content) return;
  // a redraw within one mode keeps the reader's place, through a reload
  // ("Check again") too: the place is the last one a drawn trace had
  const was = content.querySelector && content.querySelector('.trace-body');
  if (S.traceDrawn !== r.mode) S.traceTop = null;
  else if (was && !(was.dataset && was.dataset.loading)) S.traceTop = was.scrollTop;
  S.traceDrawn = r.mode;
  content.innerHTML = '';
  traceModeBar(r);
  const body = h('div', { class: 'trace-body' });
  content.append(h('div', { class: 'trace-page' }, body));
  const t = S.trace || {};
  const data = t.data;
  if (t.loading) { body.dataset.loading = '1'; body.append(h('div', { class: 'empty' }, 'Checking trace.json against this evidence…')); }
  else if (t.error) body.append(traceProblem('The trace could not be fetched', [String(t.error.message || t.error)], true));
  else if (data && data.state === 'current') {
    if (t.historical) body.append(historicalBanner(() => { S.trace = { ...t, data: t.historical, historical: null, idx: null }; drawTrace(); }));
    if (r.mode === 'code') renderTraceCode(body, t.idx, r.sel);
    else renderTraceReq(body, t.idx, r.sel);
  } else if (data) body.append(traceNotCurrent(data));
  if (!t.loading && S.traceTop) body.scrollTop = S.traceTop;
  const sel = body.querySelector && body.querySelector('.sel');
  if (sel && sel.scrollIntoView) sel.scrollIntoView({ block: 'nearest' });
  renderTraceSide(r);
  renderTop();
  renderCaveat();
}

function traceModeBar(r) {
  const bar = $('#modebar');
  if (!bar) return;
  bar.innerHTML = '';
  bar.classList.remove('hidden');
  const t = S.trace || {};
  const current = t.data && t.data.state === 'current';
  const tab = (mode, label) => h('button', { class: r.mode === mode ? 'on' : '', 'aria-pressed': String(r.mode === mode), disabled: current ? null : 'disabled', onclick: () => navigate(traceHash(mode, null)) }, label);
  bar.append(
    h('span', { class: 'mono muted' }, '#trace'),
    h('div', { class: 'seg' }, tab('code', 'From the code'), tab('req', 'From the requirements')),
    h('span', { class: 'muted trace-note' }, r.mode === 'req'
      ? 'Read-only: it shows trace.json, and changes no record. Click a row to open it; click a function to open it in the code view.'
      : 'Read-only: it shows trace.json, and changes no record.'),
    // a trace that is not current has its own button, beside its reasons
    current ? h('button', { class: 'ghost', title: 'Ask the server to check trace.json again', onclick: () => traceLoad() }, 'Check again') : null,
    h('button', { class: 'ghost', title: 'Open this page in a window of its own', onclick: () => window.open(location.href, '_blank') }, 'Open in its own window ↗'));
}

// A box of reasons: why there is nothing to show.
function traceProblem(title, reasons, retry) {
  return h('div', { class: 'trace-problem' },
    h('h2', {}, title),
    reasons.length ? h('ul', {}, reasons.map(x => h('li', {}, x))) : null,
    retry ? h('button', { class: 'ghost', onclick: () => traceLoad() }, 'Try again') : null);
}

// V1 support rule: the evidence is a snapshot of the project. When the
// project changed after it was taken, this says what changed and how,
// and offers the previous results only as historical, with no credit.
function projectChangedBanner(changes, onHistory, onRefresh = () => traceLoad()) {
  return h('div', { class: 'trace-problem project-changed', role: 'alert' },
    h('h2', {}, '⚠️ Project changes detected'),
    h('p', {}, 'The current project no longer matches the collected coverage evidence, so nothing in it earns credit now.'),
    h('ul', {}, changes.map(c => h('li', {}, 'Changed file: ', h('code', {}, c.file), ' — ', c.how))),
    h('p', {}, 'Rebuild and rerun your tests to refresh the evidence.'),
    h('div', {},
      h('button', { class: 'ghost', title: "Rebuild and rerun the tests first (prepare, collect, ingest), then serve the new evidence", onclick: onRefresh }, 'Refresh evidence'),
      onHistory ? h('button', { class: 'ghost', onclick: onHistory }, 'View previous results') : null));
}

function historicalBanner(onBack) {
  return h('div', { class: 'trace-problem project-changed historical', role: 'note' },
    h('b', {}, 'Historical — '), 'these are the previous results, for the project as it was measured. The project has changed since, so they earn no current verification credit.',
    onBack ? [' ', h('button', { class: 'ghost', onclick: onBack }, 'Back to the changes')] : null);
}

// What the page says when there is no current trace to show. Never a
// number, never a verdict.
function traceNotCurrent(d) {
  if (d.state === 'project-changed') {
    const t = S.trace;
    return projectChangedBanner(d.projectChanges || [], d.historical ? () => {
      S.trace = { ...t, historical: d, data: d.historical, idx: traceIndex(d.historical) };
      drawTrace();
    } : null);
  }
  if (d.state === 'off') {
    return h('div', { class: 'trace-problem' }, h('h2', {}, 'No trace was given to this server'),
      h('p', {}, 'The trace page shows a trace sidecar, and only one it is given: nothing is found by itself. Build one and serve it:'),
      h('pre', { class: 'mono' }, 'butterfly trace build --evidence evidence.json\nbutterfly serve evidence.json --trace trace.json'));
  }
  if (d.state === 'other-variant') {
    return h('div', { class: 'trace-problem' }, h('h2', {}, `The trace is about variant ${d.variant}`),
      h('p', {}, `This server shows trace.json against variant ${d.variant} only; variant ${S.variant} is on screen.`),
      h('button', { class: 'ghost', onclick: () => switchVariant(d.variant) }, `Switch to ${d.variant}`));
  }
  const stale = d.state === 'stale';
  const ev = (S.variants.find(v => v.name === S.variant) || {}).path || 'evidence.json';
  return h('div', { class: 'trace-problem' },
    h('h2', {}, stale ? `${d.sidecar} is stale` : `${d.sidecar} cannot be used`),
    h('p', {}, stale
      ? `It no longer describes what it is checked against${d.profile ? ` (the ${d.profile} profile, ${d.config} and this evidence)` : ''}, so none of its numbers or verdicts is shown.`
      : 'It could not be read now, so none of its numbers or verdicts is shown.'),
    h('ul', {}, (d.reasons || []).map(x => h('li', {}, x))),
    stale ? [h('p', {}, 'Build it again, then check again:'), h('pre', { class: 'mono' }, d.rebuild || `butterfly trace build --evidence ${ev}`)] : null,
    h('button', { class: 'ghost', onclick: () => traceLoad() }, 'Check again'));
}

// The top bar on the trace page: whether trace.json is current, the
// profile and the level it was checked under. A profile is shown, not
// offered: it is part of what the sidecar is bound to.
function traceChips(chips) {
  const t = S.trace || {};
  const d = t.data;
  const chip = (label, val, cls, title) => chips.append(h('span', { class: 'chip', title: title || label }, cls ? h('i', { class: 'dot', style: `background: var(--${cls})` }) : null, h('span', { class: 'lbl' }, label), h('b', {}, val)));
  if (t.loading) { chip('trace.json', 'checking…', 'unk'); return; }
  if (!d || t.error) { chip('trace.json', 'not fetched', 'unc'); return; }
  if (t.historical) { chip(d.sidecar || 'trace.json', 'historical — no credit', 'unc', 'the project changed after the evidence was taken'); return; }
  const state = { 'project-changed': 'project changed', current: 'current', stale: 'stale', unreadable: 'unreadable', off: 'not given', 'other-variant': `variant ${d.variant}` }[d.state] || d.state;
  chip(d.sidecar || 'trace.json', state, d.state === 'current' ? 'cov' : d.state === 'off' || d.state === 'other-variant' ? 'unk' : 'unc',
    d.state === 'current' ? `bound to this evidence, ${d.config} and the ${d.profile} profile, and the files it read; checked ${t.at ? t.at.toLocaleTimeString() : ''}` : 'see the page for why');
  if (d.profile) chip('profile', d.profile, null, 'the profile it is checked under (serve --trace-profile, else [trace] default_profile)');
  if (d.level) chip('level', d.level, null, 'the software level [trace] level assigns');
}

function traceCaveatText() {
  const d = S.trace && S.trace.data;
  const lead = d && d.state === 'current' ? `Trace from ${d.sidecar}` : 'Trace';
  const what = d && d.state === 'current'
    ? `, current: bound to this evidence, ${d.config} and the ${d.profile} profile, and the files it read, checked when the page opened. `
    : ': a trace sidecar is shown only while it is current, and nothing is shown from one that is not. ';
  return [{ lead, plain: true, text: what + 'Only resolved links give credit; an ambiguous or unresolved one is shown and gives none. A test\'s reach is drawn only where per-test coverage measured it. Butterfly reports what the records and the evidence show; it is not a qualification or a certification.' }];
}

// The sidebar on the trace page: the list each mode reads from.
function renderTraceSide(r) {
  const side = $('#traceside');
  if (!side) return;
  const idx = S.trace && S.trace.idx;
  const req = r.mode === 'req';
  // a redraw keeps the list where the reader left it, and the search its focus
  const old = side.querySelector && side.querySelector('#tracelist');
  const keepTop = old && side.dataset.mode === r.mode ? old.scrollTop : 0;
  const hadFocus = !!(document.activeElement && document.activeElement.id === 'traceSearch');
  side.dataset.mode = r.mode;
  side.innerHTML = '';
  const q = h('input', { id: 'traceSearch', type: 'search', placeholder: req ? 'Find requirement…  ( / )' : 'Find function…  ( / )', 'aria-label': req ? 'Find a requirement by ID or text' : 'Find a function by name or file', autocomplete: 'off', spellcheck: 'false', value: S.traceFilters[r.mode] || '' });
  const list = h('div', { id: 'tracelist', class: 'fnlist' });
  const sort = req ? null : h('select', { 'aria-label': 'order the functions by', onchange: e => { S.traceSort = e.target.value; drawTrace(); } },
    Object.entries(T_SORTS).map(([k, label]) => h('option', { value: k, selected: S.traceSort === k || null }, label)));
  side.append(h('div', { class: 'side-head' }, h('span', {}, req ? 'Requirements' : 'Functions'), sort), h('div', { class: 'side-search' }, q), list);
  const fill = () => { list.innerHTML = ''; if (!idx) { list.append(h('div', { class: 'empty' }, 'Nothing to list until the trace is current.')); return; } (req ? traceReqList : traceFnList)(list, idx, r.sel, (S.traceFilters[r.mode] || '').trim().toLowerCase()); };
  q.oninput = e => { S.traceFilters[r.mode] = e.target.value; fill(); };
  fill();
  if (keepTop) list.scrollTop = keepTop;
  const active = list.querySelector && list.querySelector('.active');
  if (active && active.scrollIntoView) active.scrollIntoView({ block: 'nearest' });
  if (hadFocus && q.focus) { q.focus(); if (q.setSelectionRange) q.setSelectionRange(q.value.length, q.value.length); }
}

// ---- shared by both modes ----

// The class of the worst outcome among obligations `ois`: what a pill for
// an item says at a glance. Nothing but not applicable is `na`; nothing at
// all is null.
const T_RANK = { gap: 4, notChecked: 3, declared: 2, satisfied: 1, notApplicable: 0 };
function tWorst(idx, ois) {
  let worst = null;
  for (const i of ois || []) { const o = idx.r.obligations[i].outcome; if (worst == null || T_RANK[o] > T_RANK[worst]) worst = o; }
  return worst;
}
// A function's name without its file: the item is `<file>::<name>`, and a
// name can hold `::` of its own.
const tFnName = f => f.file && f.item.startsWith(f.file + '::') ? f.item.slice(f.file.length + 2) : f.item;
const tClsOf = outcome => outcome == null ? 'o-none' : T_CLS[outcome];
// The obligations an item carries, by obligation code.
const tOf = (idx, item, code) => (idx.byItem.get(item) || []).filter(i => !code || idx.r.obligations[i].obligation === code);
// Why an item's obligations came out as they did, one line each, worst first.
function tWhy(idx, ois) {
  return [...ois].sort((a, b) => T_RANK[idx.r.obligations[b].outcome] - T_RANK[idx.r.obligations[a].outcome])
    .map(i => { const o = idx.r.obligations[i]; return `${o.obligation}: ${T_WORD[o.outcome]} — ${o.reason}`; }).join('\n');
}
// A pill: an item with its outcome's colour. `go` makes it a link.
function tPill(text, outcome, title, go) {
  return h('span', { class: `t-pill ${tClsOf(outcome)}${go ? ' go' : ''}`, title: title || null, ...(go ? activatable(e => { e.stopPropagation(); go(); }) : {}) }, h('i', {}), text);
}
const tNone = text => h('span', { class: 't-none' }, text);
function tCopy(text, btn) {
  const done = ok => { if (btn) { const was = btn.textContent; btn.textContent = ok ? 'Copied' : 'Could not copy'; setTimeout(() => { btn.textContent = was; }, 1400); } };
  try { navigator.clipboard.writeText(text).then(() => done(true), () => done(false)); } catch (e) { done(false); }
}

// What the executions of a row came to: "2 of 2 pass", "1 pass · 1 fail",
// "2 not checked". The colour is what they give their procedure (credit),
// not how the test ended: a pass of another build gives none.
const T_ENDED = ['fail', 'conflict', 'flaky', 'notRun', 'notChecked', 'passAfterRetry', 'pass'];
const T_ENDED_WORD = { pass: 'pass', passAfterRetry: 'pass after a retry', fail: 'fail', flaky: 'flaky', conflict: 'conflict', notRun: 'not run', notChecked: 'not checked' };
const T_ENDED_PAST = { pass: 'passed', passAfterRetry: 'passed after a retry', fail: 'failed', flaky: 'flaky', conflict: 'in conflict', notRun: 'not run', notChecked: 'not checked' };
const T_ENDED_TEST = { pass: 'Test passed', passAfterRetry: 'Test passed after a retry', fail: 'Test failed', flaky: 'Test flaky', conflict: 'Results in conflict', notRun: 'Test not run', notChecked: 'Result not checked' };
// How an execution ended and what it gives, apart, with why where it gives
// none: "passed · no credit · <why>" is never read as "passed · credited".
function tCredited(e) {
  const word = { credited: 'credited', waived: 'waived', notChecked: 'not checked', gap: 'no credit' }[e.credit] || e.credit;
  const waivers = [...new Set(Object.values(e.waived || {}))];
  const why = e.credit === 'credited' ? '' : e.noCredit || (e.credit === 'waived' && waivers.length ? `by ${waivers.join(', ')}` : '')
    || (e.reason && !Object.values(T_ENDED_PAST).includes(e.reason) && e.reason !== 'skipped' ? e.reason : '');
  return `${T_ENDED_PAST[e.ended] || e.ended} · ${word}${why ? ` · ${why}` : ''}`;
}
function tResults(execs) {
  if (!execs.length) return null;
  const by = {};
  for (const e of execs) by[e.ended] = (by[e.ended] || 0) + 1;
  const credit = execs.some(e => e.credit === 'gap') ? 'gap' : execs.some(e => e.credit === 'notChecked') ? 'notChecked' : execs.some(e => e.credit === 'waived') ? 'declared' : 'satisfied';
  const text = by.pass === execs.length ? `${execs.length} of ${execs.length} pass`
    : T_ENDED.filter(k => by[k]).map(k => `${by[k]} ${T_ENDED_WORD[k]}`).join(' · ');
  const reasons = [...new Set(execs.filter(e => e.credit !== 'credited').map(e => e.noCredit || e.reason))];
  return { text, credit, reasons };
}

// ---- from the requirements ----

const T_FILTERS = [['all', 'All'], ['gap', 'Gaps'], ['notChecked', 'Not checked'], ['notApplicable', 'Not applicable'], ['declared', 'Declared']];
// The statuses a reader is told about on the row: what is not simply in force.
const tStatus = rec => rec.status || rec.class;
// A test case's category, which a case written without one lacks (TR-I-03).
const tCat = c => c.category || 'no category';
// How an edge resolved, in words.
const T_RES = { resolved: 'resolved', ambiguous: 'ambiguous', unresolved: 'unresolved', outOfScope: 'out of scope' };
// Why a link gives no credit, or null where it gives some. An implements
// link credits only as O-CODE-REQ credits it (and the view joins it):
// resolved, able to credit, to an active low-level requirement. `short`
// is for a pill or a chip, `long` for its title.
function tNoCredit(idx, e) {
  if (e.no_credit) return { short: e.no_credit, long: e.no_credit, red: true };
  const out = e.resolution ? e.resolution.outcome : 'unresolved';
  if (out !== 'resolved') return { short: T_RES[out] || out, long: `${T_RES[out] || out}${e.resolution && e.resolution.reason ? `: ${e.resolution.reason}` : ''}`, red: true };
  if (e.role !== 'implements') return null;
  const i = idx.rec.get(e.requirement);
  const rec = i == null ? null : idx.r.records[i];
  if (!rec) return { short: 'not defined', long: `${e.requirement} is not defined`, red: true };
  if (rec.kind !== 'low-level') return { short: `not low-level`, long: `${e.requirement} is ${rec.kind === 'high-level' ? 'a high-level' : rec.kind === 'system' ? 'a system' : 'not a'} requirement: the code obligation asks for an active low-level one` };
  if (rec.class !== 'active') return { short: tStatus(rec), long: `${e.requirement} is ${tStatus(rec)}: it is not in force` };
  return null;
}
// The kind of a requirement's parents: one level up.
const T_PARENT = { 'high-level': 'system', 'low-level': 'high-level' };
// Why a parent requirement `child` names is not one that counts, or null
// where it does. The view gives such a parent no record (O-HLR-UP and
// O-LLR-UP take it the same way): retired, not defined, or not of the kind
// one level up. A chain never climbs through one.
function tParentWhy(idx, child, u) {
  if (u.record != null) return null;
  const p = idx.rec.has(u.id) ? idx.r.records[idx.rec.get(u.id)] : null;
  if (!p) return 'no record';
  if (p.class === 'retired') return `${tStatus(p)}: not in force`;
  const kind = T_PARENT[child && child.kind];
  return kind ? `not a ${kind} requirement` : `a ${(child && child.kind) || 'requirement'} requirement takes no parent`;
}
// Every way up from `row` through parents that count, each from the top
// down to `row` (at most `limit`, the rest counted), and each parent named
// that does not count, with why.
function tPaths(idx, row, limit = 50) {
  const paths = [], loose = [], named = new Set();
  let more = 0;
  const walk = (r, below, onPath) => {
    const rec = idx.r.records[r.record];
    for (const u of r.up) {
      const why = tParentWhy(idx, rec, u);
      if (why && !named.has(`${r.id}>${u.id}`)) { named.add(`${r.id}>${u.id}`); loose.push({ child: r.id, parent: u.id, why }); }
    }
    const here = [r, ...below];
    const ups = r.up.filter(u => u.record != null && idx.row.has(u.id) && !onPath.has(u.id));
    if (!ups.length) { if (paths.length < limit) paths.push(here); else more++; return; }
    for (const u of ups) walk(idx.v.rows[idx.row.get(u.id)], here, new Set([...onPath, u.id]));
  };
  walk(row, [], new Set([row.id]));
  return { paths, more, loose };
}

// The cells of one requirement row, from the view's joins and the report.
function tReqCells(idx, row) {
  const R = idx.r, rec = R.records[row.record];
  const ownUp = tOf(idx, row.id, rec.kind === 'high-level' ? 'O-HLR-UP' : 'O-LLR-UP');
  const ownDown = tOf(idx, row.id, rec.kind === 'system' ? 'O-SYS-DOWN' : 'O-HLR-DOWN');
  const ownCode = tOf(idx, row.id, 'O-LLR-CODE');
  const goReq = id => idx.row.has(id) ? () => navigate(traceHash('req', id)) : null;
  // a case or a procedure: its own obligations' colour; one not in force
  // says what it is, and carries none unless its profile gives it some (a
  // planned item under release is a gap)
  const tItemPill = (x, more = '') => {
    const ois = idx.byItem.get(x.id) || [];
    if (x.class !== 'active') return tPill(`${x.id}${more} · ${tStatus(x)}`, ois.length ? tWorst(idx, ois) : 'notApplicable', `${x.id} is ${tStatus(x)}: it is not in force, and gives no credit${ois.length ? `\n${tWhy(idx, ois)}` : ''}`);
    return tPill(x.id + more, tWorst(idx, ois), tWhy(idx, ois));
  };
  // a parent or child not in force: what it is, coloured by its own
  // obligations (none for a draft or retired one; a gap for a planned one
  // under release)
  const tNotInForce = (id, x) => {
    const ois = idx.byItem.get(id) || [];
    return tPill(`${id} · ${tStatus(x)}`, ois.length ? tWorst(idx, ois) : 'notApplicable', `${id} is ${tStatus(x)}: it is not in force, and gives no credit${ois.length ? `\n${tWhy(idx, ois)}` : ''}`, goReq(id));
  };
  // an obligation of the row's own that is unmet, as its own pill
  const tUnmet = ois => { const w = tWorst(idx, ois); return w === 'gap' || w === 'notChecked' || w === 'declared' ? tPill(T_WORD[w], w, tWhy(idx, ois)) : null; };
  // traces up
  let up;
  if (rec.kind === 'system') up = tNone('system level');
  else if (rec.derived) up = tPill('derived', tWorst(idx, ownUp), tWhy(idx, ownUp));
  else if (!row.up.length) up = tPill('no parent', tWorst(idx, ownUp), tWhy(idx, ownUp));
  else up = h('span', { class: 't-cell up' }, h('span', { class: 't-arrow' }, '↑'), row.up.map(u => {
    // `record` is null for a parent that does not count: retired, of another
    // kind than one level up, or no record at all (the code view's rule)
    const p = u.record != null ? R.records[u.record] : null;
    const why = tParentWhy(idx, rec, u);
    // each parent its own colour: the obligation is met by any parent that
    // counts, and one that does not is never drawn as meeting it
    if (why) return tPill(`${u.id} · ${why}`, null, `${u.id}: ${why}; it gives no credit`, goReq(u.id));
    if (p.class !== 'active') return tNotInForce(u.id, p);
    return tPill(u.id, tWorst(idx, ownUp), tWhy(idx, ownUp), goReq(u.id));
  }), row.up.some(u => u.record != null && R.records[u.record].class === 'active') ? null : tUnmet(ownUp));
  // developed into: its children, and the code credited with implementing
  // it -- a claim can name a requirement at any level
  const kids = row.down.map(ci => { const c = R.records[ci]; return c.class !== 'active' ? tNotInForce(c.id, c) : tPill(c.id, tWorst(idx, ownDown), tWhy(idx, ownDown), goReq(c.id)); });
  // the row's own obligations down, where nothing in force carries their
  // colour: no child in force, no code credited
  const unmetDown = [];
  if (!row.down.some(ci => R.records[ci].class === 'active')) unmetDown.push(tUnmet(ownDown));
  if (rec.kind === 'low-level' && !row.functions.length) unmetDown.push(tUnmet(ownCode));
  const fns = row.functions.map(fi => {
    const f = idx.v.functions[fi];
    const ois = rec.kind === 'low-level' ? ownCode : f.obligation == null ? [] : [f.obligation];
    return tPill(tFnName(f), tWorst(idx, ois), `${f.item}\n${tWhy(idx, ois)}`, () => navigate(traceHash('code', f.functionId)));
  });
  // a link that gives no credit is shown, and says why: red where the link
  // itself is wrong, neutral where it lands on code and the requirement is
  // not one code can be credited with (high-level, planned, draft)
  const loose = row.code.map(ei => R.edges[ei]).map(e => [e, tNoCredit(idx, e)]).filter(([, w]) => w)
    .map(([e, w]) => {
      const at = e.source.claim || (e.resolution && e.resolution.place && e.resolution.place.function) || (e.source.kind === 'tag' ? `${e.source.file}:${e.source.line}` : e.requirement);
      const fn = e.resolution && e.resolution.place && idx.fnOf.has(e.resolution.place.functionId) ? idx.v.functions[idx.fnOf.get(e.resolution.place.functionId)] : null;
      return tPill(`${fn ? tFnName(fn) : at} · ${w.short}`, w.red ? 'gap' : null, `${at}: ${w.long}; it gives no credit`, fn ? () => navigate(traceHash('code', fn.functionId)) : null);
    });
  let down;
  if (kids.length || fns.length || loose.length) down = h('span', { class: 't-cell' }, kids, fns, loose, unmetDown.filter(Boolean));
  else if (rec.kind === 'low-level') down = tPill(rec.class === 'planned' ? 'no code yet' : 'no code', tWorst(idx, ownCode), tWhy(idx, ownCode));
  else down = ownDown.length ? tPill('none', tWorst(idx, ownDown), tWhy(idx, ownDown)) : tNone('—');
  // cases, by category; a requirement verified otherwise says how
  const caseCell = category => {
    const own = tOf(idx, row.id, category === 'normal' ? 'O-REQ-NORMAL' : 'O-REQ-ROB');
    const cs = row.cases.map(ci => R.records[ci]).filter(c => c.category === category);
    // a method beside test (analysis, review, inspection) has an obligation
    // of its own, shown whatever the test cases are
    const other = category === 'normal' ? tOf(idx, row.id, 'O-REQ-OTHER') : [];
    const by = other.length ? tPill(`by ${(rec.verificationMethod || []).filter(m => m !== 'test').join(', ') || 'other means'}`, tWorst(idx, other), tWhy(idx, other)) : null;
    if (cs.length) {
      // the requirement's own obligation, where its cases do not meet it
      const ow = tWorst(idx, own);
      const unmet = ow === 'gap' || ow === 'notChecked' || ow === 'declared';
      return h('span', { class: 't-cell' }, cs.map(c => tItemPill(c)), unmet ? tPill(T_WORD[ow], ow, tWhy(idx, own)) : null, by);
    }
    if (own.length) return by ? h('span', { class: 't-cell' }, tPill('no case', tWorst(idx, own), tWhy(idx, own)), by) : tPill('no case', tWorst(idx, own), tWhy(idx, own));
    if (by) return by;
    return tNone(category === 'normal' && rec.kind === 'system' ? 'no test method' : '—');
  };
  const others = row.cases.map(ci => R.records[ci]).filter(c => c.category !== 'normal' && c.category !== 'robustness');
  const normal = caseCell('normal');
  const procs = row.procedures.length ? h('span', { class: 't-cell' }, row.procedures.map(pi => tItemPill(R.records[pi]))) : tNone('—');
  const res = tResults(row.executions.map(i => R.executions[i]));
  const results = !res ? tNone('—') : h('span', { class: 't-res' },
    h('span', { class: 't-out ' + T_CLS[res.credit], title: row.executions.map(i => { const e = R.executions[i]; return `${e.test} (${e.procedure}): ${T_ENDED_WORD[e.ended]} — ${e.noCredit || e.reason}`; }).join('\n') }, res.text),
    res.reasons.length === 1 && res.credit !== 'satisfied' ? h('span', { class: 't-small', title: res.reasons[0] }, res.reasons[0]) : null);
  return { up, down, normal: others.length ? h('span', { class: 't-cell' }, normal, others.map(c => tItemPill(c, ` · ${tCat(c)}`))) : normal, robust: caseCell('robustness'), procs, results };
}

// The outcome cell: the worst outcome in words, then the rest.
function tOutcome(c) {
  const n = tTotal(c);
  if (!n) return tNone('—');
  const first = c.gap ? 'gap' : c.notChecked ? 'notChecked' : c.declared ? 'declared' : c.satisfied ? 'satisfied' : 'notApplicable';
  const head = first === 'satisfied'
    ? (c.notApplicable ? `✓ ${c.satisfied} satisfied` : `✓ ${c.satisfied} of ${c.satisfied}`)
    : `${first === 'gap' ? '✗ ' : ''}${c[first]} ${c[first] === 1 ? T_WORD[first] : T_PLURAL[first]}`;
  const rest = tBreakdown({ ...c, [first]: 0 });
  return h('span', { class: 't-res' }, h('span', { class: 't-out ' + T_CLS[first], title: tBreakdown(c) }, head), rest ? h('span', { class: 't-small' }, rest) : null);
}

// Rows that hold an obligation with this outcome; every row for `all`.
const tHas = (c, f) => f === 'all' || c[f] > 0;
// Whether a row matches the search: its ID, its text, its cases,
// procedures, tests and functions.
function tReqMatches(idx, row, q) {
  if (!q) return true;
  const R = idx.r, rec = R.records[row.record];
  const words = [row.id, rec.text || '', ...row.cases.map(i => R.records[i].id), ...row.procedures.map(i => R.records[i].id),
    ...row.executions.map(i => R.executions[i].test), ...row.functions.map(i => idx.v.functions[i].item),
    // and every function a link of it lands on, credited or not
    ...row.code.map(i => R.edges[i].resolution).filter(x => x && x.place && idx.fnOf.has(x.place.functionId)).map(x => idx.v.functions[idx.fnOf.get(x.place.functionId)].item)].join('\n').toLowerCase();
  return q.split(/\s+/).filter(Boolean).every(w => words.includes(w));
}
// What DO-178C asks of a derived requirement, and no more: the reason it
// exists is defined (5.1.2.h, 5.2.2.b), and it is provided to the system
// processes, the safety assessment included (5.1.1.b, 5.2.1.b). The trace
// holds the first; whether the second was done is not in it.
const T_DERIVED = 'DO-178C 5.1.2.h and 5.2.2.b: a derived requirement and the reason it exists are defined. 5.1.1.b and 5.2.1.b: derived requirements are provided to the system processes, including the system safety assessment process; the trace does not record that.';
// Analysed functions in the trace that implement no requirement (TR-U-03):
// those whose own O-CODE-REQ is a gap, as the check counts them. That asks
// for a link to an active low-level requirement, so a function credited only
// with a high-level or a planned one is among them, its link shown.
const tCodeOutcome = (idx, f) => f.obligation == null ? null : idx.r.obligations[f.obligation].outcome;
const tOrphans = idx => idx.v.functions.filter(f => f.scope === 'in' && tCodeOutcome(idx, f) === 'gap');
const tOutside = idx => idx.v.functions.filter(f => f.scope !== 'in');

function renderTraceReq(body, idx, sel) {
  const R = idx.r, c = R.counts;
  const filter = S.traceShow || 'all';
  // toolbar: what to show
  const chipsEl = h('div', { class: 't-filters', role: 'group', 'aria-label': 'Show the rows that hold' },
    T_FILTERS.map(([k, label]) => h('button', { class: `t-fchip ${k === 'all' ? '' : T_CLS[k]}${filter === k ? ' on' : ''}`, 'aria-pressed': String(filter === k), onclick: () => { S.traceShow = k; drawTrace(); } }, label, h('b', {}, k === 'all' ? tTotal(c) : c[k]))));
  const search = h('input', { id: 'traceQuery', type: 'search', class: 't-search', placeholder: 'Find a requirement, case, procedure or test…', 'aria-label': 'Find a requirement, case, procedure or test', autocomplete: 'off', spellcheck: 'false', value: S.traceQuery || '' });
  search.oninput = e => { S.traceQuery = e.target.value; fillRows(); };
  body.append(h('div', { class: 't-toolbar' }, chipsEl, h('span', { class: 'spacer' }), search));
  if (sel && !idx.row.has(sel)) body.append(h('div', { class: 't-missing' }, `${sel} is not a requirement of this trace${idx.rec.has(sel) ? ` (it is ${R.records[idx.rec.get(sel)].kind ? `a ${R.records[idx.rec.get(sel)].kind}` : 'of no known kind'}, ${tStatus(R.records[idx.rec.get(sel)])})` : ''}.`));
  // summary: every obligation of the check, as the report counts them
  const fails = R.failedObligations;
  body.append(h('div', { class: 't-summary' },
    h('b', {}, `${tTotal(c)} obligations`), tBar(c),
    h('span', { class: 't-legend' }, ['satisfied', 'gap', 'notChecked', 'notApplicable', 'declared'].map(k => h('span', { class: 't-out ' + T_CLS[k] }, `${c[k]} ${c[k] === 1 ? T_WORD[k] : T_PLURAL[k]}`))),
    h('span', { class: 'muted t-sumtext' }, `Under ${R.settings.profile}, ${fails === 0 ? 'no obligation fails' : fails === 1 ? '1 obligation fails' : `${fails} obligations fail`} the check` +
      (R.errors ? `, and ${R.errors === 1 ? '1 finding is an error' : `${R.errors} findings are errors`}` : '') + `: trace check exits ${R.exit}.`)));
  // the matrix
  const table = h('table', { class: 't-mx' },
    h('colgroup', {}, ['t-c-req', 't-c-up', 't-c-down', 't-c-tc', 't-c-tc', 't-c-tp', 't-c-res', 't-c-out'].map(cl => h('col', { class: cl }))),
    h('thead', {},
      h('tr', { class: 't-grp' }, h('th', {}), h('th', { colspan: '2', class: 'impl' }, h('span', {}, 'Implementation')), h('th', { colspan: '4', class: 'verif' }, h('span', {}, 'Verification')), h('th', {})),
      h('tr', {}, ['Requirement', 'Traces up', 'Developed into', 'Normal-range case', 'Robustness case', 'Procedure', 'Results', 'Outcome'].map(t => h('th', {}, t)))));
  const tbody = h('tbody', {});
  table.append(tbody);
  body.append(h('div', { class: 't-mx-wrap' }, table));
  // the rows, drawn again on each keystroke: the words are read here, as
  // they stand now, never from when the page was drawn
  function fillRows() {
    const q = (S.traceQuery || '').trim().toLowerCase();
    tbody.innerHTML = '';
    let shown = 0, lastGroup = 'hierarchy';
    const sect = (text, title) => tbody.append(h('tr', { class: 't-sect' }, h('td', { colspan: '8', ...(title ? { title } : {}) }, text)));
    for (const row of idx.v.rows) {
      // the open row is shown whatever the filter or the search, and says so:
      // a link to it must lead somewhere
      const hidden = !tHas(row.counts, filter) || !tReqMatches(idx, row, q);
      if (hidden && row.id !== sel) continue;
      if (row.group !== lastGroup) { lastGroup = row.group; row.group === 'derived' ? sect('Derived: no parent, each with the reason it exists', T_DERIVED) : sect('Unparented: no parent in force, and not derived'); }
      const rec = R.records[row.record];
      const open = sel === row.id;
      const cells = tReqCells(idx, row);
      const tags = [h('span', { class: 't-st' + (rec.class !== 'active' ? ' ' + rec.class : '') }, tStatus(rec)), rec.derived ? h('span', { class: 't-st' }, 'derived') : null,
        hidden ? h('span', { class: 't-st', title: 'opened by a link; the filter or the search would hide it' }, 'outside the filter') : null];
      const tr = h('tr', { class: 't-row' + (open ? ' sel' : '') + (rec.class !== 'active' ? ' dim' : ''), 'data-id': row.id, tabindex: '0', 'aria-expanded': String(open),
        onclick: () => navigate(traceHash('req', open ? null : row.id)),
        onkeydown: e => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); navigate(traceHash('req', open ? null : row.id)); } } },
        h('td', {}, h('div', { class: 't-rq' },
          h('div', { class: 't-top' }, row.depth ? h('span', { class: 't-tree', style: `padding-left:${(row.depth - 1) * 12}px` }, '└') : null, h('span', { class: 't-id' }, row.id), tags),
          h('div', { class: 't-txt', title: rec.text || '' }, rec.text || ''))),
        h('td', {}, cells.up), h('td', {}, cells.down), h('td', {}, cells.normal), h('td', {}, cells.robust), h('td', {}, cells.procs), h('td', {}, cells.results), h('td', {}, tOutcome(row.counts)));
      tbody.append(tr);
      if (open) tbody.append(tReqDetail(idx, row));
      shown++;
    }
    // the analysed functions no requirement claims, and those left out
    const orphans = tOrphans(idx).filter(f => tHas(f.counts, filter) && (!q || q.split(/\s+/).filter(Boolean).every(w => f.item.toLowerCase().includes(w))));
    if (orphans.length) {
      sect('Analysed functions that implement no requirement (TR-U-03)');
      for (const f of orphans) {
        const ois = f.obligation == null ? [] : [f.obligation];
        // a link wrong in itself is red and says why; one to a requirement
        // code is not credited with is neutral, and leads to its row
        const loose = tFnLinks(idx, f).map(l => l.red
          ? tPill(`${l.id} · ${l.why}`, 'gap', `${l.id} · ${l.why}: gives no credit`)
          : tPill(l.id, null, `${l.why}; it gives no credit`, idx.row.has(l.id) ? () => navigate(traceHash('req', l.id)) : null));
        tbody.append(h('tr', { class: 't-row', tabindex: '0', onclick: () => navigate(traceHash('code', f.functionId)), onkeydown: e => { if (e.key === 'Enter') navigate(traceHash('code', f.functionId)); } },
          h('td', {}, h('div', { class: 't-rq' }, h('div', { class: 't-top' }, h('span', { class: 't-id fn' }, tFnName(f)), h('span', { class: 't-st' }, 'function')),
            h('div', { class: 't-txt', title: ois.length ? R.obligations[ois[0]].reason : '' }, `${f.file || '?'}:${f.lines[0]}` + (ois.length ? ` · ${R.obligations[ois[0]].reason}` : '')))),
          h('td', { colspan: '2' }, loose.length ? h('span', { class: 't-cell' }, loose) : tNone('none')),
          h('td', {}, tNone('—')), h('td', {}, tNone('—')), h('td', {}, tNone('—')), h('td', {}, tNone('—')), h('td', {}, tOutcome(f.counts))));
        shown++;
      }
    }
    const outside = tOutside(idx);
    if (outside.length && (filter === 'all' || filter === 'notApplicable') && !q) {
      const excluded = outside.filter(f => f.scope === 'excluded').length;
      tbody.append(h('tr', { class: 't-sect quiet' }, h('td', { colspan: '8' },
        `${outside.length} analysed ${outside.length === 1 ? 'function is' : 'functions are'} outside the trace` +
        (excluded ? ` (${excluded === outside.length ? 'all' : excluded} by [trace] exclude)` : '') + ': each has its code obligation, not applicable. Open them from the code view.')));
    }
    if (!shown) tbody.append(h('tr', {}, h('td', { colspan: '8', class: 'empty' }, 'No row matches.')));
  }
  fillRows();
}

// The opened row: what is not satisfied and why, the executions, and the
// ways out of it.
function tReqDetail(idx, row) {
  const R = idx.r, rec = R.records[row.record];
  const all = row.obligations.map(i => [i, R.obligations[i]]).sort((a, b) => T_RANK[b[1].outcome] - T_RANK[a[1].outcome]);
  const notSat = all.filter(([, o]) => o.outcome !== 'satisfied');
  const item = ([, o]) => h('div', { class: 't-it ' + T_CLS[o.outcome] }, h('b', {}, `${T_WORD[o.outcome][0].toUpperCase() + T_WORD[o.outcome].slice(1)} · ${o.obligation}`), ` · ${o.item}: ${o.reason}`, o.fails ? h('span', { class: 't-fails' }, ' fails the check') : null);
  const list = h('div', { class: 't-items' }, notSat.length ? notSat.map(item)
    : !all.length ? h('div', { class: 't-it o-na' }, h('b', {}, 'No obligation'), rec.class !== 'active' ? ` · ${row.id} is ${tStatus(rec)}: it is not in force, and carries none` : ` · none applies to ${row.id}`)
    : h('div', { class: 't-it o-ok' }, h('b', {}, 'Satisfied'), ` · all ${all.length} obligations of this row`));
  const more = h('div', { class: 't-items hidden' }, all.filter(([, o]) => o.outcome === 'satisfied').map(item));
  const execs = row.executions.map(i => R.executions[i]);
  const statement = h('div', { class: 't-statement hidden' },
    h('div', {}, h('b', {}, row.id), ` · ${rec.kind} · ${tStatus(rec)} · ${rec.file}:${rec.line}`),
    h('p', {}, rec.text || 'This record has no statement.'),
    rec.rationale ? h('p', { class: 'muted' }, h('b', {}, 'Rationale: '), rec.rationale) : null);
  const fns = row.functions.map(fi => idx.v.functions[fi]);
  const copyBtn = h('button', { class: 't-btn', onclick: e => { e.stopPropagation(); tCopy(tChain(idx, row), copyBtn); } }, 'Copy the chain');
  return h('tr', { class: 't-expand' }, h('td', { colspan: '8' },
    list,
    execs.length ? h('div', { class: 't-execs' }, execs.map(e => h('div', { class: 't-exec ' + ({ credited: 'o-ok', waived: 'o-decl', notChecked: 'o-nc', gap: 'o-gap' }[e.credit] || 'o-nc') },
      h('code', {}, e.test), ` (${e.adapter}, ${e.procedure}; ${e.cases.join(', ')}): ${T_ENDED_WORD[e.ended]}`,
      e.run ? ` in run ${e.run}` : '', ` — ${e.noCredit || e.reason}`,
      e.attempts && e.attempts.length > 1 ? ` · attempts ${e.attempts.map(a => a.verdict).join(', ')}` : '',
      e.disposition ? h('div', { class: 't-small' }, `Disposition by ${e.disposition.reviewer}, ${e.disposition.date}${e.disposition.problemReport ? `, ${e.disposition.problemReport}` : ''}: ${e.disposition.explanation}. The execution stays ${T_ENDED_WORD[e.ended]}.`) : null,
      Object.keys(e.waived || {}).length ? h('div', { class: 't-small' }, `Waived: ${Object.entries(e.waived).map(([c, w]) => `${c} by ${w}`).join(', ')}`) : null))) : null,
    more, statement,
    h('div', { class: 't-acts' },
      fns.map(f => h('button', { class: 't-btn', onclick: e => { e.stopPropagation(); navigate(traceHash('code', f.functionId)); } }, `Open ${tFnName(f)} in the code view →`)),
      h('button', { class: 't-btn', onclick: e => { e.stopPropagation(); statement.classList.toggle('hidden'); } }, 'Show the statement'),
      all.length > notSat.length && notSat.length ? h('button', { class: 't-btn', onclick: e => { e.stopPropagation(); more.classList.toggle('hidden'); } }, `Show the ${all.length - notSat.length} satisfied`) : null,
      copyBtn)));
}

// The chain of a row as text: up to the system level, down to the code,
// and its verification, each link with the outcome the report gives it.
function tChain(idx, row) {
  const R = idx.r;
  // each way up on a line of its own, so that every parent stays with its
  // own parent when the text is pasted into a review record
  const { paths, more, loose } = tPaths(idx, row);
  const name = r => r.id + (R.records[r.record].derived ? ' (derived)' : '');
  const lines = paths.map(p => p.map(name).join(' → '));
  if (more) lines.push(`… and ${more} more way${more === 1 ? '' : 's'} up, not listed`);
  for (const l of loose) lines.push(`  ${l.child} names ${l.parent} as a parent, which gives no credit: ${l.why}`);
  for (const fi of row.functions) lines.push(`  implemented by ${idx.v.functions[fi].item}`);
  for (const ei of row.code) { const e = R.edges[ei], w = tNoCredit(idx, e); if (w) lines.push(`  linked by ${e.source.claim || (e.resolution && e.resolution.place && e.resolution.place.function) || (e.source.kind === 'tag' ? `${e.source.file}:${e.source.line}` : e.requirement)}, no credit: ${w.long}`); }
  for (const ci of row.cases) {
    const c = R.records[ci];
    const procs = row.procedures.map(pi => R.records[pi]).filter(p => (p.implements || []).some(x => x.id === c.id));
    const ex = row.executions.map(i => R.executions[i]).filter(e => e.cases.includes(c.id) && procs.some(p => p.id === e.procedure));
    lines.push(`  verified by ${c.id} (${tCat(c)}) → ${procs.map(p => p.id).join(', ') || 'no procedure'}${ex.length ? '' : ' → no execution'}`);
    for (const e of ex) lines.push(`    ${e.test} (${e.adapter}${e.run ? `, run ${e.run}` : ''}): ${tCredited(e)}`);
  }
  lines.push(`  outcome: ${tBreakdown(row.counts) || 'no obligation'}`);
  return lines.join('\n');
}

// The requirements in the sidebar: by hierarchy, derived, unparented, then
// the functions no requirement claims.
function traceReqList(list, idx, sel, q) {
  const R = idx.r;
  let group = null;
  const head = text => list.append(h('div', { class: 't-ghead' }, text));
  const heads = { hierarchy: 'system → high level → low level', derived: 'derived', unparented: 'unparented' };
  for (const row of idx.v.rows) {
    const rec = R.records[row.record];
    if (q && row.id !== sel && !(row.id.toLowerCase().includes(q) || (rec.text || '').toLowerCase().includes(q))) continue;
    if (row.group !== group) { group = row.group; head(heads[group]); }
    const s = tSummary(row.counts);
    list.append(h('div', { class: 'fn-row t-srow' + (row.id === sel ? ' active' : ''), style: `padding-left:${12 + row.depth * 12}px`, 'data-id': row.id, ...activatable(() => navigate(traceHash('req', row.id === sel ? null : row.id))) },
      h('span', { class: 'name' }, row.id), h('span', { class: 'badges' }, h('span', { class: 'badge t-b ' + s.cls }, s.text)),
      h('span', { class: 't-sub' }, rec.class !== 'active' ? h('span', { class: 't-st ' + rec.class }, tStatus(rec)) : null, rec.text || ''),
      tBar(row.counts)));
  }
  const orphans = tOrphans(idx).filter(f => !q || f.item.toLowerCase().includes(q));
  if (orphans.length) {
    head('functions with no requirement');
    for (const f of orphans) {
      const s = tSummary(f.counts);
      list.append(h('div', { class: 'fn-row t-srow', ...activatable(() => navigate(traceHash('code', f.functionId))) },
        h('span', { class: 'name' }, tFnName(f)), h('span', { class: 'badges' }, h('span', { class: 'badge t-b ' + s.cls }, s.cls === 'o-gap' ? 'gap' : s.text)), tBar(f.counts)));
    }
  }
  if (!list.children.length) list.append(h('div', { class: 'empty' }, 'Nothing matches.'));
}

// ---- from the code ----

const T_SORTS = { gaps: 'most gaps', file: 'file order', name: 'name' };
// The functions the code view lists: those in the trace by file, sorted;
// then those outside it.
function tFnOrder(idx, sort) {
  const worst = f => [f.counts.gap, f.counts.notChecked, f.counts.declared];
  const cmp = {
    gaps: (a, b) => { const x = worst(a), y = worst(b); return y[0] - x[0] || y[1] - x[1] || y[2] - x[2] || a.lines[0] - b.lines[0]; },
    file: (a, b) => a.lines[0] - b.lines[0],
    name: (a, b) => tFnName(a).localeCompare(tFnName(b)),
  }[sort] || ((a, b) => a.lines[0] - b.lines[0]);
  const files = new Map();
  for (const f of idx.v.functions.filter(f => f.scope === 'in')) {
    const k = f.file || '';
    if (!files.has(k)) files.set(k, []);
    files.get(k).push(f);
  }
  const groups = [...files.entries()].sort((a, b) => a[0].localeCompare(b[0])).map(([file, fns]) => ({ file, fns: fns.sort(cmp) }));
  return { groups, outside: tOutside(idx).sort((a, b) => (a.file || '').localeCompare(b.file || '') || a.lines[0] - b.lines[0]) };
}
// The function the code view opens on: the one asked for, else the first listed.
function tFnSelected(idx, sel) {
  if (sel != null && sel !== '') { const i = idx.fnOf.get(+sel); return i == null || !/^\d+$/.test(sel) ? null : idx.v.functions[i]; }
  const { groups, outside } = tFnOrder(idx, S.traceSort);
  return (groups[0] && groups[0].fns[0]) || outside[0] || null;
}
// The requirement IDs a function's links name, credited or not, with why
// one gives no credit.
function tFnLinks(idx, f) {
  const R = idx.r;
  const credited = f.requirements.map(id => ({ id, ok: true }));
  const loose = [];
  for (const ei of f.edges) {
    const e = R.edges[ei];
    if (e.role !== 'implements' || f.requirements.includes(e.requirement)) continue;
    const w = tNoCredit(idx, e) || { long: 'it gives no credit here', red: true };
    if (!loose.some(x => x.id === e.requirement)) loose.push({ id: e.requirement, ok: false, why: w.long, red: !!w.red });
  }
  for (const ei of f.ambiguous) { const e = R.edges[ei]; if (e.role !== 'implements' || f.requirements.includes(e.requirement)) continue; if (!loose.some(x => x.id === e.requirement)) loose.push({ id: e.requirement, ok: false, why: 'ambiguous: it may name this function or another', red: true }); }
  return [...credited, ...loose];
}
// Whether a function's links name a requirement the records define, though
// none credits it: "no low-level requirement" rather than "no requirement".
const tNamesOne = (idx, f) => tFnLinks(idx, f).some(l => idx.rec.has(l.id));
// A requirement ID as a chip: blue when the function is credited with it;
// dashed where the link gives none, red where the link is wrong in itself
// and grey where it names a requirement code is not credited with.
function tReqChip(l) {
  return h('span', { class: 't-req' + (l.ok ? '' : l.red ? ' bad' : ' none'), title: l.ok ? `credited with implementing ${l.id}` : `${l.red ? `${l.id}: ` : ''}${l.why}; it gives no credit` }, l.id);
}

function traceFnList(list, idx, sel, q) {
  const cur = tFnSelected(idx, sel);
  const match = f => !q || q.split(/\s+/).filter(Boolean).every(w => f.item.toLowerCase().includes(w));
  const { groups, outside } = tFnOrder(idx, S.traceSort);
  const row = f => {
    const links = tFnLinks(idx, f);
    const s = tSummary(f.counts);
    const orphan = f.scope === 'in' && tCodeOutcome(idx, f) === 'gap';
    const derived = f.requirements.some(id => idx.rec.has(id) && idx.r.records[idx.rec.get(id)].derived);
    return h('div', { class: 'fn-row t-srow' + (cur && f.functionId === cur.functionId ? ' active' : ''), 'data-fn': f.functionId, ...activatable(() => navigate(traceHash('code', f.functionId))) },
      h('span', { class: 'name', title: f.item }, tFnName(f)),
      h('span', { class: 'badges' }, f.scope !== 'in'
        ? h('span', { class: 'badge t-b o-na' }, f.scope === 'excluded' ? 'excluded' : 'outside')
        : h('span', { class: 'badge t-b ' + (orphan ? 'o-gap' : s.cls), title: orphan ? idx.r.obligations[f.obligation].reason : tBreakdown(f.counts) }, orphan ? (tNamesOne(idx, f) ? 'no low-level requirement' : 'no requirement') : s.text)),
      links.length || derived ? h('span', { class: 't-sub' }, links.map(tReqChip), derived ? h('span', { class: 't-st' }, 'derived') : null)
        : orphan ? h('span', { class: 't-sub' }, 'no tag, and no record names it') : null,
      tBar(f.counts));
  };
  for (const g of groups) {
    const fns = g.fns.filter(f => match(f) || (cur && f.functionId === cur.functionId));
    if (!fns.length) continue;
    list.append(h('div', { class: 't-ghead' }, `▾ ${g.file || '(no file)'} `, h('span', { class: 'muted' }, `· ${g.fns.length} analysed`)));
    fns.forEach(f => list.append(row(f)));
  }
  // those the configuration leaves out: folded until asked for, or searched
  const out = outside.filter(f => match(f) || (cur && f.functionId === cur.functionId));
  if (out.length) {
    const open = S.traceOutside || !!q || (cur && cur.scope !== 'in');
    list.append(h('div', { class: 't-ghead go', 'aria-expanded': String(open), ...activatable(() => { S.traceOutside = !open; drawTrace(); }) }, `${open ? '▾' : '▸'} outside the trace `, h('span', { class: 'muted' }, `· ${outside.length}`)));
    if (open) out.forEach(f => list.append(row(f)));
  }
  if (!list.children.length) list.append(h('div', { class: 'empty' }, 'Nothing matches.'));
  const inFns = groups.flatMap(g => g.fns), inScope = inFns.length;
  // Where the code obligation does not apply (level D: DO-178C Table A-5
  // asks no trace from Source Code to low-level requirements there, or a
  // project that turned it off), no function is checked for one, and the
  // check raises no TR-U-03: "0 of N implement no requirement" would be false.
  const na = inFns.filter(f => tCodeOutcome(idx, f) === 'notApplicable');
  if (inScope && na.length === inScope) {
    list.append(h('div', { class: 't-note muted' },
      'The code obligation (', h('span', { class: 'mono' }, 'O-CODE-REQ'),
      `) is not applicable to the ${inScope} analysed ${inScope === 1 ? 'function' : 'functions'}: ${idx.r.obligations[na[0].obligation].reason}. None is checked for a requirement.`));
    return;
  }
  const orphans = tOrphans(idx).length;
  list.append(h('div', { class: 't-note muted' },
    `${orphans} of ${inScope} analysed ${inScope === 1 ? 'function implements' : 'functions implement'} no requirement (`, h('span', { class: 'mono' }, 'TR-U-03'),
    '). Counted over the functions in this evidence, not every function in the build.'));
}

function renderTraceCode(body, idx, sel) {
  const f = tFnSelected(idx, sel);
  if (!f) {
    body.append(h('div', { class: 't-missing' }, sel != null && sel !== '' ? `Function ${sel} is not one this trace analysed.` : 'This trace analysed no function.'));
    return;
  }
  const R = idx.r, c = f.counts, links = tFnLinks(idx, f);
  const metric = (n, label, cls) => h('div', { class: 'metric' + (cls ? ' ' + cls : '') }, h('b', {}, n), h('span', {}, label));
  body.append(h('div', { class: 'fn-head' },
    h('h1', {}, tFnName(f)),
    h('span', { class: 'loc' }, `${f.file || '?'}:${f.lines[0]}–${f.lines[1]}`),
    links.map(tReqChip),
    h('div', { class: 'metrics' },
      metric(tTotal(c), 'obligations'), metric(c.satisfied, 'satisfied', 'cov'), metric(c.gap, c.gap === 1 ? 'gap' : 'gaps', c.gap ? 'unc' : ''),
      metric(c.notChecked, 'not checked'), c.declared ? metric(c.declared, 'declared') : null, c.notApplicable ? metric(c.notApplicable, 'not applicable') : null)));
  const panes = h('div', { class: 'panes t-panes' });
  body.append(panes);
  panes.append(tSourcePane(idx, f), tSidePane(idx, f));
}

// The tests the trace says verify what this function implements, each with
// the coverage measured for that execution in this evidence: never inferred
// from the links, and never from a test's name.
// The per-test coverage of execution `e`, or why it has none. An evidence
// file holds one source of it (the ingest refuses two): a Monarch run's own
// profiles, which are that run's and bind only to a Monarch execution of
// it; or a collection's exports, each linked by the engine to one
// execution (adapter, run and test) from a verified collection record. An
// export with no such link is not used, whatever name it carries. Two
// executions are one test only where adapter and test are both the same.
function tCoverage(idx, e) {
  const runs = (S.ev && S.ev.tests) || [];
  if (!runs.length) return { why: 'this evidence has no per-test coverage', plain: true };
  // only a test that ran, in the one run of this build that decides it
  // (the engine sets `run` for that alone), has coverage of its own: an
  // absent or skipped one has none, whatever an export of its name holds
  if (e.ended === 'notRun') return { why: 'it did not run', plain: true };
  if (!e.run) return { why: 'no run of the analysed build decides it' };
  const m = runs.find(r => r.name === e.test);
  const tr = S.ev.testResults;
  // the coverage is the Monarch run's profiles where its tests carry the
  // decisions (as the evidence's own check reads it), not merely where the
  // run made profiles: coverage exports may be given beside such a run
  if (tr && (tr.tests || []).some(t => t.coverage)) {
    if (e.adapter === 'monarch' && e.run === tr.sha256) {
      const t = tr.tests.find(t => t.id === e.test);
      const k = t && t.coverage ? t.coverage.testRun : null;
      return k != null && runs[k] ? { run: runs[k], how: 'its own profile in this run' } : { why: 'Monarch attributed no profile of this run to it', plain: true };
    }
    return m ? { why: `this evidence's per-test coverage is Monarch run ${String(tr.sha256).slice(0, 12)}'s, and this ${e.adapter} execution is not of it` } : { why: 'no per-test coverage recorded for it', plain: true };
  }
  // Only a measurement linked to this very execution -- its adapter, its
  // run and its test, as the engine verified them from the collection
  // record -- says what it reached. An export that merely carries the
  // test's name could be another execution's, exchanged or foreign, and
  // would show the wrong test's reach (setup plan r6.1 §4.1, BF-SETUP-070).
  const own = runs.find(r => r.execution && r.execution.adapter === e.adapter && r.execution.run === e.run && r.execution.test === e.test && r.name === e.test);
  if (own) return { run: own, how: `its own measurement, execution ${own.execution.execution} of run ${e.run}` };
  if (m) return { why: 'a coverage export carries its name, but nothing links it to this execution, so it is not used' };
  return { why: 'no per-test coverage recorded for it', plain: true };
}
// One line per execution the trace runs for what `f` implements, as the
// engine tells them apart (adapter, test and run), never merged by name.
const tExecKey = e => `${e.adapter}\u0000${e.test}\u0000${e.run || ''}`;
function tReach(idx, f) {
  const R = idx.r;
  const seen = new Map();
  for (const id of f.requirements) {
    const row = idx.row.has(id) ? idx.v.rows[idx.row.get(id)] : null;
    for (const i of row ? row.executions : []) {
      const e = R.executions[i], k = tExecKey(e);
      const t = seen.get(k) || { key: k, name: e.test, adapter: e.adapter, run: e.run || null, ended: e.ended, verifies: [], cov: tCoverage(idx, e) };
      if (T_ENDED.indexOf(e.ended) < T_ENDED.indexOf(t.ended)) t.ended = e.ended;
      if (!t.verifies.includes(id)) t.verifies.push(id);
      seen.set(k, t);
    }
  }
  const runs = (S.ev && S.ev.tests) || [];
  const reach = [...seen.values()].map(t => ({ ...t, measured: !!t.cov.run, ranges: t.cov.run ? tLinesIn(t.cov.run, f) : [] }));
  // coverage measured on this function that is bound to none of them: an
  // export of a listed test's name says why it is not that test's
  const bound = new Set(reach.filter(t => t.measured).map(t => t.cov.run));
  // each line its hit is surely f's, apart from those another function it
  // entered also holds, which line coverage cannot tell apart (nesting.rs)
  const others = runs.filter(r => tLinked(r) && !bound.has(r) && tLinesIn(r, f).length).map(r => {
    const own = [], shared = new Map();
    for (const [a, b] of tLinesIn(r, f)) for (let ln = a; ln <= b; ln++) {
      const o = hitOwner(r.functions, f.functionId, ln);
      if (Array.isArray(o)) shared.set(ln, o.map(g => (S.ev.functions[g] || {}).name || String(g)));
      else if (o === 'its') own.push(ln);
    }
    return { name: r.name, measured: true, ranges: tRangesOf(own), shared, other: true, namesake: reach.find(t => t.name === r.name) || null };
  }).filter(r => r.ranges.length || r.shared.size);
  return { reach, others, perTest: runs.some(tLinked), unlinked: runs.filter(r => !tLinked(r)).length };
}

// Whether a per-test run says what a test reached: one the engine linked
// to the execution it was measured from (a verified collection), or a
// Monarch run's own profile. A coverage export that only carries a test's
// name could be any execution's, and its reach is never shown.
function tLinked(r) {
  if (r.execution) return true;
  const tr = S.ev && S.ev.testResults;
  const k = ((S.ev && S.ev.tests) || []).indexOf(r);
  return !!(tr && (tr.tests || []).some(t => t.coverage && t.coverage.testRun === k));
}
// The ranges of function `f`'s lines a measured test hit, where its own
// export says it entered `f`: a line range of the file says nothing of which
// function on a shared line ran.
function tLinesIn(run, f) {
  if (!(run.functions || []).includes(f.functionId)) return [];
  const within = ([a, b]) => a <= f.lines[1] && b >= f.lines[0];
  return ((run.lines || {})[f.fileId] || []).filter(within).map(([a, b]) => [Math.max(a, f.lines[0]), Math.min(b, f.lines[1])]);
}
// Of `lines` of `f` that requirement `id` claims and a measured test hit:
// those surely its code's (hitOwner, the rule of crates/model/src/nesting.rs),
// and those another function it also entered holds, whose code is neither
// `f`'s own text nor claiming the line for `id` too: line coverage cannot
// tell those apart (two functions on one line). A closure inside `f`, or a
// copy written at the same place, is `f`'s own.
function tHitIn(idx, run, f, id, lines) {
  const ranges = tLinesIn(run, f);
  const hit = lines.filter(ln => ranges.some(([a, b]) => a <= ln && ln <= b));
  // the functions that claim a line for `id` too, as the view gives them
  const claiming = ln => idx.v.functions.filter(g => g.fileId === f.fileId && g.claims && g.claims[id] && g.claims[id].lines.includes(ln)).map(g => g.functionId);
  const shared = new Map(), reached = [];
  for (const ln of hit) {
    const o = hitOwner(run.functions, f.functionId, ln);
    // a hit no function of the evidence can own is not counted
    if (o === 'notRun') continue;
    const others = Array.isArray(o) ? o.filter(g => !claiming(ln).includes(g)) : [];
    if (others.length) shared.set(ln, others.map(g => (S.ev.functions[g] || {}).name || String(g)));
    else reached.push(ln);
  }
  return { reached, shared, entered: (run.functions || []).includes(f.functionId) };
}
// Sorted line numbers as ranges: [1, 2, 3, 7] -> [[1, 3], [7, 7]].
const tRangesOf = lines => lines.reduce((rs, ln) => { const l = rs[rs.length - 1]; if (l && ln === l[1] + 1) l[1] = ln; else rs.push([ln, ln]); return rs; }, []);
const tRanges = rs => rs.map(([a, b]) => a === b ? `${a}` : `${a}–${b}`).join(', ');
// Sorted line numbers as ranges.
const tRun = lns => lns.reduce((rs, ln) => { const l = rs[rs.length - 1]; if (l && ln === l[1] + 1) l[1] = ln; else rs.push([ln, ln]); return rs; }, []);
const tLines = lns => `${lns.length === 1 ? 'line' : 'lines'} ${tRanges(tRun(lns))}`;
// The lines of function `f` that requirement `id` claims, as the view gives
// them (`claims`, built from the evidence the trace was checked against):
// placed only by the links that credit it there -- a tag in the body on the
// line it is about, a tag on the function or a record no tag places on all
// of it -- and counted where the compiler emitted code, as the
// requirements panel counts. The page works out none of it.
function tClaimed(f, id) {
  const c = f.claims && f.claims[id];
  if (!c) return { lines: [], how: 'the trace gives no lines for it here' };
  const tags = c.how.kind === 'tags' ? c.how.tags : [];
  const how = c.how.kind === 'function' ? 'its tag on the function'
    : c.how.kind === 'record' ? 'its record names the function, and no tag places it'
      : tags.every(t => t.at === t.line) ? (tags.length === 1 ? `its tag on line ${tags[0].line}` : `its tags on lines ${tRanges(tRun(tags.map(t => t.line)))}`)
        : tags.map(t => t.at === t.line ? `its tag on line ${t.line}` : `its tag on line ${t.line}, about line ${t.at}`).join('; ');
  return { lines: c.lines, how };
}
// For each requirement `f` is credited with: the lines it claims, and each
// test the trace runs for what `f` implements, with how it ended (the worst
// of its executions) and how many of those lines its own per-test coverage
// reached. A test that verifies another of f's requirements is listed too
// where it was measured: whether it reaches this requirement's lines is the
// question. Joined by test name only, never inferred.
function tReqReach(idx, f, reach) {
  const groups = f.requirements.map(id => {
    const scope = tClaimed(f, id);
    const list = reach.filter(t => t.verifies.includes(id) || t.measured)
      .sort((a, b) => b.verifies.includes(id) - a.verifies.includes(id))
      .map(t => {
        const hit = t.measured ? tHitIn(idx, t.cov.run, f, id, scope.lines) : null;
        return { ...t, own: t.verifies.includes(id), reached: hit ? hit.reached : null, shared: hit ? hit.shared : new Map(), entered: hit ? hit.entered : null, total: scope.lines.length };
      });
    return { id, scope, tests: list };
  });
  return { groups };
}
const T_DOTS = ['var(--accent)', 'var(--accent-2)', 'var(--cov)', 'var(--jus)', '#f78c6c', '#89ddff'];
// A colour for each of the first few measurements bound to an execution and
// reaching the function: one per measurement, however many executions it
// is bound to.
const tDots = reach => [...new Set(reach.filter(r => r.measured && r.ranges.length).map(r => r.cov.run))].slice(0, T_DOTS.length).map((run, i) => [run, T_DOTS[i]]);

function tSourcePane(idx, f) {
  const R = idx.r;
  const evFile = S.ev && S.ev.files && S.ev.files[f.fileId];
  const pane = h('div', { class: 'pane' });
  pane.append(h('div', { class: 'tabs' },
    h('span', { class: 'tab active' }, 'Source'),
    h('span', { class: 'tab', ...activatable(() => navigate(`#/fn/${f.functionId}/flow`)), title: 'open this function\'s coverage in the function view' }, 'Coverage →'),
    h('span', { class: 'tab', ...activatable(() => navigate(`#/fn/${f.functionId}/mcdc`)), title: 'open this function\'s MC/DC in the function view' }, 'MC/DC →')));
  const { reach } = tReach(idx, f);
  const dots = tDots(reach).map(([run, colour]) => ({ run, name: run.name, ranges: reach.find(r => r.cov.run === run).ranges, colour }));
  // a dot where the test's hit is this function's; hollow, and saying so,
  // where another function it entered also holds the line (nesting.rs)
  const dot = (d, ln) => {
    const o = hitOwner(d.run.functions, f.functionId, ln);
    if (o === 'notRun') return null;
    if (Array.isArray(o)) {
      const names = o.map(g => (S.ev.functions[g] || {}).name || String(g));
      return h('span', { class: 't-rdot', style: `background:transparent;border:1px solid ${d.colour};box-sizing:border-box`, title: `${d.name} hit this line, which ${names.join(', ')} also hold${names.length === 1 ? 's' : ''} and it entered too: not told apart` });
    }
    return h('span', { class: 't-rdot', style: `background:${d.colour}`, title: `${d.name} reached this line (measured)` });
  };
  // what the trace says of each line of this file
  const credit = new Map(); // line -> 'ok' | 'bad' | 'none'
  const tags = new Map();   // line -> [{ id, ok, red, why }]
  const inFile = idx.v.functions.filter(g => g.fileId === f.fileId);
  // a function's lines are green where its code obligation is met
  for (const g of inFile) if (tCodeOutcome(idx, g) === 'satisfied') for (let ln = g.lines[0]; ln <= g.lines[1]; ln++) credit.set(ln, 'ok');
  // a tag's line: red where the tag is wrong in itself, grey where it names
  // a requirement code is not credited with, the worse of a line's tags
  const RANK = { ok: 0, none: 1, bad: 2 };
  for (const e of R.edges) {
    if (e.source.kind !== 'tag' || e.source.file !== f.file) continue;
    if (!tags.has(e.source.line)) tags.set(e.source.line, []);
    const line = tags.get(e.source.line);
    // a tag resolved to two functions (a closure and the code around it) is
    // one tag on its line, shown once
    const add = tg => { if (!line.some(x => x.id === tg.id && x.ok === tg.ok && x.why === tg.why)) line.push(tg); };
    // a verifies tag cites what a test verifies: it implements nothing, and
    // its line is not marked as code that does
    if (e.role !== 'implements') {
      // one that is wrong in itself (unresolved, ambiguous, naming nothing)
      // is red as an implements tag would be
      const bad = tNoCredit(idx, e);
      if (bad) { if (credit.get(e.source.line) !== 'bad') credit.set(e.source.line, 'bad'); add({ id: e.requirement, ok: false, red: true, why: `a verifies tag: ${bad.long}` }); }
      else add({ id: e.requirement, ok: false, red: false, why: `a verifies tag: it cites ${e.requirement} as verified here, and implements nothing` });
      continue;
    }
    const w = tNoCredit(idx, e), mark = !w ? 'ok' : w.red ? 'bad' : 'none';
    const had = credit.get(e.source.line);
    if (had == null || (mark !== 'ok' && RANK[mark] > RANK[had])) credit.set(e.source.line, mark);
    add({ id: e.requirement, ok: !w, red: !!(w && w.red), why: w ? w.long : '' });
  }
  const marks = new Set(credit.values());
  const lensId = S.traceLens && S.traceLens.fn === f.functionId ? S.traceLens.id : null;
  const lensLines = lensId ? new Set(tClaimed(f, lensId).lines) : null;
  const bar = colour => h('span', { class: 't-gbar', style: `background:${colour}` });
  pane.append(h('div', { class: 'pane-tools' },
    h('span', {}, bar('var(--t-ok)'), ' implements a requirement'), h('span', {}, bar('var(--t-gap)'), ' a tag that gives no credit'),
    marks.has('none') ? h('span', {}, bar('var(--fg-2)'), ' a tag naming a requirement code is not credited with') : null,
    lensId ? h('span', { class: 't-lenskey' }, h('span', { class: 't-lensbox' }), ` lines ${lensId} claims`) : null,
    dots.length ? h('span', {}, dots.map(d => [h('span', { class: 't-rdot', style: `background:${d.colour}` }), ` ${d.name} `]), 'reached the line (measured)') : null));
  const bodyEl = h('div', { class: 'pane-body' });
  pane.append(bodyEl);
  if (!evFile || !evFile.text) { bodyEl.append(h('div', { class: 'empty' }, 'This evidence carries no source text for this file.')); return pane; }
  // the innermost function at a line, the one open on a tie: a click opens
  // the closure inside it, never the code around the one open
  const fnAt = ln => {
    let best = null;
    for (const g of inFile) {
      if (g.lines[0] > ln || ln > g.lines[1]) continue;
      const w = g.lines[1] - g.lines[0], bw = best ? best.lines[1] - best.lines[0] : Infinity;
      if (w < bw || (w === bw && g.functionId === f.functionId)) best = g;
    }
    return best;
  };
  const text = evFile.text;
  // a long file is shown around the function, not whole
  const from = text.length > 4000 ? Math.max(1, f.lines[0] - 400) : 1;
  const to = text.length > 4000 ? Math.min(text.length, f.lines[1] + 400) : text.length;
  const t = h('table', { class: 't-src' });
  for (let ln = from; ln <= to; ln++) {
    const sel = ln >= f.lines[0] && ln <= f.lines[1];
    const owner = fnAt(ln);
    const cls = ['l', credit.get(ln) === 'ok' ? 'impl' : credit.get(ln) === 'bad' ? 'implbad' : credit.get(ln) === 'none' ? 'implnone' : '', sel ? 'sel' : '', sel && ln === f.lines[0] ? 'top' : '', sel && ln === f.lines[1] ? 'bot' : '', lensLines && lensLines.has(ln) ? 'lens' : ''].filter(Boolean).join(' ');
    const code = h('td', { class: 'code', html: highlight(text[ln - 1] || '', false) });
    for (const tg of tags.get(ln) || []) code.append(tReqChip(tg));
    t.append(h('tr', { class: cls, 'data-line': ln, title: owner && owner.functionId !== f.functionId ? `${tFnName(owner)}: click to open it` : null,
      onclick: owner && owner.functionId !== f.functionId ? () => navigate(traceHash('code', owner.functionId)) : null },
      h('td', { class: 'ln' }, ln),
      h('td', { class: 'rc' }, dots.filter(d => d.ranges.some(([a, b]) => a <= ln && ln <= b)).map(d => dot(d, ln))),
      code));
  }
  bodyEl.append(t);
  // open at the function, with its own tags above it in view
  const ownTags = [...f.edges, ...(f.ambiguous || [])].map(i => R.edges[i]).filter(e => e.source.kind === 'tag' && e.source.file === f.file).map(e => e.source.line);
  const first = Math.max(from, Math.min(f.lines[0], ...ownTags.filter(l => l < f.lines[0] && l >= f.lines[0] - 12)) - 2);
  setTimeout(() => { const r = t.querySelector && t.querySelector(`tr[data-line="${first}"]`); if (r && bodyEl.isConnected) bodyEl.scrollTop = r.offsetTop; }, 0);
  return pane;
}

function tSidePane(idx, f) {
  const R = idx.r;
  const tab = S.traceTab || 'trace';
  const finds = tFindingsOf(idx, f);
  const pane = h('div', { class: 'pane' });
  const tabEl = (k, label, n, red) => h('span', { class: 'tab' + (tab === k ? ' active' : ''), ...activatable(() => { S.traceTab = k; drawTrace(); }) }, label, n != null ? h('span', { class: 'n' + (red ? ' red' : '') }, n) : null);
  pane.append(h('div', { class: 'tabs' }, tabEl('trace', 'Trace'), tabEl('obligations', 'Obligations', f.obligations.length), tabEl('findings', 'Findings', finds.length, finds.some(x => x.severity === 'error'))));
  const bodyEl = h('div', { class: 'pane-body' });
  pane.append(bodyEl);
  if (tab === 'obligations') bodyEl.append(tObligationList(idx, f.obligations));
  else if (tab === 'findings') bodyEl.append(finds.length ? h('div', { class: 't-items t-pad' }, finds.map(x => h('div', { class: 't-it ' + (x.severity === 'error' ? 'o-gap' : 'o-nc') },
    h('b', {}, `${x.severity} ${x.code}`), x.file ? ` (${x.file}${x.line ? ':' + x.line : ''})` : '', `: ${x.message}`))) : h('div', { class: 'empty' }, 'No finding is about this function, its requirements, or their cases and procedures.'));
  else bodyEl.append(tTracePanel(idx, f));
  return pane;
}

// The findings about this function: on its lines or its tags, or about a
// requirement it is credited with, or a case or procedure of one.
function tFindingsOf(idx, f) {
  const R = idx.r;
  const ids = new Set(f.requirements);
  for (const id of f.requirements) {
    const row = idx.row.has(id) ? idx.v.rows[idx.row.get(id)] : null;
    if (row) { row.cases.forEach(i => ids.add(R.records[i].id)); row.procedures.forEach(i => ids.add(R.records[i].id)); }
  }
  const tagLines = new Set([...f.edges, ...(f.ambiguous || [])].map(i => R.edges[i]).filter(e => e.source.kind === 'tag' && e.source.file === f.file).map(e => e.source.line));
  return (R.findings || []).filter(x => (x.id && ids.has(x.id)) || (x.file && x.file === f.file && x.line != null && ((x.line >= f.lines[0] && x.line <= f.lines[1]) || tagLines.has(x.line))));
}

// Obligations as a list: item, obligation, outcome, and why.
function tObligationList(idx, ois) {
  const R = idx.r;
  const sorted = [...ois].sort((a, b) => T_RANK[R.obligations[b].outcome] - T_RANK[R.obligations[a].outcome] || a - b);
  return h('table', { class: 'tbl t-obl' },
    h('thead', {}, h('tr', {}, ['Item', 'Obligation', 'Outcome', 'Why'].map(x => h('th', {}, x)))),
    h('tbody', {}, sorted.map(i => { const o = R.obligations[i]; return h('tr', {},
      h('td', { class: 'mono' }, o.item), h('td', { class: 'mono' }, o.obligation),
      h('td', {}, h('span', { class: 't-out ' + T_CLS[o.outcome] }, T_WORD[o.outcome]), o.fails ? h('div', { class: 't-fails' }, 'fails the check') : null),
      h('td', {}, o.reason, o.setting && o.setting !== 'required' ? h('span', { class: 'muted' }, ` (${o.setting} under ${R.settings.profile})`) : null)); })));
}

// A record in the chain: its ID, status, own outcome and statement.
function tNode(idx, id, extra, invalid) {
  const R = idx.r;
  const i = idx.rec.get(id);
  const rec = i == null ? null : R.records[i];
  const go = idx.row.has(id) ? () => navigate(traceHash('req', id)) : null;
  // named as a parent and not one that counts: never its own colour, which
  // would read as an established link
  if (invalid) return h('div', { class: 't-node o-none' },
    h('span', { class: 't-id' + (go ? ' go' : ''), ...(go ? activatable(go) : {}) }, id),
    rec ? h('span', { class: 't-st' + (rec.class !== 'active' ? ' ' + rec.class : '') }, tStatus(rec)) : h('span', { class: 't-st' }, 'no record'),
    h('span', { class: 't-meta' }, h('span', { class: 't-out o-na' }, 'no credit')),
    h('span', { class: 't-ntxt' }, `Named as a parent, which it is not: ${invalid}.`));
  const own = idx.byItem.get(id) || [];
  const s = tSummary(tCounts(idx, own));
  // the node takes the colour of its own worst obligation; one with none
  // (not in force, or no record) is dashed, never green
  const cls = own.length ? tClsOf(tWorst(idx, own)) : rec ? 'o-na' : 'o-none';
  return h('div', { class: `t-node ${cls}` + (rec && rec.class !== 'active' ? ' dim' : '') },
    h('span', { class: 't-id' + (go ? ' go' : ''), ...(go ? activatable(go) : {}), title: go ? 'open it in the requirements view' : null }, id),
    rec ? h('span', { class: 't-st' + (rec.class !== 'active' ? ' ' + rec.class : '') }, tStatus(rec)) : h('span', { class: 't-st' }, 'no record'),
    rec && rec.derived ? h('span', { class: 't-st' }, 'derived') : null,
    h('span', { class: 't-meta' }, own.length ? h('span', { class: 't-out ' + s.cls, title: tWhy(idx, own) }, (s.cls === 'o-ok' ? '✓ ' : s.cls === 'o-gap' ? '✗ ' : '') + s.text) : null),
    rec && rec.text ? h('span', { class: 't-ntxt' }, rec.text) : null,
    extra || null);
}
function tCounts(idx, ois) { const c = { satisfied: 0, declared: 0, gap: 0, notChecked: 0, notApplicable: 0 }; for (const i of ois) c[idx.r.obligations[i].outcome]++; return c; }
const tLink = (verb, more) => h('div', { class: 't-link' }, h('span', { class: 't-stem' }), '↑ ', h('b', {}, verb), more ? [' ', more] : null);

// How a function is linked to a requirement, in words: the tags and claims
// that make the link.
function tHow(idx, f, id) {
  const R = idx.r;
  const parts = [];
  for (const i of f.edges) {
    const e = R.edges[i];
    if (e.role !== 'implements' || e.requirement !== id || e.no_credit) continue;
    if (e.source.kind === 'tag') parts.push(`the tag on line ${e.source.line}`);
    else if (e.source.kind === 'yaml') parts.push(`${id}'s traceability.code (${e.source.file}:${e.source.line})`);
    else parts.push(`${e.source.kind} ${e.source.file || ''}`.trim());
  }
  return parts.length ? [...new Set(parts)].join(', and ') : null;
}

function tTracePanel(idx, f) {
  const R = idx.r;
  const out = h('div', { class: 't-tp' });
  // ---- implementation: up to the system level ----
  const own = f.obligation == null ? null : R.obligations[f.obligation];
  const fnNode = h('div', { class: 't-node fn' },
    h('span', { class: 't-id' }, tFnName(f)), h('span', { class: 't-st' }, 'function'),
    h('span', { class: 't-meta' }, own ? h('span', { class: 't-out ' + T_CLS[own.outcome], title: own.reason },
      own.outcome === 'satisfied' ? '✓ implements a requirement' : own.outcome === 'gap' ? (tNamesOne(idx, f) ? '✗ implements no low-level requirement' : '✗ implements no requirement') : T_WORD[own.outcome]) : null),
    h('span', { class: 't-ntxt' }, `${f.file || '?'}:${f.lines[0]}–${f.lines[1]}, in this build's evidence` + (own && own.outcome !== 'satisfied' ? ` · ${own.reason}` : '')));
  const chain = h('div', { class: 't-chain' }, fnNode);
  // up the levels as a tree: each requirement's parents under it, through
  // the links the view checked, so a parent stays with its own parents; one
  // that does not count is shown, gives no credit, and is not climbed
  const LIMIT = 60;
  let drawn = 0, cut = 0;
  const lvl = (depth, ...kids) => h('div', { class: 't-lvl', 'data-depth': String(depth), style: `margin-left:${depth * 14}px` }, ...kids);
  const climb = (id, depth, path) => {
    const row = idx.row.has(id) ? idx.v.rows[idx.row.get(id)] : null;
    const i = idx.rec.get(id);
    const rec = i == null ? null : R.records[i];
    if (rec && rec.derived) chain.append(lvl(depth, tLink('derived', rec.rationale ? `: ${rec.rationale}` : ': no parent, and no reason given for it (TR-I-05)')));
    for (const u of row ? row.up : []) {
      if (drawn >= LIMIT) { cut++; continue; }
      drawn++;
      const why = tParentWhy(idx, rec, u);
      if (why) { chain.append(lvl(depth + 1, tLink('names as its parent', `${u.id}, which gives no credit: ${why}`), tNode(idx, u.id, null, why))); continue; }
      if (path.includes(u.id)) { chain.append(lvl(depth + 1, tLink('decomposes', `${u.id} again: a cycle (TR-L-03)`))); continue; }
      chain.append(lvl(depth + 1, tLink('decomposes'), tNode(idx, u.id)));
      climb(u.id, depth + 1, [...path, u.id]);
    }
  };
  for (const id of f.requirements) {
    chain.append(lvl(0, tLink('implements', tHow(idx, f, id)), tNode(idx, id)));
    climb(id, 0, [id]);
  }
  if (cut) chain.append(h('div', { class: 't-small' }, `${cut} more parent link${cut === 1 ? '' : 's'} not drawn here; the requirements view gives each row's parents.`));
  // a link that gives no credit: red where the link is wrong in itself,
  // neutral where it names a requirement code is not credited with
  for (const l of tFnLinks(idx, f).filter(l => !l.ok)) {
    const go = idx.row.has(l.id) ? () => navigate(traceHash('req', l.id)) : null;
    chain.append(h('div', { class: 't-node ' + (l.red ? 'o-gap' : 'o-none') },
      h('span', { class: 't-id' + (go ? ' go' : ''), ...(go ? activatable(go) : {}) }, l.id),
      h('span', { class: 't-meta' }, h('span', { class: 't-out ' + (l.red ? 'o-gap' : 'o-na') }, 'no credit')), h('span', { class: 't-ntxt' }, l.why)));
  }
  out.append(h('section', {}, h('h3', {}, 'Implementation ', h('span', { class: 'muted' }, 'this function, up to the system level')), chain));
  // ---- verification: case → procedure → execution → result ----
  for (const id of f.requirements) {
    const row = idx.row.has(id) ? idx.v.rows[idx.row.get(id)] : null;
    if (!row) continue;
    out.append(h('section', {}, h('h3', {}, 'Verification ', h('span', { class: 'muted' }, `${id} → test case → procedure → execution → result`)), tFlow(idx, row)));
  }
  // ---- reach: measured, never inferred ----
  // the question a reviewer asks of a test: did it reach the lines this
  // requirement claims, not merely the function
  const { reach, others, perTest, unlinked } = tReach(idx, f);
  const { groups } = tReqReach(idx, f, reach);
  // the source draws the first few measurements' dots, each its colour
  const colourOf = new Map(tDots(reach));
  const lens = S.traceLens && S.traceLens.fn === f.functionId ? S.traceLens.id : null;
  const rs = h('div', { class: 't-reach' });
  if (!perTest) rs.append(h('div', { class: 't-small' }, 'This evidence has no per-test coverage linked to an execution, so no test\'s reach can be shown. Collect the tests with butterfly collect and ingest with --run to measure it.'));
  if (unlinked) rs.append(h('div', { class: 't-small' }, `${unlinked} coverage export${unlinked === 1 ? ' carries' : 's carry'} a test's name but no link to the execution measured, so what ${unlinked === 1 ? 'it' : 'they'} reached is not shown.`));
  if (!groups.length) rs.append(h('div', { class: 't-small' }, 'This function is credited with no requirement, so no requirement\'s lines can be reached.'));
  for (const g of groups) {
    const on = lens === g.id;
    rs.append(h('div', { class: 't-rhead' },
      h('button', { class: 'ghost t-lens' + (on ? ' on' : ''), 'aria-pressed': String(on), title: on ? 'stop marking its lines in the source' : 'mark its lines in the source',
        onclick: () => { S.traceLens = on ? null : { fn: f.functionId, id: g.id }; drawTrace(); } }, g.id),
      g.scope.lines.length ? ` claims ${tLines(g.scope.lines)} here: ${g.scope.how}` : ` claims no instrumented line here: ${g.scope.how}`));
    if (!g.tests.length) rs.append(h('div', { class: 't-r t-in' }, h('span', { class: 't-small' }, 'No test the trace runs verifies it.')));
    for (const t of g.tests) {
      const colour = t.measured ? colourOf.get(t.cov.run) : null;
      // green where a test that verifies it reached every line it claims, red
      // where it reached none of them; partial reach is no fault in itself
      const mark = !t.measured || !t.own || !t.total ? '' : t.reached.length === t.total ? 'ok' : !t.reached.length && !t.shared.size ? 'unc' : '';
      const sharedText = [...t.shared].map(([ln, gs]) => `line ${ln} is also ${gs.join(', ')}'s, which it entered too`).join('; ');
      const reachText = !t.measured ? 'reach not measured'
        : !t.total ? 'no line of it here to reach'
          : `${t.reached.length}/${t.total} requirement line${t.total === 1 ? '' : 's'} reached` + (t.reached.length ? ` (${tLines(t.reached)})` : '')
            + (!t.entered ? `; it never entered ${tFnName(f)}` : '') + (t.shared.size ? `; not told apart: ${sharedText}` : '');
      rs.append(h('div', { class: 't-r t-in', title: t.measured ? `measured by ${t.cov.how}` : t.cov.why }, colour ? h('span', { class: 't-rdot', style: `background:${colour}` }) : h('span', { class: 't-rdot none' }), h('code', {}, t.name),
        h('span', { class: 't-ad' }, `${t.adapter}${t.run ? ` · run ${String(t.run).slice(0, 12)}` : ''}`),
        h('span', {}, `${T_ENDED_TEST[t.ended] || t.ended} · `, h('span', { class: mark }, reachText),
          !t.measured && !t.cov.plain ? `: ${t.cov.why}` : '',
          !t.own ? ` · verifies ${t.verifies.join(', ')}` : '',
          t.measured && !colour && t.reached.length ? `; not drawn in the source, which draws the first ${T_DOTS.length}` : '')));
    }
  }
  if (others.length) rs.append(h('div', { class: 't-rhead' }, 'Other measured tests that reached this function'));
  for (const r of others) rs.append(h('div', { class: 't-r t-in' }, h('span', { class: 't-rdot none' }), h('code', {}, r.name), (r.ranges.length ? ` reached lines ${tRanges(r.ranges)}; ` : ' ')
    + (r.shared.size ? `hit ${r.shared.size === 1 ? 'line' : 'lines'} ${tRanges(tRangesOf([...r.shared.keys()]))}, which ${[...new Set([...r.shared.values()].flat())].join(', ')} also hold${new Set([...r.shared.values()].flat()).size === 1 ? 's' : ''} and it entered too: not told apart; ` : '')
    + (r.namesake ? `the ${r.namesake.adapter} execution of that name is not bound to it: ${r.namesake.cov.why}` : 'it verifies nothing this function is credited with')));
  rs.append(h('div', { class: 't-small' }, 'Drawn only where a per-test measurement is bound to the execution: a Monarch run\'s own profile, or a collected run\'s export the engine verified as that execution\'s. Never inferred from the links above, nor from a test\'s name.'));
  const measured = groups.some(g => g.tests.some(t => t.measured)) || others.length > 0;
  out.append(h('section', {}, h('h3', {}, 'Reach ', h('span', { class: measured ? 'badge blue' : 'badge' }, measured ? 'measured' : 'not measured'), ' ',
    h('span', { class: 'muted' }, measured ? 'per test, on the lines each requirement claims' : perTest ? 'no test listed here has per-test coverage in this evidence' : 'this evidence has no per-test coverage')), rs));
  return out;
}

// The obligations of verification: a requirement's cases, theirs, their procedures'.
const T_VERIFY = new Set(['O-REQ-NORMAL', 'O-REQ-ROB', 'O-REQ-OTHER', 'O-TC-TP', 'O-TC-RUN', 'O-TP-CASES', 'O-TP-RUN']);
// A requirement's verification as rows of case → procedure → execution →
// result, a procedure spanning the rows of its cases; then why anything in
// it is not satisfied.
function tFlow(idx, row) {
  const R = idx.r;
  const lines = [];
  for (const ci of row.cases) {
    const c = R.records[ci];
    const procs = row.procedures.map(pi => R.records[pi]).filter(p => (p.implements || []).some(x => x.id === c.id));
    if (!procs.length) { lines.push([c, null, null]); continue; }
    for (const p of procs) {
      const ex = row.executions.map(i => R.executions[i]).filter(e => e.procedure === p.id && e.cases.includes(c.id));
      if (!ex.length) lines.push([c, p, null]);
      else ex.forEach(e => lines.push([c, p, e]));
    }
  }
  // what of its verification is unmet or only declared, with why: shown
  // with its cases, or without any
  const unmet = row.obligations.map(i => R.obligations[i]).filter(o => T_VERIFY.has(o.obligation) && o.outcome !== 'satisfied' && o.outcome !== 'notApplicable');
  const why = unmet.length ? h('div', { class: 't-why' }, unmet.map(o => h('div', {}, h('b', {}, `${T_WORD[o.outcome][0].toUpperCase() + T_WORD[o.outcome].slice(1)} · ${o.obligation}`), ` · ${o.item}: ${o.reason}`))) : null;
  if (!lines.length) {
    const rec = R.records[row.record], methods = (rec.verificationMethod || []).filter(m => m !== 'test');
    const none = methods.length && !(rec.verificationMethod || []).includes('test') ? `${row.id} is verified by ${methods.join(', ')}, not by test cases.` : `${row.id} has no test case.`;
    return [h('div', { class: 't-small' }, none), why];
  }
  const cell = (id, ois, ...meta) => { const w = tWorst(idx, ois); return h('div', { class: 't-vcell ' + tClsOf(w), title: tWhy(idx, ois) }, h('span', { class: 't-id' }, id), meta.filter(Boolean).map(m => h('span', { class: 't-m' }, m))); };
  // a case or a procedure that is not in force carries no obligation: it
  // says what it is, and is drawn as not applicable
  const status = x => x.class !== 'active' ? `${tStatus(x)}: not in force` : null;
  // what the report asks of it: nothing of a draft or retired one, and of a
  // planned one what its profile asks (a gap under release)
  const own = x => idx.byItem.get(x.id) || [];
  // where a step is missing, the colour of the obligation it leaves unmet
  const missing = (text, ois) => h('div', { class: 't-vcell ' + (ois.length ? tClsOf(tWorst(idx, ois)) : 'o-na'), title: ois.length ? tWhy(idx, ois) : 'not in force: no obligation asks for it' }, h('span', { class: 't-m' }, text));
  const tb = h('tbody', {});
  lines.forEach(([c, p, e], i) => {
    const tr = h('tr', {});
    if (i === 0 || lines[i - 1][0] !== c) tr.append(h('td', { rowspan: String(lines.filter(x => x[0] === c).length) }, cell(c.id, own(c), c.category === 'robustness' ? 'robustness' : c.category === 'normal' ? 'normal range' : tCat(c), status(c))), h('td', { class: 't-arw', rowspan: String(lines.filter(x => x[0] === c).length) }, '→'));
    if (!p) tr.append(h('td', { colspan: '5' }, missing('no procedure implements it', tOf(idx, c.id, 'O-TC-TP'))));
    else {
      // a procedure spans its consecutive rows
      const firstOfP = i === 0 || lines[i - 1][1] !== p;
      if (firstOfP) {
        let n = 0; for (let j = i; j < lines.length && lines[j][1] === p; j++) n++;
        const pex = row.executions.map(k => R.executions[k]).filter(x => x.procedure === p.id);
        // how the executions ended, worst first, apart from the credit they
        // give: a test that did not run did not fail
        const ended = T_ENDED.map(k => [k, pex.filter(x => x.ended === k).length]).filter(([, m]) => m);
        const allPassed = ended.length === 1 && ended[0][0] === 'pass';
        const endedText = !pex.length || allPassed ? null : ended.map(([k, m]) => `${m} ${T_ENDED_PAST[k]}`).join(', ');
        tr.append(h('td', { rowspan: String(n) }, cell(p.id, own(p), `${pex.length} execution${pex.length === 1 ? '' : 's'}`, endedText, status(p))), h('td', { class: 't-arw', rowspan: String(n) }, '→'));
      }
      // the case's run obligation; beside a procedure not in force, only
      // where it is unmet (another procedure may meet it)
      const run = tOf(idx, c.id, 'O-TC-RUN');
      if (!e) tr.append(h('td', { colspan: '3' }, missing('no execution covers this case', p.class === 'active' ? run : run.filter(k => R.obligations[k].outcome !== 'satisfied'))));
      else {
        const cls = { credited: 'o-ok', waived: 'o-decl', notChecked: 'o-nc', gap: 'o-gap' }[e.credit] || 'o-nc';
        tr.append(h('td', {}, h('div', { class: 't-vcell ' + cls }, h('span', { class: 't-id' }, e.test), h('span', { class: 't-m' }, `${e.adapter}${e.run ? ` · run ${e.run}` : ''}`))),
          h('td', { class: 't-arw' }, '→'),
          h('td', {}, h('div', { class: 't-vcell res ' + cls, title: e.noCredit || e.reason },
            h('span', { class: 't-verdict' }, T_ENDED_WORD[e.ended].toUpperCase()),
            h('span', { class: 't-out ' + cls }, { credited: '✓ credited', waived: 'waived', notChecked: 'not checked', gap: '✗ gap' }[e.credit] || e.credit))));
      }
    }
    tb.append(tr);
  });
  const disp = row.executions.map(i => R.executions[i]).filter(e => e.disposition);
  return [h('table', { class: 't-flow' }, tb), why,
    disp.length ? h('div', { class: 't-why decl' }, disp.map(e => h('div', {}, h('b', {}, 'Disposition'), ` · ${e.test}: ${e.disposition.explanation} (${e.disposition.reviewer}, ${e.disposition.date}${e.disposition.problemReport ? `, ${e.disposition.problemReport}` : ''}). The execution stays ${T_ENDED_WORD[e.ended]}.`))) : null];
}

init().catch(e => {
  // a missing token is an ordinary situation, not a crash: ask for it
  if (e.needsToken) tokenPage(document.body);
  // a 401 inside loadVariant already put the token page up; keep it
  else if (!tokenPageShown) document.body.innerHTML = `<pre style="padding:20px;white-space:pre-wrap;color:#f85149">${esc(e.stack || e)}</pre>`;
});
