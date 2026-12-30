/* ---------- building blocks, Claude Code, MCP servers ---------- */
let blocksTimer = null;
async function loadBlocks() {
  clearTimeout(blocksTimer);
  let d;
  try { d = await get('/api/blocks'); } catch (e) { $('blocks').innerHTML = '<p class="err">' + esc(e.message) + '</p>'; return; }
  const builds = d.builds.map(b => `<div class="card" style="max-width:760px;margin-top:8px"><div class="k">${esc(day(b.started))} · ${esc({building:'Claude Code builds…', testing:'Zetlyn tests…', proposed:'Built: waits for your approval below', failed:'Failed'}[b.state] || b.state)}</div>
    <b>${esc(b.manifest ? b.manifest.name : b.wish.slice(0, 80))}</b>
    ${b.error ? `<div class="err">${esc(b.error)}</div>` : ''}
    <details ${b.state === 'building' || b.state === 'testing' ? 'open' : ''}><summary class="k">What happened (${b.steps.length})</summary><ol style="font-size:13px">${b.steps.map(x => `<li>${esc(x)}</li>`).join('')}</ol></details></div>`).join('');
  const apps = d.apps.map(x => appCard(x)).join('') || '<p class="k">No block apps yet.</p>';
  const origin = {'built-in': 'Built in', app: 'Block app', mcp: 'MCP'};
  const cat = `<details class="setmore"><summary class="k">All building blocks (${d.catalogue.length})</summary><table><thead><tr><th>Block</th><th>Does</th><th>Takes → gives</th><th></th></tr></thead><tbody>${d.catalogue.map(b => `<tr><td><b>${esc(b.name)}</b><div class="k">${esc(b.kind)}</div></td><td>${esc(b.does)}</td><td class="k">${esc(b.input)} → ${esc(b.output)}</td><td class="k">${esc(origin[b.origin] || b.origin)}</td></tr>`).join('')}</tbody></table></details>`;
  $('blocks').innerHTML = (d.apps.length || d.builds.length ? apps + builds : '<p class="k">No block apps yet. Build one with Claude Code or install one from a folder, under “Add a tool”.</p>') + cat;
  if (d.builds.some(b => b.state === 'building' || b.state === 'testing')) blocksTimer = setTimeout(() => { if (current.view === 'settings') loadBlocks(); }, 3000);
}
function appCard(x) {
  const a = x.app, r = x.running, p = a.proposed, ap = a.approved;
  const m = p ? p.manifest : a.manifest;
  const reaches = mm => `${mm.reaches.network.length ? 'Internet: ' + mm.reaches.network.map(esc).join(', ') : 'No internet'} · ${mm.reaches.files ? 'reads your documents' : 'no documents'}${mm.reaches.paths.length ? ' · paths: ' + mm.reaches.paths.map(esc).join(', ') : ''}`;
  const state = ap ? (r ? {running:'Runs', starting:'Starts…', restarting:'Restarts', stopped:'Stopped', refused:'Not started'}[r.state] || r.state : 'Approved') : 'Waits for your approval';
  return `<div class="card" style="max-width:760px;margin-top:8px"><div class="k"><span class="dot ${ap && r && r.state === 'running' ? 'ok' : 'you'}"></span>${esc(state)}${ap ? ' · version ' + esc(ap.manifest.version) + ' (' + esc(ap.code_sha256.slice(0, 8)) + ')' : ''}${r && r.note ? ' · ' + esc(r.note) : ''}</div>
    <b>${esc(a.manifest.name)}</b> <span class="k">${esc(a.kind)}</span><div style="font-size:14px;color:var(--ink2)">${esc(a.manifest.does)}</div>
    ${ap ? `<div class="k">Reaches: ${reaches(ap.manifest)}<br>Its key may: ${ap.grants.map(esc).join(', ')}</div>` : ''}
    ${p ? `<div class="problem" style="margin-top:8px"><b>${ap ? 'A new version' : 'This version'} waits for your approval</b> <span class="k">(${esc(p.code_sha256.slice(0, 8))}, from ${esc(p.source)})</span>
      <div style="font-size:14px;margin:4px 0">It says it reaches: ${reaches(p.manifest)}.<br>Its key would only be allowed: ${(x.grants_if_approved || []).map(esc).join(', ')}.<br>It runs with your user's rights on this computer: approve only what you trust.${p.manifest.build ? `<br>Built reproducibly with ${esc(p.manifest.build.rustc)} for ${esc(p.manifest.build.target)}: “Check its build” builds it again here from its source and compares.` : ''}</div>
      <div class="acts"><button class="small quiet" data-btest="${esc(a.kind)}">Run its tests</button>${p.manifest.build ? `<button class="small quiet" data-bcheck="${esc(a.kind)}" title="Builds it again here from its source (needs ${esc(p.manifest.build.rustc)}) and compares the program byte for byte">Check its build</button>` : ''}<button class="small" data-bapprove="${esc(a.kind)}" data-sha="${esc(p.code_sha256)}" ${p.manifest.reaches.files ? 'data-files="1"' : ''}>Approve this version</button><span class="k" id="bt-${esc(a.kind)}"></span></div></div>` : ''}
    ${x.log ? `<details><summary class="k">Log</summary><pre style="font-size:12px;white-space:pre-wrap">${esc(x.log)}</pre></details>` : ''}
    ${ap ? `<div class="acts" style="margin-top:6px"><button class="small quiet" data-bremove="${esc(a.kind)}">Remove</button></div>` : ''}</div>`;
}
$('blocks').addEventListener('click', async e => {
  const t = e.target.closest('[data-btest]'), a = e.target.closest('[data-bapprove]'), r = e.target.closest('[data-bremove]'), c = e.target.closest('[data-bcheck]');
  if (c) {
    const out = $('bt-' + c.dataset.bcheck); out.textContent = 'Building it again from its source… (a few minutes)'; c.disabled = true;
    try { const res = await post('/api/blocks/' + c.dataset.bcheck + '/check-build'); out.textContent = res.note; out.dataset.build = res.same ? 'same' : res.checked ? 'differs' : 'unchecked'; }
    catch (err) { out.textContent = err.message; }
    c.disabled = false;
  }
  if (t) {
    const out = $('bt-' + t.dataset.btest); out.textContent = 'Testing…'; t.disabled = true;
    try { const res = await post('/api/blocks/' + t.dataset.btest + '/test'); out.textContent = res.ok ? `Tests pass (${res.output.cases} case(s)).` : 'Tests do not pass: ' + (res.output && res.output.failed != null ? res.output.failed + ' failed' : res.log.slice(-200)); }
    catch (err) { out.textContent = err.message; }
    t.disabled = false;
  }
  if (a) {
    const fx = await nameEffects('Approve this version? It then runs on this computer with its own key, as described.', a.dataset.files ? ['reads'] : []);
    if (fx) { try { await post('/api/blocks/' + a.dataset.bapprove + '/approve', {code_sha256: a.dataset.sha, effects: fx}); loadBlocks(); } catch (err) { $('bt-' + a.dataset.bapprove).textContent = err.message; } }
  }
  if (r && confirm('Remove this block app? Flows that use it then wait at that block.')) {
    try { await post('/api/blocks/' + r.dataset.bremove + '/remove'); loadBlocks(); } catch (err) { alert(err.message); }
  }
});
/// Whether an MCP tool changes something at its server: as the server marks it (readOnlyHint,
/// destructiveHint), else by its name (get_, list_, search_ read; add_, create_, remove_ … change).
/// Unknown counts as changing.
function mcpChanges(t) {
  const a = t.annotations || {};
  if (a.readOnlyHint === true) return false;
  if (a.readOnlyHint === false || a.destructiveHint === true) return true;
  const n = (t.name || '').toLowerCase();
  if (/^(get|list|search|find|read|fetch|lookup|query|describe|explain|check|ping|show|view)(_|$)/.test(n) || n === 'ping') return false;
  return true;
}
/// The tools of an MCP server as two short lists: what only reads, what changes things.
function mcpSplit(tools) {
  const ch = (tools || []).filter(mcpChanges), rd = (tools || []).filter(t => !mcpChanges(t));
  return {ch, rd};
}
/// A server you just added yourself: what its tools do, and approving it right there (founder,
/// 2026-12-29: "why approve what I just added?"). Resolves 'approved' or 'later'.
function mcpOffer(box, name, tools) {
  const {ch, rd} = mcpSplit(tools);
  const tip = x => esc((x.description || '').split(/(?<=\.)\s/)[0]);
  box.innerHTML = `<div class="mcp-sum" style="margin:10px 0 0"><h3>${esc(name)} is added</h3>
    <p>${tools.length} tools: <b>${rd.length} only read</b>${ch.length ? `; <b>${ch.length} change${ch.length === 1 ? 's' : ''} things there</b>: ${ch.map(x => `<span title="${tip(x)}">${esc(toolWords(x.name).toLowerCase())}</span>`).join(', ')}` : ', none changes anything'}.</p>
    <p class="k">Approved, a mandate's step may call ${ch.length ? `its ${rd.length} reading tools; the ${ch.length} that change things stay off` : 'its tools'}. <a href="/settings/tools/mcp/${esc(encodeURIComponent(name))}" data-go="/settings/tools/mcp/${esc(encodeURIComponent(name))}">All tools with what they do</a></p>
    <p class="acts" style="margin:10px 0 0"><button class="small" type="button" data-offer="ok">Approve</button><button class="small quiet" type="button" data-offer="later">Not now</button><span class="err"></span></p></div>`;
  return new Promise(done => {
    box.querySelector('[data-offer=later]').onclick = () => done('later');
    box.querySelector('[data-offer=ok]').onclick = async () => {
      try { await post('/api/mcp/' + encodeURIComponent(name) + '/approve', {effects: ['reads']}); done('approved'); }
      catch (e) { box.querySelector('.err').textContent = e.message; }
    };
  });
}
/// Signs in to an MCP server on the internet: its page opens in your browser, Zetlyn waits for it
/// (10 minutes at most). `true` once signed in, or when the server needs no sign-in.
async function mcpSignIn(name, url, msg) {
  msg.textContent = 'Asking the server…';
  // The tab opens on your click (a browser lets only that open one), its page once it is known.
  const tab = window.open('about:blank', '_blank');
  let s;
  try { s = await post('/api/mcp/signin', {name, url}); } catch (e) { if (tab) tab.close(); throw e; }
  if (!s.needed) { if (tab) tab.close(); return true; }
  msg.innerHTML = `Sign in in the page that opened (<a href="${esc(s.url)}" target="_blank" rel="noopener">open it again</a>); Zetlyn waits for you…`;
  // The service's page gets no hold on this one.
  if (tab) { tab.opener = null; tab.location = s.url; } else window.open(s.url, '_blank', 'noopener');
  for (let i = 0; i < 300; i++) {
    await new Promise(r => setTimeout(r, 2000));
    let st; try { st = await get('/api/mcp/signin/' + encodeURIComponent(s.id)); } catch (e) { msg.textContent = e.message; return false; }
    if (st.state === 'done') { msg.textContent = 'Signed in.'; return true; }
    if (st.state === 'failed') { msg.textContent = 'Not signed in: ' + st.note; return false; }
  }
  msg.textContent = 'The sign-in took too long: try again.';
  return false;
}
/* ---------- Add a tool: one dialog in steps (founder, 2026-12-30: a dialog instead of a form,
   a few things per step, a button to choose a folder or file instead of only typing a path).
   Each has its own address: /settings/tools/available/<kind>. ---------- */
