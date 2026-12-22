// SPDX-License-Identifier: MIT OR Apache-2.0
// Run with: node --test ui/monarch_coverage.test.cjs
//
// A Monarch test's reach in the viewer's requirement panel (#20, #20
// review): scoped as the requirements matrix scopes a requirement, a
// function-level tag the function's instrumented lines, a line-level tag only
// its own lines, and none said as none.
const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');

class Element {
  constructor(tag, text = '') { this.tag = tag; this.children = []; this.attrs = {}; this.text = text; this.style = {}; }
  append(...c) { this.children.push(...c); }
  setAttribute(k, v) { this.attrs[k] = v; }
  addEventListener() {}
  get textContent() { return this.text + this.children.map(c => c.textContent).join(''); }
}

function setup(ev) {
  const context = vm.createContext({
    console: { error() {} }, URL, setTimeout, clearTimeout,
    localStorage: { getItem: () => null },
    document: { addEventListener() {}, getElementById: () => null, createElement: t => new Element(t), createTextNode: t => new Element('#text', t) },
  });
  const source = fs.readFileSync(`${__dirname}/app.js`, 'utf8');
  vm.runInContext(source.slice(0, source.lastIndexOf('\ninit().catch')), context);
  context.EV = ev;
  vm.runInContext('S.ev = EV;', context);
  return code => vm.runInContext(code, context);
}

// One file of 10 lines, all instrumented; f0 spans 1-5 and is tagged R1 as a
// whole; f1 spans 6-10 with only line 8 tagged R2.
const line = { count: 1 };
const ev = tests => ({
  files: [{ lines: Array(10).fill(line), text: Array(10).fill('x') }],
  functions: [
    { id: 0, fileId: 0, lineStart: 1, lineEnd: 5, requirements: ['R1'], lineRequirements: {} },
    { id: 1, fileId: 0, lineStart: 6, lineEnd: 10, requirements: [], lineRequirements: { 8: ['R2'] } },
  ],
  tests,
});
const tag = (run, id, coverage) => run(`coverageTag(${JSON.stringify({ coverage })}, ${JSON.stringify(id)})`);

test('a function-level tag: the test reached some of the function', () => {
  const run = setup(ev([{ id: 0, name: 't', functions: [0], lines: { 0: [[1, 2]] } }]));
  assert.match(tag(run, 'R1', { eligible: true, inAggregate: true, testRun: 0 }).textContent, /reached 2 of 5 line/);
});

test('a line-level tag: only its own line counts, not the whole function', () => {
  const run = setup(ev([{ id: 0, name: 't', functions: [1], lines: { 0: [[6, 7], [9, 10]] } }]));
  assert.match(tag(run, 'R2', { eligible: true, inAggregate: true, testRun: 0 }).textContent, /reached 0 of 1 line/);
  const hit = setup(ev([{ id: 0, name: 't', functions: [1], lines: { 0: [[8, 8]] } }]));
  assert.match(tag(hit, 'R2', { eligible: true, inAggregate: true, testRun: 0 }).textContent, /reached 1 of 1 line/);
});

test('no reach is said as none, never as attributed', () => {
  const run = setup(ev([{ id: 0, name: 't', functions: [], lines: {} }]));
  const t = tag(run, 'R1', { eligible: true, inAggregate: true, testRun: 0 }).textContent;
  assert.match(t, /reached 0 of 5 line/);
  assert.doesNotMatch(t, /coverage attributed/);
});

test('a profile not attributed says why, in what Monarch established', () => {
  const run = setup(ev([]));
  const t = tag(run, 'R1', { eligible: false, inAggregate: true, reason: 'fork-free-not-established' }).textContent;
  assert.match(t, /did not establish that no fork occurred/);
  assert.doesNotMatch(t, /forked/);
});

test('a hit on a line another function shares is the requirement\'s only where its own code ran there', () => {
  // f (claims R1) and g written on one line, without columns
  const one = (entered, gReq) => setup({ files: [{ text: ['int f(void){return 1;} int g(void){return 2;}'], lines: [{ count: 1 }] }],
    functions: [{ id: 0, name: 'f', fileId: 0, lineStart: 1, lineEnd: 1, requirements: ['R1'], lineRequirements: {} },
      { id: 1, name: 'g', fileId: 0, lineStart: 1, lineEnd: 1, requirements: gReq ? ['R1'] : [], lineRequirements: {} }],
    tests: [{ id: 0, name: 't', functions: entered, lines: { 0: [[1, 1]] } }] });
  const said = (entered, gReq) => tag(one(entered, gReq), 'R1', { eligible: true, inAggregate: true, testRun: 0 }).textContent;
  assert.match(said([1]), /reached 0 of 1 line\(s\) this requirement claims$/, 'only g ran: the hit is g\'s');
  assert.match(said([0, 1]), /reached 0 of 1 line\(s\) this requirement claims; lines it hit that g also holds, which it entered too, are not told apart and not counted$/);
  assert.match(said([0]), /reached 1 of 1 line/);
  // g claims the line for R1 too: a hit by either is the requirement's
  assert.match(said([0, 1], true), /reached 1 of 1 line\(s\) this requirement claims$/);
});

// Ownership contract draft 3, O-15: the panel reads the same not-measured
// state as the report. Part of the requirement's code left out of the
// measurement: never shown complete. All of it left out: said not measured,
// never "no code here claims this requirement".
const withheld = (e, reqs) => ({ ...e, provenance: { unmeasuredFunctions: [{ name: 'sensor.c:limit', files: ['a/sensor.c'], ownersKnown: true, requirements: reqs, reason: 'two functions share one profile name' }] } });

test('a requirement part of whose code was left out of the measurement is never shown complete', () => {
  const run = setup(withheld(ev([{ id: 0, name: 't', functions: [0], lines: { 0: [[1, 5]] } }]), ['R1']));
  const t = tag(run, 'R1', { eligible: true, inAggregate: true, testRun: 0 });
  assert.match(t.textContent, /reached 5 of 5 line/);
  assert.match(t.textContent, /part.*not measured/);
  assert.ok(!String(t.attrs.class).split(' ').includes('ok'), t.attrs.class);
});

test('a requirement whose code was all left out of the measurement is said not measured', () => {
  const run = setup(withheld(ev([{ id: 0, name: 't', functions: [0], lines: { 0: [[1, 5]] } }]), ['R3']));
  const t = tag(run, 'R3', { eligible: true, inAggregate: true, testRun: 0 });
  assert.match(t.textContent, /not measured/);
  assert.doesNotMatch(t.textContent, /no code here claims/);
});
