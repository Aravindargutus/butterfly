// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 Dhakshnamoorthy Durgaraj
//
// The trace page (#/trace, T3) in a real browser.
//
// ui/trace.test.cjs drives the page's functions over a synthetic trace with
// a minimal DOM. What only a rendered page can show is here: that the page
// a server given `--trace` opens agrees with the check the server ran, that
// a row leads to its code and the code back, that each pane scrolls on its
// own and nothing overflows the window, that leaving the page gives the
// viewer back as it was, and that a sidecar which goes stale while served
// is shown with its reasons and nothing else.
//
// # The fixture
//
// examples/c-per-test, ingested with its per-test coverage, under the
// records of crates/trace/tests/fixtures/trace-complete, with one run of
// results in which `limits::rate_robust` fails. Two of the procedures are
// pointed at tests per-test coverage measured (`t_clamp`, `t_ceiling`), so
// that a test's reach has something to be drawn from: a coverage export
// names no adapter or run, so the page binds it to an execution by test
// name, where one adapter alone runs a test of that name.

const fs = require('node:fs');
const path = require('node:path');
const assert = require('node:assert/strict');
const {spawnSync} = require('node:child_process');
const {ROOT, BIN, scratch, ingest, serve, stop, browser, waitFor} = require('../harness.cjs');

const {createHash} = require('node:crypto');

function bf(dir, args) {
  const r = spawnSync(BIN, args, {cwd: dir, encoding: 'utf8'});
  return {code: r.status, out: r.stdout, err: r.stderr};
}

/// The project: evidence, records, configuration, results and the sidecar.
function project(dir) {
  const got = ingest('c-per-test', dir);
  if (got.skip) return got;
  const ev = JSON.parse(fs.readFileSync(got.evidence, 'utf8'));
  // As in testsupport/fixtures/receipt.rs, simulate a controlled builder
  // for this test only. Let ingest generate the audit from the real files.
  const rev = ev.provenance.sourceRevision;
  assert.equal(rev.state, 'clean', 'trace fixture needs an unchanged Git checkout');
  const revision = rev.id.revision;
  const root = fs.realpathSync(path.join(ROOT, 'examples/c-per-test'));
  const build = path.join(root, 'build');
  const info = fs.readFileSync(path.join(build, 'build-info.txt'), 'utf8').replace('build_system=shell', 'build_system=make');
  const digest = bytes => createHash('sha256').update(bytes).digest('hex');
  const hashes = role => ev.provenance.inputs.filter(i => i.role === role).map(i => i.sha256);
  const object = hashes('object')[0];
  const receipt = {
    schema: 'butterfly-build/1', policy: 'clean-snapshot/1', revision,
    builder: 'browser test fixture', system: 'make', language: 'c',
    compiler: /^compiler=(.+)$/m.exec(info)[1], compiler_sha256: digest('fixture compiler'),
    target: /^target=(.+)$/m.exec(info)[1], command: ['make'],
    executable: object, objects: [object], dwarf: hashes('dwarf'),
    build_info: digest(info), coverage: hashes('coverage-json')[0], origins: null
  };
  fs.writeFileSync(path.join(dir, 'fixture-info.txt'), info);
  fs.writeFileSync(path.join(dir, 'fixture-receipt.json'), JSON.stringify(receipt));
  const bound = bf(dir, ['ingest', build, '--source-root', root, '--tests', path.join(build, 'tests'),
    '--build-info', 'fixture-info.txt', '--build-record', 'fixture-receipt.json', '-o', got.evidence]);
  assert.equal(bound.code, 0, bound.err);

  const records = path.join(ROOT, 'crates/trace/tests/fixtures/trace-complete');
  for (const f of ['requirements.yaml', 'cases.yaml', 'procedures.yaml']) fs.copyFileSync(path.join(records, f), path.join(dir, f));
  const procs = path.join(dir, 'procedures.yaml');
  fs.writeFileSync(procs, fs.readFileSync(procs, 'utf8').replace('limits::alt_normal', 't_clamp').replace('limits::alt_robust', 't_ceiling'));
  // relative from where butterfly will find the configuration: the real
  // path, since a temp directory can be reached through a symlink
  // (macOS: /var -> /private/var) and the configuration is read canonically
  const src = path.relative(fs.realpathSync(dir), fs.realpathSync(path.join(ROOT, 'examples/c-per-test'))).split(path.sep).join('/');
  fs.writeFileSync(path.join(dir, 'butterfly.toml'),
    `[trace]\nlevel = "C"\nsource_root = "${src}"\nexclude = ["src/tests.c"]\n\n` +
    '[trace.files]\nrequirements = ["requirements.yaml"]\ncases = ["cases.yaml"]\nprocedures = ["procedures.yaml"]\n\n' +
    '[trace.results]\ngeneric = ["out/results.jsonl"]\n');

  // one run: every declared test passes but limits::rate_robust
  let r = bf(dir, ['trace', 'check', '--evidence', 'evidence.json', '--json']);
  if (!r.out) throw new Error(`trace check: ${r.err}`);
  const tests = JSON.parse(r.out).executions.map(x => x.test);
  r = bf(dir, ['trace', 'digests', '--json']);
  if (r.code !== 0) throw new Error(`trace digests: ${r.err}`);
  const header = {...JSON.parse(r.out), schema: 'butterfly-results/1', run_id: 'ci-1', attempts: 'all'};
  const lines = [JSON.stringify(header), ...tests.map(t => JSON.stringify({
    build: {executable_sha256: object, revision}, attempt: 1, test: t, outcome: t === 'limits::rate_robust' ? 'fail' : 'pass'}))];
  fs.mkdirSync(path.join(dir, 'out'));
  fs.writeFileSync(path.join(dir, 'out/results.jsonl'), lines.join('\n') + '\n');

  r = bf(dir, ['trace', 'build', '--evidence', 'evidence.json']);
  if (r.code !== 0 && r.code !== 3) throw new Error(`trace build: ${r.err}${r.out}`);
  return {evidence: got.evidence};
}