const ADD_KINDS = {
  'block-app': {title: 'A block app', steps: ['Choose', 'Check', 'Approve']},
  program: {title: 'A program', steps: ['Folder', 'What runs', 'Approve']},
  mcp: {title: 'An MCP server', steps: ['Where', 'Name', 'Approve']},
  build: {title: 'Build a block', steps: ['Describe', 'Build', 'Check', 'Approve']},
};
let ADD = null;
function addDlg() {
  let d = $('addlg');
  if (!d) {
    document.body.insertAdjacentHTML('beforeend', '<dialog id="addlg" class="effdlg addlg" aria-labelledby="adtitle"></dialog>');
    d = $('addlg');
    d.addEventListener('cancel', e => { e.preventDefault(); addClose(ADD && ADD.left ? 'waiting' : undefined); });
    // Esc may close it without a cancel event (Chrome, without a click since): then the same.
    // A late close event after another dialog opened (it is open again) is not about that one.
    d.addEventListener('close', () => { if (ADD && !d.open) addClose(ADD.left ? 'waiting' : undefined); });
  }
  return d;
}
function addOpen(kind, push = true) {
  if (!ADD_KINDS[kind]) return;
  if (ADD && ADD.kind === kind && $('addlg') && $('addlg').open) return;
  ADD = {kind, step: 0, d: {}};
  const path = '/settings/tools/available/' + kind;
  if (push && location.pathname !== path) history.pushState({}, '', path);
  const d = addDlg();
  d.innerHTML = `<p class="k">${esc(ADD_KINDS[kind].title)}…</p>`;
  if (!d.open) d.showModal();
  addShow();
}
/// Closes the dialog; `how`: 'approved' (to Active), 'waiting' (to Waiting), else back to Available.
function addClose(how, quiet) {
  const d = $('addlg');
  if (d && d.open) d.close();
  ADD = null;
  if (quiet) return;
  if (how) TL_TAB = how === 'approved' ? 'active' : 'waiting';
  if (location.pathname.startsWith('/settings/tools')) history.replaceState({}, '', '/settings/tools/' + (how ? TL_TAB : 'available'));
  if (settings.sec === 'tools') { loadBlocks(); toolsCard(); }
}
/// The frame: title, the steps, this step's body, Back / the next action / Close.
function addFrame(body, {next, nextLabel = 'Next', back = true, close = 'Cancel', extra = ''} = {}) {
  const k = ADD_KINDS[ADD.kind];
  addDlg().innerHTML = `<div class="ad-head"><h3 id="adtitle">${esc(k.title)}</h3><button type="button" class="dockx" data-adx="1" aria-label="Close">✕</button></div>
    <ol class="ad-steps">${k.steps.map((s, i) => `<li class="${i === ADD.step ? 'on' : i < ADD.step ? 'done' : ''}"><span>${i + 1}</span>${esc(s)}</li>`).join('')}</ol>
    <div class="ad-body">${body}</div>
    <p class="err" id="admsg" role="status"></p>
    <div class="acts ad-foot">${back && ADD.step > 0 ? '<button type="button" class="small quiet" data-adback="1">Back</button>' : ''}<span class="grow"></span>${extra}${close ? `<button type="button" class="small quiet" data-adx="1">${esc(close)}</button>` : ''}${next ? `<button type="button" class="small" id="adnext">${esc(nextLabel)}</button>` : ''}</div>`;
  const d = addDlg();
  d.querySelectorAll('[data-adx]').forEach(b => b.onclick = () => addClose(ADD && ADD.left ? 'waiting' : undefined));
  const bk = d.querySelector('[data-adback]');
  if (bk) bk.onclick = () => { ADD.step = Math.max(0, ADD.step - (ADD.backBy || 1)); ADD.backBy = 0; addShow(); };
  if (next) $('adnext').onclick = async () => {
    const b = $('adnext'); b.disabled = true; $('admsg').textContent = '';
    try { await next(); } catch (e) { if ($('admsg')) $('admsg').textContent = e.message; }
    if ($('adnext')) $('adnext').disabled = false;
  };
  const first = d.querySelector('.ad-body input:not([type=radio]), .ad-body textarea');
  if (first && !first.value) first.focus();
}
/// A path field with "Choose…": the system's own picker (a page cannot learn a folder's path).
function pathField(id, value, kind, forWhat, placeholder, startFrom) {
  setTimeout(() => {
    const b = document.querySelector(`[data-adpick="${id}"]`);
    if (b) b.onclick = async () => {
      b.disabled = true;
      try {
        const r = await post('/api/pick', {kind, for: forWhat, start: startFrom ? startFrom() : ($(id).value.trim() || '')});
        if (r.path) { $(id).value = r.path; $(id).dispatchEvent(new Event('input', {bubbles: true})); }
      } catch (e) { $('admsg').textContent = e.message; }
      b.disabled = false;
    };
  }, 0);
  return `<div class="ad-path"><button type="button" class="small" data-adpick="${id}">${kind === 'file' ? 'Choose file…' : 'Choose folder…'}</button><input class="field" id="${id}" value="${esc(value || '')}" placeholder="${esc(placeholder)}" spellcheck="false" aria-label="${esc(placeholder)}"></div>`;
}
const slugOf = s => String(s || '').toLowerCase().replace(/\.[a-z0-9]+$/, '').replace(/[^a-z0-9]+/g, '-').replace(/^-+|-+$/g, '').slice(0, 40);
const baseName = p => String(p || '').replace(/[\/\\]+$/, '').split(/[\/\\]/).pop();
function addShow() {
  if (!ADD) return;
  ({'block-app': addBlockApp, program: addProgram, mcp: addMcp, build: addBuild})[ADD.kind]();
}

