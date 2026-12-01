// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj
// Run with: node --test ui/source_copies.test.cjs
//
// A generic function compiled once per set of parameters: the source pane's
// line counts are the sum over every copy unless the reader chooses the
// selected copy's own, which is what the object code beside it was projected
// from. A line one copy ran is green in the sum and red for a copy that never
// ran it.
const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');

function setup(ev) {
  const context = vm.createContext({
    console: { error() {} }, URL, setTimeout, clearTimeout,
    localStorage: { getItem: () => null },
    document: { addEventListener() {}, getElementById: () => null, createElement: () => ({}), createTextNode: () => ({}) },
  });
  const source = fs.readFileSync(`${__dirname}/app.js`, 'utf8');
  vm.runInContext(source.slice(0, source.lastIndexOf('\ninit().catch')), context);
  context.EV = ev;
  vm.runInContext("S.ev = EV; S.mode = 'projected';", context);
  // each function's object fingerprint, as ingest records it; and a saved
  // review stamped with its function's, as the server does on write
  vm.runInContext(`for (const g of S.ev.functions) if (g.objectFingerprint === undefined) g.objectFingerprint = 'fp' + g.id;
    function stamped(entries) { const m = new Map(entries); for (const [k, r] of m) { const g = s2oOwner(k); if (g && r.object === undefined) r.object = g.objectFingerprint; } return m; }`, context);
  return code => vm.runInContext(code, context);
}

// Lines 1-4 of one file; two copies of the function over lines 2-4. Copy A
// ran line 3, copy B did not; the file's count is their sum. Line 1 is a
// comment above the function. A third function elsewhere is not a copy.
// Copy B's line 2 has a branch it took only one way, which copy A took both
// ways. `f::<_>` is LLVM's record of the generic definition itself: no object
// code, so not a compiled copy.
const ev = {
  files: [{ lines: [{ count: null }, { count: 2 }, { count: 1 }, { count: 2 }], text: ['// doc', 'fn f() {', '  x', '}'] }],
  functions: [
    { id: 0, name: 'f::<A>', fileId: 0, lineStart: 2, lineEnd: 4, colStart: 1, colEnd: 2, ownLines: [1, 1, 1], object: {}, branches: [{ line: 2, col: 1, trueCount: 1, falseCount: 1 }], decisions: [] },
    { id: 1, name: 'f::<B>', fileId: 0, lineStart: 2, lineEnd: 4, colStart: 1, colEnd: 2, ownLines: [1, 0, 1], object: {}, branches: [{ line: 2, col: 1, trueCount: 1, falseCount: 0 }], decisions: [] },
    { id: 2, name: 'g', fileId: 0, lineStart: 1, lineEnd: 4, colStart: 1, colEnd: 2, ownLines: [null, 1, 1, 1], object: {}, branches: [], decisions: [] },
    { id: 3, name: 'f::<_>', fileId: 0, lineStart: 2, lineEnd: 4, colStart: 1, colEnd: 2, ownLines: [0, 0, 0], branches: [], decisions: [] },
  ],
};

test('the other compiled copies are the same source range, not every function in the file', () => {
  const run = setup(ev);
  assert.deepEqual(JSON.parse(run('JSON.stringify(otherCopies(S.ev.functions[1]).map(g => g.id))')), [0]);
  assert.deepEqual(JSON.parse(run('JSON.stringify(otherCopies(S.ev.functions[2]).map(g => g.id))')), []);
});

test("a function opens on its own copy's counts unless the reader chose the sum", () => {
  assert.equal(setup(ev)('S.copyCounts'), 'this');
});

test("the generic definition's own record, with no object code, is not a compiled copy", () => {
  const run = setup(ev);
  assert.deepEqual(JSON.parse(run('JSON.stringify(otherCopies(S.ev.functions[0]).map(g => g.id))')), [1]);
  assert.deepEqual(JSON.parse(run('JSON.stringify(otherCopies(S.ev.functions[3]).map(g => g.id))')), [0, 1]);
});

test("a line is partly covered by this copy's own branch outcomes, not another copy's", () => {
  const run = setup(ev);
  assert.equal(run('JSON.stringify(copyLine(S.ev.functions[1], 2, true))'), JSON.stringify({ cnt: 1, stt: 'part' }));
  assert.equal(run('JSON.stringify(copyLine(S.ev.functions[0], 2, true))'), JSON.stringify({ cnt: 1, stt: 'cov' }));
});

test('summed over all copies, a line one copy ran is covered', () => {
  const run = setup(ev);
  assert.equal(run('JSON.stringify(copyLine(S.ev.functions[1], 3, false))'), JSON.stringify({ cnt: 1, stt: 'cov' }));
});

test("this copy's own counts: a line it never ran is uncovered, as its object code is", () => {
  const run = setup(ev);
  // copy A ran it, so the source line is covered: a miss of this copy only
  assert.equal(run('JSON.stringify(copyLine(S.ev.functions[1], 3, true))'), JSON.stringify({ cnt: 0, stt: 'unc', copyOnly: true }));
  assert.equal(run('JSON.stringify(copyLine(S.ev.functions[0], 3, true))'), JSON.stringify({ cnt: 1, stt: 'cov' }));
});

test('a line outside the copy, such as its doc comment, has no count of its own', () => {
  const run = setup(ev);
  assert.equal(run('JSON.stringify(copyLine(S.ev.functions[1], 1, true))'), JSON.stringify({ cnt: null, stt: 'none' }));
});