async function run({out}) {
  const dir = scratch('trace');
  let got;
  try { got = project(dir); } catch (e) { return [{name: 'fixture', pass: false, error: e.message}]; }
  if (got.skip) return [{name: 'fixture', pass: false, skip: got.skip}];

  const results = [];
  let srv, plain, br, page;
  const pageErrors = [];
  const check = async (name, fn) => {
    try {
      const detail = await fn();
      results.push({name, pass: true, ...(detail ? {detail} : {})});
    } catch (e) {
      const shot = path.join(out, `trace-${name}.png`);
      await page?.screenshot({path: shot}).catch(() => {});
      results.push({name, pass: false, error: e.message, screenshot: shot});
    }
  };
  const go = async hash => {
    await page.evaluate(h => { location.hash = h; }, hash);
    await waitFor(page, h => location.hash === h, hash, {what: `the hash ${hash}`});
  };
  // a current trace drawn in the mode the hash names: the hash changes
  // before the redraw, so what is on screen may still be the last mode's
  const current = () => waitFor(page, () => {
    const mode = (location.hash.match(/^#\/trace\/(req|code)/) || [null, 'req'])[1];
    // `S` is a top-level const: reachable by bare name, not on window
    return S.traceDrawn === mode && !!document.querySelector(mode === 'code' ? '.trace-body .fn-head h1' : '.trace-body .t-mx');
  }, null, {what: 'the trace page to draw a current trace'});
  const text = sel => page.evaluate(s => (document.querySelector(s) || {}).textContent || '', sel);

  try {
    // the server runs in the project, so the paths it shows are as given
    srv = await serve(got.evidence, {readOnly: true, dir, out, cwd: dir, args: ['--trace', 'trace.json']});
    const api = await (await fetch(`${srv.url}/api/trace`)).json();
    assert.equal(api.state, 'current', `the fixture's sidecar is current: ${JSON.stringify(api.reasons)}`);
    br = await browser();
    page = await br.newPage({viewport: {width: 1600, height: 1000}});
    page.on('pageerror', e => pageErrors.push(e.message));

    await check('the-trace-button-opens-the-page', async () => {
      await page.goto(`${srv.url}/#/overview`);
      await page.locator('#traceBtn').waitFor({state: 'visible'});
      await page.locator('#traceBtn').click();
      await waitFor(page, () => location.hash === '#/trace', null, {what: 'the trace route'});
      await current();
      assert.ok(await page.locator('#modebar').isVisible(), 'the mode bar is shown');
      assert.match(await text('#chips'), /trace\.jsoncurrent.*profiledevelopment.*levelC/);
      assert.match(await text('#caveat'), /^Trace from trace\.json, current: bound to this evidence, butterfly\.toml and the development profile/);
      await page.screenshot({path: path.join(out, 'trace-from-the-requirements.png')});
    });

    await check('the-matrix-is-the-check-the-server-ran', async () => {
      const c = api.report.counts;
      const total = c.satisfied + c.declared + c.gap + c.notChecked + c.notApplicable;
      assert.match(await text('.t-summary'), new RegExp(`^${total} obligations`));
      const rows = await page.locator('.t-mx tr.t-row[data-id]').count();
      assert.equal(rows, api.view.rows.length, 'one row per requirement');
      // the gaps filter keeps the rows that hold one
      await page.locator('.t-fchip', {hasText: 'Gaps'}).click();
      const kept = await page.locator('.t-mx tr.t-row[data-id]').evaluateAll(rs => rs.map(r => r.dataset.id));
      assert.deepEqual(kept, api.view.rows.filter(r => r.counts.gap > 0).map(r => r.id));
      await page.locator('.t-fchip', {hasText: 'All'}).click();
      // the search filters as it is typed, key by key
      const ids = () => page.locator('.t-mx tr.t-row[data-id]').evaluateAll(rs => rs.map(r => r.dataset.id));
      await page.locator('#traceQuery').pressSequentially('TC-LIM-RATE-R');
      await waitFor(page, () => document.querySelectorAll('.t-mx tr.t-row[data-id]').length === 1, null, {what: 'the search to filter the rows'});
      assert.deepEqual(await ids(), ['LLR-LIM-002'], 'a case finds the requirement it verifies');
      await page.locator('#traceQuery').fill('');
      await waitFor(page, n => document.querySelectorAll('.t-mx tr.t-row[data-id]').length === n, api.view.rows.length, {what: 'every row back'});
    });

    await check('a-row-opens-and-leads-to-its-code-and-back', async () => {
      await page.locator('.t-mx tr.t-row[data-id="LLR-LIM-002"]').click();
      // the hash changes first; the redraw follows on hashchange
      await waitFor(page, () => location.hash === '#/trace/req/LLR-LIM-002' && !!document.querySelector('.t-expand'), null, {what: 'the row to open'});
      const detail = await text('.t-expand');
      assert.match(detail, /Gap · O-TC-RUN · TC-LIM-RATE-R/);
      assert.match(detail, /limits::rate_robust \(generic, TP-LIM-RATE; TC-LIM-RATE-R\): fail in run ci-1/);
      await page.getByRole('button', {name: 'Open rate_ok in the code view →'}).click();
      await waitFor(page, () => /^#\/trace\/code\/\d+$/.test(location.hash), null, {what: 'the code view'});
      await current();
      assert.equal(await text('.fn-head h1'), 'rate_ok');
      // and the chain's requirement goes back to its row
      await page.locator('.t-node .t-id.go', {hasText: 'LLR-LIM-002'}).click();
      await waitFor(page, () => location.hash === '#/trace/req/LLR-LIM-002' && !!document.querySelector('.t-expand'), null, {what: 'the way back'});
    });

    await check('the-code-view-scrolls-its-own-panes-and-draws-measured-reach', async () => {
      const fn = api.view.functions.find(f => f.item.endsWith('::clamp_alt'));
      await go(`#/trace/code/${fn.functionId}`);
      await current();
      await page.screenshot({path: path.join(out, 'trace-from-the-code.png')});
      // the page itself never scrolls: each pane does
      const s = await page.evaluate(() => ({
        doc: document.scrollingElement.scrollHeight <= innerHeight + 1,
        body: (b => b.scrollHeight <= b.clientHeight + 1)(document.querySelector('.trace-body')),
        sel: (() => { const r = document.querySelector('.t-src tr.sel'), p = r && r.closest('.pane-body'); if (!r) return false; const a = r.getBoundingClientRect(), b = p.getBoundingClientRect(); return a.top >= b.top && a.bottom <= b.bottom; })(),
        dots: document.querySelectorAll('.t-src .rc .t-rdot').length,
        reach: document.querySelector('.t-reach').textContent,
      }));
      assert.ok(s.doc && s.body, 'neither the page nor the trace body scrolls in the code view');
      assert.ok(s.sel, 'the function is in view in its pane');
      assert.ok(s.dots > 0, 'measured reach is drawn');
      // each test against the lines the requirement claims, not the function
      assert.match(s.reach, /LLR-LIM-001 claims lines [\d–, ]+ here: its tag on the function/);
      assert.match(s.reach, /t_clampgeneric · run .{1,12}?Test passed · \d+\/\d+ requirement lines reached/);
      assert.match(s.reach, /t_ceilinggeneric · run .{1,12}?Test passed · \d+\/\d+ requirement lines reached/);
      // choosing the requirement marks exactly the lines it claims
      const claimed = s.reach.match(/LLR-LIM-001 claims lines ([\d–, ]+) here/)[1].split(', ')
        .flatMap(r => { const [a, b = a] = r.split('–').map(Number); return Array.from({length: b - a + 1}, (_, i) => a + i); });
      await page.locator('.t-lens', {hasText: 'LLR-LIM-001'}).click();
      await waitFor(page, () => document.querySelectorAll('.t-src tr.lens').length > 0, null, {what: 'the lines to be marked'});
      const marked = await page.locator('.t-src tr.lens').evaluateAll(rs => rs.map(r => +r.dataset.line));
      assert.deepEqual(marked, claimed);
      await page.locator('.t-lens', {hasText: 'LLR-LIM-001'}).click();
    });

    await check('nothing-overflows-the-window', async () => {
      const fn = api.view.functions.find(f => f.item.endsWith('::rate_ok'));
      for (const width of [1024, 1280, 1920]) {
        await page.setViewportSize({width, height: 900});
        for (const hash of ['#/trace/req/LLR-LIM-002', `#/trace/code/${fn.functionId}`]) {
          await go(hash);
          await current();
          const o = await page.evaluate(() => ({w: document.documentElement.scrollWidth, v: innerWidth}));
          assert.ok(o.w <= o.v + 1, `${hash} at ${width}px: the page is ${o.w}px wide in a ${o.v}px window`);
        }
      }
      await page.setViewportSize({width: 1600, height: 1000});
    });

    await check('keys-stay-on-the-page', async () => {
      const fn = api.view.functions.find(f => f.item.endsWith('::rate_ok'));
      const hash = `#/trace/code/${fn.functionId}`;
      // from a file first: a key the viewer's own handler took would have
      // somewhere to go back to
      await go('#/file/0');
      await page.locator('.fn-head h1').waitFor();
      await go(hash);
      await current();
      await page.locator('body').click({position: {x: 5, y: 995}});
      // j/k and the digits are the function view's; here they would leave
      await page.keyboard.press('j');
      await page.keyboard.press('1');
      await page.keyboard.press('f');
      assert.equal(await page.evaluate(() => location.hash), hash);
      await page.keyboard.press('/');
      assert.equal(await page.evaluate(() => document.activeElement && document.activeElement.id), 'traceSearch');
    });

    await check('the-list-keeps-its-place-and-the-search-its-focus', async () => {
      // short enough that the requirement list scrolls
      await page.setViewportSize({width: 1600, height: 420});
      try {
        await go('#/trace/req');
        await current();
        const last = await page.evaluate(() => {
          const l = document.querySelector('#tracelist');
          l.scrollTop = l.scrollHeight;
          const rows = l.querySelectorAll('.t-srow[data-id]');
          return {id: rows[rows.length - 1].dataset.id, scrolls: l.scrollHeight > l.clientHeight};
        });
        assert.ok(last.scrolls, 'the list scrolls at this height');
        await page.locator(`#tracelist .t-srow[data-id="${last.id}"]`).click();
        await waitFor(page, id => location.hash === `#/trace/req/${id}` && !!document.querySelector('#tracelist .t-srow.active'), last.id, {what: 'the row to open'});
        const kept = await page.evaluate(() => {
          const l = document.querySelector('#tracelist'), a = l.querySelector('.active').getBoundingClientRect(), b = l.getBoundingClientRect();
          return {top: l.scrollTop, seen: a.top >= b.top - 1 && a.bottom <= b.bottom + 1};
        });
        assert.ok(kept.top > 0, 'the list did not jump back to its top');
        assert.ok(kept.seen, 'the opened row is in view');
        // typing filters the list, and a redraw keeps the search its focus and its words
        await page.locator('#traceSearch').fill('');
        await page.locator('#traceSearch').pressSequentially('LLR');
        const listed = await page.locator('#tracelist .t-srow[data-id]').evaluateAll(rs => rs.map(r => r.dataset.id));
        assert.ok(listed.length > 0 && listed.every(id => id.startsWith('LLR')), `the list holds only LLR rows: ${listed}`);
        await go('#/trace/req/LLR-LIM-002');
        await waitFor(page, () => !!document.querySelector('#tracelist .t-srow.active[data-id="LLR-LIM-002"]'), null, {what: 'the redraw'});
        assert.deepEqual(await page.evaluate(() => [document.activeElement && document.activeElement.id, document.querySelector('#traceSearch').value]), ['traceSearch', 'LLR']);
        // the code view has a search of its own
        await go('#/trace/code');
        await current();
        assert.equal(await page.locator('#traceSearch').inputValue(), '');
        await go('#/trace/req');
        await current();
        assert.equal(await page.locator('#traceSearch').inputValue(), 'LLR');
        await page.locator('#traceSearch').fill('');
      } finally {
        await page.setViewportSize({width: 1600, height: 1000});
      }
    });

    await check('leaving-the-page-gives-the-viewer-back', async () => {
      // the function the page was opened from, zoomed: back to it as it was
      await go('#/fn/0');
      await page.locator('.fn-head h1').waitFor();
      await page.locator('button[title="zoom in"]').first().click();
      const zoom = await page.evaluate(() => S.zoom);
      assert.equal(typeof zoom, 'number');
      await go('#/trace');
      await current();
      await go('#/fn/0');
      await page.locator('.fn-head h1').waitFor();
      assert.equal(await page.evaluate(() => S.zoom), zoom, 'the function keeps its zoom');
      // by way of another page it is opened afresh, as any function is
      await go('#/trace');
      await current();
      await go('#/file/0');
      await page.locator('.fn-head h1').waitFor();
      await go('#/fn/0');
      await page.locator('.fn-head h1').waitFor();
      assert.notEqual(await page.evaluate(() => S.zoom), zoom, 'a detour resets the zoom');
      const s = await page.evaluate(() => ({
        mode: document.body.classList.contains('trace-mode'),
        bar: document.querySelector('#modebar').classList.contains('hidden'),
        list: getComputedStyle(document.querySelector('#fnlist')).display !== 'none' && document.querySelectorAll('#fnlist .fn-row').length,
        chips: document.querySelector('#chips').textContent,
        foot: document.querySelector('#caveat').textContent,
      }));
      assert.equal(s.mode, false);
      assert.equal(s.bar, true, 'the mode bar is hidden');
      assert.ok(s.list > 0, 'the function list is back');
      assert.doesNotMatch(s.chips, /trace\.json/);
      assert.doesNotMatch(s.foot, /^Trace/);
      await go('#/trace');
      await current();
      assert.ok(await page.locator('#modebar').isVisible());
    });

    await check('a-sidecar-gone-stale-shows-its-reasons-and-no-result', async () => {
      // on the page, whatever the check before left
      await go('#/trace');
      await current();
      const cases = path.join(dir, 'cases.yaml');
      const was = fs.readFileSync(cases);
      fs.appendFileSync(cases, '\n# edited while served\n');
      try {
        // past the server's few seconds of single-flight reuse
        await new Promise(r => setTimeout(r, 5300));
        await page.getByRole('button', {name: 'Check again'}).first().click();
        await waitFor(page, () => !!document.querySelector('.trace-problem'), null, {what: 'the stale page'});
        const box = await text('.trace-problem');
        assert.match(box, /trace\.json is stale/);
        assert.match(box, /cases\.yaml changed since the trace was built/);
        assert.match(box, /butterfly trace build --evidence/);
        assert.equal(await page.locator('.t-mx, .t-summary, .t-out').count(), 0, 'no number or verdict of a stale trace');
        assert.match(await text('#chips'), /trace\.jsonstale/);
      } finally {
        fs.writeFileSync(cases, was);
      }
      await new Promise(r => setTimeout(r, 5300));
      await page.locator('.trace-problem').getByRole('button', {name: 'Check again'}).click();
      await current();
      assert.match(await text('#chips'), /trace\.jsoncurrent/);
    });

    await check('without-trace-there-is-no-page', async () => {
      plain = await serve(got.evidence, {readOnly: true, dir, out, cwd: dir});
      await page.goto(`${plain.url}/#/overview`);
      await page.locator('#content h2').first().waitFor();
      assert.equal(await page.locator('#traceBtn').isVisible(), false, 'no Trace button');
      await page.goto(`${plain.url}/?again#/trace`);
      await waitFor(page, () => !!document.querySelector('.trace-problem'), null, {what: 'the off page'});
      assert.match(await text('.trace-problem'), /No trace was given to this server/);
    });

    await check('no-page-errors', async () => {
      assert.deepEqual(pageErrors, []);
    });
  } finally {
    await br?.close();
    if (srv) await stop(srv.child);
    if (plain) await stop(plain.child);
  }
  return results;
}

module.exports = {run};
