// SPDX-License-Identifier: MIT OR Apache-2.0
// Run with: node --test ui/trace.test.cjs
//
// The trace page (T3): its route, its words for a set of outcomes, and what
// it shows of a trace that is not current -- the reasons, and never a
// number or a verdict. Over the production code, with a minimal DOM.
const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');

class Element {
  constructor(tag, text = '') {
    this.tag = tag; this.nodeType = 1; this.children = []; this.attrs = {}; this.listeners = {};
    this.text = text; this.isConnected = true; this.dataset = {}; this.style = {};
    const self = this;
    this.classList = {
      add(c) { self.setAttribute('class', ((self.attrs.class || '') + ' ' + c).trim()); },
      remove(c) { self.setAttribute('class', (self.attrs.class || '').split(' ').filter(x => x !== c).join(' ')); },
      toggle(c, on) { if (on === undefined ? !this.contains(c) : on) this.add(c); else this.remove(c); },
      contains(c) { return (self.attrs.class || '').split(' ').includes(c); },
    };
  }
  append(...children) { this.children.push(...children); }
  setAttribute(k, v) { this.attrs[k] = String(v); }
  getAttribute(k) { return this.attrs[k]; }
  addEventListener(k, f) { this.listeners[k] = f; }
  set innerHTML(v) { this.children = []; this.text = ''; }
  set textContent(text) { this.text = text; this.children = []; }
  get textContent() { return this.text + this.children.map(c => c.textContent).join(''); }
}
function all(el, pred) { return el.children.flatMap(c => [...(pred(c) ? [c] : []), ...all(c, pred)]); }
const byClass = (el, cls) => all(el, c => (c.attrs.class || '').split(' ').includes(cls));

function setup() {
  const context = vm.createContext({
    console: { error() {} }, URL, setTimeout, clearTimeout,
    localStorage: { getItem: () => null }, sessionStorage: { getItem: () => null },
    location: { hash: '' },
    document: {
      addEventListener() {}, getElementById: () => null, querySelector: () => null,
      createElement: tag => new Element(tag),
      createTextNode: text => new Element('#text', text),
    },
  });
  const source = fs.readFileSync(`${__dirname}/app.js`, 'utf8');
  vm.runInContext(source.slice(0, source.lastIndexOf('\ninit().catch')), context);
  return { context, run: code => vm.runInContext(code, context) };
}

const C = o => ({ satisfied: 0, declared: 0, gap: 0, notChecked: 0, notApplicable: 0, ...o });

test('the route names a mode and a selection, and only the trace page is one', () => {
  const { run } = setup();
  const r = h => JSON.parse(JSON.stringify(run(`traceRoute(${JSON.stringify(h)})`)));
  assert.deepEqual(r('#/trace'), { mode: 'req', sel: null });
  assert.deepEqual(r('#/trace/code'), { mode: 'code', sel: null });
  assert.deepEqual(r('#/trace/code/12'), { mode: 'code', sel: '12' });
  assert.deepEqual(r('#/trace/req/LLR-LIM-002'), { mode: 'req', sel: 'LLR-LIM-002' });
  // an ID is any text: it goes out encoded and comes back whole
  const id = 'REQ/1 #a?b&c';
  assert.deepEqual(r(run(`traceHash('req', ${JSON.stringify(id)})`)), { mode: 'req', sel: id });
  // and a malformed escape is taken as written, not thrown
  assert.deepEqual(r('#/trace/req/%E0%A4%A'), { mode: 'req', sel: '%E0%A4%A' });
  for (const h of ['', '#/overview', '#/fn/3', '#/traces', '#/trace/other', '#/tracex']) assert.equal(run(`traceRoute(${JSON.stringify(h)})`), null, h);
});

test('a summary reads worst first, and neither not checked nor not applicable reads as a pass', () => {
  const { context, run } = setup();
  const s = c => JSON.parse(JSON.stringify(context.tSummary(C(c))));
  const breakdown = c => run(`tBreakdown(${JSON.stringify(C(c))})`);
  assert.deepEqual(s({ satisfied: 9, gap: 2 }), { text: '2 gaps', cls: 'o-gap' });
  assert.deepEqual(s({ satisfied: 9, gap: 1, notChecked: 3 }), { text: '1 gap', cls: 'o-gap' });
  assert.deepEqual(s({ satisfied: 8, notChecked: 3 }), { text: '3 not checked', cls: 'o-nc' });
  assert.deepEqual(s({ satisfied: 11 }), { text: '11 of 11', cls: 'o-ok' });
  // what does not apply is out of the count, not in it as a pass
  assert.deepEqual(s({ satisfied: 9, notApplicable: 1 }), { text: '9 of 9', cls: 'o-ok' });
  assert.deepEqual(s({ notApplicable: 4 }), { text: '4 not applicable', cls: 'o-na' });
  assert.deepEqual(s({ satisfied: 3, declared: 1 }), { text: '3 of 4 · 1 declared', cls: 'o-decl' });
  assert.deepEqual(s({}), { text: 'no obligation', cls: 'o-na' });
  assert.equal(breakdown({ satisfied: 9, gap: 2, notApplicable: 1 }), '2 gaps · 1 not applicable · 9 satisfied');
  assert.equal(breakdown({ gap: 1, notChecked: 1 }), '1 gap · 1 not checked');
});

test('the bar draws each outcome as its share, and nothing for no obligation', () => {
  const { context } = setup();
  const bar = context.tBar(C({ satisfied: 2, gap: 1, notApplicable: 1 }));
  assert.deepEqual(bar.children.map(i => i.attrs.class), ['o-ok', 'o-gap', 'o-na']);
  assert.deepEqual(bar.children.map(i => i.attrs.style), ['width:50.000%', 'width:25.000%', 'width:25.000%']);
  assert.equal(context.tBar(C({})).children.length, 0);
});

test('a stale sidecar shows its reasons and the command, and no number or verdict', () => {
  const { context, run } = setup();
  run('S.variants = [{ name: "evidence", path: "build/evidence.json" }]; S.variant = "evidence";');
  const d = { state: 'stale', sidecar: 'trace.json', config: 'butterfly.toml', profile: 'release', reasons: ['cases.yaml changed since the trace was built', 'the source revision differs (built for a, given b)'] };
  const box = context.traceNotCurrent(d);
  const text = box.textContent;
  assert.match(text, /trace\.json is stale/);
  for (const why of d.reasons) assert.ok(text.includes(why), why);
  assert.match(text, /butterfly trace build --evidence build\/evidence\.json/);
  assert.doesNotMatch(text, /satisfied|\bgaps?\b|not checked|\d+ of \d+/, 'no outcome of a stale trace');

  const un = context.traceNotCurrent({ state: 'unreadable', sidecar: 'trace.json', config: 'butterfly.toml', reasons: ['butterfly.toml: [trace] level "Z" is not one of A, B, C or D'] }).textContent;
  assert.match(un, /trace\.json cannot be used/);
  assert.match(un, /level "Z"/);

  assert.match(context.traceNotCurrent({ state: 'off' }).textContent, /butterfly serve evidence\.json --trace trace\.json/);
  assert.match(context.traceNotCurrent({ state: 'other-variant', variant: 'O2' }).textContent, /about variant O2/);
});

test('the chips say whether trace.json is current, and a stale one shows no level', () => {
  const { context, run } = setup();
  const chips = d => { run(`S.trace = ${JSON.stringify({ variant: 'a', data: d })}`); const el = new Element('div'); context.traceChips(el); return el.children.map(c => c.textContent); };
  assert.deepEqual(chips({ state: 'current', sidecar: 'trace.json', config: 'butterfly.toml', profile: 'development', level: 'C' }), ['trace.jsoncurrent', 'profiledevelopment', 'levelC']);
  assert.deepEqual(chips({ state: 'stale', sidecar: 'trace.json', profile: 'release', reasons: [] }), ['trace.jsonstale', 'profilerelease']);
  assert.deepEqual(chips({ state: 'off' }), ['trace.jsonnot given']);
  run('S.trace = { variant: "a", loading: true }');
  const el = new Element('div'); context.traceChips(el);
  assert.deepEqual(el.children.map(c => c.textContent), ['trace.jsonchecking…']);
});

test('the footer says what the outcomes are, and that a trace not current shows none', () => {
  const { context, run } = setup();
  run('S.trace = { data: { state: "current", sidecar: "trace.json", config: "butterfly.toml", profile: "development" } }');
  const [cur] = context.traceCaveatText();
  assert.equal(cur.lead, 'Trace from trace.json');
  assert.ok(cur.plain, 'the lead is not drawn as a warning');
  assert.match(cur.text, /^, current: bound to this evidence, butterfly\.toml and the development profile/);
  assert.match(cur.text, /Only resolved links give credit/);
  assert.match(cur.text, /not a qualification or a certification/);
  run('S.trace = { data: { state: "stale", sidecar: "trace.json", reasons: [] } }');
  const [st] = context.traceCaveatText();
  assert.equal(st.lead, 'Trace');
  assert.match(st.text, /nothing is shown from one that is not/);
});

// ---- from the requirements (M4) ----