// The function search: a compiler's spelling of a generic name has spaces and
// angle brackets where a reader does not type them; each word must match.
test('the function search ignores spaces and angle brackets, and needs every word', () => {
  const run = setup({
    files: [{ display: 'crates/afdx-es/src/config.rs', lines: [], text: [] }],
    functions: [
      { id: 0, name: '<afdx_es::config::EsConfig<1, 0>>::new::<8, 4>', fileId: 0 },
      { id: 1, name: '<afdx_es::config::EsConfig<0, 0>>::new::<4, 4>', fileId: 0 },
    ],
  });
  const hits = q => JSON.parse(run(`JSON.stringify(S.ev.functions.filter(f => fnMatches(f, ${JSON.stringify(q)})).map(f => f.id))`));
  assert.deepEqual(hits('EsConfig<1,0>::new::<8,4>'.toLowerCase()), [0]);
  assert.deepEqual(hits('esconfig<1, 0> new'), [0]);
  assert.deepEqual(hits('esconfig new'), [0, 1]);
  assert.deepEqual(hits('config.rs <4,4>'), [1]);
  assert.deepEqual(hits('esconfig nothere'), []);
  assert.deepEqual(hits(''), [0, 1]);
});

// #22 review. A copy whose only other copy has no object code still shows
// its own counts; a line-level justification, keyed by file and line, is not
// read for a line only this copy missed; another function that merely shares
// the lines is not a copy; the definition's record is counted out of the
// copies everywhere; a partly covered line names this copy's own outcomes.
const review = () => ({
  files: [{ display: 'a.rs', lines: [{ count: 3 }, { count: 0 }], text: ['  run()', '  never()'] }],
  functions: [
    // the selected copy, which never ran line 1
    { id: 0, name: '<a::C<1>>::f::<2>', fileId: 0, lineStart: 1, lineEnd: 2, colStart: 1, colEnd: 2, ownLines: [0, 0], object: {}, branches: [{ line: 1, col: 3, trueCount: 0, falseCount: 2 }], decisions: [] },
    // the specialization that ran it, with no matched object code
    { id: 1, name: '<a::C<2>>::f::<2>', fileId: 0, lineStart: 1, lineEnd: 2, colStart: 1, colEnd: 2, ownLines: [3, 0], branches: [{ line: 1, col: 3, trueCount: 2, falseCount: 0 }], decisions: [] },
    // the generic definition's own record
    { id: 2, name: '<a::C<_>>::f::<_>', fileId: 0, lineStart: 1, lineEnd: 2, colStart: 1, colEnd: 2, ownLines: [0, 0], branches: [], decisions: [] },
    // a second copy with object code
    { id: 3, name: '<a::C<3>>::f::<2>', fileId: 0, lineStart: 1, lineEnd: 2, colStart: 1, colEnd: 2, ownLines: [0, 0], object: {}, branches: [], decisions: [] },
    // an unrelated function on the same lines
    { id: 4, name: 'a::other', fileId: 0, lineStart: 1, lineEnd: 2, colStart: 1, colEnd: 2, ownLines: [0, 0], object: {}, branches: [], decisions: [] },
  ],
});

test('a copy with counts of its own shows them, whether or not another copy has object code', () => {
  const run = setup(review());
  assert.equal(run('ownCounts(S.ev.functions[0])'), true);
  assert.equal(run('JSON.stringify(copyLine(S.ev.functions[0], 1, ownCounts(S.ev.functions[0])))'), JSON.stringify({ cnt: 0, stt: 'unc', copyOnly: true }));
  // the definition's record opens on the sum
  assert.equal(run('ownCounts(S.ev.functions[2])'), false);
  // the sum, when the reader asks for it
  assert.equal(run("S.copyCounts = 'all'; ownCounts(S.ev.functions[0])"), false);
});

test('a line-level justification is not read for a line only this copy missed', () => {
  const run = setup(review());
  run("S.res = stamped([[lineKey(0, 1), { author: 'r' }], [lineKey(0, 2), { author: 'r' }]]);");
  // line 1 ran in another copy: uncovered for this copy, and no justification applies
  assert.equal(run('JSON.stringify(copyLine(S.ev.functions[0], 1, true))'), JSON.stringify({ cnt: 0, stt: 'unc', copyOnly: true }));
  assert.equal(run('JSON.stringify(copyLine(S.ev.functions[3], 1, true))'), JSON.stringify({ cnt: 0, stt: 'unc', copyOnly: true }));
  // line 2 ran in no copy: a source-level miss, which the justification covers
  assert.equal(run('JSON.stringify(copyLine(S.ev.functions[0], 2, true))'), JSON.stringify({ cnt: 0, stt: 'jus' }));
});

test('copies share a function identity, not only a source range, and the definition is not one', () => {
  const run = setup(review());
  assert.equal(run("genericIdentity('<a::EsConfig<0, 0>>::new::<4, 4>')"), '<a::EsConfig<>>::new::<>');
  assert.equal(run("genericIdentity('<a::EsConfig<_, _>>::new::<_, _>')"), '<a::EsConfig<>>::new::<>');
  assert.equal(run("genericIdentity('Foo::operator<')"), 'Foo::operator<');
  // every specialization, whether or not its object code was matched
  assert.deepEqual(JSON.parse(run('JSON.stringify(otherCopies(S.ev.functions[0]).map(g => g.id))')), [1, 3]);
  // from the definition's record: the three specializations, itself not counted
  assert.deepEqual(JSON.parse(run('JSON.stringify(otherCopies(S.ev.functions[2]).map(g => g.id))')), [0, 1, 3]);
  assert.deepEqual(JSON.parse(run('JSON.stringify(otherCopies(S.ev.functions[4]).map(g => g.id))')), []);
});

test("a partly covered line's explanation names the selected copy's own untaken outcome", () => {
  const run = setup(review());
  const mine = run('partialWhy(0, 1, S.ev.functions[0])');
  const all = run('partialWhy(0, 1)');
  assert.match(mine, /never happened/);
  assert.ok(all.length > mine.length, 'the file-wide explanation also names the other copy\'s outcome');
});