// A block app: choose its folder (it then waits for you, nothing runs), check it, approve it.
function addBlockApp() {
  const d = ADD.d;
  if (ADD.step === 0) return addFrame(`<p>A block app's package: a folder with <code>block.json</code>, its finished program in <code>bin/</code> and its source in <code>source/</code>.</p>
      ${pathField('adpath', d.path, 'folder', 'block_app', 'or type its path, e.g. /Users/you/blocks/news')}
      <p class="k">Installing runs nothing: it waits for your approval.</p>`, {next: async () => {
    d.path = $('adpath').value.trim();
    if (!d.path) throw new Error('Choose its folder first.');
    d.prop = await post('/api/blocks/install', {path: d.path});
    ADD.left = true; ADD.step = 1; addShow();
  }});
  return addCheck(1);
}
/// Checking a block app that waits (installed, or built by Claude Code): what it is, its tests,
/// its build; then yes or no.
function addCheck(at) {
  const d = ADD.d, p = d.prop, m = p.manifest;
  const reaches = `${m.reaches.network.length ? 'the internet: ' + m.reaches.network.map(esc).join(', ') : 'no internet'} · ${m.reaches.files ? 'reads your documents' : 'no documents'}${m.reaches.paths.length ? ' · paths: ' + m.reaches.paths.map(esc).join(', ') : ''}`;
  if (ADD.step === at) {
    addFrame(`<h4 class="ad-name">${esc(m.name)} <span class="k">${esc(m.kind)} · version ${esc(m.version)}</span></h4>
      <p>${esc(m.does)}</p>
      <dl class="ad-facts"><dt>Reaches</dt><dd>${reaches}</dd><dt>Takes → gives</dt><dd>${esc(m.input)} → ${esc(m.output)}</dd>
      <dt>Built</dt><dd>${m.build ? `reproducibly with ${esc(m.build.rustc)} for ${esc(m.build.target)}` : esc(m.language)}</dd></dl>
      <div class="ad-checks">
        <div><button type="button" class="small quiet" data-adcheck="test">Run its tests</button> <span class="k" id="adtest">${esc(d.test || '')}</span></div>
        ${m.build ? `<div><button type="button" class="small quiet" data-adcheck="build">Check its build</button> <span class="k" id="adbuild" data-build="${esc(d.buildState || '')}">${esc(d.build || 'Builds it again here from its source and compares it byte for byte (a few minutes).')}</span></div>` : ''}
      </div>`, {next: async () => { ADD.step = at + 1; addShow(); }, close: 'Close', back: ADD.kind !== 'build'});
    ADD.backBy = 0;
    addDlg().querySelectorAll('[data-adcheck]').forEach(b => b.onclick = async () => {
      const what = b.dataset.adcheck, out = $(what === 'test' ? 'adtest' : 'adbuild');
      b.disabled = true; out.textContent = what === 'test' ? 'Testing…' : 'Building it again from its source…';
      try {
        const r = await post('/api/blocks/' + m.kind + (what === 'test' ? '/test' : '/check-build'));
        if (what === 'test') d.test = r.ok ? `Tests pass (${r.output.cases} case(s)).` : 'Tests do not pass: ' + (r.output && r.output.failed != null ? r.output.failed + ' failed' : (r.log || '').slice(-200));
        else { d.build = r.note; d.buildState = r.same ? 'same' : r.checked ? 'differs' : 'unchecked'; out.dataset.build = d.buildState; }
        out.textContent = what === 'test' ? d.test : d.build;
      } catch (e) { out.textContent = e.message; }
      b.disabled = false;
    });
    return;
  }
  addFrame(`<p><b>Approve ${esc(m.name)}?</b></p><p>It then runs on this computer with its own key, reaching ${reaches}, and flows can use it as a step.</p>
    ${d.buildState === 'differs' ? '<p class="err">Its build differs from its source: do not approve it.</p>' : ''}
    <p class="k">Not now: it waits under “Waiting for you”.</p>`, {nextLabel: 'Approve', close: 'Not now', next: async () => {
    await post('/api/blocks/' + m.kind + '/approve', {code_sha256: p.code_sha256, effects: m.reaches.files ? ['reads'] : []});
    say(`${m.name} is approved.`); addClose('approved');
  }});
}

// A program: its folder, what runs there, approve.
function addProgram() {
  const d = ADD.d;
  if (ADD.step === 0) return addFrame(`<p>A script or tool on this computer, e.g. what prepares a report. First the folder it runs in.</p>
      ${pathField('adfolder', d.folder, 'folder', 'program_folder', 'or type its path, e.g. /Users/you/Documents/invest')}
      <p class="k">Zetlyn takes a fingerprint of the command and the folder's scripts and runs only the version you approved.</p>`, {next: async () => {
    d.folder = $('adfolder').value.trim();
    if (!d.folder) throw new Error('Choose its folder first.');
    if (!d.name) { d.name = slugOf(baseName(d.folder)); d.title = baseName(d.folder); }
    ADD.step = 1; addShow();
  }});
  if (ADD.step === 1) {
    addFrame(`<p>What runs in <code>${esc(d.folder)}</code>: choose the script, or type the command.</p>
      ${pathField('adfile', '', 'file', 'program_file', 'the script or program', () => d.folder)}
      <label class="ad-lab">Command<input class="field" id="adcmd" value="${esc((d.command || []).join(' '))}" placeholder="e.g. python3 make_report.py" spellcheck="false"></label>
      <div class="ad-two"><label class="ad-lab">Name<input class="field" id="adname" value="${esc(d.name || '')}" placeholder="e.g. swing-report"></label><label class="ad-lab">Title<input class="field" id="adtitl" value="${esc(d.title || '')}" placeholder="e.g. Swing report"></label></div>
      <p class="k">It cannot see what a program does: add what prepares, never what sends. A command with <code>--send</code> is never run.</p>`, {nextLabel: 'Add', next: async () => {
      const command = $('adcmd').value.trim().split(/\s+/).filter(Boolean);
      if (!command.length) throw new Error('Choose the script or type the command.');
      d.command = command; d.name = $('adname').value.trim(); d.title = $('adtitl').value.trim();
      d.added = await post('/api/programs', {name: d.name, title: d.title, folder: d.folder, command});
      ADD.left = true; ADD.step = 2; addShow();
    }});
    $('adfile').addEventListener('input', () => {
      const f = $('adfile').value.trim(), dir = d.folder.replace(/[\/\\]+$/, '');
      const rel = f.startsWith(dir + '/') || f.startsWith(dir + '\\') ? f.slice(dir.length + 1) : f;
      const run = {py: 'python3', sh: '/bin/sh', js: 'node', rb: 'ruby', pl: 'perl'}[(rel.match(/\.([a-z]+)$/i) || [])[1]];
      const q = s => /\s/.test(s) ? JSON.stringify(s) : s;
      $('adcmd').value = run ? `${run} ${q(rel)}` : q(f);
      if (!$('adname').value || $('adname').value === slugOf(baseName(d.folder))) $('adname').value = slugOf(baseName(rel));
    });
    return;
  }
  const a = d.added;
  addFrame(`<p><b>Approve ${esc(a.title)}?</b></p><p>Mandates may then run exactly <code>${esc(a.command.join(' '))}</code> in <code>${esc(a.folder)}</code>, as you, until ${a.scripts.length === 1 ? 'its script changes' : `one of its ${a.scripts.length} scripts changes`}.</p>
    <p class="k">Not now: it waits under “Waiting for you”.</p>`, {nextLabel: 'Approve', close: 'Not now', back: false, next: async () => {
    await post('/api/programs/' + encodeURIComponent(a.name) + '/approve', {effects: ['reads', 'writes_local']});
    say(`${a.title} is approved.`); addClose('approved');
  }});
}