// A small trace, shaped as /api/trace gives one: a hierarchy with a planned
// child, a derived requirement, one under a retired parent and verified by
// review, a claim on a high-level requirement, a failed execution with a
// disposition, a function no requirement claims, and one left out.
function sample() {
  const rec = (id, kind, status, cls, more) => ({ id, kind, status, class: cls, derived: false, file: 'r.yaml', line: 1, text: `${id} text`, ...more });
  const records = [
    rec('SYS-1', 'system', 'approved', 'active'),
    rec('HLR-1', 'high-level', 'approved', 'active', { parents: [{ id: 'SYS-1' }], verificationMethod: ['test'] }),
    rec('LLR-1', 'low-level', 'implemented', 'active', { parents: [{ id: 'HLR-1' }], verificationMethod: ['test'] }),
    rec('LLR-2', 'low-level', 'planned', 'planned', { parents: [{ id: 'HLR-1' }] }),
    rec('TC-1N', 'test-case', 'approved', 'active', { category: 'normal' }),
    rec('TC-1R', 'test-case', 'approved', 'active', { category: 'robustness' }),
    rec('TP-1', 'test-procedure', 'approved', 'active', { implements: [{ id: 'TC-1N' }, { id: 'TC-1R' }] }),
    rec('SYS-OLD', 'system', 'obsolete', 'retired'),
    rec('HLR-2', 'high-level', 'approved', 'active', { parents: [{ id: 'SYS-OLD' }, { id: 'SYS-GONE' }], verificationMethod: ['review'] }),
    rec('LLR-3', 'low-level', 'implemented', 'active', { derived: true, rationale: 'a design decision' }),
  ];
  const ob = (item, obligation, outcome, reason, fails = false) => ({ item, obligation, outcome, reason, fails, setting: 'required' });
  const obligations = [
    ob('SYS-1', 'O-SYS-DOWN', 'satisfied', 'by HLR-1'),
    ob('HLR-1', 'O-HLR-UP', 'satisfied', 'traces to SYS-1'),
    ob('HLR-1', 'O-HLR-DOWN', 'satisfied', 'by LLR-1'),
    ob('LLR-1', 'O-LLR-UP', 'satisfied', 'traces to HLR-1'),
    ob('LLR-1', 'O-LLR-CODE', 'satisfied', 'by claim a.c::f'),
    ob('LLR-1', 'O-REQ-NORMAL', 'satisfied', 'by TC-1N'),
    ob('LLR-1', 'O-REQ-ROB', 'satisfied', 'by TC-1R'),
    ob('TC-1N', 'O-TC-TP', 'satisfied', 'by TP-1'),
    ob('TC-1N', 'O-TC-RUN', 'satisfied', 'TP-1 generic:t::n passed'),
    ob('TC-1R', 'O-TC-TP', 'satisfied', 'by TP-1'),
    ob('TC-1R', 'O-TC-RUN', 'gap', 'TP-1 generic:t::r failed', true),
    ob('TP-1', 'O-TP-CASES', 'satisfied', 'executions cover TC-1N, TC-1R'),
    ob('TP-1', 'O-TP-RUN', 'gap', 'generic:t::r failed', true),
    ob('LLR-2', 'O-LLR-UP', 'notApplicable', 'planned: not expected yet'),
    ob('LLR-2', 'O-LLR-CODE', 'notApplicable', 'planned: not expected yet'),
    ob('HLR-2', 'O-HLR-UP', 'gap', 'no parent in force'),
    ob('HLR-2', 'O-REQ-OTHER', 'declared', 'verified by review: declared'),
    ob('LLR-3', 'O-LLR-UP', 'satisfied', 'derived, with a rationale'),
    ob('LLR-3', 'O-LLR-CODE', 'gap', 'no code implements it'),
    ob('a.c::f', 'O-CODE-REQ', 'satisfied', 'implements LLR-1'),
    ob('a.c::ns::g', 'O-CODE-REQ', 'gap', 'implements no active low-level requirement: LLR-9 (it names no defined requirement)'),
    ob('t.c::main', 'O-CODE-REQ', 'notApplicable', 'excluded by [trace] exclude'),
  ];
  const place = (fn, id) => ({ outcome: 'resolved', place: { file: 'a.c', function: fn, functionId: id, lines: [1, 5], whole: true } });
  const edges = [
    { requirement: 'LLR-1', role: 'implements', resolution: place('f', 0), source: { kind: 'yaml', claim: 'a.c::f', file: 'r.yaml', line: 3 } },
    { requirement: 'LLR-9', role: 'implements', resolution: place('ns::g', 1), no_credit: 'it names no defined requirement', source: { kind: 'tag', file: 'a.c', line: 9 } },
    { requirement: 'HLR-1', role: 'implements', resolution: place('f', 0), source: { kind: 'tag', file: 'a.c', line: 1 } },
  ];
  const executions = [
    { procedure: 'TP-1', adapter: 'generic', test: 't::n', cases: ['TC-1N'], ended: 'pass', credit: 'credited', reason: 'passed', run: 'ci-1' },
    { procedure: 'TP-1', adapter: 'generic', test: 't::r', cases: ['TC-1R'], ended: 'fail', credit: 'gap', reason: 'failed', run: 'ci-1',
      disposition: { explanation: 'a known limit of the stub', reviewer: 'A. Reviewer', date: '2026-12-01', problemReport: 'PR-7' } },
  ];
  const count = ois => { const c = C({}); for (const i of ois) c[obligations[i].outcome]++; return c; };
  const all = obligations.map((_, i) => i);
  const fnv = (item, functionId, file, scope, obligation, edges, requirements, ois) => ({ item, functionId, fileId: 0, file, scope, lines: [functionId * 10 + 1, functionId * 10 + 5], obligation, edges, ambiguous: [], requirements, obligations: ois, counts: count(ois) });
  const functions = [
    // credited only with LLR-1, as O-CODE-REQ credits: the tag naming HLR-1
    // is among its edges and credits nothing
    fnv('a.c::f', 0, 'a.c', 'in', 19, [0, 2], ['LLR-1'], [3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 19]),
    fnv('a.c::ns::g', 1, 'a.c', 'in', 20, [1], [], [20]),
    fnv('t.c::main', 2, 't.c', 'excluded', 21, [], [], [21]),
  ];
  // as the server sends them, built from the evidence: LLR-1 by its record
  functions[0].claims = { 'LLR-1': { lines: [1, 2, 3, 4, 5], how: { kind: 'record' } } };
  const row = (id, record, group, depth, up, more) => {
    const r = { id, record, group, depth, up, down: [], code: [], functions: [], cases: [], procedures: [], executions: [], obligations: [], ...more };
    r.counts = count(r.obligations);
    return r;
  };
  const rows = [
    row('SYS-1', 0, 'hierarchy', 0, [], { down: [1], obligations: [0] }),
    row('HLR-1', 1, 'hierarchy', 1, [{ id: 'SYS-1', record: 0 }], { down: [2, 3], code: [2], obligations: [1, 2] }),
    row('LLR-1', 2, 'hierarchy', 2, [{ id: 'HLR-1', record: 1 }], { code: [0], functions: [0], cases: [4, 5], procedures: [6], executions: [0, 1], obligations: [3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 19] }),
    row('LLR-2', 3, 'hierarchy', 2, [{ id: 'HLR-1', record: 1 }], { obligations: [13, 14] }),
    row('LLR-3', 9, 'derived', 0, [], { obligations: [17, 18] }),
    row('HLR-2', 8, 'unparented', 0, [{ id: 'SYS-OLD', record: null }, { id: 'SYS-GONE', record: null }], { obligations: [15, 16] }),
  ];
  const report = { records, obligations, edges, executions, findings: [], counts: count(all), settings: { profile: 'development' }, failedObligations: 2, errors: 1, exit: 3 };
  return { state: 'current', sidecar: 'trace.json', config: 'butterfly.toml', profile: 'development', level: 'C', report, view: { schema: 'butterfly-trace-view/1', rows, functions } };
}
// The page over `sample()`, with these matrix settings and this selection.
function reqPage(opts = {}) {
  const env = setup();
  env.run(`S.traceShow = ${JSON.stringify(opts.show || 'all')}; S.traceQuery = ${JSON.stringify(opts.query || '')};`);
  env.context.__d = sample();
  if (opts.mutate) opts.mutate(env.context.__d);
  const idx = env.run('traceIndex(__d)');
  const body = new Element('div');
  env.context.renderTraceReq(body, idx, opts.sel || null);
  const tbody = all(body, e => e.tag === 'tbody')[0];
  return { ...env, idx, body, tbody, rows: tbody.children };
}
const rowOf = (p, id) => p.rows.find(r => r.attrs['data-id'] === id);
const cellText = (p, id, i) => rowOf(p, id).children[i].textContent;

test('results say how the tests ended, coloured by what they give their procedure', () => {
  const { run } = setup();
  const r = execs => JSON.parse(JSON.stringify(run(`tResults(${JSON.stringify(execs)})`)));
  const ex = (ended, credit, reason = ended) => ({ ended, credit, reason });
  assert.deepEqual(r([ex('pass', 'credited'), ex('pass', 'credited')]), { text: '2 of 2 pass', credit: 'satisfied', reasons: [] });
  assert.deepEqual(r([ex('pass', 'credited'), ex('fail', 'gap', 'failed')]), { text: '1 fail · 1 pass', credit: 'gap', reasons: ['failed'] });
  // a pass of another build is still a pass, and gives no credit
  const unbound = 'its result is not bound to the analysed build';
  assert.deepEqual(r([ex('pass', 'notChecked', unbound)]), { text: '1 of 1 pass', credit: 'notChecked', reasons: [unbound] });
  assert.deepEqual(r([ex('notChecked', 'notChecked', 'no results given'), ex('notChecked', 'notChecked', 'no results given')]), { text: '2 not checked', credit: 'notChecked', reasons: ['no results given'] });
  assert.deepEqual(r([ex('fail', 'waived', 'failed')]), { text: '1 fail', credit: 'declared', reasons: ['failed'] });
  assert.equal(run('tResults([])'), null);
});

test('the outcome cell leads with the worst outcome and lists the rest', () => {
  const { context } = setup();
  const o = c => { const el = context.tOutcome(C(c)); return el.children.map(x => x.textContent); };
  assert.deepEqual(o({ satisfied: 11 }), ['✓ 11 of 11']);
  assert.deepEqual(o({ satisfied: 9, gap: 2 }), ['✗ 2 gaps', '9 satisfied']);
  assert.deepEqual(o({ satisfied: 9, notApplicable: 1 }), ['✓ 9 satisfied', '1 not applicable']);
  assert.deepEqual(o({ satisfied: 3, notChecked: 3, notApplicable: 4 }), ['3 not checked', '4 not applicable · 3 satisfied']);
  assert.deepEqual(o({ declared: 1, gap: 1 }), ['✗ 1 gap', '1 declared']);
  assert.deepEqual(o({ notApplicable: 2 }), ['2 not applicable']);
  assert.equal(context.tOutcome(C({})).textContent, '—');
});

test('the matrix lists the hierarchy, then derived, unparented and unclaimed functions, each under its heading', () => {
  const p = reqPage();
  const seq = p.rows.map(r => r.attrs['data-id'] || (r.attrs.class || '').split(' ')[0] + ':' + r.textContent.slice(0, 40));
  assert.deepEqual(seq.slice(0, 5), ['SYS-1', 'HLR-1', 'LLR-1', 'LLR-2', 't-sect:Derived: no parent, each with the reason']);
  assert.equal(seq[5], 'LLR-3');
  assert.match(seq[6], /^t-sect:Unparented/);
  assert.equal(seq[7], 'HLR-2');
  assert.match(seq[8], /^t-sect:Analysed functions that implement no req/);
  assert.match(p.rows[9].textContent, /^ns::g/, 'a name keeps its own ::');
  assert.match(p.rows[10].textContent, /1 analysed function is outside the trace \(all by \[trace\] exclude\)/);
  assert.equal(p.rows.length, 11);
  // the summary is the report's
  assert.match(p.body.textContent, /22 obligations/);
  assert.match(p.body.textContent, /Under development, 2 obligations fail the check, and 1 finding is an error: trace check exits 3\./);
});

test('each cell names its items, and a link not in force says why', () => {
  const p = reqPage();
  assert.equal(cellText(p, 'SYS-1', 1), 'system level');
  assert.equal(cellText(p, 'SYS-1', 2), 'HLR-1');
  assert.equal(cellText(p, 'SYS-1', 3), 'no test method');
  // a high-level requirement shows its children, and code tagged with it as
  // a link that credits nothing (O-CODE-REQ asks for a low-level one):
  // neutral, not a gap of its own, and leading to the function
  assert.equal(cellText(p, 'HLR-1', 2), 'LLR-1LLR-2 · plannedf · not low-level');
  const hlrDown = all(p.rows.find(r => r.attrs['data-id'] === 'HLR-1').children[2], e => (e.attrs.class || '').startsWith('t-pill'));
  assert.deepEqual(hlrDown.map(x => x.attrs.class), ['t-pill o-ok go', 't-pill o-na go', 't-pill o-none go']);
  assert.match(hlrDown[2].attrs.title, /HLR-1 is a high-level requirement: the code obligation asks for an active low-level one; it gives no credit/);
  assert.equal(cellText(p, 'LLR-1', 1), '↑HLR-1');
  assert.equal(cellText(p, 'LLR-1', 2), 'f');
  assert.equal(cellText(p, 'LLR-1', 3), 'TC-1N');
  assert.equal(cellText(p, 'LLR-1', 4), 'TC-1R');
  assert.equal(cellText(p, 'LLR-1', 5), 'TP-1');
  assert.equal(cellText(p, 'LLR-1', 6), '1 fail · 1 passfailed');
  assert.equal(cellText(p, 'LLR-2', 2), 'no code yet');
  assert.equal(cellText(p, 'LLR-3', 1), 'derived');
  // a retired parent is named as retired; one with no record says so
  // and with no parent that counts, its own O-HLR-UP gap beside them
  assert.equal(cellText(p, 'HLR-2', 1), '↑SYS-OLD · obsolete: not in forceSYS-GONE · no recordgap');
  assert.equal(cellText(p, 'HLR-2', 3), 'by review');
  // pills take the colour of their item's worst obligation
  const pill = (id, i, n = 0) => all(rowOf(p, id).children[i], e => (e.attrs.class || '').startsWith('t-pill'))[n].attrs.class.split(' ')[1];
  assert.equal(pill('LLR-1', 3), 'o-ok');
  assert.equal(pill('LLR-1', 4), 'o-gap');
  assert.equal(pill('LLR-1', 5), 'o-gap');
  assert.equal(pill('HLR-1', 2, 1), 'o-na', 'a planned child is not applicable, never a pass');
  assert.equal(pill('HLR-2', 3), 'o-decl');
  assert.equal(pill('LLR-3', 2), 'o-gap');
  // the function no requirement claims shows the tag that gives no credit
  assert.match(p.rows[9].children[1].textContent, /LLR-9 · it names no defined requirement/);
});

test('a filter keeps the rows that hold that outcome, and the search any of their names', () => {
  const ids = p => p.rows.map(r => r.attrs['data-id']).filter(Boolean);
  assert.deepEqual(ids(reqPage({ show: 'gap' })), ['LLR-1', 'LLR-3', 'HLR-2']);
  assert.deepEqual(ids(reqPage({ show: 'declared' })), ['HLR-2']);
  assert.deepEqual(ids(reqPage({ show: 'notApplicable' })), ['LLR-2']);
  // the function rows obey the filter too, and the excluded line shows only
  // where not applicable is wanted
  assert.match(reqPage({ show: 'gap' }).tbody.textContent, /ns::g/);
  assert.doesNotMatch(reqPage({ show: 'gap' }).tbody.textContent, /outside the trace/);
  assert.match(reqPage({ show: 'notApplicable' }).tbody.textContent, /outside the trace/);
  assert.doesNotMatch(reqPage({ show: 'declared' }).tbody.textContent, /ns::g/);
  // a case, a test or a function finds the requirement it belongs to
  assert.deepEqual(ids(reqPage({ query: 'tc-1r' })), ['LLR-1']);
  assert.deepEqual(ids(reqPage({ query: 't::r' })), ['LLR-1']);
  // a function finds every requirement a link of it names, credited or not
  assert.deepEqual(ids(reqPage({ query: 'a.c::f' })), ['HLR-1', 'LLR-1']);
  assert.match(reqPage({ query: 'nothing-like-this' }).tbody.textContent, /No row matches\./);
});