// #22 second review. A specialization whose object code was not matched is
// a copy with counts of its own, not the definition's record; the definition
// is told by its name. C++ instantiations of one template are copies of each
// other although their names carry the substituted types.
test('a specialization without matched object code is a copy with its own counts', () => {
  const run = setup(review());
  assert.equal(run('isDefinitionRecord(S.ev.functions[1])'), false);
  assert.equal(run('isDefinitionRecord(S.ev.functions[2])'), true);
  assert.equal(run('ownCounts(S.ev.functions[1])'), true);
  // its own count (3), not the file's -- partly covered, by its own branch
  // taken one way -- and the line it alone ran is found from the others
  assert.equal(run('JSON.stringify(copyLine(S.ev.functions[1], 1, true))'), JSON.stringify({ cnt: 3, stt: 'part' }));
  const ran = run('JSON.stringify(otherCopies(S.ev.functions[0]).filter(g => (g.ownLines[1 - g.lineStart] || 0) > 0).map(g => g.id))');
  assert.deepEqual(JSON.parse(ran), [1]);
});

test('C++ instantiations of one template are copies; an unrelated function on the lines is not', () => {
  const run = setup({
    files: [{ display: 'util.hpp', lines: [], text: [] }],
    functions: [
      { id: 0, name: 'int flight::scale_by<int>(int, int, int)', fileId: 0, lineStart: 19, lineEnd: 24, colStart: 31, colEnd: 2, ownLines: [1], object: {} },
      { id: 1, name: 'short flight::scale_by<short>(short, short, short)', fileId: 0, lineStart: 19, lineEnd: 24, colStart: 31, colEnd: 2, ownLines: [1], object: {} },
      { id: 2, name: 'int flight::other(int)', fileId: 0, lineStart: 19, lineEnd: 24, colStart: 31, colEnd: 2, ownLines: [1], object: {} },
      { id: 3, name: 'std::vector<int> flight::Foo::operator()(int) const', fileId: 0, lineStart: 30, lineEnd: 31, colStart: 1, colEnd: 2, ownLines: [1], object: {} },
    ],
  });
  assert.equal(run("genericIdentity('int flight::scale_by<int>(int, int, int)')"), 'flight::scale_by<>(T,T,T)');
  assert.equal(run("genericIdentity('short flight::scale_by<short>(short, short, short)')"), 'flight::scale_by<>(T,T,T)');
  assert.equal(run("genericIdentity('std::vector<int> flight::Foo::apply<int>(int) const')"), 'flight::Foo::apply<>(T)');
  assert.deepEqual(JSON.parse(run('JSON.stringify(otherCopies(S.ev.functions[0]).map(g => g.id))')), [1]);
  assert.deepEqual(JSON.parse(run('JSON.stringify(otherCopies(S.ev.functions[2]).map(g => g.id))')), []);
});

// #22 third review. A Rust tuple argument is not a C++ parameter list; C++
// overloads that are not template instances stay apart, including when only
// a return type has template arguments.
test('a Rust tuple specialization is a copy of the others', () => {
  const run = setup({
    files: [{ display: 'lib.rs', lines: [], text: [] }],
    functions: [
      { id: 0, name: 'demo::f::<u16>', fileId: 0, lineStart: 5, lineEnd: 9, colStart: 1, colEnd: 2, ownLines: [1], object: {} },
      { id: 1, name: 'demo::f::<(u8, u8)>', fileId: 0, lineStart: 5, lineEnd: 9, colStart: 1, colEnd: 2, ownLines: [1], object: {} },
    ],
  });
  assert.equal(run("genericIdentity('demo::f::<(u8, u8)>')"), 'demo::f::<>');
  assert.deepEqual(JSON.parse(run('JSON.stringify(otherCopies(S.ev.functions[1]).map(g => g.id))')), [0]);
  assert.deepEqual(JSON.parse(run('JSON.stringify(otherCopies(S.ev.functions[0]).map(g => g.id))')), [1]);
});

test('C++ overloads that are not template instances are not copies', () => {
  const run = setup({
    files: [{ display: 'step.cpp', lines: [], text: [] }],
    functions: [
      { id: 0, name: 'flight::step(int)', fileId: 0, lineStart: 3, lineEnd: 3, colStart: 1, colEnd: 2, ownLines: [1], object: {} },
      { id: 1, name: 'flight::step(double)', fileId: 0, lineStart: 3, lineEnd: 3, colStart: 1, colEnd: 2, ownLines: [1], object: {} },
      { id: 2, name: 'std::vector<int> flight::g(int)', fileId: 0, lineStart: 4, lineEnd: 4, colStart: 1, colEnd: 2, ownLines: [1], object: {} },
      { id: 3, name: 'std::vector<int> flight::g(double)', fileId: 0, lineStart: 4, lineEnd: 4, colStart: 1, colEnd: 2, ownLines: [1], object: {} },
    ],
  });
  for (const id of [0, 1, 2, 3]) assert.deepEqual(JSON.parse(run(`JSON.stringify(otherCopies(S.ev.functions[${id}]).map(g => g.id))`)), []);
});

// #22 fourth review. Two C++ template declarations on one line with the
// same number of parameters stay apart by the shape of their parameters; a
// Rust function-pointer argument's arrow does not close the argument list.
test('same-line template overloads of one arity stay apart by their declaration shape', () => {
  const run = setup({
    files: [{ display: 'step.hpp', lines: [], text: [] }],
    functions: [
      { id: 0, name: 'void flight::step<int>(int)', fileId: 0, lineStart: 7, lineEnd: 7, colStart: 30, colEnd: 40, ownLines: [1], object: {} },
      { id: 1, name: 'void flight::step<int>(int*)', fileId: 0, lineStart: 7, lineEnd: 7, colStart: 70, colEnd: 80, ownLines: [0], object: {} },
      { id: 2, name: 'void flight::step<short>(short)', fileId: 0, lineStart: 7, lineEnd: 7, colStart: 30, colEnd: 40, ownLines: [0], object: {} },
    ],
  });
  assert.equal(run("genericIdentity('void flight::step<int>(int*)')"), 'flight::step<>(T*)');
  // the pointer overload has no copy here; the value overload's other instance does
  assert.deepEqual(JSON.parse(run('JSON.stringify(otherCopies(S.ev.functions[1]).map(g => g.id))')), []);
  assert.deepEqual(JSON.parse(run('JSON.stringify(otherCopies(S.ev.functions[0]).map(g => g.id))')), [2]);
});

