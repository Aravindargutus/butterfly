// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj
//
// Run with: node --test ui/object_mcdc.test.cjs
//
// Object-code MC/DC in the viewer (docs/design/object-mcdc-cli-and-viewer.md
// §5, §9; review checklist B1-B3). The evidence is the report's own fixtures,
// crates/view/tests/fixtures/object-mcdc-*.json, and object-mcdc-expected.json
// is what the report says about each: the deciding line and the categories.
// The viewer is held to the same words, so a discrepancy is in the display,
// not the data.
const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');

const FIX = `${__dirname}/../crates/view/tests/fixtures`;
const load = name => fs.readFileSync(`${FIX}/object-mcdc-${name}.json`, 'utf8');
const EXPECT = JSON.parse(fs.readFileSync(`${FIX}/object-mcdc-expected.json`, 'utf8'));

function element(tag) {
  const el = {
    tag, nodeType: 1, children: [], attrs: {}, dataset: {}, listeners: {},
    classList: { toggle() {}, add() {}, remove() {}, contains: () => false },
    // As a browser does: append() writes a null or undefined as text. Only
    // h() drops them, so a bare append of one is a visible bug.
    append(...c) { this.children.push(...c.map(x => (x != null && x.nodeType ? x : { nodeType: 3, children: [], textContent: String(x) }))); },
    replaceChildren(...c) { this.children = c; this._t = ''; },
    setAttribute(k, v) { this.attrs[k] = v; if (k.startsWith('data-')) this.dataset[k.slice(5)] = String(v); },
    getAttribute(k) { return this.attrs[k]; },
    addEventListener(k, f) { this.listeners[k] = f; },
    querySelectorAll() { return []; },
    querySelector() { return null; },
    set innerHTML(t) { this._t = String(t); this.children = []; },
    set textContent(t) { this._t = String(t); this.children = []; },
    get textContent() { return (this._t || '') + this.children.map(c => c.textContent || '').join(''); },
  };
  return el;
}

function setup(evidence, { minMcdc = null } = {}) {
  const ids = {};
  const navigated = [];
  const context = vm.createContext({
    console: { error() {} }, URL, setTimeout() {}, clearTimeout() {},
    localStorage: { getItem: () => null, setItem() {} },
    location: { hash: '' },
    document: {
      addEventListener() {}, getElementById: () => null,
      querySelector: sel => (ids[sel] = ids[sel] || element('div')),
      createElement: element,
      createTextNode: text => ({ nodeType: 3, children: [], textContent: String(text) }),
    },
  });
  const source = fs.readFileSync(`${__dirname}/app.js`, 'utf8');
  vm.runInContext(source.slice(0, source.lastIndexOf('\ninit().catch')), context);
  context.EV = JSON.parse(evidence);
  vm.runInContext(`S.res = new Map(); S.ev = EV; S.variants = []; S.minMcdc = ${minMcdc == null ? 'null' : minMcdc};`, context);
  context.navigate = h => navigated.push(h);
  const run = code => vm.runInContext(code, context);
  run.ids = ids;
  run.navigated = navigated;
  return run;
}

// Every text node under `n`, and every element matching `pred`.
function find(n, pred, out = []) {
  if (!n || !n.children) return out;
  if (pred(n)) out.push(n);
  n.children.forEach(c => find(c, pred, out));
  return out;
}
const cls = c => n => n.attrs && (n.attrs.class || '').split(' ').includes(c);

test('B1: the deciding line is the report\'s, word for word, for every fixture', () => {
  for (const name of ['mixed', 'image-g', 'states', 'same-symbol']) {
    const run = setup(load(name));
    assert.equal(run('omText(omDeciding(S.ev, null))'), EXPECT[name].deciding, name);
    assert.equal(run('omText(omDeciding(S.ev, 50))'), EXPECT[name].decidingAt50, `${name} with serve --min-mcdc 50`);
  }
  assert.match(EXPECT.mixed.deciding, /^1\/2 \(50%\), failed against 90% \(butterfly\.toml\)/);
  assert.match(EXPECT.mixed.decidingAt50, /^1\/2 \(50%\), passed against 50% \(--min-mcdc\)/);
  assert.match(EXPECT['image-g'].deciding, /^0\/2 \(0%\) · .*; 2 more conditionally witnessed, resting on an exclusion, not counted$/);
});

