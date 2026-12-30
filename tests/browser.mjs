// Driving headless Chrome in the e2e suites (2026-12-30): one helper instead of the same 30 lines in
// each suite. A suite's driver imports it, `const b = await connect(port)`, then uses
// b.go(url), b.ev(js), b.until(js), b.click(selector) (a real mouse click, as a browser opens a tab
// only on one), b.key('Escape'), b.shot(), and prints one JSON line at the end. `zproc.browser`
// starts Chrome, runs the driver and reads that line.
//
// A fresh Zetlyn has no model: setup would come first. Pages that need none are told a made-up one
// is set up (`fakeModel`, on by default; `model` gives the whole answer, best the instance's own with
// only its model set, so pages find every field they read).

export async function connect(port, { fakeModel = true, model = null, width = 1280, height = 900 } = {}) {
  let list = [];
  for (let i = 0; i < 60 && !list.some(t => t.type === 'page'); i++) {
    try { list = await (await fetch(`http://127.0.0.1:${port}/json/list`)).json(); } catch { await new Promise(r => setTimeout(r, 500)); }
  }
  const page = list.find(t => t.type === 'page');
  if (!page) throw new Error('no Chrome page on port ' + port);
  const ws = new WebSocket(page.webSocketDebuggerUrl);
  let id = 0;
  const wait = {}, errs = [], logs = [];
  // `model`: the instance's own answer with a model set (its shape stays whole); else a minimal one.
  const MODEL = Buffer.from(JSON.stringify(model || { space: { model: 'builtin/made-up' }, models: [], running: false })).toString('base64');
  ws.onmessage = m => {
    const d = JSON.parse(m.data);
    if (wait[d.id]) { wait[d.id](d.result || d.error); delete wait[d.id]; }
    if (d.method === 'Runtime.exceptionThrown') errs.push(d.params.exceptionDetails.exception?.description || d.params.exceptionDetails.text);
    if (d.method === 'Runtime.consoleAPICalled' && d.params.type === 'error') logs.push(d.params.args.map(a => a.value ?? a.description).join(' '));
    if (d.method === 'Fetch.requestPaused') ws.send(JSON.stringify({ id: ++id, method: 'Fetch.fulfillRequest', params: { requestId: d.params.requestId, responseCode: 200, responseHeaders: [{ name: 'Content-Type', value: 'application/json' }], body: MODEL } }));
  };
  await new Promise(r => ws.onopen = r);
  const send = (method, params = {}) => new Promise(r => { const i = ++id; wait[i] = r; ws.send(JSON.stringify({ id: i, method, params })); });
  const sleep = ms => new Promise(r => setTimeout(r, ms));
  /// The value of an expression in the page; an exception gives undefined (and is not an error of the page).
  const ev = async e => (await send('Runtime.evaluate', { expression: e, awaitPromise: true, returnByValue: true })).result?.value;
  const until = async (e, secs = 20) => { for (let i = 0; i < secs * 2; i++) { if (await ev(e)) return true; await sleep(500); } return false; };
  await send('Runtime.enable');
  await send('Page.enable');
  await send('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 1, mobile: false });
  if (fakeModel) await send('Fetch.enable', { patterns: [{ urlPattern: '*/api/model', requestStage: 'Request' }] });
  const mouse = async (x, y) => {
    await send('Input.dispatchMouseEvent', { type: 'mousePressed', x, y, button: 'left', clickCount: 1 });
    await send('Input.dispatchMouseEvent', { type: 'mouseReleased', x, y, button: 'left', clickCount: 1 });
  };
  return {
    send, ev, until, sleep, errs, logs,
    /// Opens a page; resolves once its document has loaded.
    go: async url => { const loaded = new Promise(r => { const prev = ws.onmessage; ws.onmessage = m => { prev(m); if (JSON.parse(m.data).method === 'Page.loadEventFired') { ws.onmessage = prev; r(); } }; }); await send('Page.navigate', { url }); await Promise.race([loaded, sleep(15000)]); },
    /// A real mouse click in the middle of the first element the selector finds (scrolled into view); false if there is none.
    click: async sel => {
      const r = await ev(`(() => { const e = document.querySelector(${JSON.stringify(sel)}); if (!e) return null; e.scrollIntoView({ block: 'center' }); const b = e.getBoundingClientRect(); return [b.x + b.width / 2, b.y + b.height / 2]; })()`);
      if (!r) return false;
      await mouse(r[0], r[1]);
      return true;
    },
    key: async (key, code = key, keyCode = { Escape: 27, Enter: 13, Tab: 9 }[key] || 0) => {
      // Enter carries its character, as a real key press does (a form is sent only then).
      await send('Input.dispatchKeyEvent', { type: 'keyDown', key, code, windowsVirtualKeyCode: keyCode, ...(key === 'Enter' ? { text: '\r' } : {}) });
      await send('Input.dispatchKeyEvent', { type: 'keyUp', key, code, windowsVirtualKeyCode: keyCode });
    },
    /// A screenshot as base64 PNG (the whole page with `full`).
    shot: async (full = false) => (await send('Page.captureScreenshot', { format: 'png', captureBeyondViewport: full })).data,
    close: () => ws.close(),
  };
}