test('a Rust function-pointer specialization is a copy of the others', () => {
  const run = setup({
    files: [{ display: 'lib.rs', lines: [], text: [] }],
    functions: [
      { id: 0, name: 'demo::f::<u16>', fileId: 0, lineStart: 5, lineEnd: 9, colStart: 1, colEnd: 2, ownLines: [1], object: {} },
      { id: 1, name: 'demo::f::<fn(u8) -> u16>', fileId: 0, lineStart: 5, lineEnd: 9, colStart: 1, colEnd: 2, ownLines: [1], object: {} },
    ],
  });
  assert.equal(run("genericIdentity('demo::f::<fn(u8) -> u16>')"), 'demo::f::<>');
  assert.deepEqual(JSON.parse(run('JSON.stringify(otherCopies(S.ev.functions[1]).map(g => g.id))')), [0]);
  assert.deepEqual(JSON.parse(run('JSON.stringify(otherCopies(S.ev.functions[0]).map(g => g.id))')), [1]);
});

// #22 fifth review. Two C++ declarations on one line whose names reduce
// alike (`step(A, B)` and `step(B, A)` at <int, double>) are told apart by
// the columns the evidence records; without columns a C++ copy is not
// claimed at all, while a Rust one, which cannot be overloaded, still is.
test('same-line C++ declarations whose names reduce alike are apart by their columns', () => {
  const run = setup({
    files: [{ display: 'step.hpp', lines: [], text: [] }],
    functions: [
      { id: 0, name: 'void step<int, double>(int, double)', fileId: 0, lineStart: 1, lineEnd: 1, colStart: 40, colEnd: 60, ownLines: [1], object: {} },
      { id: 1, name: 'void step<int, double>(double, int)', fileId: 0, lineStart: 1, lineEnd: 1, colStart: 90, colEnd: 110, ownLines: [0], object: {} },
    ],
  });
  assert.equal(run("genericIdentity(S.ev.functions[0].name)"), run("genericIdentity(S.ev.functions[1].name)"));
  assert.deepEqual(JSON.parse(run('JSON.stringify(otherCopies(S.ev.functions[1]).map(g => g.id))')), []);
  assert.deepEqual(JSON.parse(run('JSON.stringify(otherCopies(S.ev.functions[0]).map(g => g.id))')), []);
});

test('without columns no copy is claimed, C++ or Rust; a placed and an unplaced record are not matched', () => {
  const run = setup({
    files: [{ display: 'x', lines: [], text: [] }],
    functions: [
      { id: 0, name: 'int flight::scale_by<int>(int, int, int)', fileId: 0, lineStart: 19, lineEnd: 24, ownLines: [1], object: {} },
      { id: 1, name: 'short flight::scale_by<short>(short, short, short)', fileId: 0, lineStart: 19, lineEnd: 24, ownLines: [1], object: {} },
      { id: 2, name: 'demo::f::<u16>', fileId: 0, lineStart: 5, lineEnd: 9, ownLines: [1], object: {} },
      { id: 3, name: 'demo::f::<u8>', fileId: 0, lineStart: 5, lineEnd: 9, ownLines: [1], object: {} },
      { id: 4, name: 'demo::f::<u32>', fileId: 0, lineStart: 5, lineEnd: 9, colStart: 1, colEnd: 2, ownLines: [1], object: {} },
    ],
  });
  assert.deepEqual(JSON.parse(run('JSON.stringify(otherCopies(S.ev.functions[0]).map(g => g.id))')), []);
  // the reviewer's two same-line Rust method bodies are just as indistinguishable
  assert.deepEqual(JSON.parse(run('JSON.stringify(otherCopies(S.ev.functions[2]).map(g => g.id))')), []);
  assert.deepEqual(JSON.parse(run('JSON.stringify(otherCopies(S.ev.functions[4]).map(g => g.id))')), []);
});

test('two functions a macro expanded at one place are not copies, though their positions agree', () => {
  const run = setup({
    files: [{ display: 'x.rs', lines: [], text: [] }],
    functions: [
      { id: 0, name: '<demo::X as core::fmt::Debug>::fmt', fileId: 0, lineStart: 3, lineEnd: 3, colStart: 10, colEnd: 15, ownLines: [1], object: {} },
      { id: 1, name: '<demo::X as core::clone::Clone>::clone', fileId: 0, lineStart: 3, lineEnd: 3, colStart: 10, colEnd: 15, ownLines: [1], object: {} },
    ],
  });
  assert.deepEqual(JSON.parse(run('JSON.stringify(otherCopies(S.ev.functions[0]).map(g => g.id))')), []);
});