test('an opened row says what is not satisfied and why, and how each test ended', () => {
  const p = reqPage({ sel: 'LLR-1' });
  const i = p.rows.indexOf(rowOf(p, 'LLR-1'));
  assert.equal(rowOf(p, 'LLR-1').attrs['aria-expanded'], 'true');
  const ex = p.rows[i + 1];
  assert.equal(ex.attrs.class, 't-expand');
  const items = byClass(ex, 't-it');
  assert.deepEqual(items.filter(x => !x.attrs.class.includes('o-ok')).map(x => x.textContent), [
    'Gap · O-TC-RUN · TC-1R: TP-1 generic:t::r failed fails the check',
    'Gap · O-TP-RUN · TP-1: generic:t::r failed fails the check',
  ]);
  const execs = byClass(ex, 't-exec').map(x => x.textContent);
  assert.equal(execs[0], 't::n (generic, TP-1; TC-1N): pass in run ci-1 — passed');
  assert.match(execs[1], /^t::r \(generic, TP-1; TC-1R\): fail in run ci-1 — failed/);
  // a disposition explains a failure, and the execution stays failed
  assert.match(execs[1], /Disposition by A\. Reviewer, 2026-12-01, PR-7: a known limit of the stub\. The execution stays fail\./);
  const acts = byClass(ex, 't-acts')[0].children.map(b => b.textContent);
  assert.deepEqual(acts, ['Open f in the code view →', 'Show the statement', 'Show the 9 satisfied', 'Copy the chain']);
  // a row with nothing open has no detail row
  assert.equal(reqPage().rows.filter(r => r.attrs.class === 't-expand').length, 0);
});

test('the chain runs up to the system level and down to the results', () => {
  const env = setup();
  env.context.__d = sample();
  const idx = env.run('traceIndex(__d)');
  env.context.__idx = idx;
  assert.equal(env.run('tChain(__idx, __idx.v.rows[2])'), [
    'SYS-1 → HLR-1 → LLR-1',
    '  implemented by a.c::f',
    '  verified by TC-1N (normal) → TP-1',
    '    t::n (generic, run ci-1): passed · credited',
    '  verified by TC-1R (robustness) → TP-1',
    '    t::r (generic, run ci-1): failed · no credit',
    '  outcome: 2 gaps · 9 satisfied',
  ].join('\n'));
  assert.equal(env.run('tChain(__idx, __idx.v.rows[4])').split('\n')[0], 'LLR-3 (derived)');
});

test('the sidebar lists the requirements by group, and the functions no requirement claims', () => {
  const env = setup();
  env.context.__d = sample();
  const idx = env.run('traceIndex(__d)');
  const list = new Element('div');
  env.context.traceReqList(list, idx, 'LLR-1', '');
  const seq = list.children.map(c => c.attrs.class === 't-ghead' ? '# ' + c.textContent : c.children[0].textContent + ' ' + c.children[1].textContent);
  assert.deepEqual(seq, ['# system → high level → low level', 'SYS-1 1 of 1', 'HLR-1 2 of 2', 'LLR-1 2 gaps', 'LLR-2 2 not applicable',
    '# derived', 'LLR-3 1 gap', '# unparented', 'HLR-2 1 gap', '# functions with no requirement', 'ns::g gap']);
  assert.ok(list.children[3].attrs.class.includes('active'));
  const q = new Element('div');
  env.context.traceReqList(q, idx, null, 'llr-3');
  assert.deepEqual(q.children.map(c => c.attrs.class === 't-ghead' ? c.textContent : c.children[0].textContent), ['derived', 'LLR-3']);
});

test('a case not in force says so, and an unmet case obligation shows beside the cases', () => {
  const p = reqPage({ mutate: d => {
    const r = d.report;
    Object.assign(r.records.find(x => x.id === 'TC-1R'), { status: 'draft', class: 'draft' });
    // the report gives a draft record no obligations of its own
    for (const o of r.obligations) if (o.item === 'TC-1R') o.item = 'TC-ELSEWHERE';
    Object.assign(r.obligations.find(o => o.item === 'LLR-1' && o.obligation === 'O-REQ-ROB'), { outcome: 'gap', reason: 'no active robustness case' });
  } });
  assert.equal(cellText(p, 'LLR-1', 4), 'TC-1R · draftgap');
  const pills = all(rowOf(p, 'LLR-1').children[4], e => (e.attrs.class || '').startsWith('t-pill')).map(e => e.attrs.class.split(' ')[1]);
  assert.deepEqual(pills, ['o-na', 'o-gap'], 'a draft case gives no credit; the gap is the requirement\'s');
  assert.equal(cellText(p, 'LLR-1', 3), 'TC-1N', 'a met obligation adds nothing');
});

test('a selection that is not a requirement row says what it is', () => {
  assert.match(reqPage({ sel: 'NOPE-1' }).body.textContent, /NOPE-1 is not a requirement of this trace\./);
  assert.match(reqPage({ sel: 'TC-1N' }).body.textContent, /TC-1N is not a requirement of this trace \(it is a test-case, approved\)\./);
  assert.doesNotMatch(reqPage({ sel: 'LLR-1' }).body.textContent, /is not a requirement/);
});

// ---- from the code (M5) ----

// The page's evidence: a.c's text, and two measured runs of collection
// ci-1, each linked by the engine to its execution -- one of an execution
// the trace declares, one of a test it does not.
const LINK = (execution, test) => JSON.stringify({ adapter: 'generic', run: 'ci-1', execution, test, resultsSha256: 'r', exportSha256: 'x' });
function withEvidence(run) {
  run(`S.ev = { files: [{ text: Array.from({ length: 16 }, (_, i) => 'line ' + (i + 1)) }, { text: ['int main() {', '}'] }],
    functions: [{ id: 0, name: 'f', fileId: 0, lineStart: 1, lineEnd: 5 }, { id: 1, name: 'ns::g', fileId: 0, lineStart: 11, lineEnd: 15 }, { id: 2, name: 'main', fileId: 1, lineStart: 1, lineEnd: 2 }],
    tests: [{ name: 't::n', functions: [0], lines: { 0: [[1, 3], [7, 8]] }, execution: ${LINK('e1', 't::n')} },
      { name: 'smoke', functions: [0, 1], lines: { 0: [[2, 2], [12, 13]] }, execution: ${LINK('e3', 'smoke')} }] };`);
}
function codePage(sel, opts = {}) {
  const env = setup();
  withEvidence(env.run);
  if (opts.noTests) env.run('S.ev.tests = [];');
  env.run(`S.traceTab = ${JSON.stringify(opts.tab || 'trace')}; S.traceSort = ${JSON.stringify(opts.sort || 'gaps')};`);
  env.context.__d = sample();
  env.context.__d.view.functions[2].fileId = 1;
  if (opts.mutate) opts.mutate(env.context.__d);
  const idx = env.run('traceIndex(__d)');
  const body = new Element('div');
  env.context.renderTraceCode(body, idx, sel);
  return { ...env, idx, body };
}

test('lists left out of the JSON when empty read as empty lists', () => {
  const env = setup();
  withEvidence(env.run);
  const d = sample();
  for (const k of ['edges', 'runs', 'executions', 'waivers']) delete d.report[k];
  for (const x of d.report.records) for (const k of ['verificationMethod', 'parents', 'verifies', 'implements', 'executes', 'codeClaims', 'testClaims']) delete x[k];
  for (const f of d.view.functions) delete f.ambiguous;
  // the rows still index into executions; with none, they index nothing
  for (const r of d.view.rows) { r.executions = []; r.code = []; }
  for (const f of d.view.functions) f.edges = [];
  env.context.__d = d;
  const idx = env.run('traceIndex(__d)');
  assert.deepEqual([idx.r.edges, idx.r.executions, idx.v.functions[0].ambiguous, idx.r.records[0].parents].map(x => x.length), [0, 0, 0, 0]);
  // and both modes draw from it
  env.context.renderTraceReq(new Element('div'), idx, 'LLR-1');
  env.context.renderTraceCode(new Element('div'), idx, '0');
  env.context.traceFnList(new Element('div'), idx, '0', '');
});

test('the function list goes by file, worst first, with what each claims, and folds what is outside the trace', () => {
  const env = setup();
  withEvidence(env.run);
  env.context.__d = sample();
  const idx = env.run('traceIndex(__d)');
  const list = new Element('div');
  env.context.traceFnList(list, idx, null, '');
  const rows = list.children.map(c => c.attrs.class.includes('t-ghead') ? '# ' + c.textContent : c.attrs.class.includes('t-note') ? 'note' : c.textContent);
  assert.deepEqual(rows, [
    '# ▾ a.c · 2 analysed',
    'f2 gapsLLR-1HLR-1',
    'ns::gno requirementLLR-9',
    '# ▸ outside the trace · 1',
    'note',
  ]);
  assert.match(list.children[4].textContent, /^1 of 2 analysed functions implement no requirement \(TR-U-03\)\./);
  // the uncredited claim is drawn as one that gives no credit
  const g = list.children[2];
  assert.equal(all(g, e => (e.attrs.class || '').startsWith('t-req'))[0].attrs.class, 't-req bad');
  // unfolded on asking, or when one of them is open, or searched for
  env.run('S.traceOutside = true');
  const open = new Element('div');
  env.context.traceFnList(open, idx, null, '');
  assert.match(open.textContent, /mainexcluded/);
  const searched = new Element('div');
  env.run('S.traceOutside = false');
  env.context.traceFnList(searched, idx, null, 'main');
  assert.match(searched.textContent, /▾ outside the trace · 1mainexcluded/);
  // by name, ns::g comes before f
  env.run('S.traceSort = "name"');
  const byName = new Element('div');
  env.context.traceFnList(byName, idx, null, '');
  assert.deepEqual(byName.children.slice(1, 3).map(c => c.children[0].textContent), ['f', 'ns::g']);
});

test('the code view opens the function asked for, or the first listed, and says when there is none', () => {
  assert.match(codePage('0').body.children[0].textContent, /^fa\.c:1–5LLR-1HLR-111obligations9satisfied2gaps0not checked/);
  // the first listed is the one with most gaps
  assert.match(codePage(null).body.children[0].textContent, /^fa\.c:1–5/);
  assert.match(codePage('1').body.children[0].textContent, /^ns::ga\.c:11–15LLR-9/);
  assert.match(codePage('7').body.textContent, /Function 7 is not one this trace analysed\./);
  assert.match(codePage('x1').body.textContent, /Function x1 is not one this trace analysed\./);
});

test('the source marks credited code, tags that give no credit, the function, and measured reach', () => {
  const p = codePage('0');
  const src = all(p.body, e => e.attrs.class === 't-src')[0];
  const line = n => src.children[n - 1];
  const cls = n => line(n).attrs.class.split(' ');
  // line 1 is f's, and its tag names HLR-1, which code is not credited
  // with: grey, not red, and its chip says why
  assert.deepEqual(cls(1), ['l', 'implnone', 'sel', 'top']);
  const chip = all(line(1), e => (e.attrs.class || '').startsWith('t-req'))[0];
  assert.equal(chip.attrs.class, 't-req none');
  assert.match(chip.attrs.title, /^HLR-1 is a high-level requirement: the code obligation asks for an active low-level one; it gives no credit$/);
  assert.match(all(p.body, e => e.attrs.class === 'pane-tools')[0].textContent, /a tag naming a requirement code is not credited with/);
  assert.deepEqual(cls(5), ['l', 'impl', 'sel', 'bot']);
  assert.deepEqual(cls(6), ['l']);
  assert.ok(cls(9).includes('implbad'), 'the tag naming LLR-9 gives no credit');
  assert.equal(all(line(9), e => (e.attrs.class || '').startsWith('t-req'))[0].attrs.class, 't-req bad');
  assert.match(line(9).textContent, /LLR-9$/);
  assert.ok(!cls(11).includes('impl'), 'ns::g is credited with nothing');
  // a line of another function opens it
  assert.equal(line(12).attrs.title, 'ns::g: click to open it');
  // reach: only the run named as the declared test t::n, on this function's lines
  const dots = n => line(n).children[1].children.length;
  assert.deepEqual([1, 2, 3, 4, 5, 7].map(dots), [1, 1, 1, 0, 0, 0]);
  assert.match(p.body.textContent, /t::n reached the line \(measured\)/);
  assert.doesNotMatch(all(p.body, e => (e.attrs.class || '') === 'pane-tools')[0].textContent, /smoke/);
});