// An MCP server: where it is, its name (and the sign-in), its tools and approve.
function addMcp() {
  const d = ADD.d;
  d.where = d.where || 'url';
  if (ADD.step === 0) {
    addFrame(`<p>Calendar, GitHub, your broker, web pages and more, through its tools. Where is it?</p>
      <div class="ad-choice" role="radiogroup">
        <label class="ad-opt"><input type="radio" name="adwhere" value="url" ${d.where === 'url' ? 'checked' : ''}><b>An address on the internet</b><span class="k">e.g. https://mcp.example.com/mcp</span></label>
        <label class="ad-opt"><input type="radio" name="adwhere" value="cmd" ${d.where === 'cmd' ? 'checked' : ''}><b>A program on this computer</b><span class="k">e.g. uvx mcp-server-fetch</span></label>
      </div>
      <div id="adwurl" ${d.where === 'url' ? '' : 'hidden'}><input class="field" id="adurl" value="${esc(d.url || '')}" placeholder="https://…" spellcheck="false" aria-label="Its address"></div>
      <div id="adwcmd" ${d.where === 'cmd' ? '' : 'hidden'}>${pathField('adprog', '', 'file', 'mcp_program', 'the program that starts it')}<label class="ad-lab">Command<input class="field" id="admcmd" value="${esc(d.cmd || '')}" placeholder="e.g. uvx mcp-server-fetch" spellcheck="false"></label></div>`, {next: async () => {
      if (d.where === 'url') {
        d.url = $('adurl').value.trim();
        if (!/^https?:\/\/\S+$/.test(d.url)) throw new Error('Its address starts with https://');
      } else {
        d.cmd = $('admcmd').value.trim();
        if (!d.cmd) throw new Error('Choose the program or type the command.');
      }
      d.name = d.name || mcpNameOf(d.where === 'url' ? d.url : d.cmd);
      ADD.step = 1; addShow();
    }});
    addDlg().querySelectorAll('[name=adwhere]').forEach(r => r.onchange = () => { d.where = r.value; $('adwurl').hidden = d.where !== 'url'; $('adwcmd').hidden = d.where !== 'cmd'; });
    $('adprog').addEventListener('input', () => { const v = $('adprog').value.trim(); $('admcmd').value = /\s/.test(v) ? JSON.stringify(v) : v; });
    return;
  }
  if (ADD.step === 1) return addFrame(`<label class="ad-lab">Its name in Zetlyn<input class="field" id="admname" value="${esc(d.name || '')}" placeholder="e.g. broker" spellcheck="false"></label>
      <p class="k">${d.where === 'url' ? `<code>${esc(d.url)}</code>. If it wants a sign-in, its page opens in your browser: you sign in there yourself, Zetlyn never sees a password.` : `<code>${esc(d.cmd)}</code> starts it on this computer.`} Zetlyn then asks it for its tools.</p>`, {nextLabel: 'Add', next: async () => {
    d.name = $('admname').value.trim();
    if (!d.name) throw new Error('Give it a name.');
    let command;
    if (d.where === 'url') {
      command = [d.url];
      if (!(await mcpSignIn(d.name, d.url, $('admsg')))) return;
    } else {
      try { command = d.cmd.startsWith('[') ? JSON.parse(d.cmd) : d.cmd.match(/"[^"]*"|\S+/g).map(s => s.replace(/^"|"$/g, '')); } catch { command = d.cmd.split(/\s+/); }
    }
    $('admsg').textContent = 'Asking it for its tools…';
    const added = await post('/api/mcp', {name: d.name, command});
    d.tools = added.tools || [];
    ADD.left = true; ADD.step = 2; addShow();
  }});
  addFrame('<div id="adoffer"></div>', {back: false, close: ''});
  mcpOffer($('adoffer'), d.name, d.tools).then(how => { say(how === 'approved' ? `${d.name} is approved.` : `${d.name} waits for your approval.`); addClose(how === 'approved' ? 'approved' : 'waiting'); });
}
/// A name for a server from its address (mcp.scalable.capital → scalable) or its command
/// (uvx mcp-server-fetch → fetch).
function mcpNameOf(s) {
  if (/^https?:\/\//.test(s)) {
    let host = ''; try { host = new URL(s).hostname; } catch {}
    if (/^[\d.]+$|^localhost$|^\[/.test(host)) return 'local';
    const parts = host.split('.').filter(p => !['mcp', 'www', 'api'].includes(p));
    return slugOf(parts.length > 1 ? parts[parts.length - 2] : parts[0] || 'server');
  }
  const words = s.replace(/^\[|\]$/g, '').split(/[\s,"]+/).filter(w => w && !w.startsWith('-') && !['uvx', 'npx', 'node', 'python', 'python3', 'deno', 'bunx', 'run', '-y'].includes(baseName(w)));
  const w = baseName(words[words.length - 1] || 'server').replace(/^@[^/]+\//, '');
  return slugOf(w.replace(/^mcp-server-|^server-|-mcp(-server)?$|^mcp-/g, '')) || 'server';
}

// Build a block: describe it, Claude Code builds it (Zetlyn packs and tests it), check, approve.
async function addBuild() {
  const d = ADD.d;
  if (ADD.step === 0) {
    let c = d.claude;
    if (!c) { try { c = d.claude = (await get('/api/blocks')).claude; } catch (e) { c = null; } if (!ADD || ADD.kind !== 'build') return; }
    const ready = c && c.installed && c.logged_in && c.cargo;
    return addFrame(`<p>Say what the block should do. Claude Code builds it in Rust in its own folder; Zetlyn builds it again from the source, runs its tests, and you decide.</p>
      ${ready ? `<textarea id="adwish" rows="4" placeholder="e.g. Watch the tenders of the city of Munich and give me new ones about IT services">${esc(d.wish || '')}</textarea>` : `<p class="err">${!c ? 'Cannot see whether Claude Code is there.' : !c.installed ? 'Install Claude Code (claude.com/claude-code), then log in.' : !c.logged_in ? 'Run claude once in the terminal and log in.' : 'Blocks are built in Rust: install it from rustup.rs.'}</p>`}
      <p class="k">Only your description and made-up test data go to Claude, never your mail or documents.</p>`, ready ? {nextLabel: 'Build it', next: async () => {
      d.wish = $('adwish').value.trim();
      await post('/api/blocks/build', {wish: d.wish});
      d.since = Date.now() / 1000 - 5; ADD.left = true; ADD.step = 1; addShow();
    }} : {});
  }
  if (ADD.step === 1) {
    addFrame('<div id="adbuildlog"><p class="k">Claude Code starts…</p></div>', {back: false, close: 'Close (it goes on)'});
    const me = ADD;
    for (;;) {
      await new Promise(r => setTimeout(r, 2500));
      if (ADD !== me || ADD.step !== 1) return;
      let st; try { st = await get('/api/blocks'); } catch { continue; }
      const b = st.builds.filter(x => x.wish === d.wish).sort((x, y) => y.started - x.started)[0];
      if (!b || !$('adbuildlog')) continue;
      $('adbuildlog').innerHTML = `<p><b>${esc({building: 'Claude Code builds…', testing: 'Zetlyn tests…', proposed: 'Built.', failed: 'It failed.'}[b.state] || b.state)}</b></p><ol class="ad-log">${b.steps.map(x => `<li>${esc(x)}</li>`).join('')}</ol>${b.error ? `<p class="err">${esc(b.error)}</p>` : ''}`;
      if (b.state === 'failed') { ADD.left = false; return; }
      if (b.state === 'proposed' && b.kind) {
        const a = st.apps.find(x => x.app.kind === b.kind);
        if (a && a.app.proposed) { d.prop = a.app.proposed; if (b.test) d.test = b.test.ok ? 'Tests pass.' : 'Tests do not pass: look before approving.'; ADD.step = 2; return addShow(); }
      }
    }
  }
  return addCheck(2);
}
const REACH = {mac: ['Reads and runs on this computer', 'It reaches what you can reach on this computer.'], outside: ['Reads from outside', 'What it asks for is seen by the other side.'], sends: ['Sends out', 'What it gets leaves this computer.']};
/// A moment as "today 07:30", "Thu 07:30", "18 Dec 07:30".
function at(t) {
  if (!t) return '';
  const d = new Date(t * 1000), n = new Date();
  const hm = d.toLocaleTimeString(undefined, {hour:'2-digit', minute:'2-digit'});
  const days = Math.round((new Date(d.toDateString()) - new Date(n.toDateString())) / 86400000);
  if (days === 0) return 'today ' + hm;
  if (days === 1) return 'tomorrow ' + hm;
  if (days === -1) return 'yesterday ' + hm;
  if (days > 1 && days < 7) return d.toLocaleDateString(undefined, {weekday:'short'}) + ' ' + hm;
  return d.toLocaleDateString(undefined, {day:'numeric', month:'short'}) + ' ' + hm;
}
function toolState(t) {
  if (!t.set_up) return ['', 'Not set up'];
  if (t.off) return ['you', 'Off: you took its access away' + (t.switched_at ? ' ' + ago(t.switched_at) : '')];
  if (t.approval && t.approval !== 'approved') return ['you', t.approval[0].toUpperCase() + t.approval.slice(1)];
  return ['ok', 'On'];
}
function toolLines(t) {
  const out = [];
  if (t.last) out.push(`Last access ${esc(at(t.last.at))}: ${esc(t.last.what)}${t.last.count ? ' (' + t.last.count + ')' : ''}`);
  if (t.look && (!t.last || t.look.at > t.last.at + 5)) out.push(`Last look ${esc(at(t.look.at))}: ${esc(t.look.note)}`);
  if (!t.last && !t.look) out.push('No access yet');
  if (t.off) out.push('Next: none while it is off');
  else if (t.next) out.push(`Next ${esc(at(t.next))}`);
  return out.join(' · ');
}
/// Connections (2026-12-18): one line each, the rest under Details. What waits for your OK says so
/// in its own row; the pause switch is in the header.
/// Settings → Tools (2026-12-22, founder: improve it as the others): your tools as cards, adding one
/// as four tiles that open their form, the building blocks below.
const TOOL_ICON = {
  program: '<rect x="3" y="4.5" width="18" height="15" rx="1.5"/><path d="M7 10l3 2-3 2M12 15h5"/>',
  mcp: '<path d="M9 3v5m6-5v5M7 8h10v3a5 5 0 0 1-10 0zm5 8v5"/>',
  app: '<rect x="4" y="4" width="7" height="7"/><rect x="13" y="4" width="7" height="7"/><rect x="4" y="13" width="7" height="7"/><path d="M16.5 13v7M13 16.5h7"/>',
  claude: '<path d="M12 3l2.2 5.8L20 11l-5.8 2.2L12 19l-2.2-5.8L4 11l5.8-2.2z"/>',
  other: '<circle cx="12" cy="12" r="7.5"/>',
};
const TL_ADD = [
  ['program', 'program', 'A program', 'A script or tool on this computer, e.g. what prepares a report.'],
  ['mcp', 'mcp', 'An MCP server', 'Calendar, GitHub, web pages and more, through its tools.'],
  ['build', 'claude', 'Build a block', 'Say what it should do; Claude Code builds it, Zetlyn tests it.'],
  ['block-app', 'app', 'A block app', 'Install one from a folder with its package.'],
];
var TL_TAB = '';
/// A tool's page: /settings/tools/mcp/scalable for the tool `mcp:scalable` (founder, 2026-12-29).
function toolPath(id) { return '/settings/tools/' + String(id).split(':').map(encodeURIComponent).join('/'); }
/// The tool a page's path names: /settings/tools/mcp/scalable, or the older /settings/tools/mcp%3Ascalable.
function toolOfPath(path) { return path.split('/').filter(Boolean).slice(2).map(decodeURIComponent).join(':'); }
async function toolsCard() {
  let list;
  try { list = await get('/api/tools'); } catch (e) { $('toolsbody').innerHTML = '<p class="err">' + esc(e.message) + '</p>'; return; }
  const waits = t => t.approval && t.approval !== 'approved';
  const unnamed = t => t.names_effects && t.approval === 'approved' && !t.effects;
  const READS = ['mail', 'calendar', 'files', 'web'];
  const reachName = {mac: 'on this computer', outside: 'reads from outside', sends: 'sends out'};
  const ts = list.filter(t => !READS.includes(t.id));
  const card = t => {
    const kind = t.id.includes('claude') ? 'claude' : t.id.split(':')[0], k = TOOL_ICON[kind] ? kind : 'other';
    const state = !t.set_up ? ['', 'not set up'] : t.off ? ['you', 'off: you took its access away'] : waits(t) ? ['you', t.approval] : unnamed(t) ? ['you', 'say what it does'] : ['ok', 'on'];
    const act = waits(t) || unnamed(t) ? `<button class="small" type="button" data-tool="${esc(t.id)}">${waits(t) ? 'Look and approve' : 'Name it'}</button>` : '';
    const used = t.uses.length ? `used by ${t.uses.length} mandate${t.uses.length > 1 ? 's' : ''}` : 'not used yet';
    return `<section class="ab-card tl-card" data-tool="${esc(t.id)}" tabindex="0" role="button">
      <div class="ar-head"><svg viewBox="0 0 24 24" aria-hidden="true">${TOOL_ICON[k]}</svg><div><b class="ar-name">${esc(t.name)}</b><span class="tl-reach tl-${esc(t.reach)}">${t.remote ? 'on the internet' : esc(reachName[t.reach] || t.reach)}</span></div><span class="chev" aria-hidden="true">›</span></div>
      <p class="tl-state"><span class="dot ${state[0]}"></span>${esc(state[1])}</p>
      <p class="k tl-used">${esc(used)}${t.last ? ` · last ${esc(at(t.last.at))}` : ''}</p>${act}</section>`;
  };
  // Three tabs (founder, 2026-12-29): what is active, what waits for you, what you can add.
  const groups = {active: ts.filter(t => t.set_up && !waits(t) && !unnamed(t)), waiting: ts.filter(t => t.set_up && (waits(t) || unnamed(t))), available: ts.filter(t => !t.set_up)};
  const want = location.pathname.split('/')[3];
  if (want && groups[want]) TL_TAB = want;
  if (!TL_TAB) TL_TAB = groups.waiting.length ? 'waiting' : groups.active.length ? 'active' : 'available';
  // The same tabs as Connections (founder, 2026-12-30): framed, a count in a small badge.
  $('tltabs').innerHTML = [['active', 'Active'], ['waiting', 'Waiting for you'], ['available', 'Available']].map(([k, l]) => `<button role="tab" type="button" data-tltab="${k}" aria-selected="${k === TL_TAB}" class="${k === TL_TAB ? 'on' : ''}">${l}${k === 'available' ? '' : `<span class="n">${groups[k].length}</span>`}</button>`).join('');
  const shown = groups[TL_TAB];
  const empty = {active: 'Nothing is active yet: what you approve shows here.', waiting: 'Nothing waits for you.', available: ''}[TL_TAB];
  $('toolsbody').innerHTML = shown.length ? `${TL_TAB === 'available' ? '<h3 class="tl-h">Built in, not set up yet</h3>' : ''}<div class="ar-grid">${shown.map(card).join('')}</div>`
    : empty ? `<div class="ab-card tl-empty"><p class="k" style="margin:0">${empty} Zetlyn reads mail, calendars and folders through <a href="/settings/connections" data-go="/settings/connections">Connections</a>; tools are extra, each runs only after you approve it.</p></div>` : '';
  $('tlavail').hidden = TL_TAB !== 'available';
  $('tltabs').onclick = e => { const b = e.target.closest('[data-tltab]'); if (!b) return; TL_TAB = b.dataset.tltab; history.replaceState(history.state, '', '/settings/tools/' + TL_TAB); toolsCard(); };
  if (!$('tladd').childElementCount) {
    $('tladd').innerHTML = TL_ADD.map(([box, icon, name, what]) => `<button class="tl-tile" type="button" data-tladd="${box}"><svg viewBox="0 0 24 24" aria-hidden="true">${TOOL_ICON[icon]}</svg><b>${name}</b><span>${what}</span></button>`).join('');
    // Each opens its dialog, in steps (2026-12-30).
    $('tladd').onclick = e => { const b = e.target.closest('[data-tladd]'); if (b) addOpen(b.dataset.tladd); };
  }
  later(() => { if (settings.sec === 'tools') toolsCard(); }, 30000);
}
async function toolDetail(id) {
  let t;
  try { t = await get('/api/tools/' + encodeURIComponent(id)); } catch (e) { $('tooldetail').innerHTML = '<p class="err">' + esc(e.message) + '</p>'; return; }
  crumbs([{label:'Settings', go:'/settings'}, {label:'Tools', go:'/settings/tools'}, {label:t.name, go:''}], 'a hand-off or a setting');
  const [dot, state] = toolState(t);
  const kind = id.split(':')[0];
  const approve = kind === 'program' ? (t.approval === 'waits for your approval' ? `<button class="small" data-progapprove="${esc(id.slice(8))}">Approve</button>` : t.approval === 'changed since you approved it' ? `<button class="small" data-progagain="${esc(id.slice(8))}">Look again</button>` : '') + `<button class="small quiet" data-progremove="${esc(id.slice(8))}">Remove</button>`
    : kind === 'mcp' ? (t.approval === 'waits for your approval' ? `<button class="small" data-mcpapprove="${esc(id.slice(4))}">Approve</button>` : '') + (t.remote ? `<button class="small${t.remote.signed_in ? ' quiet' : ''}" data-mcpsignin="${esc(id.slice(4))}" data-url="${esc(t.remote.url)}">${t.remote.signed_in ? 'Sign in again' : 'Sign in'}</button>` : '') + `<button class="small quiet" data-mcpremove="${esc(id.slice(4))}">Remove</button>`
    : kind === 'app' ? `<button class="small quiet" data-go="/settings/blocks">Approve or remove in Building blocks</button>` : '';
  const control = t.switchable ? (t.off
      ? `<div class="box" style="max-width:none;margin-top:12px"><b>Its access is off.</b> <span class="k">Nothing of it runs: mandates that need it stop at that step and show it under Problems.</span><p class="acts" style="margin:8px 0 0"><button class="small" data-toolon="${esc(id)}">Allow access again</button></p></div>`
      : `<div class="box" style="max-width:none;margin-top:12px"><b>Take its access away</b> <span class="k">at once: Zetlyn checks this before every access. Mandates that need it stop at that step until you allow it again; nothing is lost.</span><p class="acts" style="margin:8px 0 0"><button class="small" data-tooloff="${esc(id)}">Take access away</button></p></div>`)
    : '';
  const extra = id === 'mail' || id === 'calendar' ? `<p class="acts"><button class="small quiet" data-go="${connTab(id)}">${id === 'mail' ? 'Mail' : 'Calendar'} connections</button>${id === 'mail' ? '<button class="small quiet" data-connect="macos-mail">Check that Zetlyn may read Mail</button>' : ''}</p>` : '';
  const uses = t.uses.length ? `<table><thead><tr><th>Who</th><th>Area</th><th>When</th><th>Next</th></tr></thead><tbody>${t.uses.map(u => `<tr><td>${u.mandate ? `<a href="/mandates/${esc(u.mandate)}" data-go="/mandates/${esc(u.mandate)}">${esc(u.name)}</a>` : esc(u.name)}${u.paused ? ' <span class="k">(paused)</span>' : ''}</td><td class="k">${esc(u.area)}</td><td class="k">${esc(u.when)}</td><td>${t.off ? '<span class="k">off</span>' : u.next ? esc(at(u.next)) : '<span class="k">when it happens</span>'}</td></tr>`).join('')}</tbody></table>` : '<p class="k">No mandate uses it yet.</p>';
  const names = {};
  try { Object.entries((await get('/api/overview')).mandates || {}).forEach(([k, m]) => names[k] = m.name); } catch {}
  const who = b => names[b] ? `<a href="/mandates/${esc(b)}" data-go="/mandates/${esc(b)}">${esc(names[b])}</a>` : esc(b);
  const accesses = t.accesses.length ? t.accesses.map(a => `<div class="setrow" style="align-items:flex-start;margin-top:6px"><div style="flex:1;min-width:0"><b>${esc(at(a.at))}</b> · ${esc(a.what)} <span class="k">· for ${who(a.by)}</span>
      ${a.items.length ? `<details ${a.items.length <= 3 ? 'open' : ''}><summary class="k">${a.items.length} thing(s)</summary><div style="font-size:13px">${a.items.map(i => esc(i)).join('<br>')}</div></details>` : ''}</div></div>`).join('')
    : '<p class="k">Nothing recorded' + (t.total ? '' : ' yet') + '.</p>';
  if (kind === 'mcp') return mcpDetail(t, id, {dot, state, uses, accesses});
  if (kind === 'app') return appDetail(t, id, {dot, state, uses, accesses});
  $('tooldetail').innerHTML = `<div class="k"><span class="dot ${dot}"></span>${esc(state)} · ${esc((REACH[t.reach] || [t.reach])[0])}</div>
    <h2 style="margin:4px 0 6px">${esc(t.name)}</h2>
    <p style="max-width:760px">${esc(t.what)}</p>
    ${t.names_effects && t.approval && t.approval !== 'waits for your approval' ? `<p class="k" style="max-width:760px">${t.effects ? `What it does, as you named it: <b>${esc(effectWords(t.effects))}</b>.` : '<b>What it does is not named yet:</b> until you name it, Zetlyn holds back every step that uses it.'} <button class="small quiet" data-nameeff="${esc(id)}" data-current="${esc(JSON.stringify(t.effects || []))}">${t.effects ? 'Change' : 'Name what it does'}</button></p>` : ''}
    ${approve ? `<p class="acts">${approve}</p>` : ''}${extra}
    ${control}
    <h3 class="seth">When</h3><p class="k">${esc(t.when)}${t.look ? ` · last look ${esc(at(t.look.at))}: ${esc(t.look.note)}` : ''}${!t.off && t.next ? ` · next ${esc(at(t.next))}` : ''}</p>
    ${uses}
    <h3 class="seth">What it read and did <span class="k" style="font-weight:400">· ${t.total} in all, newest first${t.total > t.accesses.length ? ', the last ' + t.accesses.length + ' shown' : ''}</span></h3>
    <p class="k">The things read are kept sealed on this computer. A look that found nothing is not listed (see "last look").</p>
    ${accesses}
    ${t.total ? `<p class="acts" style="margin-top:14px"><button class="small quiet" data-toolforget="${esc(id)}">Forget its history</button><span class="k">Erases what it read from the record; that it ran stays in the signed log.</span></p>` : ''}`;
}
/// A block app's page (founder, 2026-12-30: it could not be removed, and looked awful): like an MCP
/// server's, what it is, checking and approving it, where it is used, Remove.
async function appDetail(t, id, {dot, state, uses, accesses}) {
  const kind = id.slice(4);
  let x = null;
  try { x = ((await get('/api/blocks')).apps || []).find(a => a.app.kind === kind) || null; } catch {}
  if (!x) { $('tooldetail').innerHTML = `<h2 style="margin:6px 0 2px">${esc(t.name)}</h2><p class="k">This block app is not installed (any more).</p>`; return; }
  const a = x.app, p = a.proposed, ap = a.approved, m = (p || ap || a).manifest;
  const reach = mm => `${mm.reaches.network.length ? 'the internet: ' + mm.reaches.network.map(esc).join(', ') : 'no internet'} · ${mm.reaches.files ? 'reads your documents' : 'no documents'}${mm.reaches.paths.length ? ' · paths: ' + mm.reaches.paths.map(esc).join(', ') : ''}`;
  const built = mm => mm.build ? `reproducibly with ${esc(mm.build.rustc)} for ${esc(mm.build.target)}` : esc(mm.language);
  const sha = (p || ap || {}).code_sha256 || '';
  const running = x.running ? `running${x.running.pid ? ` (process ${esc(x.running.pid)})` : ''}` : ap ? 'not running' : '';
  const sum = p ? `<div class="mcp-sum"><h3>${ap ? 'A new version waits for your approval' : 'Before you approve'}</h3>
      <p>It reaches ${reach(p.manifest)}. Approved, it runs on this computer with its own key, and flows can use it as a step.</p>
      <div class="ad-checks" style="margin:8px 0">
        <div><button type="button" class="small quiet" data-appcheck="test">Run its tests</button> <span class="k" id="aptest"></span></div>
        ${p.manifest.build ? `<div><button type="button" class="small quiet" data-appcheck="build">Check its build</button> <span class="k" id="apbuild">Builds it again here from its source and compares it byte for byte (a few minutes).</span></div>` : ''}
      </div>
      <p class="acts" style="margin:10px 0 0"><button class="small" data-appapprove="${esc(p.code_sha256)}" data-files="${p.manifest.reaches.files ? 1 : ''}">Approve</button><button class="small quiet" data-go="/settings/tools/waiting">Not now</button></p></div>`
    : `<p class="k" style="max-width:780px;margin-top:12px">Approved: flows can use it as the step “${esc(m.name)}”. Only this version runs; a new one waits for you again.</p>`;
  $('tooldetail').innerHTML = `<div class="mcp-head"><span><span class="dot ${dot}"></span>${esc(state)}</span><span>Block app · ${esc(m.kind)}</span>${running ? `<span>${running}</span>` : ''}</div>
    <h2 style="margin:6px 0 2px">${esc(m.name)}</h2>
    <p style="max-width:780px;margin:4px 0 0">${esc(m.does)}</p>
    ${sum}
    <h3 class="seth">What it is</h3>
    <div class="mcp-row"><b>Takes → gives</b><span class="k">${esc(m.input)} → ${esc(m.output)}</span></div>
    <div class="mcp-row"><b>Reaches</b><span class="k">${reach(m)}</span></div>
    <div class="mcp-row"><b>Built</b><span class="k">${built(m)} · version ${esc(m.version)}${sha ? ` · <code title="${esc(sha)}">${esc(sha.slice(0, 12))}</code>` : ''}</span></div>
    <div class="mcp-row"><b>Its key</b><span class="k">${(ap ? ap.grants : x.grants_if_approved || []).map(g => `<code>${esc(g)}</code>`).join(' · ') || 'none yet'}</span></div>
    <h3 class="seth">Use</h3>
    <div class="mcp-row"><b>Used by</b><div style="flex:1;min-width:0">${uses}</div></div>
    <div class="mcp-row"><b>When</b><span class="k">${esc(t.when)}${t.off ? ' · its access is off: nothing of it runs' : ''}</span>${t.off ? `<button class="small" data-toolon="${esc(id)}">Allow access again</button>` : ''}</div>
    ${x.log ? `<details class="mcp-row" style="display:block"><summary><b>Its log</b> <span class="k">the last lines</span></summary><pre class="mcp-out">${esc(x.log)}</pre></details>` : ''}
    <h3 class="seth">What it read and did <span class="k" style="font-weight:400">· ${t.total} in all, newest first${t.total > t.accesses.length ? ', the last ' + t.accesses.length + ' shown' : ''}</span></h3>
    ${accesses}
    <div class="mcp-foot">${!p ? '<button class="small quiet" data-appcheck="test">Run its tests</button>' + (m.build ? '<button class="small quiet" data-appcheck="build">Check its build</button>' : '') + '<span class="k" id="aptest"></span><span class="k" id="apbuild"></span>' : ''}${t.switchable && !t.off && ap ? `<button class="small quiet" data-tooloff="${esc(id)}">Take access away</button>` : ''}${t.total ? `<button class="small quiet" data-toolforget="${esc(id)}">Forget its history</button>` : ''}<button class="small quiet" data-appremove="${esc(kind)}">Remove</button></div>`;
  const box = $('tooldetail');
  box.querySelectorAll('[data-appcheck]').forEach(b => b.onclick = async () => {
    const what = b.dataset.appcheck, out = $(what === 'test' ? 'aptest' : 'apbuild');
    b.disabled = true; out.textContent = what === 'test' ? 'Testing…' : 'Building it again from its source…';
    try {
      const r = await post('/api/blocks/' + kind + (what === 'test' ? '/test' : '/check-build'));
      out.textContent = what === 'test' ? (r.ok ? `Tests pass (${r.output.cases} case(s)).` : 'Tests do not pass: ' + (r.output && r.output.failed != null ? r.output.failed + ' failed' : (r.log || '').slice(-200))) : r.note;
      if (what === 'build') out.dataset.build = r.same ? 'same' : r.checked ? 'differs' : 'unchecked';
    } catch (e) { out.textContent = e.message; }
    b.disabled = false;
  });
  const apv = box.querySelector('[data-appapprove]');
  if (apv) apv.onclick = async () => {
    try { await post('/api/blocks/' + kind + '/approve', {code_sha256: apv.dataset.appapprove, effects: apv.dataset.files ? ['reads'] : []}); say(`${m.name} is approved.`); toolDetail(id); }
    catch (e) { $('aptest').textContent = e.message; }
  };
  box.querySelector('[data-appremove]').onclick = async () => {
    if (!confirm(`Remove ${m.name}? Flows that use it then wait at that step.`)) return;
    try { await post('/api/blocks/' + kind + '/remove'); say(`${m.name} is removed.`); go('/settings/tools'); } catch (e) { alert(e.message); }
  };
}
/// The structure of an answer without its values: field names, types, list lengths (to show or
/// pass on what a tool gives, without what it says).
function shapeOf(v, depth = 0) {
  const pad = '  '.repeat(depth);
  if (Array.isArray(v)) return v.length ? `list of ${v.length}, each:\n${pad}  ${shapeOf(v[0], depth + 1)}` : 'empty list';
  if (v && typeof v === 'object') { const ks = Object.keys(v); return ks.length ? '{\n' + ks.map(k => `${pad}  ${k}: ${shapeOf(v[k], depth + 1)}`).join('\n') + `\n${pad}}` : '{}'; }
  return v === null ? 'null' : typeof v;
}
document.addEventListener('click', async e => {
  const b = e.target.closest('[data-trytool]'); if (!b) return;
  const tool = b.dataset.trytool, out = document.querySelector(`[data-tryout="${CSS.escape(tool)}"]`), name = location.pathname.split('/').filter(Boolean).slice(-1)[0];
  let args; try { args = JSON.parse(document.querySelector(`[data-tryargs="${CSS.escape(tool)}"]`).value || '{}'); } catch { out.hidden = false; out.textContent = 'The arguments are not valid JSON, e.g. {"isin": "US0378331005"}.'; return; }
  out.hidden = false; out.textContent = 'Asking…'; b.disabled = true;
  try {
    const r = await post('/api/mcp/' + encodeURIComponent(decodeURIComponent(name)) + '/try', {tool, arguments: args});
    let v = null; try { v = JSON.parse(r.text); } catch {}
    out.textContent = (r.error ? 'The server answered with an error.\n' : '') + (b.dataset.shape ? (v === null ? `Text, ${r.text.length} characters (not JSON).` : shapeOf(v)) : (v === null ? r.text : JSON.stringify(v, null, 2)));
  } catch (err) { out.textContent = err.message; }
  b.disabled = false;
});
/// A tool's name as words: get_portfolio_holdings → Portfolio holdings.
function toolWords(n) {
  const w = (n || '').replace(/^(get|list|fetch|read)_/, '').replace(/[_-]+/g, ' ').trim();
  return w ? w[0].toUpperCase() + w.slice(1) : n;
}
/// An MCP server's page (founder, 2026-12-29): what approving means first, its tools as what only
/// reads and what changes things, the sign-in as a line, the rare actions quiet at the bottom.
async function mcpDetail(t, id, {dot, state, uses, accesses}) {
  const name = id.slice(4);
  let srv = {};
  try { srv = ((await get('/api/blocks')).mcp || []).find(x => x.name === name) || {}; } catch {}
  const tools = srv.tools || [], {ch, rd} = mcpSplit(tools);
  const where = t.remote ? (() => { try { return new URL(t.remote.url).host; } catch { return t.remote.url; } })() : '';
  const waits = t.approval === 'waits for your approval';
  // What a tool takes, as its schema says: name, type or allowed values, required, what it is.
  const argList = x => {
    const sc = x.input_schema || x.inputSchema || {}, p = sc.properties || {}, req = sc.required || [];
    const ks = Object.keys(p);
    if (!ks.length) return '<p class="k" style="font-size:12.5px">Takes no arguments.</p>';
    const kind = d => d.enum ? 'one of ' + d.enum.map(v => JSON.stringify(v)).join(', ') : (d.type || (d.anyOf || d.oneOf || []).map(o => o.enum ? 'one of ' + o.enum.map(v => JSON.stringify(v)).join(', ') : o.type).filter(Boolean).join(' or ') || 'any') + (d.items && d.items.enum ? ' of ' + d.items.enum.map(v => JSON.stringify(v)).join(', ') : '') + (d.pattern ? ` (pattern ${d.pattern})` : '') + (d.minimum !== undefined || d.maximum !== undefined ? ` (${d.minimum ?? ''}…${d.maximum ?? ''})` : '') + (d.default !== undefined ? `, default ${JSON.stringify(d.default)}` : '');
    return `<ul class="mcp-args">${ks.map(k => `<li><code>${esc(k)}</code> ${req.includes(k) ? '<b>required</b> · ' : ''}${esc(kind(p[k]))}${p[k].description ? ` <span class="k">— ${esc(p[k].description)}</span>` : ''}</li>`).join('')}</ul>`;
  };
  // A reading tool can be tried here: its arguments, then its answer or only its structure.
  const tryArgs = x => { const p = (x.input_schema || x.inputSchema || {}).properties || {}, req = (x.input_schema || x.inputSchema || {}).required || []; const o = {}; Object.keys(p).filter(k => req.includes(k)).forEach(k => o[k] = p[k].default !== undefined ? p[k].default : p[k].enum ? p[k].enum[p[k].enum.length > 6 ? p[k].enum.length - 2 : 0] : p[k].type === 'number' || p[k].type === 'integer' ? 0 : /isin/i.test(k) ? 'US0378331005' : ''); return JSON.stringify(o); };
  const col = (list, cls, title) => `<div class="mcp-col ${cls}"><h4>${title} (${list.length})</h4>${list.length ? list.map(x => `<details><summary>${esc(toolWords(x.name))}<code>${esc(x.name)}</code></summary><p>${esc(x.description || 'No description.')}</p>${argList(x)}${cls === 'rd' ? `<div class="mcp-try"><input class="field" data-tryargs="${esc(x.name)}" value="${esc(tryArgs(x))}" title="Arguments as JSON" style="font:12.5px var(--mono);max-width:100%"><p class="acts" style="margin:6px 0"><button class="small quiet" type="button" data-trytool="${esc(x.name)}" data-shape="1">Try: structure only</button><button class="small quiet" type="button" data-trytool="${esc(x.name)}">Try: whole answer</button></p><pre class="mcp-out" data-tryout="${esc(x.name)}" hidden></pre></div>` : ''}</details>`).join('') : '<p class="k">None.</p>'}</div>`;
  const chNames = ch.slice(0, 6).map(x => esc(toolWords(x.name).toLowerCase())).join(', ') + (ch.length > 6 ? ` and ${ch.length - 6} more` : '');
  const sum = waits ? `<div class="mcp-sum"><h3>Before you approve</h3>
      <p>${tools.length} tools: <b>${rd.length} only read</b>${ch.length ? `; <b>${ch.length} change${ch.length === 1 ? 's' : ''} things${where ? ' at ' + esc(where) : ''}</b>: ${chNames}` : ', none changes anything'}.</p>
      <p class="k">Approved, a mandate's step may call ${ch.length ? `its ${rd.length} reading tools; the ${ch.length} that change things stay off` : 'its tools'}, and only the one it names.</p>
      <p class="acts" style="margin:10px 0 0"><button class="small" data-mcpapprove="${esc(name)}">Approve</button><button class="small quiet" data-go="/settings/tools">Not now</button></p></div>`
    : `<p class="k" style="max-width:780px;margin-top:12px">Approved: mandates may call ${ch.length ? `its ${rd.length} reading tools; the ${ch.length} that change things stay off` : 'its tools'}.</p>`;
  const reach = t.remote ? `On the internet: ${esc(where)}` : `Started on this computer: <code>${esc((srv.command || []).join(' '))}</code>`;
  const signed = t.remote ? (t.remote.signed_in ? '<span class="ok">✓ Signed in</span>' : '<span class="no">Not signed in</span>') : '';
  $('tooldetail').innerHTML = `<div class="mcp-head"><span><span class="dot ${dot}"></span>${esc(state)}</span><span>${reach}</span>${signed}${ch.length ? `<span>${ch.length === 1 ? '1 tool changes' : ch.length + ' tools change'} things there</span>` : ''}</div>
    <h2 style="margin:6px 0 2px">${esc(name)}</h2>
    ${sum}
    <h3 class="seth">Tools</h3>
    <div class="mcp-cols">${col(rd, 'rd', 'Only reads')}${col(ch, 'ch', 'Changes things · off')}</div>
    <h3 class="seth">Use</h3>
    ${t.remote ? `<div class="mcp-row"><b>Sign-in</b><span class="k">${t.remote.signed_in ? `Signed in at ${esc(where)}; the access is renewed on its own. If it ends, steps stop and say so.` : `Not signed in: steps that use it stop until you sign in.`}</span><button class="small${t.remote.signed_in ? ' quiet' : ''}" data-mcpsignin="${esc(name)}" data-url="${esc(t.remote.url)}">${t.remote.signed_in ? 'Sign in again' : 'Sign in'}</button></div>` : ''}
    <div class="mcp-row"><b>Used by</b><div style="flex:1;min-width:0">${uses}</div></div>
    <div class="mcp-row"><b>When</b><span class="k">${esc(t.when)}${t.off ? ' · its access is off: nothing of it runs' : ''}</span>${t.off ? `<button class="small" data-toolon="${esc(id)}">Allow access again</button>` : ''}</div>
    <h3 class="seth">What it read and did <span class="k" style="font-weight:400">· ${t.total} in all, newest first${t.total > t.accesses.length ? ', the last ' + t.accesses.length + ' shown' : ''}</span></h3>
    ${accesses}
    <div class="mcp-foot">${t.off ? '' : `<button class="small quiet" data-tooloff="${esc(id)}">Take access away</button>`}${t.total ? `<button class="small quiet" data-toolforget="${esc(id)}">Forget its history</button>` : ''}<button class="small quiet" data-mcpremove="${esc(name)}">Remove</button></div>`;
}
document.addEventListener('click', async e => {
  const row = e.target.closest('[data-tool]');
  if (row && !e.target.closest('[data-connect]')) { go(toolPath(row.dataset.tool)); return; }
  const off = e.target.closest('[data-tooloff]'), on = e.target.closest('[data-toolon]'), fg = e.target.closest('[data-toolforget]');
  const pa = e.target.closest('#tooldetail [data-progapprove]'), pg = e.target.closest('#tooldetail [data-progagain]'), pr = e.target.closest('#tooldetail [data-progremove]');
  const ma = e.target.closest('#tooldetail [data-mcpapprove]'), mr = e.target.closest('#tooldetail [data-mcpremove]'), nf = e.target.closest('#tooldetail [data-nameeff]');
  const ms = e.target.closest('#tooldetail [data-mcpsignin]');
  if (ms) { ms.disabled = true; const m = document.createElement('span'); m.className = 'k'; ms.after(m); try { if (await mcpSignIn(ms.dataset.mcpsignin, ms.dataset.url, m)) toolDetail('mcp:' + ms.dataset.mcpsignin); } catch (err) { m.textContent = err.message; } ms.disabled = false; return; }
  const id = (off || on || fg || {dataset: {}}).dataset.tooloff || (on || {dataset: {}}).dataset.toolon || (fg || {dataset: {}}).dataset.toolforget;
  try {
    if (off && confirm('Take its access away now? Mandates that need it stop at that step until you allow it again.')) { await post('/api/tools/' + encodeURIComponent(id) + '/switch', {on: false}); say('Access taken away.'); }
    else if (on) { await post('/api/tools/' + encodeURIComponent(id) + '/switch', {on: true}); say('Access allowed again.'); }
    else if (fg && confirm('Forget what it read? The things read are erased; that it ran stays in the log.')) { await post('/api/tools/' + encodeURIComponent(id) + '/forget', {}); say('Forgotten.'); }
    else if (pa) { const fx = await nameEffects('Approve this program? Mandates may then run exactly this command in this folder, as you, until a script changes.', ['reads', 'writes_local']); if (!fx) return; await post('/api/programs/' + pa.dataset.progapprove + '/approve', {effects: fx}); }
    else if (pg) { const p = (await get('/api/programs')).find(x => x.name === pg.dataset.progagain); await post('/api/programs', {name: p.name, title: p.title, folder: p.folder, command: p.command}); say('Read again: look at the scripts, then approve.'); }
    else if (pr && confirm('Remove this program? Mandates that run it stop at that step.')) { await post('/api/programs/' + pr.dataset.progremove + '/remove'); return go('/settings/tools'); }
    // Yes or no (founder, 2026-12-29): approved, mandates call only its tools that read.
    else if (ma) { await post('/api/mcp/' + ma.dataset.mcpapprove + '/approve', {effects: ['reads']}); say('Approved: mandates may call its tools that read.'); }
    else if (nf) {
      const [k, n] = [nf.dataset.nameeff.split(':')[0], nf.dataset.nameeff.slice(nf.dataset.nameeff.indexOf(':') + 1)];
      const fx = await nameEffects('What does it do?', JSON.parse(nf.dataset.current || '[]')); if (!fx) return;
      if (k === 'program') await post('/api/programs/' + n + '/approve', {effects: fx});
      else if (k === 'mcp') await post('/api/mcp/' + n + '/approve', {effects: fx});
      else await post('/api/blocks/' + n + '/effects', {effects: fx});
      say('Noted what it does.');
    }
    else if (mr && confirm('Remove this MCP server?')) { await post('/api/mcp/' + mr.dataset.mcpremove + '/remove'); return go('/settings/tools'); }
    else return;
  } catch (err) { alert(err.message); return; }
  if (settings.sec === 'tool') toolDetail(toolOfPath(location.pathname));
});
document.addEventListener('click', e => { const b = e.target.closest('[data-connect]'); if (b) go('/settings/connections/' + b.dataset.connect); });

async function wizard(n) {
  const w = $('wizard');
  clearTimeout(timer);
  crumbs([{label:'Settings', go:'/settings'}, {label:'Connect Mail', go:''}], 'a hand-off or a setting');
  // Checks that Zetlyn may read Mail; the accounts are chosen per connection.
  w.innerHTML = '<p class="k">Checking what Zetlyn may read… macOS may ask now whether Zetlyn may control Mail.</p>';
  w.scrollIntoView({behavior:'smooth', block:'start'});
  let c;
  try { c = await post('/api/connections/macos-mail/check'); } catch (e) { w.innerHTML = '<p class="err">' + esc(e.message) + '</p>'; return; }
  if (c.ok) { w.innerHTML = `<div class="good">Zetlyn may read Mail: ${c.accounts.length} account(s). Choose per connection which ones it reads.</div>`; return; }
  w.innerHTML = c.problems.map(p => problem(p, c.started_by)).join('') +
    '<p class="k">Zetlyn checks again every few seconds. <button class="small quiet" id="again">Check now</button></p>';
  $('again').onclick = () => wizard(1);
  // Again only while its page is open: elsewhere it would keep asking macOS for the Mail app.
  later(() => { if (location.pathname === '/settings/connections/macos-mail') wizard(1); }, 4000);
}
function problem(p, startedBy) {
  if (p.code === 'no-full-disk-access') return `<div class="problem"><b>Zetlyn may not read Mail's files yet.</b>
    <div style="margin:4px 0 8px">Mail keeps its mail on this Mac. To read it (read-only), <b>${esc(startedBy)}</b> needs Full Disk Access${startedBy === 'Zetlyn' ? '' : ', because it started Zetlyn'}.
    ${startedBy === 'Zetlyn'
      ? 'In System Settings → Privacy &amp; Security → Full Disk Access, switch on Zetlyn (if it is not in the list, add it with + from Applications), then restart Zetlyn.'
      : `In System Settings → Privacy &amp; Security → Full Disk Access, switch on ${esc(startedBy)}. If it still says no afterwards, quit ${esc(startedBy)}, open it again and start Zetlyn again.`}</div>
    <button class="small" data-pane="full-disk-access">Open System Settings</button>${startedBy === 'Zetlyn' ? ' <button class="small quiet" data-restartz="1">Restart Zetlyn</button>' : ''}<div class="k" style="margin-top:6px">${esc(p.message)}</div></div>`;
  if (p.code === 'no-automation') return `<div class="problem"><b>Zetlyn may not ask Mail for its accounts.</b>
    <div style="margin:4px 0 8px">Zetlyn asks Mail only for account names and addresses. Allow it in System Settings → Privacy &amp; Security → Automation (${esc(startedBy)} → Mail). Mail must be set up on this Mac.</div>
    <button class="small" data-pane="automation">Open System Settings</button><div class="k" style="margin-top:6px">${esc(p.message)}</div></div>`;
  return `<div class="problem"><b>Mail cannot be read.</b><div>${esc(p.message)}</div></div>`;
}
$('wizard').addEventListener('click', async e => {
  const b = e.target.closest('[data-pane]'); if (!b) return;
  try { await post('/api/connections/macos-mail/open-settings', {pane: b.dataset.pane}); } catch (err) { b.insertAdjacentHTML('afterend', '<div class="err">' + esc(err.message) + '</div>'); }
});