// #22 sixth review. Two same-line C++ declarations of one demangled name are
// told apart by their review key -- one review is not read as the other's,
// and a name-only review is honoured for neither -- and are not offered as
// copies of one function in two translation units.
test("a source-to-object review is keyed by declaration where two functions share a name", () => {
  const run = setup({
    files: [{ display: 'case.cpp', lines: [], text: [], functionIds: [0, 1, 2] }],
    functions: [
      { id: 0, name: 'step<int>(int)', mangled: '_Z4stepIiEvT_', fileId: 0, lineStart: 1, lineEnd: 1, colStart: 52, colEnd: 63 },
      { id: 1, name: 'step<int>(int)', mangled: '_Z4stepIiEvi', fileId: 0, lineStart: 1, lineEnd: 1, colStart: 132, colEnd: 143 },
      { id: 2, name: 'other()', mangled: '_Z5otherv', fileId: 0, lineStart: 3, lineEnd: 3, colStart: 1, colEnd: 9 },
    ],
  });
  // every function is keyed by what was compiled, its name shared or not
  assert.equal(run('s2oKey(S.ev.functions[2])'), `s2o:other()|sym:_Z5otherv|case.cpp|h:${'cbf29ce484222325'}`);
  assert.equal(run('s2oKey(S.ev.functions[0])'), `s2o:step<int>(int)|sym:_Z4stepIiEvT_|case.cpp|h:${'cbf29ce484222325'}`);
  run(`S.res = stamped([['s2o:step<int>(int)|sym:_Z4stepIiEvT_|case.cpp|h:cbf29ce484222325', { category: 'traceable' }], ['s2o:step<int>(int)', { category: 'traceable' }], ['s2o:other()', { category: 'traceable' }]]);`);
  assert.equal(run('!!s2oOf(S.ev.functions[0])'), true, 'the reviewed declaration');
  assert.equal(run('!!s2oOf(S.ev.functions[1])'), false, 'not the other, and not by the name-only review');
  // an earlier Butterfly's name-only review credits no function, even of a
  // unique name: it cannot tell the function from one that replaced it
  assert.equal(run('!!s2oOf(S.ev.functions[2])'), false);
  assert.deepEqual(JSON.parse(run(`JSON.stringify(s2oResolve('s2o:other()'))`)), { ids: [2], identified: false, nameOnly: true });
  assert.match(run('s2oPending(S.ev.functions[2])[0].why'), /earlier Butterfly under the function’s name only/);
});

test('two same-line declarations of one name are not one function in two translation units', () => {
  const run = setup({
    files: [{ display: 'case.cpp', lines: [], text: [], functionIds: [0, 1] }, { display: 'h.h', lines: [], text: [], functionIds: [2, 3] }],
    functions: [
      { id: 0, name: 'step<int>(int)', fileId: 0, lineStart: 1, lineEnd: 1, colStart: 52, colEnd: 63 },
      { id: 1, name: 'step<int>(int)', fileId: 0, lineStart: 1, lineEnd: 1, colStart: 132, colEnd: 143 },
      // a static header function compiled into two C units: the unit is in the name
      { id: 2, name: 'a.c:clamp', fileId: 1, lineStart: 4, lineEnd: 9 },
      { id: 3, name: 'b.c:clamp', fileId: 1, lineStart: 4, lineEnd: 9 },
    ],
  });
  assert.deepEqual(JSON.parse(run('JSON.stringify(tuSiblings(S.ev.functions[0]).map(g => g.id))')), []);
  assert.deepEqual(JSON.parse(run('JSON.stringify(tuSiblings(S.ev.functions[2]).map(g => g.id))')), [3]);
});

// #22 seventh review. Overloads at the same line and column in two files are
// two declarations, and one review is not read as the other's.
test('the same line and column in two files are two declarations', () => {
  const run = setup({
    files: [{ display: 'first.cpp', lines: [], text: [], functionIds: [0] }, { display: 'second.cpp', lines: [], text: [], functionIds: [1] }],
    functions: [
      { id: 0, name: 'step<int>(int)', fileId: 0, lineStart: 1, lineEnd: 1, colStart: 61, colEnd: 70 },
      { id: 1, name: 'step<int>(int)', fileId: 1, lineStart: 1, lineEnd: 1, colStart: 61, colEnd: 70 },
    ],
  });
  assert.equal(run('s2oKey(S.ev.functions[0])'), 's2o:step<int>(int)|first.cpp|h:cbf29ce484222325');
  assert.equal(run('s2oKey(S.ev.functions[1])'), 's2o:step<int>(int)|second.cpp|h:cbf29ce484222325');
  run("S.res = stamped([['s2o:step<int>(int)|first.cpp|h:cbf29ce484222325', { category: 'traceable' }]]);");
  assert.equal(run('!!s2oOf(S.ev.functions[0])'), true);
  assert.equal(run('!!s2oOf(S.ev.functions[1])'), false);
});

// #22 eighth review. Two files displayed alike are keyed by their paths; a
// key two functions share is credited to neither.
test('files displayed alike are keyed by path, and a shared key credits no one', () => {
  const run = setup({
    files: [
      { display: 'unit.cpp', path: '/p/project/unit.cpp', lines: [], text: [], functionIds: [0, 2, 3] },
      { display: 'unit.cpp', path: '/p/vendor/unit.cpp', lines: [], text: [], functionIds: [1] },
    ],
    functions: [
      { id: 0, name: 'step<int>(int)', fileId: 0, lineStart: 1, lineEnd: 1, colStart: 61, colEnd: 70 },
      { id: 1, name: 'step<int>(int)', fileId: 1, lineStart: 1, lineEnd: 1, colStart: 61, colEnd: 70 },
      { id: 2, name: 'g()', fileId: 0, lineStart: 5, lineEnd: 5 },
      { id: 3, name: 'g()', fileId: 0, lineStart: 5, lineEnd: 5 },
    ],
  });
  assert.equal(run('s2oKey(S.ev.functions[0])'), 's2o:step<int>(int)|/p/project/unit.cpp|h:cbf29ce484222325');
  assert.equal(run('s2oKey(S.ev.functions[1])'), 's2o:step<int>(int)|/p/vendor/unit.cpp|h:cbf29ce484222325');
  run("S.res = stamped([['s2o:step<int>(int)|/p/project/unit.cpp|h:cbf29ce484222325', { category: 'traceable' }], ['s2o:g()|unit.cpp|L5', { category: 'traceable' }], ['s2o:g()|/p/project/unit.cpp|h:cbf29ce484222325', { category: 'traceable' }]]);");
  assert.equal(run('!!s2oOf(S.ev.functions[0])'), true);
  assert.equal(run('!!s2oOf(S.ev.functions[1])'), false, 'the other file');
  assert.equal(run('s2oCredited(S.ev.functions[2])'), false, 'two records the evidence cannot tell apart');
  assert.equal(run('!!s2oOf(S.ev.functions[2]) || !!s2oOf(S.ev.functions[3])'), false);
});