test('B3: the summary categories are the report\'s, per form', () => {
  for (const name of ['mixed', 'image-g', 'states']) {
    const run = setup(load(name));
    for (const form of ['unique-cause', 'masking']) {
      assert.deepEqual(JSON.parse(run(`JSON.stringify(omCategories(S.ev.objectMcdc, '${form}'))`)), EXPECT[name].categories[form], `${name} ${form}`);
    }
  }
});

test('B1: the chip, tile and badge show the stored fraction with the threshold it was judged against', () => {
  const run = setup(load('mixed'));
  run('renderTop()');
  const chips = run.ids['#chips'];
  const deciding = find(chips, cls('om-chip'))[0];
  assert.ok(deciding, 'a deciding chip');
  assert.match(deciding.textContent, /MC\/DC deciding1\/2 \(50%\), failed against 90% \(butterfly\.toml\)/);
  assert.ok(chips.textContent.includes('MC/DC (LLVM, informational)1/1'), chips.textContent);
  // The overview tile says the same.
  run('S.fresh = null; renderOverview()');
  const tile = find(run.ids['#content'], cls('om-tile'))[0];
  assert.match(tile.textContent, /^1\/2 \(50%\), failed against 90% \(butterfly\.toml\)MC\/DC, deciding · object-trace MC\/DC \(masking\): conditions of 1 declared decision/);
  assert.ok(tile.attrs.class.includes('unc'), 'drawn failed');
  // serve --min-mcdc 50: passes, and says it was the option.
  const at50 = setup(load('mixed'), { minMcdc: 50 });
  at50('renderTop()');
  assert.match(find(at50.ids['#chips'], cls('om-chip'))[0].textContent, /passed against 50% \(--min-mcdc\)/);
  // The sidebar badge: guard's share, under the policy form.
  assert.equal(run('(function(){ var c = omCounts(omDecisionsOf(S.ev.functions[0])); return c.p + "/" + c.n + " " + c.cw; })()'), '1/2 0');
});

test('B1: image G is 0/2 with its two conditionally witnessed conditions beside it, never in it', () => {
  const run = setup(load('image-g'));
  run('renderTop()');
  const chip = find(run.ids['#chips'], cls('om-chip'))[0];
  assert.match(chip.textContent, /0\/2 \(0%\)/);
  assert.doesNotMatch(chip.textContent, /against/, 'no threshold saved or given: no verdict');
  assert.equal(find(chip, cls('cw-beside'))[0].textContent, ' +2 conditionally witnessed');
  // Its decision is in two functions' code, so it is listed in the
  // campaign panel and drawn there, never in a proven colour.
  run('S.fresh = null; renderOverview()');
  const content = run.ids['#content'];
  const list = find(content, cls('om-list'))[0];
  assert.match(list.textContent, /not anchored: its copies are in 2 functions/);
  const res = find(content, cls('om-res'));
  assert.equal(res.length, 4, 'two conditions, two forms');
  for (const r of res) {
    assert.ok(r.attrs.class.includes('cw') && !r.attrs.class.includes('ok'), r.attrs.class);
    assert.match(r.textContent, /conditionally witnessed — not counted/);
  }
  assert.match(find(content, cls('om-excl'))[0].textContent, /REVIEW-0042 · author an author · reviewer a reviewer/);
});

test('B2: a refusal, a copy that never ran, a contradicted copy and an incomplete evaluation are told apart', () => {
  const run = setup(load('states'));
  run('BODY = h("div", {}); renderMcdc(BODY, S.ev.functions[0])');
  const body = run('BODY');
  const rows = find(body, n => n.tag === 'tr' && n.attrs['data-state']);
  const by = s => rows.filter(r => r.attrs['data-state'] === s).map(r => r.textContent);
  assert.equal(by('never-ran').length, 1);
  assert.match(by('never-ran')[0], /never executed in this start/);
  assert.doesNotMatch(by('never-ran')[0], /passed|failed/, 'a check that did not run never reads passed');
  assert.match(by('contradicted')[0], /contradicted: the entry check failed/);
  assert.match(by('ran')[0], /1 incomplete/);
  // The refused decision is unanchored: the campaign panel shows it.
  run('S.fresh = null; renderOverview()');
  const refused = find(run.ids['#content'], n => n.attrs && n.attrs['data-state'] === 'refused');
  assert.equal(refused.length, 1);
  assert.match(refused[0].textContent, /refused at mapping \(shape-differs\)/);
});