test('reach is joined by test name and adapter, and says so where nothing was measured', () => {
  const env = setup();
  withEvidence(env.run);
  env.context.__d = sample();
  const idx = env.run('traceIndex(__d)');
  env.context.__idx = idx;
  const r = JSON.parse(JSON.stringify(env.run('tReach(__idx, __idx.v.functions[0])')));
  assert.deepEqual(r.reach.map(t => ({ name: t.name, adapter: t.adapter, measured: t.measured, ranges: t.ranges })),
    [{ name: 't::n', adapter: 'generic', measured: true, ranges: [[1, 3]] }, { name: 't::r', adapter: 'generic', measured: false, ranges: [] }]);
  assert.deepEqual(r.others, [{ name: 'smoke', measured: true, ranges: [[2, 2]], shared: {}, other: true, namesake: null }]);
  assert.equal(r.perTest, true);
  const panel = codePage('0').body.textContent;
  assert.match(panel, /Reach measured per test, on the lines each requirement claims/);
  assert.match(panel, /t::ngeneric · run ci-1Test passed · 3\/5 requirement lines reached \(lines 1–3\)/);
  assert.match(panel, /t::rgeneric · run ci-1Test failed · reach not measured/);
  assert.match(panel, /smoke reached lines 2; it verifies nothing this function is credited with/);
  const none = codePage('0', { noTests: true }).body.textContent;
  assert.match(none, /This evidence has no per-test coverage linked to an execution, so no test's reach can be shown\./);
  // the heading never says measured where nothing listed was
  assert.match(none, /Reach not measured this evidence has no per-test coverage/);
});

test('an export that only carries a test\'s name, or is linked to another execution, gives that test no reach', () => {
  // the exchange the link is for: a file named t::n holding what another
  // execution reached must never be drawn as t::n's (BF-SETUP-070)
  const reach = (js) => {
    const env = setup();
    withEvidence(env.run);
    env.run(js);
    env.context.__d = sample();
    env.context.__idx = env.run('traceIndex(__d)');
    return JSON.parse(JSON.stringify(env.run('tReach(__idx, __idx.v.functions[0])')));
  };
  const tn = r => r.reach.find(t => t.name === 't::n');
  const named = reach('delete S.ev.tests[0].execution;');
  assert.equal(tn(named).measured, false);
  assert.equal(tn(named).cov.why, 'a coverage export carries its name, but nothing links it to this execution, so it is not used');
  assert.equal(named.unlinked, 1);
  assert.ok(!named.others.some(o => o.name === 't::n'), 'nor is it listed as another measured test');
  // linked to t::r's execution while it carries t::n's name: neither is it
  const crossed = reach(`S.ev.tests[0].execution = ${LINK('e2', 't::r')};`);
  assert.deepEqual(crossed.reach.map(t => t.measured), [false, false]);
  // linked to t::n in another run
  const old = reach(`S.ev.tests[0].execution.run = 'ci-0';`);
  assert.equal(tn(old).measured, false);
  // and the panel says so
  const env = setup();
  withEvidence(env.run);
  env.run('for (const t of S.ev.tests) delete t.execution;');
  env.context.__d = sample();
  const idx = env.run('traceIndex(__d)');
  const body = new Element('div');
  env.context.renderTraceCode(body, idx, '0');
  assert.match(body.textContent, /This evidence has no per-test coverage linked to an execution/);
  assert.match(body.textContent, /2 coverage exports carry a test's name but no link to the execution measured, so what they reached is not shown\./);
  assert.doesNotMatch(body.textContent, /requirement lines? reached/);
});

test('the trace panel climbs every level, says how each link is made, and lays out the verification', () => {
  const p = codePage('0');
  const nodes = byClass(p.body, 't-node').map(n => n.children[0].textContent);
  // LLR-1 up to SYS-1; then the tag naming HLR-1, which credits nothing
  assert.deepEqual(nodes, ['f', 'LLR-1', 'HLR-1', 'SYS-1', 'HLR-1']);
  const links = byClass(p.body, 't-link').map(l => l.textContent.replace(/\s+/g, ' ').trim());
  assert.deepEqual(links, ['↑ implements LLR-1\'s traceability.code (r.yaml:3)', '↑ decomposes', '↑ decomposes']);
  // each node the colour of its own outcome: green only where satisfied; the
  // link that credits nothing neutral, as it names a high-level requirement
  assert.deepEqual(byClass(p.body, 't-node').map(n => n.attrs.class), ['t-node fn', 't-node o-ok', 't-node o-ok', 't-node o-ok', 't-node o-none']);
  assert.match(byClass(p.body, 't-node')[4].textContent, /^HLR-1no creditHLR-1 is a high-level requirement: the code obligation asks for an active low-level one$/);
  // each node carries its own obligations only
  assert.match(byClass(p.body, 't-node')[1].textContent, /✓ 4 of 4/);
  // verification: two cases, one procedure spanning them, the failed run a gap
  const flow = all(p.body, e => e.attrs.class === 't-flow')[0];
  const trs = flow.children[0].children;
  assert.equal(trs.length, 2);
  assert.match(trs[0].textContent, /^TC-1Nnormal range→TP-12 executions1 failed, 1 passed→t::ngeneric · run ci-1→PASS✓ credited$/);
  assert.match(trs[1].textContent, /^TC-1Rrobustness→t::rgeneric · run ci-1→FAIL✗ gap$/);
  assert.match(p.body.textContent, /Gap · O-TC-RUN · TC-1R: TP-1 generic:t::r failed/);
  assert.match(p.body.textContent, /Disposition · t::r: a known limit of the stub \(A\. Reviewer, 2026-12-01, PR-7\)\. The execution stays fail\./);
  // a function credited with nothing says so, and names the link that gives none
  const g = codePage('1').body.textContent;
  assert.match(g, /✗ implements no requirement/);
  assert.match(g, /LLR-9no creditit names no defined requirement/);
});

test('a node is never green unless its own obligations are met, and a parent with no record is dashed', () => {
  const p = codePage('0', { mutate: d => {
    Object.assign(d.report.obligations.find(o => o.item === 'LLR-1' && o.obligation === 'O-REQ-ROB'), { outcome: 'notChecked', reason: 'no results' });
    // as the view gives it: a parent with no record has none
    d.report.records.find(r => r.id === 'LLR-1').parents.push({ id: 'HLR-GONE' });
    d.view.rows.find(r => r.id === 'LLR-1').up.push({ id: 'HLR-GONE', record: null });
  } });
  const nodes = byClass(p.body, 't-node');
  const of = id => nodes.find(n => n.children[0].textContent === id).attrs.class;
  assert.equal(of('LLR-1'), 't-node o-nc');
  assert.equal(of('HLR-GONE'), 't-node o-none');
  assert.match(nodes.find(n => n.children[0].textContent === 'HLR-GONE').textContent, /no record/);
});

test('a derived requirement ends its chain with its rationale', () => {
  const p = codePage('0', { mutate: d => {
    d.view.functions[0].requirements = ['LLR-3'];
    d.view.rows.find(r => r.id === 'LLR-3').functions = [0];
    d.report.edges[0].requirement = 'LLR-3';
  } });
  const links = byClass(p.body, 't-link').map(l => l.textContent.replace(/\s+/g, ' ').trim());
  assert.deepEqual(links, ['↑ implements LLR-3\'s traceability.code (r.yaml:3)', '↑ derived : a design decision']);
  // one without its reason (TR-I-05) is not said to have one
  const bare = codePage('0', { mutate: d => {
    d.view.functions[0].requirements = ['LLR-3'];
    d.view.rows.find(r => r.id === 'LLR-3').functions = [0];
    d.report.edges[0].requirement = 'LLR-3';
    delete d.report.records.find(r => r.id === 'LLR-3').rationale;
  } });
  const last = byClass(bare.body, 't-link').map(l => l.textContent.replace(/\s+/g, ' ').trim()).pop();
  assert.equal(last, '↑ derived : no parent, and no reason given for it (TR-I-05)');
});

test('the derived heading claims what the trace holds, and cites what DO-178C asks', () => {
  const p = reqPage();
  const sect = p.rows.find(r => /^Derived/.test(r.textContent));
  assert.equal(sect.textContent, 'Derived: no parent, each with the reason it exists');
  const title = sect.children[0].attrs.title;
  for (const clause of ['5.1.2.h', '5.2.2.b', '5.1.1.b', '5.2.1.b']) assert.ok(title.includes(clause), clause);
  assert.match(title, /the trace does not record that/);
});

test('the obligations and findings tabs list this function\'s', () => {
  const p = codePage('0', { tab: 'obligations', mutate: d => {
    d.report.findings = [
      { code: 'TR-R-01', severity: 'warning', id: 'TP-1', file: 'p.yaml', line: 4, message: 't::r failed' },
      { code: 'TR-K-05', severity: 'error', file: 'a.c', line: 9, message: 'names LLR-9' },
      { code: 'TR-X-01', severity: 'error', file: 'a.c', line: 3, message: 'on f' },
      { code: 'TR-U-03', severity: 'warning', message: 'global' },
    ];
  } });
  const rows = all(p.body, e => e.tag === 'tbody')[0].children;
  assert.equal(rows.length, 11);
  assert.match(rows[0].textContent, /^TC-1RO-TC-RUNgapfails the check/);
  // findings: by record ID, or on the function's lines; not another's tag line
  const tabs = byClass(p.body, 'tab').map(t => t.textContent);
  assert.deepEqual(tabs.slice(-3), ['Trace', 'Obligations11', 'Findings2']);
  const env = setup();
  withEvidence(env.run);
  const d = sample();
  d.report.findings = [{ code: 'TR-K-05', severity: 'error', file: 'a.c', line: 9, message: 'names LLR-9' }];
  env.context.__d = d;
  env.context.__idx = env.run('traceIndex(__d)');
  assert.equal(env.run('tFindingsOf(__idx, __idx.v.functions[1]).length'), 1, 'ns::g owns the tag on line 9');
  assert.equal(env.run('tFindingsOf(__idx, __idx.v.functions[0]).length'), 0);
});

test('where the code obligation does not apply, no function is said to implement none', () => {
  // level D: Table A-5 asks no trace from Source Code to low-level
  // requirements, so O-CODE-REQ is not applicable and TR-U-03 is not raised
  const levelD = d => {
    d.report.settings.level = 'D';
    for (const f of d.view.functions) if (f.obligation != null) Object.assign(d.report.obligations[f.obligation], { outcome: 'notApplicable', reason: 'not required at level D' });
  };
  const env = setup();
  withEvidence(env.run);
  const d = sample(); levelD(d);
  env.context.__d = d;
  const idx = env.run('traceIndex(__d)');
  const list = new Element('div');
  env.context.traceFnList(list, idx, null, '');
  const note = list.children[list.children.length - 1].textContent;
  assert.equal(note, 'The code obligation (O-CODE-REQ) is not applicable to the 2 analysed functions: not required at level D. None is checked for a requirement.');
  assert.doesNotMatch(list.textContent, /implement no requirement|no requirement/);
  // nor does the matrix hold a TR-U-03 section
  const body = new Element('div');
  env.run('S.traceShow = "all"; S.traceQuery = "";');
  env.context.renderTraceReq(body, idx, null);
  assert.doesNotMatch(body.textContent, /TR-U-03/);
});

test('a function credited only with a high-level requirement does not meet its code obligation, and says so everywhere', () => {
  // as the view gives it: credited with nothing, the tag naming HLR-1 among
  // its links
  const hlrOnly = d => {
    const f = d.view.functions[0];
    f.requirements = [];
    f.edges = [2];
    Object.assign(d.report.obligations[19], { outcome: 'gap', reason: 'implements no active low-level requirement: HLR-1 (not a low-level requirement)' });
    f.counts = C({ gap: 1 });
  };
  // the code view: its lines are not green, its node says what is missing
  const p = codePage('0', { mutate: hlrOnly });
  const src = all(p.body, e => e.attrs.class === 't-src')[0];
  assert.deepEqual([2, 3, 4, 5].map(n => src.children[n - 1].attrs.class.includes('impl')), [false, false, false, false]);
  assert.match(p.body.textContent, /✗ implements no low-level requirement/);
  assert.match(p.body.textContent, /implements no active low-level requirement: HLR-1 \(not a low-level requirement\)/);
  // the list: among those that implement no requirement, as TR-U-03 counts
  const env = setup();
  withEvidence(env.run);
  const d = sample(); hlrOnly(d);
  env.context.__d = d;
  const idx = env.run('traceIndex(__d)');
  const list = new Element('div');
  env.context.traceFnList(list, idx, null, '');
  assert.match(list.textContent, /fno low-level requirementHLR-1/);
  assert.match(list.textContent, /2 of 2 analysed functions implement no requirement/);
  // the matrix: in the TR-U-03 section, its link shown and not called a gap
  const body = new Element('div');
  env.run('S.traceShow = "all"; S.traceQuery = "";');
  env.context.renderTraceReq(body, idx, null);
  const tb = all(body, e => e.tag === 'tbody')[0];
  const at = tb.children.findIndex(r => /^Analysed functions/.test(r.textContent));
  const fRow = tb.children[at + 1];
  assert.match(fRow.textContent, /^ffunction/);
  const pill = all(fRow.children[1], e => (e.attrs.class || '').startsWith('t-pill'))[0];
  assert.equal(pill.textContent, 'HLR-1');
  assert.equal(pill.attrs.class.split(' ')[1], 'o-none');
});

// ---- the review of T3 ----

test('a late answer to an earlier load never replaces a newer one', async () => {
  const env = setup();
  const answer = [];
  env.context.authJson = () => new Promise(res => answer.push(res));
  const first = env.run('traceLoad()');
  const second = env.run('traceLoad()');
  const older = sample(); older.sidecar = 'older.json';
  const newer = sample(); newer.sidecar = 'newer.json';
  answer[1](newer); await second;
  answer[0](older); await first;
  assert.equal(env.run('S.trace.data.sidecar'), 'newer.json');
});

test('a row with no obligation says so, and is not called satisfied', () => {
  const p = reqPage({ sel: 'LLR-2', mutate: d => {
    // a draft requirement: in force nowhere, so no obligation is its
    const row = d.view.rows.find(r => r.id === 'LLR-2');
    row.obligations = [];
    row.counts = C({});
    Object.assign(d.report.records.find(r => r.id === 'LLR-2'), { status: 'proposed', class: 'draft' });
  } });
  const detail = p.rows.find(r => r.attrs.class === 't-expand').textContent;
  assert.match(detail, /^No obligation · LLR-2 is proposed: it is not in force, and carries none/);
  assert.doesNotMatch(detail, /Satisfied/);
});

test('a case not in force and with no procedure is not drawn as a gap, and says what it is', () => {
  const p = codePage('0', { mutate: d => {
    d.report.records.push({ id: 'TC-9', kind: 'test-case', status: 'proposed', class: 'draft', category: 'normal', file: 'c.yaml', line: 1 });
    d.view.rows.find(r => r.id === 'LLR-1').cases.push(d.report.records.length - 1);
  } });
  const flow = all(p.body, e => e.attrs.class === 't-flow')[0];
  const tr = flow.children[0].children.find(r => r.textContent.startsWith('TC-9'));
  assert.match(tr.textContent, /^TC-9normal rangeproposed: not in force→no procedure implements it$/);
  const cells = all(tr, e => (e.attrs.class || '').startsWith('t-vcell'));
  assert.deepEqual(cells.map(c => c.attrs.class), ['t-vcell o-none', 't-vcell o-na']);
});

test('a case with no category says so, never "undefined"', () => {
  const p = reqPage({ mutate: d => { delete d.report.records.find(r => r.id === 'TC-1N').category; } });
  assert.match(cellText(p, 'LLR-1', 3), /TC-1N · no category/);
  assert.doesNotMatch(p.tbody.textContent, /undefined/);
  const env = setup();
  const d = sample(); delete d.report.records.find(r => r.id === 'TC-1N').category;
  env.context.__d = d;
  const idx = env.run('traceIndex(__d)');
  assert.match(env.context.tChain(idx, idx.v.rows[2]), /verified by TC-1N \(no category\)/);
});

test('a row opened by a link is shown whatever the filter, and says the filter would hide it', () => {
  const p = reqPage({ show: 'gap', sel: 'HLR-1' });
  const row = rowOf(p, 'HLR-1');
  assert.ok(row, 'shown');
  assert.match(row.textContent, /outside the filter/);
  assert.ok(!rowOf(p, 'SYS-1'), 'the others are still filtered');
  assert.doesNotMatch(rowOf(reqPage({ show: 'all', sel: 'HLR-1' }), 'HLR-1').textContent, /outside the filter/);
});

test('a parent of the wrong kind is named as such', () => {
  const p = reqPage({ mutate: d => {
    const hlr2 = d.view.rows.find(r => r.id === 'HLR-2');
    hlr2.up = [{ id: 'LLR-1', record: null }];
  } });
  assert.equal(cellText(p, 'HLR-2', 1), '↑LLR-1 · not a system requirementgap');
});

test('each mode keeps its own search across a switch of mode (the list\'s scroll is the browser check\'s)', () => {
  const env = setup();
  const side = new Element('div');
  env.context.document.querySelector = s => s === '#traceside' ? side : null;
  env.context.__d = sample();
  env.run('S.trace = { idx: traceIndex(__d) };');
  env.run(`renderTraceSide({ mode: 'req', sel: null })`);
  const search = all(side, e => e.attrs.id === 'traceSearch')[0];
  search.oninput({ target: { value: 'LLR-1' } });
  env.run(`renderTraceSide({ mode: 'code', sel: null })`);
  assert.equal(all(side, e => e.attrs.id === 'traceSearch')[0].attrs.value, '', 'the code view starts with its own search');
  assert.match(side.textContent, /ns::g/);
  env.run(`renderTraceSide({ mode: 'req', sel: null })`);
  assert.equal(all(side, e => e.attrs.id === 'traceSearch')[0].attrs.value, 'LLR-1', 'and the requirements view keeps its');
});

test('a function whose code obligation is not met is never drawn green', () => {
  const p = codePage('0', { mutate: d => {
    Object.assign(d.report.obligations[19], { outcome: 'notApplicable', reason: 'not required at level D' });
  } });
  const src = all(p.body, e => e.attrs.class === 't-src')[0];
  assert.deepEqual([2, 3, 4].map(n => src.children[n - 1].attrs.class.split(' ').includes('impl')), [false, false, false]);
});

test('a missing procedure or execution takes the colour of the obligation it leaves unmet', () => {
  const flowRow = (outcome, id) => {
    const p = codePage('0', { mutate: d => {
      d.report.records.push({ id, kind: 'test-case', status: 'approved', class: 'active', category: 'normal', file: 'c.yaml', line: 1 });
      d.report.obligations.push({ obligation: 'O-TC-TP', item: id, outcome, reason: outcome === 'gap' ? 'no procedure implements it' : 'not required at level D', fails: false });
      d.view.rows.find(r => r.id === 'LLR-1').cases.push(d.report.records.length - 1);
    } });
    const flow = all(p.body, e => e.attrs.class === 't-flow')[0];
    const tr = flow.children[0].children.find(r => r.textContent.startsWith(id));
    return all(tr, e => (e.attrs.class || '').startsWith('t-vcell')).map(c => c.attrs.class);
  };
  assert.deepEqual(flowRow('gap', 'TC-8'), ['t-vcell o-gap', 't-vcell o-gap']);
  assert.deepEqual(flowRow('notApplicable', 'TC-8'), ['t-vcell o-na', 't-vcell o-na']);
});

test('typing in a search filters as the words are typed, not as they stood when the page was drawn', () => {
  // the matrix: drawn with no words, then typed into, as a reader does
  const p = reqPage();
  const shown = () => p.tbody.children.map(r => r.attrs['data-id']).filter(Boolean);
  assert.equal(shown().length, 6);
  const box = all(p.body, e => e.attrs.id === 'traceQuery')[0];
  box.oninput({ target: { value: 'tc-1r' } });
  assert.deepEqual(shown(), ['LLR-1']);
  box.oninput({ target: { value: 'hlr' } });
  assert.deepEqual(shown(), ['HLR-1', 'HLR-2']);
  box.oninput({ target: { value: 'nothing-like-this' } });
  assert.match(p.tbody.textContent, /No row matches\./);
  box.oninput({ target: { value: '' } });
  assert.equal(shown().length, 6);
  // the sidebar's list, the same way
  const env = setup();
  const side = new Element('div');
  env.context.document.querySelector = s => s === '#traceside' ? side : null;
  env.context.__d = sample();
  env.run('S.trace = { idx: traceIndex(__d) };');
  env.run(`renderTraceSide({ mode: 'req', sel: null })`);
  const listed = () => all(side, e => e.attrs.class === 'fn-row t-srow').map(r => r.attrs['data-id']);
  assert.ok(listed().includes('HLR-2'));
  all(side, e => e.attrs.id === 'traceSearch')[0].oninput({ target: { value: 'llr-1' } });
  assert.deepEqual(listed(), ['LLR-1']);
});

// The review's fault-path question, on the sensor example's own numbers:
// process_reading, lines 9-14, LLR-1's tag on line 11 (the return into the
// safe state); the valid-reading test reached 9-10 and 13-14, the fault test
// 9-12 and 14.
// The trace links LLR-1 as the engine does for the sensor: its record
// names the function, and a tag of a project's own pattern places it on
// line 11. The evidence holds no tag (the ingest does not read that
// pattern; `evTags` gives it one): the trace's links decide. The per-test
// coverage is Monarch run r1's own profiles, unless `exports`: then each
// export carries the link the engine verified (`links` by test name, else
// solo's to generic run g-1 and the others' to Monarch run r1).
function sensorPage(opts = {}) {
  const env = setup();
  env.run(`S.ev = { files: [{ text: Array.from({ length: 16 }, (_, i) => 'line ' + (i + 1)),
      lines: Array.from({ length: 16 }, (_, i) => ({ count: i + 1 >= 9 && i + 1 <= 14 ? 1 : null })) }],
    functions: [{ id: 0, fileId: 0, lineStart: 9, lineEnd: 14, requirements: [], lineRequirements: ${JSON.stringify(opts.evTags || {})} }],
    tests: [{ name: 'valid', functions: [0], lines: { 0: [[9, 10], [13, 14]] } }, { name: 'fault', functions: [0], lines: { 0: [[9, 12], [14, 14]] } },
      { name: 'stray', functions: [0], lines: { 0: [[9, 10]] } }, { name: 'solo', functions: [0], lines: { 0: [[9, 11]] } }] };
    ${opts.exports ? `for (const t of S.ev.tests) t.execution = ${JSON.stringify(opts.links || {})}[t.name] || (t.name === 'solo' ? { adapter: 'generic', run: 'g-1', execution: 'e1', test: 'solo' } : { adapter: 'monarch', run: 'r1', execution: t.name, test: t.name });` : `S.ev.testResults = { sha256: 'r1', coverageProfiles: { directory: 'p', collected: 3, absent: 0, unreadable: 0 },
      tests: ['valid', 'fault', 'stray', 'solo'].map((id, k) => ({ id, coverage: { testRun: k, inAggregate: true } })) };`}
    ${opts.profilesOnly ? `S.ev.testResults = { sha256: 'r1', coverageProfiles: { directory: 'p', collected: 3, absent: 0, unreadable: 0 }, tests: [{ id: 'valid' }, { id: 'fault' }] };` : ''}`);
  if (opts.evJs) env.run(opts.evJs);
  if (opts.lens) env.run(`S.traceLens = { fn: 0, id: ${JSON.stringify(opts.lens)} };`);
  const d = sample();
  const f = d.view.functions[0];
  f.lines = [9, 14];
  f.requirements = ['LLR-1', 'LLR-2'];
  const at = (lines, whole) => ({ outcome: 'resolved', place: { file: 'a.c', function: 'f', functionId: 0, lines, whole } });
  d.report.edges[0].resolution = at([9, 14], true);
  d.report.edges.push(
    { requirement: 'LLR-1', role: 'implements', resolution: at([11, 11], false), source: { kind: 'tag', pattern: 'IMPLEMENTS: (\\S+)', file: 'a.c', line: 11 } },
    { requirement: 'LLR-2', role: 'implements', resolution: at([9, 14], true), source: { kind: 'yaml', claim: 'a.c::f', file: 'r.yaml', line: 20 } });
  f.edges = [0, 2, 3, 4];
  // what the server makes of those links (crates/trace view::claims_of)
  f.claims = { 'LLR-1': { lines: [11], how: { kind: 'tags', tags: [{ line: 11, at: 11 }] } },
    'LLR-2': { lines: [9, 10, 11, 12, 13, 14], how: { kind: 'record' } } };
  Object.assign(d.report.records.find(r => r.id === 'LLR-2'), { status: 'implemented', class: 'active' });
  d.report.executions = [
    { procedure: 'TP-1', adapter: 'monarch', test: 'fault', cases: ['TC-1R'], ended: 'pass', credit: 'credited', reason: 'passed', run: 'r1' },
    { procedure: 'TP-1', adapter: 'monarch', test: 'valid', cases: ['TC-1N'], ended: 'pass', credit: 'credited', reason: 'passed', run: 'r1' },
    { procedure: 'TP-1', adapter: 'monarch', test: 'ghost', cases: ['TC-1N'], ended: 'pass', credit: 'credited', reason: 'passed', run: 'r1' },
    { procedure: 'TP-1', adapter: 'monarch', test: 'stray', cases: ['TC-1R'], ended: 'pass', credit: 'credited', reason: 'passed', run: 'r1' },
    ...(opts.execs || []),
  ];
  d.view.rows.find(r => r.id === 'LLR-1').executions = [0, 2, 3];
  d.view.rows.find(r => r.id === 'LLR-2').executions = [1, ...(opts.execs || []).map((_, k) => 4 + k)];
  if (opts.mutate) opts.mutate(d);
  env.context.__d = d;
  const idx = env.run('traceIndex(__d)');
  const body = new Element('div');
  env.context.renderTraceCode(body, idx, '0');
  return { ...env, idx, body };
}

test('reach answers the fault-path question: each test against the lines the trace links its requirement to', () => {
  const p = sensorPage();
  const reach = all(p.body, e => e.attrs.class === 't-reach')[0];
  const rows = reach.children.map(e => e.textContent);
  const run = 'monarch · run r1';
  assert.deepEqual(rows, [
    'LLR-1 claims line 11 here: its tag on line 11',
    `fault${run}Test passed · 1/1 requirement line reached (line 11)`,
    `ghost${run}Test passed · reach not measured`,
    `stray${run}Test passed · 0/1 requirement line reached`,
    `valid${run}Test passed · 0/1 requirement line reached · verifies LLR-2`,
    'LLR-2 claims lines 9–14 here: its record names the function, and no tag places it',
    `valid${run}Test passed · 4/6 requirement lines reached (lines 9–10, 13–14)`,
    `fault${run}Test passed · 5/6 requirement lines reached (lines 9–12, 14) · verifies LLR-1`,
    `stray${run}Test passed · 2/6 requirement lines reached (lines 9–10) · verifies LLR-1`,
    'Other measured tests that reached this function',
    'solo reached lines 9–11; it verifies nothing this function is credited with',
    "Drawn only where a per-test measurement is bound to the execution: a Monarch run's own profile, or a collected run's export the engine verified as that execution's. Never inferred from the links above, nor from a test's name.",
  ]);
  // a tag only the evidence holds places nothing: the page shows the lines
  // the trace's links place (the server works them out; t3_view.rs tests
  // which links count), and works out none itself
  const stale = sensorPage({ evTags: { 13: ['LLR-1'] } });
  assert.equal(all(stale.body, e => e.attrs.class === 't-reach')[0].children[0].textContent, 'LLR-1 claims line 11 here: its tag on line 11');
  // each way a claim is placed is said
  const said = how => sensorPage().context.tClaimed({ claims: { X: { lines: [], how } } }, 'X').how;
  assert.equal(said({ kind: 'function' }), 'its tag on the function');
  assert.equal(said({ kind: 'tags', tags: [{ line: 11, at: 11 }, { line: 13, at: 13 }] }), 'its tags on lines 11, 13');
  assert.equal(said({ kind: 'tags', tags: [{ line: 13, at: 14 }] }), 'its tag on line 13, about line 14');
  assert.equal(sensorPage().context.tClaimed({}, 'X').how, 'the trace gives no lines for it here');
  // a test that verifies it and reaches every line it claims reads green,
  // one that verifies it and reaches none of them red; partial reach (LLR-2's
  // valid, 4 of 6) and another requirement's test are neither
  const marks = all(reach, e => e.attrs.class === 'ok' || e.attrs.class === 'unc').map(e => [e.attrs.class, e.textContent]);
  assert.deepEqual(marks, [['ok', '1/1 requirement line reached (line 11)'], ['unc', '0/1 requirement line reached']]);
});

test('choosing a requirement in reach marks exactly its lines in the source', () => {
  const before = sensorPage();
  const btn = all(before.body, e => (e.attrs.class || '').startsWith('ghost t-lens'))[0];
  assert.equal(btn.textContent, 'LLR-1');
  assert.equal(btn.attrs['aria-pressed'], 'false');
  (btn.listeners.click || btn.onclick)();
  assert.deepEqual(JSON.parse(JSON.stringify(before.run('S.traceLens'))), { fn: 0, id: 'LLR-1' });
  const p = sensorPage({ lens: 'LLR-1' });
  const src = all(p.body, e => e.attrs.class === 't-src')[0];
  const lensed = src.children.filter(r => r.attrs.class.split(' ').includes('lens')).map(r => +r.attrs['data-line']);
  assert.deepEqual(lensed, [11]);
  assert.match(all(p.body, e => e.attrs.class === 'pane-tools')[0].textContent, /lines LLR-1 claims/);
  assert.equal(all(p.body, e => (e.attrs.class || '').startsWith('ghost t-lens'))[0].attrs['aria-pressed'], 'true');
  // a lens on another function marks nothing here
  const other = sensorPage({ mutate: () => {}, lens: 'LLR-1' });
  other.run('S.traceLens = { fn: 1, id: "LLR-1" };');
  const body = new Element('div');
  other.context.renderTraceCode(body, other.idx, '0');
  assert.equal(all(body, e => e.attrs.class === 't-src')[0].children.filter(r => r.attrs.class.split(' ').includes('lens')).length, 0);
});

test('a skipped test is never counted as failed: the procedure says how each execution ended', () => {
  const p = codePage('0', { mutate: d => { Object.assign(d.report.executions[1], { ended: 'notRun', credit: 'gap', reason: 'not run' }); } });
  const flow = all(p.body, e => e.attrs.class === 't-flow')[0];
  const first = flow.children[0].children[0].textContent;
  assert.match(first, /TP-12 executions1 not run, 1 passed→/);
  assert.doesNotMatch(first, /failed/);
  // and the verification gap stays
  assert.match(flow.children[0].children[1].textContent, /NOT RUN✗ gap$/);
});

test('an invalid parent is shown with its reason in both views, earns no credit, and stops the climb', () => {
  // LLR-1 names SYS-1 directly: the view gives that parent no record
  const mutate = d => {
    d.report.records.find(r => r.id === 'LLR-1').parents = [{ id: 'SYS-1' }];
    d.view.rows.find(r => r.id === 'LLR-1').up = [{ id: 'SYS-1', record: null }];
  };
  const code = codePage('0', { mutate });
  const nodes = byClass(code.body, 't-node');
  assert.deepEqual(nodes.map(n => [n.children[0].textContent, n.attrs.class]),
    [['f', 't-node fn'], ['LLR-1', 't-node o-ok'], ['SYS-1', 't-node o-none'], ['HLR-1', 't-node o-none']]);
  assert.match(nodes[2].textContent, /no credit.*Named as a parent, which it is not: not a high-level requirement\./);
  const links = byClass(code.body, 't-link').map(l => l.textContent.replace(/\s+/g, ' ').trim());
  assert.deepEqual(links, ['↑ implements LLR-1\'s traceability.code (r.yaml:3)', '↑ names as its parent SYS-1, which gives no credit: not a high-level requirement']);
  assert.ok(!links.some(l => l.includes('decomposes')), 'nothing climbs through it');
  // the requirements view says the same of the same link
  const req = reqPage({ mutate });
  assert.equal(cellText(req, 'LLR-1', 1), '↑SYS-1 · not a high-level requirement');
  // beside a parent that counts, it is still not drawn as meeting O-LLR-UP
  const both = reqPage({ mutate: d => {
    d.report.records.find(r => r.id === 'LLR-1').parents = [{ id: 'HLR-1' }, { id: 'SYS-1' }];
    d.view.rows.find(r => r.id === 'LLR-1').up = [{ id: 'HLR-1', record: d.report.records.findIndex(r => r.id === 'HLR-1') }, { id: 'SYS-1', record: null }];
  } });
  const pills = all(rowOf(both, 'LLR-1').children[1], e => (e.attrs.class || '').startsWith('t-pill'));
  assert.deepEqual(pills.map(e => [e.textContent, e.attrs.class.split(' ')[1]]), [['HLR-1', 'o-ok'], ['SYS-1 · not a high-level requirement', 'o-none']]);
  const env = setup();
  const d = sample(); mutate(d); env.context.__d = d;
  const idx = env.run('traceIndex(__d)');
  const chain = env.context.tChain(idx, idx.v.rows[2]);
  assert.match(chain, /^LLR-1\n {2}LLR-1 names SYS-1 as a parent, which gives no credit: not a high-level requirement\n/);
});

test('a requirement verified by test and by analysis shows both obligations in its normal cell', () => {
  // O-REQ-OTHER is its own obligation beside O-REQ-NORMAL (#35 review)
  const req = reqPage({ mutate: d => {
    const llr = d.report.records.find(r => r.id === 'LLR-1');
    llr.verificationMethod = ['test', 'analysis'];
    d.report.obligations.push({ obligation: 'O-REQ-OTHER', item: 'LLR-1', outcome: 'gap', reason: 'no verified_by' });
  } });
  assert.match(cellText(req, 'LLR-1', 3), /by analysis$/);
});

test('a planned procedure under release is a gap, in the matrix and in the flow', () => {
  // O-TP-CASES and O-TP-RUN are gaps for a planned item under release
  // (crates/trace obligations.rs), and the page must not draw it as not
  // applicable (#35 review)
  const mutate = d => {
    Object.assign(d.report.records.find(r => r.id === 'TP-1'), { status: 'planned', class: 'planned' });
    for (const o of d.report.obligations) if (o.item === 'TP-1') Object.assign(o, { outcome: 'gap', reason: 'planned: a release baseline holds no planned item', fails: true });
  };
  const req = reqPage({ mutate });
  const tp = all(rowOf(req, 'LLR-1'), e => (e.attrs.class || '').startsWith('t-pill') && e.textContent.startsWith('TP-1'))[0];
  assert.equal(tp.textContent, 'TP-1 · planned');
  assert.ok(tp.attrs.class.split(' ').includes('o-gap'), tp.attrs.class);
  assert.match(tp.attrs.title, /a release baseline holds no planned item/);
  const env = setup();
  const d = sample(); mutate(d); env.context.__d = d;
  const idx = env.run('traceIndex(__d)');
  const flow = h => all(h, e => (e.attrs.class || '').startsWith('t-vcell') && e.textContent.startsWith('TP-1'))[0];
  const cell = flow({ children: [].concat(env.context.tFlow(idx, idx.v.rows[2])).filter(Boolean), attrs: {} });
  assert.ok(cell.attrs.class.split(' ').includes('o-gap'), cell.attrs.class);
});

test('a tag that resolves to no function is named by its file and line, not by the requirement', () => {
  const mutate = d => {
    d.report.edges.push({ requirement: 'LLR-1', role: 'implements', resolution: { outcome: 'outOfScope', reason: 't.c is excluded by [trace] exclude' }, source: { kind: 'tag', file: 't.c', line: 4 } });
    d.view.rows.find(r => r.id === 'LLR-1').code.push(d.report.edges.length - 1);
  };
  const req = reqPage({ mutate });
  assert.match(cellText(req, 'LLR-1', 2), /t\.c:4 · out of scope/);
  const env = setup();
  const d = sample(); mutate(d); env.context.__d = d;
  const idx = env.run('traceIndex(__d)');
  assert.match(env.context.tChain(idx, idx.v.rows[2]), /linked by t\.c:4, no credit: out of scope/);
});

test('the function list sorts by gaps, by place and by name, each its own order', () => {
  const env = setup();
  withEvidence(env.run);
  const d = sample();
  // ns::g first in the file and worse; f first by name
  Object.assign(d.view.functions[1], { lines: [1, 3] });
  d.view.functions[1].counts.gap = 3;
  Object.assign(d.view.functions[0], { lines: [5, 9] });
  env.context.__d = d;
  const idx = env.run('traceIndex(__d)');
  const order = sort => { env.run(`S.traceSort = ${JSON.stringify(sort)}`); const l = new Element('div'); env.context.traceFnList(l, idx, null, ''); return l.children.slice(1, 3).map(c => c.children[0].textContent); };
  assert.deepEqual(order('gaps'), ['ns::g', 'f']);
  assert.deepEqual(order('file'), ['ns::g', 'f']);
  assert.deepEqual(order('name'), ['f', 'ns::g']);
});

test('a requirement with no test case still says what of its verification is unmet or declared', () => {
  // HLR-2 is verified by review: no case, and O-REQ-OTHER declared (#35 review)
  const env = setup();
  const d = sample(); env.context.__d = d;
  const idx = env.run('traceIndex(__d)');
  const out = [].concat(env.context.tFlow(idx, idx.v.rows.find(r => r.id === 'HLR-2'))).filter(Boolean).map(e => e.textContent).join('\n');
  assert.match(out, /HLR-2 is verified by review, not by test cases\./);
  assert.match(out, /Declared · O-REQ-OTHER · HLR-2: verified by review: declared/);
});

test('a planned child under release is a gap, and a row with no child in force shows its own gap', () => {
  const p = reqPage({ mutate: d => {
    for (const o of d.report.obligations) if (o.item === 'LLR-2') Object.assign(o, { outcome: 'gap', reason: 'planned: a release baseline holds no planned item' });
  } });
  const kid = all(rowOf(p, 'HLR-1').children[2], e => (e.attrs.class || '').startsWith('t-pill') && e.textContent.startsWith('LLR-2'))[0];
  assert.ok(kid.attrs.class.split(' ').includes('o-gap'), kid.attrs.class);
  const lone = reqPage({ mutate: d => {
    Object.assign(d.report.records.find(r => r.id === 'LLR-1'), { status: 'draft', class: 'draft' });
    Object.assign(d.report.obligations.find(o => o.item === 'HLR-1' && o.obligation === 'O-HLR-DOWN'), { outcome: 'gap', reason: 'no active LLR' });
  } });
  assert.match(cellText(lone, 'HLR-1', 2), /^LLR-1 · draftLLR-2 · planned.*gap$/);
});

test('a reach dot on a line another entered function also holds is hollow and says so', () => {
  const env = setup();
  withEvidence(env.run);
  // t::n, the test bound to an execution, entered f and h, a function that
  // is not f's own and begins on f's line 2
  env.run(`S.ev.functions.push({ id: 3, name: 'h', fileId: 0, lineStart: 2, lineEnd: 8 }); S.ev.tests[0].functions = [0, 3];`);
  env.context.__d = sample();
  const idx = env.run('traceIndex(__d)');
  const body = new Element('div');
  env.context.renderTraceCode(body, idx, '0');
  const src = all(body, e => e.attrs.class === 't-src')[0];
  const dots = ln => all(src.children[ln - 1], e => e.attrs.class === 't-rdot').map(e => e.attrs.title);
  assert.deepEqual(dots(2), ['t::n hit this line, which h also holds and it entered too: not told apart']);
  assert.deepEqual(dots(1), ['t::n reached this line (measured)']);
  assert.deepEqual(dots(3), ['t::n hit this line, which h also holds and it entered too: not told apart']);
});

test('a developed-into cell of uncredited links alone still shows the row\'s own gap', () => {
  // HLR-1 with no child, and the tag naming it on f (crediting nothing)
  const p = reqPage({ mutate: d => {
    d.view.rows.find(r => r.id === 'HLR-1').down = [];
    Object.assign(d.report.obligations.find(o => o.item === 'HLR-1' && o.obligation === 'O-HLR-DOWN'), { outcome: 'gap', reason: 'no active LLR' });
  } });
  assert.match(cellText(p, 'HLR-1', 2), /^f · not low-levelgap$/);
});

test('a finding on an ambiguous tag above a function is among its findings', () => {
  const env = setup();
  withEvidence(env.run);
  const d = sample();
  d.report.edges.push({ requirement: 'LLR-1', role: 'implements', resolution: { outcome: 'ambiguous', candidates: [] }, source: { kind: 'tag', file: 'a.c', line: 10 } });
  d.view.functions[1].ambiguous = [d.report.edges.length - 1];
  d.report.findings = [{ code: 'TR-K-02', severity: 'error', file: 'a.c', line: 10, message: 'ambiguous' }];
  env.context.__d = d;
  env.context.__idx = env.run('traceIndex(__d)');
  assert.equal(env.run('tFindingsOf(__idx, __idx.v.functions[1]).length'), 1);
});

test('a verifies tag that is wrong in itself is drawn red, as an implements tag would be', () => {
  const p = sensorPage({ mutate: d => {
    d.report.edges.push({ requirement: 'NOPE-9', role: 'verifies', no_credit: 'it names no defined requirement', resolution: { outcome: 'resolved', place: { file: 'a.c', function: 'f', functionId: 0, lines: [12, 12], whole: false } }, source: { kind: 'tag', pattern: 'CHECKS (\\S+)', file: 'a.c', line: 12 } });
    d.view.functions[0].edges.push(d.report.edges.length - 1);
  } });
  const src = all(p.body, e => e.attrs.class === 't-src')[0];
  const chip = all(src.children[11], e => (e.attrs.class || '').startsWith('t-req'))[0];
  assert.equal(chip.attrs.class, 't-req bad');
  assert.ok(src.children[11].attrs.class.split(' ').includes('implbad'), src.children[11].attrs.class);
});

test('another measured test\'s hit on a line another function it entered holds is not counted as reached', () => {
  const env = setup();
  withEvidence(env.run);
  // smoke, bound to no execution, entered f and h, which is not f's own and
  // holds f's line 2 (#35 review)
  env.run(`S.ev.functions.push({ id: 3, name: 'h', fileId: 0, lineStart: 2, lineEnd: 8 }); S.ev.tests[1].functions = [0, 1, 3];`);
  env.context.__d = sample();
  const idx = env.run('traceIndex(__d)');
  const body = new Element('div');
  env.context.renderTraceCode(body, idx, '0');
  const row = all(body, e => (e.attrs.class || '') === 't-r t-in' && e.textContent.startsWith('smoke'))[0];
  assert.ok(row, 'smoke is listed');
  assert.doesNotMatch(row.textContent, /reached lines/);
  assert.match(row.textContent, /^smoke hit line 2, which h also holds and it entered too: not told apart; /);
});

test('a record of no known kind is named as such, not as "a null"', () => {
  const p = reqPage({ sel: 'X-1', mutate: d => { d.report.records.push({ id: 'X-1', kind: null, status: 'approved', class: 'active', file: 'r.yaml', line: 9 }); } });
  assert.match(p.body.textContent, /X-1 is not a requirement of this trace \(it is of no known kind, approved\)\./);
});

test('the copied chain gives every way up, each parent under its own parent, whatever the order', () => {
  for (const order of [['HLR-1', 'HLR-2'], ['HLR-2', 'HLR-1']]) {
    const env = setup();
    const d = sample();
    // HLR-2 under a second system requirement, SYS-2; LLR-1 under both HLRs
    d.report.records.push({ id: 'SYS-2', kind: 'system', status: 'approved', class: 'active', derived: false, file: 'r.yaml', line: 1, text: 'SYS-2 text' });
    const sys2 = d.report.records.length - 1;
    const hlr2 = d.view.rows.find(r => r.id === 'HLR-2');
    Object.assign(hlr2, { group: 'hierarchy', up: [{ id: 'SYS-2', record: sys2 }] });
    d.view.rows.push({ id: 'SYS-2', record: sys2, group: 'hierarchy', depth: 0, up: [], down: [], code: [], functions: [], cases: [], procedures: [], executions: [], obligations: [], counts: C({}) });
    const at = { 'HLR-1': 1, 'HLR-2': 8 };
    d.view.rows.find(r => r.id === 'LLR-1').up = order.map(id => ({ id, record: at[id] }));
    env.context.__d = d;
    const idx = env.run('traceIndex(__d)');
    const lines = env.context.tChain(idx, idx.v.rows[2]).split('\n');
    const paths = lines.filter(l => l.includes('→') && !l.startsWith(' '));
    assert.deepEqual([...paths].sort(), ['SYS-1 → HLR-1 → LLR-1', 'SYS-2 → HLR-2 → LLR-1'], `parents in the order ${order}`);
    // the code view draws the same tree: SYS-2 under HLR-2, not under HLR-1
    const body = new Element('div');
    env.run(`S.ev = { files: [{ text: ['a'] }], functions: [], tests: [] };`);
    env.context.renderTraceCode(body, idx, '0');
    const tree = all(body, e => e.attrs.class === 't-lvl').map(l => [+l.attrs['data-depth'], byClass(l, 't-node').map(n => n.children[0].textContent).join('')]).filter(([, n]) => n);
    const under = id => { const k = tree.findIndex(([, n]) => n === id); return tree.slice(k + 1).find(([dd]) => dd === tree[k][0] + 1); };
    assert.deepEqual(under('HLR-1'), [2, 'SYS-1']);
    assert.deepEqual(under('HLR-2'), [2, 'SYS-2']);
  }
});

test('a parent that does not count is named by one rule, at every level', () => {
  const env = setup();
  env.context.__d = sample();
  const idx = env.run('traceIndex(__d)');
  const why = (kind, u) => env.context.tParentWhy(idx, { kind }, u);
  assert.equal(why('low-level', { id: 'HLR-1', record: 1 }), null);
  assert.equal(why('low-level', { id: 'SYS-1', record: null }), 'not a high-level requirement');
  assert.equal(why('high-level', { id: 'LLR-1', record: null }), 'not a system requirement');
  assert.equal(why('system', { id: 'SYS-1', record: null }), 'a system requirement takes no parent');
  assert.equal(why('low-level', { id: 'NOPE', record: null }), 'no record');
});

test('leaving the trace page drops the marked requirement with the rest of its state', () => {
  const env = setup();
  env.run(`S.traceOpen = true; S.traceLens = { fn: 0, id: 'LLR-1' }; S.traceTop = 120; S.traceDrawn = 'code';`);
  try { env.run('leaveTrace()'); } catch (e) { /* the top bar is not drawn here; the state is reset first */ }
  assert.deepEqual(JSON.parse(JSON.stringify(env.run('[S.traceOpen, S.traceLens, S.traceTop, S.traceDrawn]'))), [false, null, null, null]);
});

test('a Monarch run that made profiles, with linked exports given instead, binds each by its link', () => {
  // the run recorded coverage_profiles, but the evidence's per-test coverage
  // is exports: no test carries a profile decision (#35 review), and each
  // export carries the execution the engine linked it to
  const execs = [{ procedure: 'TP-1', adapter: 'generic', test: 'solo', cases: ['TC-1N'], ended: 'pass', credit: 'credited', reason: 'passed', run: 'g-1' }];
  const rows = p => all(p.body, e => e.attrs.class === 't-reach')[0].children.map(e => e.textContent);
  const got = rows(sensorPage({ execs, exports: true, profilesOnly: true }));
  assert.ok(got.includes('faultmonarch · run r1Test passed · 1/1 requirement line reached (line 11)'), got.join('\n'));
  assert.ok(!got.some(r => /not of it/.test(r)), got.join('\n'));
  assert.ok(got.some(r => /^sologeneric · run g-1Test passed · \d+\/\d+/.test(r)), got.join('\n'));
});

test('a verifies tag in a function is shown as one, never as an implements link', () => {
  // a test's tag citing LLR-1 on line 12, resolved to the function; and an
  // ambiguous verifies tag naming LLR-3 (#35 review)
  const p = sensorPage({ mutate: d => {
    const at = { outcome: 'resolved', place: { file: 'a.c', function: 'f', functionId: 0, lines: [12, 12], whole: false } };
    d.report.edges.push({ requirement: 'LLR-1', role: 'verifies', resolution: at, source: { kind: 'tag', pattern: 'CHECKS (\\S+)', file: 'a.c', line: 12 } });
    d.report.edges.push({ requirement: 'LLR-3', role: 'verifies', resolution: { outcome: 'ambiguous', candidates: [] }, source: { kind: 'tag', pattern: 'CHECKS (\\S+)', file: 'a.c', line: 3 } });
    d.view.functions[0].edges.push(d.report.edges.length - 2);
    d.view.functions[0].ambiguous = [d.report.edges.length - 1];
  } });
  const src = all(p.body, e => e.attrs.class === 't-src')[0];
  const chips = all(src.children[11], e => (e.attrs.class || '').startsWith('t-req'));
  assert.equal(chips.length, 1);
  assert.ok(!/credited with implementing/.test(chips[0].attrs.title), chips[0].attrs.title);
  assert.ok(/a verifies tag/.test(chips[0].attrs.title), chips[0].attrs.title);
  assert.ok(!/the tag on line 12/.test(p.body.textContent), 'the implementation chain names only implements links');
  const head = all(p.body, e => e.attrs.class === 'fn-head')[0];
  assert.ok(!/LLR-3/.test(head.textContent), 'an ambiguous verifies tag is no uncredited implements link');
});

test('two tests of one name under two adapters are two tests: each keeps its own verdict and coverage', () => {
  // a generic test also named "fault" fails for LLR-2; Monarch's "fault"
  // passes for LLR-1, and the coverage here is Monarch run r1's own
  const execs = [{ procedure: 'TP-1', adapter: 'generic', test: 'fault', cases: ['TC-1N'], ended: 'fail', credit: 'gap', reason: 'failed', run: 'g-1' }];
  const rows = p => all(p.body, e => e.attrs.class === 't-reach')[0].children.map(e => e.textContent);
  const got = rows(sensorPage({ execs }));
  assert.ok(got.includes('faultmonarch · run r1Test passed · 1/1 requirement line reached (line 11)'), got.join('\n'));
  assert.ok(got.includes("faultgeneric · run g-1Test failed · reach not measured: this evidence's per-test coverage is Monarch run r1's, and this generic execution is not of it"), got.join('\n'));
  assert.ok(!got.some(r => /Test failed · \d+\/\d+/.test(r)), 'the failure never takes the Monarch test\'s coverage');
  assert.ok(!got.some(r => /^faultmonarch.*Test failed/.test(r)), 'nor does the pass take the failure');
  // an export is bound by the execution it is linked to, never by its
  // name: "fault"'s is Monarch r1's, so the generic "fault" has none
  const ex = rows(sensorPage({ execs, exports: true }));
  assert.ok(ex.includes('faultmonarch · run r1Test passed · 1/1 requirement line reached (line 11)'), ex.join('\n'));
  assert.ok(ex.includes('faultgeneric · run g-1Test failed · reach not measured: a coverage export carries its name, but nothing links it to this execution, so it is not used'), ex.join('\n'));
  assert.ok(ex.includes('validmonarch · run r1Test passed · 4/6 requirement lines reached (lines 9–10, 13–14)'), ex.join('\n'));
  // linked to the generic execution instead, it is that one's alone
  const gen = rows(sensorPage({ execs, exports: true, links: { fault: { adapter: 'generic', run: 'g-1', execution: 'e2', test: 'fault' } } }));
  assert.ok(gen.includes('faultgeneric · run g-1Test failed · 5/6 requirement lines reached (lines 9–12, 14)'), gen.join('\n'));
  assert.ok(gen.includes('faultmonarch · run r1Test passed · reach not measured: a coverage export carries its name, but nothing links it to this execution, so it is not used'), gen.join('\n'));
  // a Monarch execution of another run does not take this run's profiles
  const old = rows(sensorPage({ mutate: d => { d.report.executions[0].run = 'r0'; } }));
  assert.ok(old.includes("faultmonarch · run r0Test passed · reach not measured: this evidence's per-test coverage is Monarch run r1's, and this monarch execution is not of it"), old.join('\n'));
  // one adapter's test in two runs: the measurement is the run it is
  // linked to, and the other run's execution of that name takes none of it
  const twice = [1, 2].map(k => ({ procedure: 'TP-1', adapter: 'generic', test: 'solo', cases: ['TC-1N'], ended: 'pass', credit: 'credited', reason: 'passed', run: `g-${k}` }));
  const r2 = rows(sensorPage({ execs: twice, exports: true }));
  assert.ok(r2.some(r => r.startsWith('sologeneric · run g-1Test passed · ') && /requirement lines? reached/.test(r)), r2.join('\n'));
  assert.ok(r2.includes('sologeneric · run g-2Test passed · reach not measured: a coverage export carries its name, but nothing links it to this execution, so it is not used'), r2.join('\n'));
});

test('the copied chain gives each execution its run, how it ended, its credit, and why it gives none', () => {
  const env = setup();
  const d = sample();
  // a pass that gives no credit, beside one that does
  Object.assign(d.report.executions[1], { ended: 'pass', credit: 'gap', reason: 'passed', noCredit: 'old test version' });
  d.report.executions.push({ procedure: 'TP-1', adapter: 'junit', test: 't::w', cases: ['TC-1R'], ended: 'fail', credit: 'waived', reason: 'failed: off by one', run: 'ci-2', waived: { 'TC-1R': 'W-7' } });
  d.view.rows.find(r => r.id === 'LLR-1').executions.push(d.report.executions.length - 1);
  env.context.__d = d;
  const idx = env.run('traceIndex(__d)');
  const lines = env.context.tChain(idx, idx.v.rows[2]).split('\n');
  assert.ok(lines.includes('    t::n (generic, run ci-1): passed · credited'), lines.join('\n'));
  assert.ok(lines.includes('    t::r (generic, run ci-1): passed · no credit · old test version'), lines.join('\n'));
  assert.ok(lines.includes('    t::w (junit, run ci-2): failed · waived · by W-7'), lines.join('\n'));
  // and a failure says why where the engine says more than "failed"
  const env2 = setup();
  const d2 = sample();
  Object.assign(d2.report.executions[1], { reason: 'failed: assertion on line 4' });
  env2.context.__d = d2;
  const idx2 = env2.run('traceIndex(__d)');
  assert.ok(env2.context.tChain(idx2, idx2.v.rows[2]).split('\n').includes('    t::r (generic, run ci-1): failed · no credit · failed: assertion on line 4'));
});

test('a test reaches a function\'s lines only where its own export says it entered that function', () => {
  // g encloses f (f is a closure in it): g's own code may be on line 11
  const g = `S.ev.functions.push({ id: 1, name: 'g', fileId: 0, lineStart: 1, lineEnd: 16, requirements: [], lineRequirements: {} });`;
  const faultRow = p => all(p.body, e => e.attrs.class === 't-reach')[0].children.map(e => e.textContent).find(r => r.startsWith('fault'));
  // the profile shows g entered, and f not: the hit on line 11 is g's
  const gOnly = sensorPage({ evJs: g + `S.ev.tests.find(t => t.name === 'fault').functions = [1];` });
  assert.equal(faultRow(gOnly), 'faultmonarch · run r1Test passed · 0/1 requirement line reached; it never entered f');
  assert.doesNotMatch(all(gOnly.body, e => e.attrs.class === 'pane-tools')[0].textContent, /fault/, 'nor is a dot drawn for it in f');
  // both entered: line 11 cannot be told apart, and is not counted
  const both = sensorPage({ evJs: g + `S.ev.tests.find(t => t.name === 'fault').functions = [0, 1];` });
  assert.equal(faultRow(both), "faultmonarch · run r1Test passed · 0/1 requirement line reached; not told apart: line 11 is also g's, which it entered too");
  // f alone entered: its own hit
  assert.equal(faultRow(sensorPage({ evJs: g })), 'faultmonarch · run r1Test passed · 1/1 requirement line reached (line 11)');
  // a closure inside f is f's own code: entering it as well changes nothing
  const closure = `S.ev.functions.push({ id: 1, name: 'f::{closure#0}', fileId: 0, lineStart: 11, lineEnd: 11, requirements: [], lineRequirements: {} });
    S.ev.tests.find(t => t.name === 'fault').functions = [0, 1];`;
  assert.equal(faultRow(sensorPage({ evJs: closure })), 'faultmonarch · run r1Test passed · 1/1 requirement line reached (line 11)');
  // g claims line 11 for LLR-1 too: a hit by either is the requirement's
  const coClaim = sensorPage({ evJs: g + `S.ev.tests.find(t => t.name === 'fault').functions = [0, 1];`,
    mutate: d => { d.view.functions[1].claims = { 'LLR-1': { lines: [11], how: { kind: 'tags', tags: [{ line: 11, at: 11 }] } } }; } });
  assert.equal(faultRow(coClaim), 'faultmonarch · run r1Test passed · 1/1 requirement line reached (line 11)');
});

test('whose code a line is: the viewer\'s copy decides as crates/model/src/nesting.rs does', () => {
  const env = setup();
  const fn = (name, lines, cols) => ({ name, fileId: 0, lineStart: lines[0], lineEnd: lines[1], ...(cols ? { colStart: cols[0], colEnd: cols[1] } : {}) });
  // top-level consts are not on the context: ask the script for them
  const c = env.run('({ fnColocated, fnWithin, fnSameDecl })');
  // the cases of nesting.rs's own tests, one for one
  assert.ok(c.fnColocated(fn('int f<1>()', [2, 2], [27, 38]), fn('int f<2>()', [2, 2], [27, 38])));
  assert.ok(!c.fnColocated(fn('f', [1, 1]), fn('g', [1, 1])), 'without columns the same lines may hold different code');
  assert.ok(!c.fnColocated(fn('f', [1, 1], [1, 20]), fn('g', [1, 1], [22, 40])));
  const outer = fn('outer', [1, 6]);
  assert.ok(c.fnWithin(fn('outer::{closure#0}', [3, 5]), outer), 'strictly inside');
  assert.ok(c.fnWithin(fn('outer::{closure#0}', [3, 6]), outer), 'named, and ending on its last line');
  assert.ok(!c.fnWithin(fn('other', [3, 6]), outer), 'unnamed, sharing its last line');
  assert.ok(!c.fnWithin(fn('g', [1, 1]), fn('f', [1, 1])));
  assert.ok(!c.fnWithin(fn('f', [1, 1]), fn('g', [1, 1])));
  assert.ok(c.fnWithin(fn('g', [1, 1], [20, 30]), fn('f', [1, 1], [10, 40])));
  assert.ok(!c.fnWithin(fn('g', [1, 1], [20, 30]), fn('f', [1, 1], [1, 15])));
  assert.ok(c.fnSameDecl(fn('id', [1, 3]), fn('id', [1, 3])));
  assert.ok(!c.fnSameDecl(fn('f', [1, 1], [1, 9]), fn('g', [1, 1], [1, 9])));
});

test('an execution that did not run, or that no run of this build decides, takes no coverage of its name', () => {
  const execs = [
    { procedure: 'TP-1', adapter: 'generic', test: 'gone', cases: ['TC-1N'], ended: 'notRun', credit: 'gap', reason: 'absent from the run' },
    { procedure: 'TP-1', adapter: 'generic', test: 'elsewhere', cases: ['TC-1N'], ended: 'notChecked', credit: 'notChecked', reason: 'its result is not bound to the analysed build: its executable 1234 is not the analysed object' },
  ];
  // measurements linked to executions of those names in another run
  const link = test => JSON.stringify({ adapter: 'generic', run: 'g-0', execution: 'e1', test });
  const evJs = `S.ev.tests.push({ name: 'gone', functions: [0], lines: { 0: [[9, 14]] }, execution: ${link('gone')} }, { name: 'elsewhere', functions: [0], lines: { 0: [[9, 14]] }, execution: ${link('elsewhere')} });`;
  const rows = all(sensorPage({ execs, exports: true, evJs }).body, e => e.attrs.class === 't-reach')[0].children.map(e => e.textContent);
  assert.ok(rows.includes('gonegenericTest not run · reach not measured'), rows.join('\n'));
  assert.ok(rows.includes('elsewheregenericResult not checked · reach not measured: no run of the analysed build decides it'), rows.join('\n'));
  assert.ok(!rows.some(r => /^(gone|elsewhere).*requirement lines? reached/.test(r)), rows.join('\n'));
  // the exports stay in sight, apart, saying why they are not those tests'
  assert.ok(rows.includes('gone reached lines 9–14; the generic execution of that name is not bound to it: it did not run'), rows.join('\n'));
  assert.ok(rows.includes('elsewhere reached lines 9–14; the generic execution of that name is not bound to it: no run of the analysed build decides it'), rows.join('\n'));
  // and one that ran keeps its coverage
  assert.ok(rows.includes('validmonarch · run r1Test passed · 4/6 requirement lines reached (lines 9–10, 13–14)'), rows.join('\n'));
});