// #22 ninth review. A key past the stored-key limit is bounded exactly as
// `butterfly_model::s2o_bounded` bounds it -- the same FNV-1a 64 over the
// same UTF-8 bytes, checked against the same vectors as the model's test.
test('a long source path gives the same bounded review key as the server, and keeps whose it is', () => {
  const long = `/build/${'deep/'.repeat(102)}ünit.cpp`;
  const evOf = reviewedFirst => ({
    files: [
      { display: 'unit.cpp', path: long, lines: [], text: [], functionIds: [0, 1] },
      { display: 'unit.cpp', path: '/p/vendor/unit.cpp', lines: [], text: [], functionIds: [2] },
    ],
    functions: [
      { id: 0, name: 'step<int>(int)', mangled: '_Z4stepIiEvi', fileId: 0, lineStart: reviewedFirst ? 1 : 3, lineEnd: reviewedFirst ? 1 : 3, colStart: 61, colEnd: 70 },
      { id: 1, name: 'step<int>(int)', mangled: '_Z4stepIiEvT_', fileId: 0, lineStart: reviewedFirst ? 3 : 1, lineEnd: reviewedFirst ? 3 : 1, colStart: 61, colEnd: 70 },
      { id: 2, name: 'step<int>(int)', fileId: 1, lineStart: 1, lineEnd: 1, colStart: 61, colEnd: 70 },
    ],
  });
  const run = setup(evOf(true));
  assert.equal(run("fnv1a64([])"), 'cbf29ce484222325');
  assert.equal(run("fnv1a64(utf8('a'))"), 'af63dc4c8601ec8c');
  assert.equal(run(`utf8(${JSON.stringify(`s2o:step<int>(int)|sym:_Z4stepIiEvi|${long}|h:cbf29ce484222325`)}).length`), 581);
  // `#<name>-<symbol>-<file>-<key>`: the same vectors as the model's test
  const key = 's2o:#bd7a1ff43284fd54-305e1e8b1070c226-1b216c6cfa00254a-aa7e04a5f8b28bb5';
  assert.equal(run('s2oKey(S.ev.functions[0])'), key);
  assert.equal(run('s2oKey(S.ev.functions[1])'), 's2o:#bd7a1ff43284fd54-a17f1f4cf049a316-1b216c6cfa00254a-041ada8173f9a0fd');
  assert.equal(run('s2oKey(S.ev.functions[2])'), 's2o:step<int>(int)|/p/vendor/unit.cpp|h:cbf29ce484222325');
  run(`S.res = stamped([['${key}', { category: 'traceable' }]]);`);
  assert.equal(run('!!s2oOf(S.ev.functions[0]) && !s2oOf(S.ev.functions[1]) && !s2oOf(S.ev.functions[2])'), true);
  // the overloads swapped and the reviewed one changed (other text): the
  // hashed key still names its symbol, so whose it is stays known
  const ev2 = evOf(false); ev2.files[0].text = ['', '', 'int step(int v) { return v * 3; }'];
  const sw = setup(ev2);
  sw(`S.res = stamped([['${key}', { category: 'traceable' }]]);`);
  assert.equal(sw('!!s2oOf(S.ev.functions[0]) || !!s2oOf(S.ev.functions[1])'), false);
  assert.deepEqual(JSON.parse(sw(`JSON.stringify(s2oResolve('${key}'))`)), { ids: [0], identified: true, nameOnly: false });
});