test('B2: the five checks are shown as stored, and none that did not run reads passed', () => {
  const run = setup(load('states'));
  run('BODY = h("div", {}); renderMcdc(BODY, S.ev.functions[0])');
  const rows = find(run('BODY'), n => n.tag === 'tr' && n.attrs['data-state']);
  const cells = r => r.children.slice(4).map(c => c.textContent.split(':')[0]);
  const at = s => cells(rows.find(r => r.attrs['data-state'] === s));
  assert.deepEqual(at('ran').map(t => t.replace(/ ×\d+$/, '')), ['passed', 'passed', 'passed', 'inapplicable', 'passed']);
  assert.deepEqual(at('never-ran'), ['unavailable', 'unavailable', 'unavailable', 'inapplicable', 'unavailable']);
  assert.deepEqual(at('contradicted'), ['unavailable', 'unavailable', 'unavailable', 'inapplicable', 'failed']);
});

test('B2: an Object-tab point opens its decision and copy in the MC/DC tab', () => {
  const run = setup(load('image-g'));
  run('BODY = h("div", {}); renderObject(BODY, S.ev.functions[0])');
  const marks = find(run('BODY'), cls('om-mark'));
  // guard's copy: its two condition points and its outcome point; the
  // other copy (guard_cold) is not this function's code.
  assert.deepEqual(marks.map(m => m.textContent), ['◆ guard#if C1', '◆ guard#if C2', '◆ guard#if outcome']);
  marks[1].listeners.click({ stopPropagation() {} });
  assert.deepEqual(JSON.parse(run('JSON.stringify(S.omFocus)')), { decision: 'guard#if', copy: 'guard#if@guard' });
  // Not anchored: it opens in the campaign panel, with that copy selected.
  assert.deepEqual(run.navigated, ['#/overview']);
  const mixed = setup(load('mixed'));
  mixed('BODY = h("div", {}); renderObject(BODY, S.ev.functions[0])');
  find(mixed('BODY'), cls('om-mark'))[0].listeners.click({ stopPropagation() {} });
  assert.deepEqual(mixed.navigated, ['#/fn/0/mcdc']);
});

test('a functionId the evidence does not hold is no anchor, and the overview still renders', () => {
  const ev = JSON.parse(load('mixed'));
  ev.objectMcdc.decisions[0].functionId = 999;
  const run = setup(JSON.stringify(ev));
  run('OV = h("div", {}); renderObjectMcdcOverview(OV)');
  assert.match(run('OV').textContent, /Not anchored to a function/);
  assert.equal(run('omDecisionsOf(S.ev.functions[0]).length'), 0);
  run('omOpen(S.ev.objectMcdc.decisions[0], null)');
  assert.deepEqual(run.navigated, ['#/overview']);
});