// #22 review: two overloads that demangle alike are reviewed by all the
// evidence knows of each -- compiled symbol, file, position and source text
// -- as `butterfly_model::S2oIndex` keys them (the same literals as
// `impact_cases::i05f`; the text hashes computed apart from either). A
// review credits only the function exactly as reviewed: never the sibling
// that a rebuild puts at its position. Once it no longer credits, a C++
// symbol still says whose it was; a Rust symbol, numbered by declaration
// order, does not. A review that credits nothing is listed against each
// function it may be of.
test('a review credits only the function as reviewed; a stable symbol says whose it was', () => {
  const name = 'int flight::step<int>(int)';
  const T = {
    two: 'template <class T> int step(int x) { return x * 2; }',
    three: 'template <class T> int step(int x) { return x * 3; }',
    sib: 'template <class T> int step(T   x) { return x + 1; }',
  };
  const H = { two: '74906b0fc6d8083f', three: '2755630c8726b400', sib: 'ce789d3d2c011df8' };
  const evOf = (rLine, sLine, rText, syms = ['_ZN6flight4stepIiEEii', '_ZN6flight4stepIiEEiT_']) => ({
    files: [{ display: 'flight.cpp', path: '/w/flight.cpp', lines: [], text: [1, 2, 3, 4, 5].map(l => l === rLine ? T[rText] : l === sLine ? T.sib : ''), functionIds: [0, 1] }],
    functions: [
      { id: 0, name, mangled: syms[0], fileId: 0, lineStart: rLine, lineEnd: rLine, colStart: 36, colEnd: 54 },
      { id: 1, name, mangled: syms[1], fileId: 0, lineStart: sLine, lineEnd: sLine, colStart: 36, colEnd: 54 },
    ],
  });
  const key = `s2o:${name}|sym:_ZN6flight4stepIiEEii|flight.cpp|h:${H.two}`;
  const v1 = setup(evOf(4, 2, 'two'));
  assert.equal(v1('s2oKey(S.ev.functions[0])'), key);
  assert.equal(v1('s2oKey(S.ev.functions[1])'), `s2o:${name}|sym:_ZN6flight4stepIiEEiT_|flight.cpp|h:${H.sib}`);
  v1(`S.res = stamped([[${JSON.stringify(key)}, { category: 'traceable' }]]);`);
  assert.equal(v1('!!s2oOf(S.ev.functions[0]) && !s2oOf(S.ev.functions[1])'), true, 'unchanged: the reviewed one only');
  assert.equal(v1('s2oUnmatched().length'), 0);

  // swapped to each other's position, the reviewed one changed
  const v2 = setup(evOf(2, 4, 'three'));
  assert.equal(v2('s2oKey(S.ev.functions[1])'), `s2o:${name}|sym:_ZN6flight4stepIiEEiT_|flight.cpp|h:${H.sib}`);
  v2(`S.res = stamped([[${JSON.stringify(key)}, { category: 'traceable' }]]);`);
  assert.equal(v2('!!s2oOf(S.ev.functions[1])'), false, 'the sibling at the reviewed position inherits nothing');
  assert.equal(v2('!!s2oOf(S.ev.functions[0])'), false, 'the changed reviewed function is not credited as reviewed');
  assert.deepEqual(JSON.parse(v2(`JSON.stringify(s2oResolve(${JSON.stringify(key)}))`)), { ids: [0], identified: true, nameOnly: false }, 'its C++ symbol says whose the review was');
  assert.equal(v2('s2oPending(S.ev.functions[0]).length'), 1);
  assert.equal(v2('s2oPending(S.ev.functions[1]).length'), 0, 'and it is not listed on the sibling');
  assert.match(v2('s2oPending(S.ev.functions[0])[0].why'), /names this function’s compiled symbol/);

  // the same with Rust symbols, which a block inserted above renumbers:
  // the reviewed symbol is now new code's, at the reviewed position
  const rs = ['_RNvNvCs3l5j5c5PuOE_4demos_1__3run', '_RNvNvCs3l5j5c5PuOE_4demo1__3run'];
  const rkey = `s2o:${name}|sym:${rs[1]}|flight.cpp|h:${H.two}`;
  const r = setup(evOf(2, 4, 'two', rs));
  r(`S.res = stamped([[${JSON.stringify(rkey)}, { category: 'traceable' }]]);`);
  assert.equal(r('!!s2oOf(S.ev.functions[0]) || !!s2oOf(S.ev.functions[1])'), false, 'the new code at the reviewed position and symbol, with other text, is not credited');
  assert.deepEqual(JSON.parse(r(`JSON.stringify(s2oResolve(${JSON.stringify(rkey)}))`)), { ids: [0, 1], identified: false, nameOnly: false }, 'a Rust symbol does not say whose it was');
  assert.equal(r('stableSymbol("_ZN6flight4stepIiEEii") && stableSymbol("unit.cpp:_ZL6helperi")'), true);
  assert.equal(r('[ "_RNvCs1_4demo3run", "_ZN4demo3run17h0123456789abcdefE", "_ZZ4mainENKUlvE_clEv", "_ZZ4mainENK3$_0clEv" ].some(stableSymbol)'), false);

  // a position key, saved by an earlier draft: either overload's
  const pos = `s2o:${name}|flight.cpp|L4C36`;
  v2(`S.res = stamped([[${JSON.stringify(pos)}, { category: 'traceable' }]]);`);
  assert.deepEqual(JSON.parse(v2(`JSON.stringify(s2oUnmatched().map(u => u.ids))`)), [[0, 1]]);
  assert.match(v2('s2oPending(S.ev.functions[1])[0].why'), /cannot say which of the 2 functions/);
  // swapped but unchanged: each is still what was reviewed, so it keeps its
  // credit where it now stands
  const same = setup(evOf(2, 4, 'two'));
  same(`S.res = stamped([[${JSON.stringify(key)}, { category: 'traceable' }]]);`);
  assert.equal(same('!!s2oOf(S.ev.functions[0]) && !s2oOf(S.ev.functions[1])'), true, 'moved, not changed');

  // #22 review P1: reviewed while its name was unique, then replaced by
  // another function of the same display name and another symbol. The
  // replacement is not the function reviewed.
  const before = setup({ files: [{ display: 'flight.cpp', path: '/w/flight.cpp', lines: [], text: ['', T.sib], functionIds: [0] }],
    functions: [{ id: 0, name, mangled: '_ZN6flight4stepINS_3NumEEEiT_', fileId: 0, lineStart: 2, lineEnd: 2, colStart: 36, colEnd: 54 }] });
  const solo = before('s2oKey(S.ev.functions[0])');
  assert.equal(solo, `s2o:${name}|sym:_ZN6flight4stepINS_3NumEEEiT_|flight.cpp|h:${H.sib}`, 'a unique name is keyed by what was compiled too');
  const after = setup({ files: [{ display: 'flight.cpp', path: '/w/flight.cpp', lines: [], text: ['', T.two], functionIds: [0] }],
    functions: [{ id: 0, name, mangled: '_ZN6flight4stepIiEEii', fileId: 0, lineStart: 2, lineEnd: 2, colStart: 36, colEnd: 54 }] });
  after(`S.res = stamped([[${JSON.stringify(solo)}, { category: 'traceable' }]]);`);
  assert.equal(after('!!s2oOf(S.ev.functions[0])'), false, 'the replacement inherits nothing');
  assert.deepEqual(JSON.parse(after(`JSON.stringify(s2oResolve(${JSON.stringify(solo)}))`)), { ids: [0], identified: false, nameOnly: false }, 'its symbol is gone: may be of the function of its name');
  assert.deepEqual(JSON.parse(after('JSON.stringify(s2oUnmatched().map(u => u.ids))')), [[0]]);

  // a `|` in the file: the name is still found
  assert.deepEqual(JSON.parse(v2(`JSON.stringify(s2oResolve(${JSON.stringify(`s2o:${name}|lib|v1/flight.cpp|L9C1|h:${H.two}`)}))`)), { ids: [0, 1], identified: false, nameOnly: false });
});

// A symbol local to its file repeats: `static helper` in `a/unit.cpp` and
// `b/unit.cpp` is `unit.cpp:helper(int)`, `unit.cpp:_ZL6helperi`, in both.
// The file in the key tells them apart, and says whose a review was.
test('a file-local symbol that repeats is told apart by its file', () => {
  const name = 'unit.cpp:helper(int)', m = 'unit.cpp:_ZL6helperi';
  const run = setup({
    files: [
      { display: 'a/unit.cpp', path: '/w/a/unit.cpp', lines: [], text: ['static int helper(int x) { return x + 1; }'], functionIds: [0] },
      { display: 'b/unit.cpp', path: '/w/b/unit.cpp', lines: [], text: ['static int helper(int x) { return x * 2; }'], functionIds: [1] },
    ],
    functions: [
      { id: 0, name, mangled: m, fileId: 0, lineStart: 1, lineEnd: 1, colStart: 26, colEnd: 43 },
      { id: 1, name, mangled: m, fileId: 1, lineStart: 1, lineEnd: 1, colStart: 26, colEnd: 43 },
    ],
  });
  const a = `s2o:${name}|sym:${m}|a/unit.cpp|h:da6a07bb994cf309`;
  assert.equal(run('s2oKey(S.ev.functions[0])'), a);
  assert.equal(run('s2oKey(S.ev.functions[1])'), `s2o:${name}|sym:${m}|b/unit.cpp|h:76f9cbf65ea8b2bb`);
  run(`S.res = stamped([[${JSON.stringify(a)}, { category: 'traceable' }]]);`);
  assert.equal(run('!!s2oOf(S.ev.functions[0]) && !s2oOf(S.ev.functions[1])'), true);
  // changed: no credit, but still a/unit.cpp's
  const moved = `s2o:${name}|sym:${m}|a/unit.cpp|h:0000000000000000`;
  assert.deepEqual(JSON.parse(run(`JSON.stringify(s2oResolve(${JSON.stringify(moved)}))`)), { ids: [0], identified: true, nameOnly: false });
  // #23 review: with b/unit.cpp gone, b's review is not a/unit.cpp's
  const bKey = `s2o:${name}|sym:${m}|b/unit.cpp|h:76f9cbf65ea8b2bb`;
  run('S.ev.functions.pop(); S.ev.files.pop(); _s2oOf = null;');
  assert.equal(JSON.parse(run(`JSON.stringify(s2oResolve(${JSON.stringify(bKey)}))`)).identified, false);
});

// #22 review: a review is checked against the object code it was of. Lines
// inserted above `line_value() { return __LINE__; }` change its instructions
// with no line of it changed; `fixed_value() { return 42; }` compiles alike.
// Only line_value's review is withdrawn. A review saved before Butterfly
// stamped one cannot be verified, and credits nothing until redone.
test('a review credits only while the object code is the code reviewed', () => {
  const evOf = (lineFp, fixedFp) => ({
    files: [{ display: 'v.c', path: '/w/v.c', lines: [], text: ['int line_value(void) { return __LINE__; }', 'int fixed_value(void) { return 42; }'], functionIds: [0, 1] }],
    functions: [
      { id: 0, name: 'line_value', fileId: 0, lineStart: 1, lineEnd: 1, object: {}, objectFingerprint: lineFp },
      { id: 1, name: 'fixed_value', fileId: 0, lineStart: 2, lineEnd: 2, object: {}, objectFingerprint: fixedFp },
    ],
  });
  const before = setup(evOf('aaa', 'bbb'));
  const keys = JSON.parse(before('JSON.stringify(S.ev.functions.map(s2oKey))'));
  const saved = JSON.stringify([[keys[0], { category: 'traceable', object: 'aaa' }], [keys[1], { category: 'traceable', object: 'bbb' }]]);
  before(`S.res = new Map(${saved});`);
  assert.equal(before('!!s2oOf(S.ev.functions[0]) && !!s2oOf(S.ev.functions[1])'), true, 'unchanged: both current');

  const after = setup(evOf('ccc', 'bbb'));
  assert.deepEqual(JSON.parse(after('JSON.stringify(S.ev.functions.map(s2oKey))')), keys, 'same keys: the source of each is unchanged');
  after(`S.res = new Map(${saved});`);
  assert.equal(after('!!s2oOf(S.ev.functions[0])'), false, 'line_value: its instructions changed');
  assert.equal(after('!!s2oOf(S.ev.functions[1])'), true, 'fixed_value keeps its review');
  assert.match(after('s2oPending(S.ev.functions[0])[0].why'), /object code has changed since it was reviewed/);
  assert.deepEqual(JSON.parse(after('JSON.stringify(s2oUnmatched().map(u => u.ids))')), [[0]]);

  // saved before Butterfly stamped reviews: not verified, not backfilled
  const legacy = setup(evOf('aaa', 'bbb'));
  legacy(`S.res = new Map([[${JSON.stringify(keys[1])}, { category: 'traceable' }]]);`);
  assert.equal(legacy('!!s2oOf(S.ev.functions[1])'), false);
  assert.match(legacy('s2oPending(S.ev.functions[1])[0].why'), /without a record of the object code reviewed/);
});