test('the decision the Object tab opened is focused once, not on every later render', () => {
  const run = setup(load('image-g'));
  run(`S.omFocus = { decision: 'guard#if', copy: 'guard#if@guard_cold' }`);
  run('A = h("div", {}); renderObjectMcdcOverview(A)');
  assert.match(run('A').textContent, /Copy guard#if@guard_cold \(symbol/);
  assert.equal(run('S.omFocus'), null, 'the render that showed it spent the focus');
  // A later re-render (a threshold change, say) neither re-selects that
  // copy nor scrolls back to it.
  run('B = h("div", {}); renderObjectMcdcOverview(B)');
  assert.match(run('B').textContent, /Copy guard#if@guard \(symbol/);
});

test('B2: the flight label only for a verified campaign, and QEMU always named', () => {
  const run = setup(load('mixed'));
  run('BODY = h("div", {}); renderMcdc(BODY, S.ev.functions[0])');
  assert.match(find(run('BODY'), cls('om-label'))[0].textContent, /^Source-level MC\/DC measured on flight object code \(emulator\)\. Executed under QEMU/);
  run('renderCaveat()');
  assert.match(run.ids['#caveat']._t, /Object-code MC\/DC.*traced under QEMU, an emulator, not the target computer/);
  const refused = JSON.parse(load('mixed'));
  refused.objectMcdc.refusedInput = 'no object of this ingest is the campaign\'s flight ELF';
  for (const r of refused.objectMcdc.decisions[0].results) r.result = 'unproven';
  refused.objectMcdc.deciding = { numerator: 0, denominator: 2, conditionallyWitnessed: 0, unknown: 'the object-trace input was refused: x' };
  const r2 = setup(JSON.stringify(refused));
  r2('BODY = h("div", {}); renderMcdc(BODY, S.ev.functions[0])');
  const text = r2('BODY').textContent;
  assert.doesNotMatch(text, /flight object code/);
  assert.match(text, /Not a flight-object result: the object-trace input was refused/);
});

test('§5: a stored fraction that does not re-derive is an error, never a number', () => {
  for (const [why, tamper] of [
    ['a raised numerator', o => { o.deciding.numerator = 2; }],
    ['a result changed alone', o => { o.decisions[0].results.forEach(r => { r.result = 'proven'; }); }],
    ['an exclusion dropped from a decision', o => { o.decisions[0].reliedOn = []; }],
  ]) {
    const ev = JSON.parse(load('image-g'));
    tamper(ev.objectMcdc);
    const run = setup(JSON.stringify(ev));
    assert.ok(run('omView().error'), why);
    run('renderTop()');
    const chip = find(run.ids['#chips'], cls('om-chip'))[0];
    assert.match(chip.textContent, /MC\/DC decidingerror/, why);
    assert.doesNotMatch(chip.textContent, /\d\/\d/, `${why}: no number`);
  }
  assert.equal(setup(load('image-g'))('omView().error'), undefined, 'untampered evidence re-derives');
});

test('B3: evidence with no saved policy shows no deciding display', () => {
  const ev = JSON.parse(load('mixed'));
  ev.schema = 'butterfly-evidence/1';
  delete ev.objectMcdc;
  delete ev.mcdcPolicy;
  const run = setup(JSON.stringify(ev));
  assert.equal(run('omView()'), null);
  run('renderTop()');
  assert.equal(find(run.ids['#chips'], cls('om-chip')).length, 0);
  assert.ok(run.ids['#chips'].textContent.includes('MC/DC1/1'), 'the LLVM chip under its own name');
  run('BODY = h("div", {}); renderMcdc(BODY, S.ev.functions[0])');
  assert.equal(find(run('BODY'), cls('om-dec')).length, 0);
});

test('nothing the object-code displays draw prints a stray null or undefined', () => {
  for (const name of ['mixed', 'image-g', 'states']) {
    const run = setup(load(name));
    run('S.fresh = null; BODY = h("div", {}); renderMcdc(BODY, S.ev.functions[0]); OBJ = h("div", {}); renderObject(OBJ, S.ev.functions[0]); renderTop(); renderOverview()');
    for (const t of [run('BODY').textContent, run('OBJ').textContent, run.ids['#chips'].textContent, run.ids['#content'].textContent]) {
      assert.doesNotMatch(t, /null|undefined/, name);
    }
  }
});

test('under an LLVM policy, a review saved in the viewer moves the deciding fraction at once', () => {
  const ev = JSON.parse(load('mixed'));
  ev.mcdcPolicy.source = 'llvm';
  ev.objectMcdc.policy.source = 'llvm';
  ev.functions[0].decisions[0].conditions[1].independenceCovered = false;
  const run = setup(JSON.stringify(ev));
  assert.match(run('omText(omView())'), /^1\/2 \(50%\), failed against 90% \(butterfly\.toml\) · LLVM MC\/DC/);
  run('S.res.set(condKey(0, S.ev.functions[0].decisions[0], 1), { category: "infeasible", justification: "x" })');
  assert.match(run('omText(omView())'), /^2\/2 \(100%\), passed against 90%/);
});

// ---- review of d437262 ------------------------------------------------------

const badges = run => { run('S.sort = "file"; S.filter = ""; renderSidebar()'); return find(run.ids['#fnlist'], cls('badge')); };

test('one rounding rule: the viewer writes every percentage as the report does', () => {
  const run = setup(load('mixed'));
  for (const [n, d, want] of EXPECT.percent) assert.equal(run(`omPct(${n}, ${d})`), want, `${n}/${d}`);
  assert.equal(run('omPct(1, 16)'), '6.3%');
  assert.equal(run('omPct(1, 2001)'), '0%');
  assert.equal(run('omPct(1, 2000)'), '0.1%');
  assert.equal(run('omPct(1, 1999)'), '0.1%');
  // and the gate judges the exact ratio: 1/16 fails a 6.3% floor
  assert.equal(run('omMeets(1, 16, 6.3)'), false);
});

test('P1: only a body read from the flight ELF is marked; another object\'s body at the same address is not', () => {
  const flight = setup(load('mixed'));
  flight('BODY = h("div", {}); renderObject(BODY, S.ev.functions[0])');
  assert.equal(find(flight('BODY'), cls('om-mark')).length, 3, 'the flight body: C1, C2, outcome');
  for (const [why, body, note] of [
    ['another object at the same address', o => { o.objectSha256 = 'f'.repeat(64); }, /this body is from another object \(ffffffffffff…\), so none of its instructions is marked/],
    ['a body written before the identity was recorded', o => { delete o.objectSha256; }, /records no object identity .*, so none of its instructions is marked/],
  ]) {
    const ev = JSON.parse(load('mixed'));
    body(ev.functions[0].object);
    const run = setup(JSON.stringify(ev));
    run('BODY = h("div", {}); renderObject(BODY, S.ev.functions[0])');
    assert.equal(find(run('BODY'), cls('om-mark')).length, 0, why);
    assert.match(find(run('BODY'), cls('om-other'))[0].textContent, note, why);
    // the campaign itself is untouched: still 1/2
    run('renderTop()');
    assert.match(find(run.ids['#chips'], cls('om-chip'))[0].textContent, /1\/2 \(50%\)/, why);
  }
});

function assertInconsistentObjectHidden(change) {
  for (const policy of ['object-trace', 'llvm']) {
    const ev = JSON.parse(load('mixed'));
    ev.mcdcPolicy.source = policy;
    ev.objectMcdc.policy.source = policy;
    change(ev.objectMcdc.decisions[0].results, ev.objectMcdc.deciding);
    const run = setup(JSON.stringify(ev));
    run('S.fresh = null; renderTop(); renderOverview(); BODY = h("div", {}); renderMcdc(BODY, S.ev.functions[0])');
    const content = run.ids['#content'], body = run('BODY');
    for (const [where, root] of [['overview', content], ['MC/DC tab', body]]) {
      assert.equal(find(root, cls('om-error')).length, 1, `${policy} ${where}: an error`);
      assert.equal(find(root, cls('om-res')).length + find(root, cls('om-cats')).length + find(root, cls('om-list')).length, 0, `${policy} ${where}: no result, category or state`);
      assert.doesNotMatch(root.textContent, /2\/2 proven|proven under/, `${policy} ${where}`);
    }
    const b = badges(run).find(x => cls('om-badge')(x));
    assert.equal(b.textContent, 'obj MC/DC error', policy);
    const chip = find(run.ids['#chips'], cls('om-chip'))[0];
    if (policy === 'llvm') {
      // the valid LLVM result still decides and is shown
      assert.match(chip.textContent, /MC\/DC deciding2\/2 \(100%\), passed against 90%/);
      assert.match(find(content, cls('om-error'))[0].textContent, /The LLVM MC\/DC, which decides under the saved policy, is unaffected/);
    } else {
      assert.match(chip.textContent, /MC\/DC decidingerror/);
    }
    run('OBJ = h("div", {}); renderObject(OBJ, S.ev.functions[0])');
    assert.equal(find(run('OBJ'), cls('om-mark')).length, 0, policy);
  }
}

// The mixed fixture has one proven and one unproven condition per form.
const inconsistentResults = [
  ['a changed outcome', (rows, total) => {
    for (const row of rows) row.result = 'proven';
    total.numerator = 2;
  }],
  ['an extra proven result and matching inflated total', (rows, total) => {
    rows.push({ ...rows.find(r => r.form === 'masking' && r.result === 'proven') });
    total.numerator = 2;
  }],
  ['an out-of-range condition and matching inflated total', (rows, total) => {
    rows.push({ form: 'masking', condition: 47, result: 'proven' });
    total.numerator = 2;
  }],
  ['a missing unproven result', rows => { rows.pop(); }],
  ['a duplicate replacing the unproven result', (rows, total) => {
    rows[3] = { ...rows[2] };
    total.numerator = 2;
  }],
  ['an unknown form replacing a required form', rows => { rows[3].form = 'unknown'; }],
  ['an invalid index replacing a required index', rows => { rows[3].condition = -1; }],
  ['an unexpected order', rows => { rows.reverse(); }],
  ['a missing result entry', rows => { rows[3] = null; }],
];
for (const [why, change] of inconsistentResults) {
  test(`inconsistent object results under both policies: ${why}`, () => assertInconsistentObjectHidden(change));
}

test('a valid result list counts only witnesses for the selected form', () => {
  for (const [form, numerator] of [['masking', 1], ['unique-cause', 0]]) {
    const ev = JSON.parse(load('mixed'));
    ev.mcdcPolicy.form = ev.objectMcdc.policy.form = form;
    const d = ev.objectMcdc.decisions[0];
    for (const w of d.copies[0].witnesses) if (w.form === 'unique-cause') w.pair = null;
    for (const r of d.results) if (r.form === 'unique-cause') r.result = 'unproven';
    ev.objectMcdc.deciding.numerator = numerator;
    const run = setup(JSON.stringify(ev));
    assert.equal(run('omError()'), null, form);
    run('renderTop()');
    assert.ok(find(run.ids['#chips'], cls('om-chip'))[0].textContent.includes(`${numerator}/2`), form);
  }
});

test('P2: copies that share a symbol are selected and shown by their identity', () => {
  const run = setup(load('same-symbol'));
  run('BODY = h("div", {}); renderMcdc(BODY, S.ev.functions[0])');
  const body = run('BODY');
  const buttons = find(body, n => n.tag === 'button' && n.attrs['data-copy']);
  assert.deepEqual(buttons.map(b => b.textContent), ['guard#if@guard', 'guard#if@guard@0x10']);
  buttons[1].listeners.click();
  assert.deepEqual(buttons.map(b => (b.className !== undefined ? b.className : b.attrs.class)), ['', 'on'], 'exactly the second is selected');
  assert.match(body.textContent, /Copy guard#if@guard@0x10 \(symbol guard\) — points0x40080008 condition C1 · 0x40080010 condition C2 · 0x40080014 outcome/);
  assert.match(body.textContent, /guard#if@guard@0x10: inv-1 · records 200–203 & inv-1 · records 220–223/);
  assert.doesNotMatch(body.textContent, /guard#if@guard: inv-1 · records 100–103/, 'the first copy\'s pair is not shown for the second');
  // an Object-tab mark opens its own copy
  run('OBJ = h("div", {}); renderObject(OBJ, S.ev.functions[0])');
  const marks = find(run('OBJ'), cls('om-mark'));
  const second = marks.find(m => m.attrs.title.includes('copy guard#if@guard@0x10'));
  second.listeners.click({ stopPropagation() {} });
  assert.deepEqual(JSON.parse(run('JSON.stringify(S.omFocus)')), { decision: 'guard#if', copy: 'guard#if@guard@0x10' });
});

test('P2: a function\'s share is a neutral contribution; LLVM is visibly informational under the object policy', () => {
  for (const minMcdc of [null, 50]) {
    const run = setup(load('mixed'), { minMcdc });
    const all = badges(run);
    const share = all.find(x => cls('om-badge')(x));
    assert.equal(share.textContent, 'obj share 1/2', `serve --min-mcdc ${minMcdc}`);
    assert.ok(!/\b(green|red)\b/.test(share.attrs.class), `a share is never drawn pass or fail: ${share.attrs.class}`);
    assert.match(share.attrs.title, /this function's share of the campaign .* judged as a whole: see the MC\/DC deciding chip/);
    assert.ok(all.some(x => x.textContent === 'LLVM MC/DC 2/2 (info)'), all.map(x => x.textContent).join(' | '));
    // the campaign verdict names its threshold and origin
    run('renderTop()');
    assert.match(find(run.ids['#chips'], cls('om-chip'))[0].textContent, minMcdc ? /passed against 50% \(--min-mcdc\)/ : /failed against 90% \(butterfly\.toml\)/);
  }
  // no policy: the legacy badge, unchanged
  const ev = JSON.parse(load('mixed'));
  delete ev.objectMcdc; delete ev.mcdcPolicy; ev.schema = 'butterfly-evidence/1';
  assert.ok(badges(setup(JSON.stringify(ev))).some(x => x.textContent === 'MC/DC 2/2'));
});

test('nonblocking: one sidebar render re-derives the object section once, not per function', () => {
  const ev = JSON.parse(load('mixed'));
  // 200 functions, each anchoring a copy of the decision
  const f0 = ev.functions[0], d0 = ev.objectMcdc.decisions[0];
  for (let i = 1; i < 200; i++) { ev.functions.push({ ...f0, id: i, name: `guard${i}` }); ev.files[0].functionIds.push(i); }
  ev.objectMcdc.decisions = Array.from({ length: 200 }, (_, i) => ({ ...d0, id: `guard${i}#if`, functionId: i }));
  const run = setup(JSON.stringify(ev));
  run('CALLS = 0; const orig = omRecheck; omRecheck = o => { CALLS++; return orig(o); }');
  run('S.sort = "file"; S.filter = ""; renderSidebar(); renderTop(); renderSidebar()');
  assert.equal(run('CALLS'), 1);
});
