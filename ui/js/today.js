/* ---------- dashboard ---------- */
const EXAMPLES = [
  {job:'Brief me', name:'Morning briefing', kind:'ongoing', needs:[], template:'briefing', goal:'Every morning a short briefing: what came in, what is due, what needs me today.',
   first_steps:['Agree on the sources and the time', 'Write the first briefing for me to check', 'Keep the same form every day'], questions:['Which sources, and by what time?'], line:'Tell me every morning what matters today.'},
  {job:'Watch for me', name:'Tender watch', kind:'ongoing', needs:[], template:'tenders', goal:'New public tenders for software development in Germany are found; I only hear about the ones that fit my work.',
   first_steps:['Every 6 hours, read the new tenders on service.bund.de (with the bundled tender block, after you approve it)', 'Let the model judge each new tender against what I do', 'Keep the ones that fit'], questions:[], line:'Watch tenders or offers and only tell me about good matches.'},
  {job:'Remember for me', name:'Contract deadlines', kind:'ongoing', needs:[], goal:'No notice period or renewal date of my contracts passes without me knowing in time.',
   first_steps:['Collect the contracts and their dates', 'Remind me in time before each deadline'], questions:['Which contracts?'], line:'Make sure I never miss a contract deadline.'},
  {job:'Prepare for me', name:'Replies to customer mails', kind:'ongoing', needs:['mail'], template:'inbox', goal:'Customer mails that need an answer are found and a reply is drafted for me to check; nothing is sent by itself.',
   first_steps:['Watch incoming mail for customer questions', 'Draft a reply for each', 'Show me the drafts'], questions:[], line:'Prepare replies to customer mails for me to check.'},
  {job:'Do it for me', name:'Incoming invoices', kind:'ongoing', needs:['mail'], goal:'Every invoice that arrives by mail is found, read, checked against what is expected and listed with its due date. Nothing is paid; anything unusual comes to me.',
   first_steps:['Watch incoming mail for PDFs that look like invoices', 'Ask me about each new sender', 'List amount and due date of each invoice', 'Point out what is unusual'], questions:[], template:'invoices', line:'Collect the invoices that arrive by mail and tell me what is due.'},
];
/// Today: what needs you, the briefing, and one line on what Zetlyn cost you.
let LOOKED_VISIT = false, SINCE = null;
async function home() {
  LOOKED_VISIT = false;
  show('home');
  crumbs([{label:'Today', go:'/'}], 'a hand-off or a setting');
  $('tell').placeholder = 'Tell me what you want taken care of';
  let o, m;
  try { [o, m] = await Promise.all([get('/api/overview'), get('/api/model')]); } catch (e) { $('banner').innerHTML = '<p class="err">Could not load: ' + esc(e.message) + '</p>'; return; }
  if (!m.space) { go('/setup', true); return; }
  const ms = Object.entries(o.mandates || {});
  const ready = modelReady(m), modelOk = ready.ok;
  $('banner').innerHTML = modelOk ? '' : `<div class="problem"><b>Zetlyn cannot think right now.</b> ${ready.why} Your mandates wait until it works again. <button class="small" data-go="/settings/model">Fix it</button></div>`;
  $('empty').hidden = ms.length > 0;
  startCards();
  $('askform').hidden = !ms.length;
  $('todaygrid').hidden = false;
  MATTERS = o.mandates || {};
  // Needs you also without a mandate: another agent's request, an answer you asked for, an approval.
  renderNeeds();
  if (ms.length) renderMandateLines();
  else $('mlines').innerHTML = '';
  $('todaymore').hidden = true;
  if (ms.length) renderBriefing(false);
  else { $('briefing').innerHTML = ''; hint('What should I take care of?'); }
}
document.addEventListener('click', e => { if (e.target.closest('[data-handover]')) handOver(); });
/// One line per matter (2027-01-01; the warm look 2027-01-02): its part of life, and in plain words
/// how it stands: all fine, working on it, waits for you, something looks wrong, paused.
let MATTERS = {}, LINES = [];
function matterState(x) {
  const loud = (x.noticed || []).length || (x.last && ['failed', 'late', 'held back'].includes(x.last.status) && !x.paused);
  if (x.paused) return {k: 'paused', text: 'Paused'};
  if (x.waiting) return {k: 'you', text: x.waiting === 1 ? 'Waits for you' : `${x.waiting} things wait for you`};
  // A problem Today shows for it (Mail cannot be read, a step failed) counts too.
  if (SIT && SIT.needs.some(n => n.kind === 'problem' && n.mandate === x.id)) return {k: 'bad', text: 'Something went wrong'};
  if (loud) return {k: 'bad', text: (x.noticed || [])[0] ? 'Something looks wrong' : 'Something went wrong'};
  if (x.last && x.last.status === 'running') return {k: 'busy', text: 'Working on it'};
  if (!x.last) return {k: 'new', text: 'Ready, nothing to do yet'};
  return {k: 'ok', text: 'All fine'};
}
async function renderMandateLines() {
  let l;
  try { l = await get('/api/mandate-lines'); } catch { $('mlines').innerHTML = ''; return; }
  LINES = l;
  drawLines();
}
function drawLines() {
  if (!LINES.length || !$('mlines')) return;
  const l = LINES;
  const row = x => {
    const st = matterState(x), m = MATTERS[x.id] || {name: x.name};
    return `<a class="ml-row st-${st.k}" href="/mandates/${esc(x.id)}/overview" data-go="/mandates/${esc(x.id)}/overview">${amark(lifeArea(m))}<b>${esc(x.name)}</b><span class="ml-st">${esc(st.text)}</span>${x.new_results ? `<span class="tag">${x.new_results} new</span>` : ''}</a>`;
  };
  if (current.view !== 'home') return;
  $('mlines').innerHTML = `<div class="ml"><h2 class="ml-h">What I take care of</h2>${l.map(row).join('')}<a class="ml-all" href="/mandates" data-go="/mandates">All my matters ›</a></div>`;
  calmLine();
}
/// "N more matters need nothing from you": the rest, in one sentence.
function calmLine() {
  const box = $('calmline'); if (!box) return;
  const quiet = LINES.filter(x => { const k = matterState(x).k; return k === 'ok' || k === 'new' || k === 'busy'; }).length;
  box.innerHTML = LINES.length ? `<p class="calm-line">${quiet === LINES.length ? (quiet === 1 ? 'Your one matter needs nothing from you.' : `All ${quiet} matters need nothing from you.`) : quiet ? `${quiet} more matter${quiet === 1 ? ' needs' : 's need'} nothing from you.` : ''}</p>` : '';
}
document.addEventListener('click', e => { if (e.target.closest('[data-restartz]')) restartZetlyn(); });
/// What is open, by who has the ball: with you, with others, with Zetlyn (the mandates working).
async function openPage() {
  show('open');
  crumbs([{label:'Today', go:'/'}, {label:'What is open', go:'/open'}], 'a hand-off or a setting');
  let o;
  try { [, o] = await Promise.all([loadWorld(), get('/api/overview')]); } catch (e) { $('openbody').innerHTML = '<p class="err">' + esc(e.message) + '</p>'; return; }
  const th = id => WORLD.things.find(t => t.id === id) || {};
  const item = l => `<div class="stmt"><div style="flex:1;min-width:0"><a href="/world/${esc(l.id)}" data-go="/world/${esc(l.id)}"><b>${esc(l.name)}</b></a> <span class="k">· ${esc(WKIND_ONE[l.kind] || l.kind)}</span>${l.due_now ? ' <span class="state you">due</span>' : ''}<div class="k">${whenText(l) || 'no date'}${l.next ? ' · remind ' + esc(l.next) : ''}</div></div>
    <div class="acts" style="margin:0;flex-wrap:nowrap">${(STATE_MOVES[l.kind] || []).filter(([st]) => FINISHED.includes(st)).slice(0, 1).map(([st, lb]) => `<button class="small quiet" data-wact="state" data-state="${st}" data-wid="${esc(l.id)}">${esc(lb)}</button>`).join('')}<button class="small quiet" data-wact="later" data-wid="${esc(l.id)}">Later</button></div></div>`;
  const col = (title, list, empty) => `<div><div class="overline" style="margin:18px 0 6px">${esc(title)} · ${list.length}</div>${list.map(item).join('') || `<p class="k">${empty}</p>`}</div>`;
  const loops = WORLD.loops || [];
  const working = Object.entries(o.mandates || {}).filter(([, m]) => !m.paused && m.flow);
  $('openbody').innerHTML = `<div style="display:grid;grid-template-columns:repeat(auto-fit,minmax(300px,1fr));gap:24px">
    ${col('With you', loops.filter(l => l.ball === 'you'), 'Nothing waits for you.')}
    ${col('With others', loops.filter(l => l.ball === 'others'), 'You wait for nothing.')}
    <div><div class="overline" style="margin:18px 0 6px">With Zetlyn · ${working.length}</div>${working.map(([id, m]) => `<div class="stmt"><div style="flex:1"><a href="/mandates/${esc(id)}" data-go="/mandates/${esc(id)}"><b>${esc(m.name)}</b></a><div class="k">${esc(m.goal)}</div></div></div>`).join('') || '<p class="k">No mandate works yet.</p>'}
    ${loops.filter(l => l.ball === 'zetlyn').map(item).join('')}</div></div>`;
  void th;
}
/// "Hand something over": the panel opens where you are; what you say becomes a draft there.
async function handOver() {
  openDock();
  say('What should I take care of? Say it in your own words.');
}

/// Mandates: what Zetlyn takes care of, by area; examples to start from.
let showExamples = false;
async function mandatesPage() {
  show('mandates');
  crumbs([{label:'My matters', go:'/mandates'}], 'a hand-off or a setting');
  $('tell').placeholder = 'Tell me what you want taken care of';
  let o;
  try { [o, LINES] = await Promise.all([get('/api/overview'), get('/api/mandate-lines').catch(() => []), loadWorld()]); } catch (e) { $('mlist').innerHTML = '<p class="err">' + esc(e.message) + '</p>'; return; }
  AREAS = o.spaces || AREAS;
  worldView = viewFromUrl();
  if (worldView && !WORLD.views.includes(worldView)) { worldView = ''; history.replaceState({}, '', location.pathname); }
  const all = Object.entries(o.mandates || {});
  const ms = all.filter(([id]) => !worldView || ((WORLD.frames[id] || {}).views || []).includes(worldView));
  const jobOf = id => { const f = WORLD.frames[id] || {}; const j = f.job || f.guess; return j ? (WORLD.jobs.find(([k]) => k === j) || [j, j])[1] : ''; };
  void jobOf;
  // The warm look (2027-01-02): each matter with its part of life and, in plain words, how it stands.
  const card = ([id, x]) => {
    const line = LINES.find(l => l.id === id) || {paused: x.paused, waiting: x.waiting};
    const st = matterState(line);
    return `<div class="card open mcard st-${st.k}" data-id="${esc(id)}" tabindex="0" role="button">
      <div class="mc-top"><b>${esc(x.name)}</b><span class="ml-st">${esc(st.text)}</span></div>
      <div class="mc-goal">${esc(x.goal)}</div>
      <div class="k">${[x.kind === 'ongoing' ? 'keeps going' : 'once, until done', Object.keys(AREAS).length > 1 ? `<span class="arealabel">${esc(areaName(x.space || 'default'))}</span>` : '', x.new_results ? `<b>${x.new_results} new</b>` : '', x.documents ? x.documents + ' document(s)' : ''].filter(Boolean).join(' · ')}</div></div>`;
  };
  // Grouped by part of life, in a fixed order.
  const groups = Object.keys(LIFE).map(k => [k, ms.filter(([, x]) => lifeArea(x) === k)]).filter(([, g]) => g.length);
  const grouped = `<div class="lg-wrap">${groups.map(([k, g]) => `<section class="lg"><h2 class="lg-h">${amark(k)}${esc(LIFE[k])}</h2>${g.map(card).join('')}</section>`).join('')}</div>`;
  $('mlist').innerHTML = (all.length ? composeBox('mnnew') + (worldView ? `<div class="acts viewchips">${viewChips(worldView)}</div>` : '') : '') + (ms.length ? `<div style="margin-top:6px">${grouped}</div>${IDEAS}` : all.length ? `<div class="box" style="max-width:none;margin-top:14px"><b>No mandate in “${esc(worldView)}” yet.</b> <span class="k">${all.length} in all. A mandate shows here once you add “${esc(worldView)}” under “What it is for” on its page.</span><p class="acts" style="margin:10px 0 0"><button class="small" data-go="/mandates">Show all</button><button class="small quiet" data-handover="1">Hand something over</button></p></div>` : `<section class="ab-card mn-empty"><div class="mn-ehead"><svg viewBox="0 0 512 512" aria-hidden="true">${frMark()}</svg><div><h2>Nothing handed over yet</h2>
      <p>A mandate is something you hand over: your mail, your bills, a morning briefing, a report you make every week. You see a draft first; nothing runs until you hand it over.</p></div></div>
      <form class="fr-chat" id="mnchat"><label for="mnchatin" class="fr-chatlbl">Tell me what to take care of, in your own words</label>
      <div class="fr-chatbar"><input class="field" id="mnchatin" autocomplete="off" placeholder="“Sort my bills every Monday and tell me what is due”"><button type="submit">Tell</button></div></form>
      <p class="mn-down">Or start from one of the examples below ↓</p></section>`);
  bindComposeBox('mnnew');
  // Nothing handed over: the same chat bar as on Today; what you write goes straight to Zetlyn.
  watchInline($('mnchat'));
  if ($('mnchat')) $('mnchat').onsubmit = e => {
    e.preventDefault();
    const t = $('mnchatin').value.trim();
    if (!t) { $('mnchatin').focus(); return; }
    // A mandate in words goes to the builder (2027-01-01); it shows what goes out before it does.
    composeWish(t).catch(x => say(x.message));
  };
  // The examples: right away while nothing is handed over; later one click away, so they are
  // never taken for mandates (decided 2026-12-18).
  $('examplesbox').hidden = all.length > 0 && !showExamples;
  $('morex').innerHTML = all.length ? `<button class="small quiet" id="morexbtn">${showExamples ? 'Hide the examples' : 'Start from an example'}</button>` : '';
  if ($('morexbtn')) $('morexbtn').onclick = () => { showExamples = !showExamples; mandatesPage(); };
  $('starthead').textContent = all.length ? 'Examples to start from' : 'Start from an example';
  $('examples').innerHTML = EXAMPLES.map((x, i) => `<div class="card open" data-example="${i}" tabindex="0" role="button"><b style="font-size:18px;letter-spacing:-.02em">${esc(x.job)}</b><div style="font-size:14px;color:var(--ink2)">${esc(x.line)}</div><div class="k">e.g. ${esc(x.name)}</div></div>`).join('');
  if (!$('draft').innerHTML) hint(ms.length ? ms.length + ' mandate(s).' : 'Nothing handed over yet.');
  startsBox();
}
/// More Zetlyn can take off your hands: the guided starts, as ideas under My matters (they left
/// Today with the warm look, 2027-01-02).
const IDEAS = `<h2 class="lg-h" style="margin-top:36px">More I can take off your hands</h2><div class="idea-grid">
  <a class="idea" href="/archive" data-go="/archive"><b>Read my mail once</b><span>Contracts, bills and what you could hand over</span></a>
  <a class="idea" href="/start/cases" data-go="/start/cases"><b>Write to a company</b><span>Cancel, complain, ask: sent after your OK, followed until done</span></a>
  <a class="idea" href="/start/websites" data-go="/start/websites"><b>My websites</b><span>Documents and values from portals you log into</span></a>
  <a class="idea" href="/start/shared" data-go="/start/shared"><b>Shared matters</b><span>Dates, tasks and notes with your family</span></a>
  <a class="idea" href="/start/meet" data-go="/start/meet"><b>Find a time</b><span>With people who have no Zetlyn</span></a></div>`;
/// Ready starts (MILESTONE M2 2.6b): your mandates saved as starts, and starts from a file someone
/// gave you; each used again as a new mandate. Only how it works travels, never your data.
async function startsBox() {
  const box = $('startsbox'); if (!box) return;
  let list;
  try { list = await get('/api/starts'); } catch { box.innerHTML = ''; return; }
  const row = x => `<div class="ar-row"><div class="what"><div class="overline">${x.origin === 'file' ? 'From a file' : 'Saved from your mandate'} · ${esc(day(x.saved_at))}</div><b>${esc(x.name)}</b><div class="k">${esc(x.goal)}</div></div>
    <div class="acts" style="margin:0;flex-wrap:nowrap"><button class="small" data-stuse="${esc(x.id)}">Use it</button><a class="btn small quiet" href="/api/starts/${encodeURIComponent(x.id)}/file" download>Save as file</a>${x.origin === 'file' ? '' : `<button class="small quiet" data-stpub="${esc(x.id)}">Publish to zetlyn.com</button>`}<button class="small quiet" data-strm="${esc(x.id)}">Remove</button></div></div>`;
  box.innerHTML = `<h2 style="margin-top:28px">Ready starts</h2><p class="k" style="margin:0 0 10px;max-width:760px">A mandate saved as a ready start keeps only how it works: its steps, goal and limits. Never what it read or found, your folders or your connections. Use it again here, or give it to someone as a file.</p>
    ${list.length ? `<div class="ar-rows">${list.map(row).join('')}</div>` : '<p class="k">None yet: on a mandate’s Settings, “Save as a ready start”.</p>'}
    <p class="acts" style="margin-top:10px"><label class="btn small quiet" for="stfile">Add a ready start from a file…</label><input type="file" id="stfile" accept="application/json,.json" hidden><span class="k" id="stmsg"></span></p>
    <h3 style="margin:20px 0 6px">Find on zetlyn.com</h3><p class="k" style="margin:0 0 6px;max-width:760px">Ready starts and block apps others published, each signed by its author and listed after review. What you add is checked again here; a block app waits for your approval in Tools, as always.</p>
    <p class="acts" style="margin:0"><input class="field" id="catq" placeholder="contracts, bills, school…" style="max-width:300px"><button class="small quiet" id="catgo">Search</button></p><div id="catlist"></div>`;
  const catSearch = async () => {
    try {
      const d = await get('/api/catalog?q=' + encodeURIComponent($('catq').value));
      $('catlist').innerHTML = d.entries.length ? `<div class="ar-rows" style="margin-top:8px">${d.entries.map(x => `<div class="ar-row"><div class="what"><div class="overline">${x.kind === 'block' ? 'Block app' : 'Ready start'} · by ${esc(x.author.name)}</div><b>${esc(x.name)}</b><div class="k">${esc(x.about)}</div></div><div class="acts" style="margin:0"><button class="small quiet" data-catadd="${esc(x.id)}">Add</button></div></div>`).join('')}</div>` : '<p class="k">Nothing listed for that.</p>';
    } catch (e) { $('catlist').innerHTML = '<p class="k">' + esc(e.message) + '</p>'; }
  };
  $('catgo').onclick = catSearch;
  $('stfile').onchange = async () => {
    const f = $('stfile').files[0]; if (!f) return;
    try {
      const r = await fetch('/api/starts/file', {method: 'POST', headers: {'Content-Type': 'text/plain', 'X-Zetlyn': '1'}, body: await f.text()});
      if (!r.ok) throw new Error(await r.text());
      const d = await r.json(); say(`Added: “${d.start.name}”. Look at what it does before you use it.`); useStart(d.start.id);
    } catch (e) { $('stmsg').textContent = e.message; }
    startsBox();
  };
}
/// Before a ready start is used: what it does, in words; a folder if it reads one; then a new mandate.
async function useStart(id) {
  let d;
  try { d = await get('/api/starts/' + encodeURIComponent(id)); } catch (e) { say(e.message); return; }
  const s = d.start;
  let dlg = $('stdlg');
  if (!dlg) { dlg = document.createElement('dialog'); dlg.id = 'stdlg'; dlg.className = 'ab-card'; dlg.style.cssText = 'max-width:640px;width:94vw;padding:20px 24px'; document.body.appendChild(dlg); }
  const lines = (d.lines || []).map(l => l.id.startsWith('when:') ? `<div style="margin-top:8px"><b>${esc(l.text)}</b></div>` : `<div style="padding:2px 0 2px 14px;border-left:2px solid var(--line)">${esc(l.text)}</div>`).join('');
  dlg.innerHTML = `<p class="overline">${s.origin === 'file' ? 'A ready start from a file' : 'Your ready start'}</p><h3 style="margin:2px 0 6px">${esc(s.name)}</h3><p style="margin:0 0 10px">${esc(s.goal)}</p>
    ${s.origin === 'file' ? '<p class="gd-doubt" style="margin:0 0 10px">Someone else made this. Read what it does: it runs only with your connections and approvals, and it never does more on its own than Zetlyn usually does.</p>' : ''}
    <div class="k" style="margin:0 0 12px">${lines}</div>
    ${(d.missing || []).length ? `<p class="gd-doubt">It uses building blocks Zetlyn does not have yet (${esc(d.missing.join(', '))}): it waits until you add and approve them.</p>` : ''}
    <p><label class="k" for="stname">Name</label><input class="field" id="stname" value="${esc(s.name)}" maxlength="80"></p>
    ${Object.keys(AREAS).length > 1 ? `<p><label class="k" for="starea">Area of life</label><select id="starea">${Object.entries(AREAS).map(([aid, a]) => `<option value="${esc(aid)}">${esc(a.name)}</option>`).join('')}</select></p>` : ''}
    ${s.needs_folder ? '<p><label class="k" for="stfolder">It reads a folder: yours, its full path</label><input class="field" id="stfolder" placeholder="/Users/you/Documents/…"></p>' : ''}
    <p class="acts" style="margin-top:14px"><button type="button" id="stgo">Hand it over</button><button class="quiet" type="button" id="stcancel">Cancel</button><span class="err" id="stmsg2"></span></p>`;
  if (!dlg.open) dlg.showModal();
  $('stcancel').onclick = () => dlg.close();
  $('stgo').onclick = async () => {
    $('stgo').disabled = true;
    try {
      const r = await post('/api/starts/' + encodeURIComponent(id) + '/use', {name: $('stname').value, area: $('starea') ? $('starea').value : '', folder: $('stfolder') ? $('stfolder').value : ''});
      dlg.close();
      say(`Handed over: “${$('stname').value || s.name}”.${r.left_out.length ? ` Its file asked for more on its own (${r.left_out.join(', ')}) than Zetlyn usually does: left as usual.` : ''}`);
      go('/mandates/' + encodeURIComponent(r.id));
    } catch (e) { $('stmsg2').textContent = e.message; $('stgo').disabled = false; }
  };
}
document.addEventListener('click', async e => {
  const b = e.target.closest('[data-sovagain]'); if (!b) return;
  b.disabled = true;
  try { const c = await post('/api/sovereign/check'); say(c.ok ? 'Checked: the provider runs its published code again.' : 'The check failed again: still nothing is sent. ' + c.error); } catch (err) { say(err.message); }
  renderNeeds();
});
/// Joining a shared matter another agent invited you to (M3 3.2c): your click only.
document.addEventListener('click', async e => {
  const b = e.target.closest('[data-shjoinx]'); if (!b) return;
  const name = ($('shjn-' + b.dataset.shjoinx) || {}).value || '';
  if (!name.trim()) { say('Your name in it, please.'); return; }
  b.disabled = true;
  try {
    const m = await post('/api/shared/join', {link: b.dataset.link, name});
    await post('/api/exchanges/' + b.dataset.shjoinx + '/answer', {text: 'Joined.'}).catch(() => {});
    say('Joined.'); go('/start/shared?m=' + m.id);
  } catch (err) { say(err.message); b.disabled = false; }
});
/// Sending a prepared reminder after your OK (M4 4.2).
document.addEventListener('click', async e => {
  const b = e.target.closest('[data-sendrem]'); if (!b) return;
  if (!confirm(`Send this reminder now to ${b.dataset.to}?`)) return;
  b.disabled = true;
  try { await post('/api/world/' + b.dataset.sendrem + '/send-reminder', {}); say('Sent. Zetlyn waits again.'); } catch (err) { say(err.message); b.disabled = false; return; }
  if (current.view === 'home') renderNeeds();
});
/// A shared matter's reminder on Today (M3 3.2c): done, or "Got it".
document.addEventListener('click', async e => {
  const b = e.target.closest('[data-shnd]'); if (!b) return;
  b.disabled = true;
  try { await post('/api/shared/' + b.dataset.shnd + '/' + b.dataset.act, {item: b.dataset.item, key: b.dataset.key}); say(b.dataset.act === 'done' ? 'Done: everyone in it sees it.' : 'Got it.'); } catch (err) { say(err.message); }
  if (current.view === 'home') renderNeeds();
});
/// Your word about what the bank statements say (MILESTONE M2 2.7b): it does not come back.
document.addEventListener('click', async e => {
  const d = e.target.closest('[data-bkdecide]'), w = e.target.closest('[data-bkwatch]');
  if (!d && !w) return;
  try {
    if (d) { d.disabled = true; await post('/api/bank/decide', {key: d.dataset.bkdecide, what: d.dataset.what}); say({fine: 'Noted: it is right.', paid: 'Noted: paid.', not_mine: 'Noted: not yours.', not_contract: 'Noted: not a contract.'}[d.dataset.what] || 'Noted.'); }
    if (w) { w.disabled = true; const r = await post('/api/bank/watch', {key: w.dataset.bkwatch}); say('Watched: it is in Your world. Add its end and notice period there, and Zetlyn reminds you in time.'); void r; }
  } catch (err) { say(err.message); }
  if (current.view === 'home') renderNeeds(); else if (current.view === 'start') guidePage($('startbody').dataset.guide);
});
document.addEventListener('click', async e => {
  const pub = e.target.closest('[data-stpub]'), ca = e.target.closest('[data-catadd]');
  if (pub) { if (!confirm('Publish this ready start on zetlyn.com? Only how it works goes out (its steps, goal and limits), signed with your key; it is listed after review.')) return; try { await post('/api/starts/' + encodeURIComponent(pub.dataset.stpub) + '/publish'); say('Sent for review: it is listed once approved.'); } catch (err) { say(err.message); } return; }
  if (ca) { try { const r = await post('/api/catalog/' + ca.dataset.catadd + '/add'); if (r.kind === 'start') { say(`Added: “${r.start.name}”, by ${r.by}. Look at what it does before you use it.`); useStart(r.start.id); } else { say(`Proposed: the block app by ${r.by} waits for your approval in Tools.`); } } catch (err) { say(err.message); } startsBox(); return; }
  const u = e.target.closest('[data-stuse]'), rm = e.target.closest('[data-strm]');
  if (u) useStart(u.dataset.stuse);
  if (rm) { if (!confirm('Remove this ready start? Mandates made from it stay.')) return; try { await post('/api/starts/' + encodeURIComponent(rm.dataset.strm) + '/remove'); say('Removed.'); } catch (err) { say(err.message); } startsBox(); }
});
/* ---------- you: what Zetlyn knows about you ---------- */
const YOU_KIND = {appointment: 'Dates', plan: 'Plans', preference: 'Preferences', interest: 'Interests', goal: 'Goals', activity: 'What you do', person: 'People', place: 'Places', work: 'Work', habit: 'Habits', health: 'Health', feeling: 'Feelings', other: 'Other'};
let youEdit = null;
const statementActions = (sid, confirmed) => `${confirmed ? '' : `<button class="small" data-stmt="${esc(sid)}" data-act="confirm">Right</button>`}<button class="small quiet" data-stmtedit="${esc(sid)}">Correct</button><button class="small quiet" data-stmt="${esc(sid)}" data-act="forget">Forget</button>`;
/* ---------- your world: people, projects, responsibilities, commitments, your state ---------- */
const WKIND = {commitment: 'What you promised', waiting: 'What you wait for', decision: 'Decisions', agreement: 'Contracts and subscriptions', routine: 'Routines', project: 'Projects', responsibility: 'Responsibilities', person: 'People', organisation: 'Organisations', asset: 'What you own', opportunity: 'Opportunities', resource: 'Resources', state: 'Your state'};
const WKIND_ONE = {person: 'person', organisation: 'organisation', project: 'project', responsibility: 'responsibility', commitment: 'promise', waiting: 'waiting for', decision: 'decision', agreement: 'contract', asset: 'owned', routine: 'routine', opportunity: 'opportunity', resource: 'resource', state: 'state'};
const STATE_WORD = {active: 'active', paused: 'paused', completed: 'completed', dropped: 'dropped', transferred: 'handed over', ended: 'ended', open: 'open', fulfilled: 'done', current: 'now', over: 'over', known: '', waiting: 'waiting', arrived: 'arrived', 'given up': 'given up', made: 'made', running: 'running', cancelled: 'cancelled', owned: 'owned', gone: 'gone', stopped: 'stopped', taken: 'taken', passed: 'passed'};
const STATE_MOVES = {project: [['paused', 'Pause'], ['completed', 'Completed'], ['active', 'Resume'], ['dropped', 'Drop']], responsibility: [['transferred', 'Handed over'], ['ended', 'Ended'], ['active', 'Active again']], commitment: [['fulfilled', 'Done'], ['dropped', 'Drop'], ['open', 'Open again']], waiting: [['arrived', 'Arrived'], ['given up', 'Give up'], ['waiting', 'Still waiting']], decision: [['made', 'Decided'], ['dropped', 'Drop'], ['open', 'Open again']], agreement: [['cancelled', 'Cancelled'], ['ended', 'Ended'], ['running', 'Running again']], asset: [['gone', 'Gone'], ['owned', 'Still mine']], routine: [['stopped', 'Stop'], ['active', 'Resume']], opportunity: [['taken', 'Taken'], ['passed', 'Let go'], ['open', 'Open again']], state: [['over', 'Over'], ['current', 'Still so']]};
const FINISHED = ['completed', 'dropped', 'transferred', 'ended', 'fulfilled', 'arrived', 'given up', 'made', 'cancelled', 'gone', 'stopped', 'taken', 'passed', 'over'];
const DATED = ['commitment', 'waiting', 'decision', 'agreement', 'opportunity', 'state'];
const loopOf = id => ((WORLD && WORLD.loops) || []).find(l => l.id === id);
function whenText(l) {
  if (!l || l.days == null) return '';
  return `${esc(l.why)}: ${l.days < 0 ? `<b style="color:var(--bad)">${-l.days} day(s) overdue</b>` : l.days === 0 ? '<b>today</b>' : `in ${l.days} day(s)`} (${esc(l.by)})`;
}
let WORLD = null, worldView = '', worldEdit = null, viewsEdit = false;
/// The view (Work, Family, …) is part of the address: /mandates?view=Work, /world?view=Work.
const viewFromUrl = () => new URLSearchParams(location.search).get('view') || '';
async function loadWorld() { [WORLD, GW] = await Promise.all([get('/api/world'), googleWriters()]); return WORLD; }
/// The Google connections that may write now (you allowed it and Google granted it), for the buttons
/// "Save as draft in Gmail" and "Add to calendar" (2026-12-24, founder).
let GW = {mail: [], cal: []};
async function googleWriters() {
  try {
    const d = await get('/api/connections');
    const ok = c => c.on && c.access === 'write' && c.google && c.google.level === 'write';
    return {mail: d.connections.filter(c => c.type === 'gmail' && ok(c)), cal: d.connections.filter(c => c.type === 'google-calendar' && ok(c) && c.calendars.length)};
  } catch { return {mail: [], cal: []}; }
}
/// Ending a contract (MILESTONE M2 2.6): the notice letter, for you to check, complete and send
/// yourself; or into your Gmail drafts when you press for it. Never sent, never signed by Zetlyn.
async function noticeLetter(id, lang) {
  let n;
  try { n = await post('/api/world/' + encodeURIComponent(id) + '/notice', lang ? {lang} : {}); } catch (e) { say(e.message); return; }
  let dlg = $('ntdlg');
  if (!dlg) { dlg = document.createElement('dialog'); dlg.id = 'ntdlg'; dlg.className = 'ab-card'; dlg.style.cssText = 'max-width:640px;width:94vw;padding:20px 24px'; document.body.appendChild(dlg); }
  const other = n.lang === 'de' ? ['en', 'In English'] : ['de', 'Auf Deutsch'];
  dlg.innerHTML = `<h3 style="margin:0 0 4px">The notice letter</h3><p class="k" style="margin:0 0 12px">Check it, add your contract number and name, and send it yourself: by mail, letter or the provider’s cancellation page. Zetlyn never sends, cancels or signs anything. <a href="#" id="ntlang">${other[1]}</a></p>
    <p><label class="k" for="ntsubject">Subject</label><input class="field" id="ntsubject" value="${esc(n.subject)}" maxlength="200"></p>
    <p><label class="k" for="nttext">Letter</label><textarea class="field" id="nttext" rows="13" style="width:100%;font:inherit">${esc(n.text)}</textarea></p>
    ${n.gmail.length ? `<p><label class="k" for="ntto">To (the provider’s address, for a Gmail draft)</label><input class="field" id="ntto" value="${esc(n.to || '')}" placeholder="kuendigung@example.com"></p>` : ''}
    <p class="acts" style="margin-top:14px"><button type="button" id="ntcopy">Copy the letter</button>${n.gmail.length ? `<button class="quiet" type="button" id="ntgmail" title="Into the drafts of ${esc(n.gmail[0].account || n.gmail[0].name)}; not sent">Put into Gmail drafts</button>` : ''}<button class="quiet" type="button" id="ntcase">Send or print it…</button><button class="quiet" type="button" id="ntsent">I sent it</button><button class="quiet" type="button" id="ntclose">Close</button><span class="err" id="ntmsg"></span></p>`;
  if (!dlg.open) dlg.showModal();
  $('ntclose').onclick = () => dlg.close();
  $('ntlang').onclick = e => { e.preventDefault(); noticeLetter(id, other[0]); };
  $('ntcopy').onclick = async () => { try { await navigator.clipboard.writeText($('ntsubject').value + '\n\n' + $('nttext').value); $('ntmsg').textContent = 'Copied.'; } catch { $('nttext').select(); $('ntmsg').textContent = 'Select and copy it.'; } };
  if ($('ntgmail')) $('ntgmail').onclick = async () => {
    $('ntgmail').disabled = true;
    try { const r = await post('/api/world/' + encodeURIComponent(id) + '/notice-gmail', {to: $('ntto').value.trim(), subject: $('ntsubject').value, text: $('nttext').value}); $('ntmsg').innerHTML = `In your Gmail drafts, not sent. <a href="${esc(r.link)}" target="_blank" rel="noopener noreferrer">Open Gmail ↗</a>`; }
    catch (err) { $('ntmsg').textContent = err.message; $('ntgmail').disabled = false; }
  };
  $('ntcase').onclick = async () => {
    try { const r = await post('/api/cases', {kind: 'cancel', contract: id, to: ($('ntto') || {}).value || ''}); dlg.close(); go('/start/cases?c=' + encodeURIComponent(r.case.id)); }
    catch (err) { $('ntmsg').textContent = err.message; }
  };
  $('ntsent').onclick = async () => {
    if (!confirm('Did you send the notice yourself? The contract is then marked as cancelled in Your world.')) return;
    try { await post('/api/world/' + encodeURIComponent(id) + '/state', {state: 'cancelled'}); dlg.close(); say('Noted: cancelled. Keep the provider’s confirmation; if you save money with it, say so on the contract’s page.'); route(); }
    catch (err) { $('ntmsg').textContent = err.message; }
  };
}
document.addEventListener('click', e => { const b = e.target.closest('[data-notice]'); if (b) { e.preventDefault(); noticeLetter(b.dataset.notice); } });
/// Adds an appointment to a Google calendar: a small form, sent only when you press Add.
function addToCalendar(title, day) {
  const opts = GW.cal.flatMap(c => c.calendars.map(k => [`${c.id}\n${k.id}`, `${k.title} · ${c.google.account}`]));
  let dlg = $('caldlg');
  if (!dlg) { dlg = document.createElement('dialog'); dlg.id = 'caldlg'; dlg.className = 'ab-card'; dlg.style.cssText = 'max-width:520px;width:92vw;padding:20px 24px'; document.body.appendChild(dlg); }
  dlg.innerHTML = `<h3 style="margin:0 0 4px">Add to Google Calendar</h3><p class="k" style="margin:0 0 12px">Zetlyn adds this one appointment when you press Add, nothing else.</p>
    <p><label class="k" for="cdcal">Calendar</label><select id="cdcal" style="width:100%">${opts.map(([v, l]) => `<option value="${esc(v)}">${esc(l)}</option>`).join('')}</select></p>
    <p><label class="k" for="cdtitle">Title</label><input class="field" id="cdtitle" value="${esc(title || '')}" maxlength="200"></p>
    <p style="display:flex;gap:10px;flex-wrap:wrap;align-items:end"><span><label class="k" for="cdday">Day</label><input class="field" type="date" id="cdday" value="${esc(day || '')}" style="max-width:170px"></span>
      <span><label class="k" for="cdstart">From</label><input class="field" type="time" id="cdstart" style="max-width:120px"></span><span><label class="k" for="cdend">To</label><input class="field" type="time" id="cdend" style="max-width:120px"></span>
      <span class="k" style="padding-bottom:10px">no time: the whole day</span></p>
    <p><label class="k" for="cdloc">Place <span class="k">(optional)</span></label><input class="field" id="cdloc" maxlength="200"></p>
    <p class="acts" style="margin-top:14px"><button type="button" id="cdadd">Add</button><button class="quiet" type="button" id="cdcancel">Cancel</button><span class="err" id="cdmsg"></span></p>`;
  dlg.showModal();
  $('cdcancel').onclick = () => dlg.close();
  $('cdadd').onclick = async () => {
    const [connection, calendar] = $('cdcal').value.split('\n');
    const b = {connection, calendar, title: $('cdtitle').value.trim(), day: $('cdday').value, start: $('cdstart').value, end: $('cdend').value, location: $('cdloc').value.trim()};
    if (!b.title || !b.day) { $('cdmsg').textContent = 'A title and a day, please.'; return; }
    $('cdadd').disabled = true;
    try { await post('/api/google/event', b); dlg.close(); say(`Added to Google Calendar: ${b.title}, ${b.day}${b.start ? ' ' + b.start : ''}.`); }
    catch (err) { $('cdmsg').textContent = err.message; $('cdadd').disabled = false; }
  };
}
document.addEventListener('click', async e => {
  const cal = e.target.closest('[data-addcal]');
  if (cal) { e.stopPropagation(); return addToCalendar(cal.dataset.title, cal.dataset.day); }
  const dr = e.target.closest('[data-gdraft]');
  if (!dr) return;
  const text = ($('draft-' + dr.dataset.gdraft) || {}).textContent || '';
  if (!confirm(`Put this reply draft into your Gmail drafts?\n\nTo: ${dr.dataset.to}\nSubject: Re: ${dr.dataset.subject}\n\n${text.slice(0, 400)}${text.length > 400 ? '…' : ''}\n\nIt is not sent: you open it in Gmail, change it and send it yourself.`)) return;
  dr.disabled = true;
  try { const r = await post('/api/google/draft', {result: dr.dataset.gdraft, text}); dr.textContent = '✓ In your Gmail drafts'; say(`The draft is in the Gmail drafts of ${r.account || 'your account'}: not sent.`); }
  catch (err) { say(err.message); dr.disabled = false; }
}, true);
const thingName = id => id.startsWith('mandate:') ? null : ((WORLD && WORLD.things.find(t => t.id === id)) || {}).name;
/// The view chips: All, each view, and changing the list.
function viewChips(cur) {
  const vs = (WORLD && WORLD.views) || [];
  if (viewsEdit) return `<input class="field" id="viewsfield" value="${esc(vs.join(', '))}" style="max-width:520px"><button class="small" id="viewssave">Save views</button><button class="small quiet" id="viewscancel">Cancel</button><span class="k">Names, separated by commas. Views only show things from a side; they never decide who sees what.</span>`;
  return ['', ...vs].map(v => `<button class="vchip ${cur === v ? 'on' : ''}" data-view="${esc(v)}">${esc(v || 'All')}</button>`).join('') + '<button class="vchip" data-viewsedit="1" title="Add, rename or remove views">✎</button>';
}
document.addEventListener('click', async e => {
  const v = e.target.closest('[data-view]'), ed = e.target.closest('[data-viewsedit]');
  if (v) { go(location.pathname + (v.dataset.view ? '?view=' + encodeURIComponent(v.dataset.view) : '')); return; }
  if (ed) { viewsEdit = true; if (current.view === 'mandates') mandatesPage(); else youPage(); }
  if (e.target.id === 'viewscancel') { viewsEdit = false; current.view === 'mandates' ? mandatesPage() : youPage(); }
  if (e.target.id === 'viewssave') {
    try { await post('/api/world/views', {views: $('viewsfield').value.split(',').map(x => x.trim()).filter(Boolean)}); viewsEdit = false; say('Views saved.'); } catch (err) { say(err.message); }
    current.view === 'mandates' ? mandatesPage() : youPage();
  }
});
function thingRow(t) {
  if (worldEdit === t.id) return `<div class="stmt" style="display:block"><div class="acts" style="margin:0;gap:8px">
      <input class="field" id="wname" value="${esc(t.name)}" style="max-width:260px" aria-label="Name">
      <input class="field" id="wnote" value="${esc(t.note)}" placeholder="note" style="max-width:320px" aria-label="Note">
      ${DATED.includes(t.kind) ? `<label class="k">${t.kind === 'agreement' ? 'ends' : t.kind === 'waiting' ? 'expected by' : t.kind === 'state' ? 'until' : 'by'} <input class="field" type="date" id="wdue" value="${esc(t.due)}" style="max-width:160px"></label>` : ''}
      ${t.kind === 'agreement' ? `<input class="field" id="wnotice" value="${esc(t.notice)}" placeholder="notice, e.g. 3 months" style="max-width:180px" aria-label="Notice period">` : ''}
      ${['routine', 'asset'].includes(t.kind) ? `<input class="field" id="wevery" value="${esc(t.every)}" placeholder="every, e.g. 12 months" style="max-width:180px" aria-label="How often">` : ''}
      ${t.kind === 'commitment' ? `<input class="field" id="wcond" value="${esc(t.condition)}" placeholder="when, e.g. once I know more" style="max-width:240px" aria-label="Condition">` : ''}</div>
    <div class="acts" style="margin-top:6px"><button class="small" data-wsave="${esc(t.id)}">Save</button><button class="small quiet" data-wcancel="1">Cancel</button></div></div>`;
  const forWhom = t.links.filter(l => !l.startsWith('mandate:') && thingName(l)).map(l => `<a href="/world/${esc(l)}" data-go="/world/${esc(l)}">${esc(thingName(l))}</a>`);
  const mands = t.links.filter(l => l.startsWith('mandate:')).length;
  const moves = (STATE_MOVES[t.kind] || []).filter(([st]) => st !== t.state && (FINISHED.includes(t.state) ? !FINISHED.includes(st) : FINISHED.includes(st) || st === 'paused')).slice(0, 2);
  return `<div class="stmt"><div style="flex:1;min-width:0">${t.sensitive ? '<span title="Stays in Personal">🔒 </span>' : ''}<a href="/world/${esc(t.id)}" data-go="/world/${esc(t.id)}"><b>${esc(t.name)}</b></a>${t.new ? ' <span class="state you">new</span>' : ''}${STATE_WORD[t.state] && t.state !== (WORLD.states[t.kind] || [])[0] ? `<span class="statepill">${esc(STATE_WORD[t.state])}</span>` : ''}
      <div class="k" style="margin-top:2px">${[t.life_event && '<b>life event</b>', t.note && esc(t.note), whenText(loopOf(t.id)) || (t.due && (t.kind === 'state' ? 'until ' : 'by ') + esc(t.due)), t.every && esc(t.every), t.condition && esc(t.condition), forWhom.length && 'with ' + forWhom.join(', '), mands && `${mands} mandate${mands > 1 ? 's' : ''} for it`, t.area && Object.keys(AREAS).length > 1 && `<span class="arealabel">${esc(areaName(t.area))}</span>`].filter(Boolean).join(' · ')}${t.views.map(v => `<span class="vtag">${esc(v)}</span>`).join('')}</div></div>
    <div class="acts" style="margin:0;flex-wrap:nowrap">${GW.cal.length && t.due && ['commitment', 'waiting', 'decision', 'opportunity'].includes(t.kind) && !FINISHED.includes(t.state) ? `<button class="small quiet" data-addcal="1" data-title="${esc(t.name)}" data-day="${esc(t.due)}" title="Add it to your Google Calendar">Add to calendar</button>` : ''}${t.new ? `<button class="small" data-wact="confirm" data-wid="${esc(t.id)}">Right</button><button class="small quiet" data-wedit="${esc(t.id)}">Correct</button><button class="small quiet" data-wact="forget" data-wid="${esc(t.id)}">Forget</button>` : (['routine', 'asset'].includes(t.kind) && t.every ? `<button class="small quiet" data-wact="done" data-wid="${esc(t.id)}">Done now</button>` : '') + (t.kind === 'agreement' && !FINISHED.includes(t.state) && t.due ? `<button class="small quiet" data-wact="keep" data-wid="${esc(t.id)}" title="It renews; reminded again before the next last day">Keep it</button><button class="small quiet" data-notice="${esc(t.id)}">End it…</button>` : '') + moves.map(([st, l]) => `<button class="small quiet" data-wact="state" data-state="${st}" data-wid="${esc(t.id)}">${esc(l)}</button>`).join('') + (loopOf(t.id) && !FINISHED.includes(t.state) ? `<button class="small quiet" data-wact="later" data-wid="${esc(t.id)}" title="Remind me again in 3 days">Later</button>` : '')}</div></div>`;
}
async function youPage(thingId) {
  if (thingId) return thingPage(thingId);
  show('you');
  $('worldhead').hidden = false;
  crumbs([{label:'About me', go:'/world'}], 'a hand-off or a setting');
  hint('What Zetlyn knows about you and your life.');
  $('worldtop').hidden = false; $('aboutyou').hidden = false;
  try { await loadWorld(); } catch (e) { $('worldbody').innerHTML = '<p class="err">' + esc(e.message) + '</p>'; return; }
  worldView = viewFromUrl();
  if (worldView && !WORLD.views.includes(worldView)) { worldView = ''; history.replaceState({}, '', location.pathname); }
  $('worldviews').innerHTML = viewChips(worldView) + `<a href="/open" data-go="/open" style="margin-left:auto">${(WORLD.loops || []).length} open · who has the ball</a>`;
  const shown = WORLD.things.filter(t => !worldView || t.views.includes(worldView));
  const order = t => (t.new ? 0 : 1) * 1e12 + (FINISHED.includes(t.state) ? 1e11 : 0) - t.at;
  $('worldbody').innerHTML = Object.entries(WKIND).map(([k, label]) => {
    const g = shown.filter(t => t.kind === k).sort((a, b) => order(a) - order(b));
    const open = g.filter(t => !FINISHED.includes(t.state)), done = g.filter(t => FINISHED.includes(t.state));
    return g.length ? `<div class="overline" style="margin:22px 0 4px">${esc(label)} · ${open.length}</div>${open.map(thingRow).join('')}${done.length ? `<details><summary class="k">${done.length} finished</summary>${done.map(thingRow).join('')}</details>` : ''}` : '';
  }).join('') || `<p class="k" style="margin-top:18px">${worldView ? `Nothing in “${esc(worldView)}” yet. <a href="/world" data-go="/world">Show all</a>` : 'Nothing yet. Tell Zetlyn above about the people, projects and promises in your life, or just talk to it: it notes them and tells you.'}</p>`;
  const known = await aboutYou();
  // Nothing known yet (2026-12-22, founder: an empty page must say so clearly, as Mandates does):
  // the tell box becomes a card with a heading, the empty lists step aside.
  const empty = !worldView && !WORLD.things.length && known === 0;
  $('wdehead').hidden = !empty;
  if (empty && !$('wdlogo').innerHTML) $('wdlogo').innerHTML = frMark();
  $('youbox').classList.toggle('ab-card', empty); $('youbox').classList.toggle('mn-empty', empty);
  $('worldviews').hidden = empty; $('aboutyou').hidden = empty;
  if (empty) $('worldbody').innerHTML = '';
}
/// One thing on its own page: what it is, its state, views, area, links and the mandates for it.
/// A thing as a matter (PRODUCT.md §7.1): the same six questions for anything, the attention
/// contract under it, and, as a personal encyclopedia, what is open and what Zetlyn looks after.
const HOLDER = {you: 'You', others: 'Others', zetlyn: 'Zetlyn'};
async function matterBox(t, o, back) {
  let m = {open: false};
  try { m = await get('/api/matter/' + encodeURIComponent(t.id)); } catch {}
  const box = $('matterbox'); if (!box) return;
  const c = m.contract;
  const told = t.from.kind === 'you' ? 'You told Zetlyn' : 'From what you wrote';
  const q = (k, v) => `<div><div class="k">${k}</div><div>${v}</div></div>`;
  const near = [...t.links.filter(l => !l.startsWith('mandate:')).map(l => WORLD.things.find(x => x.id === l)), ...back].filter(Boolean);
  const openNear = near.filter(x => !['person', 'organisation', 'resource', 'state', 'project', 'responsibility'].includes(x.kind) && !FINISHED.includes(x.state));
  const looks = t.links.filter(l => l.startsWith('mandate:') && o.mandates[l.slice(8)]).map(l => `<a href="/mandates/${esc(l.slice(8))}" data-go="/mandates/${esc(l.slice(8))}">${esc(o.mandates[l.slice(8)].name)}</a>`);
  box.innerHTML = `<div class="matter">
    ${q('What it is about', esc(c ? c.expected : (t.note || t.name)))}
    ${q('Where it stands', esc(c ? c.state : t.state))}
    ${q('Who has it', esc(c ? HOLDER[c.holder] : (looks.length ? 'Zetlyn' : '—')))}
    ${q('What happens next', esc(c ? c.handling : (looks.length ? 'Zetlyn looks after it through its mandates.' : 'Nothing: it is something Zetlyn knows, not a task.')))}
    ${q('Does it need you', m.needs_you ? '<b style="color:var(--signal)">Yes, now</b>' : 'No')}
    ${q('What happened so far', `${told}, ${esc(day(t.at))}.${t.last ? ' Last done ' + esc(t.last) + '.' : ''}`)}
    </div>
    ${c ? `<details class="setmore"><summary class="k">How Zetlyn handles it (its attention contract)</summary><div class="matter" style="margin-top:6px">${q('Expected by', esc(c.by || 'no date'))}${q('Next check', esc(c.next_check || 'when it happens'))}${q('Informs you', esc(c.inform))}${q('Escalates', esc(c.escalate))}${q('Done', esc(c.close))}</div></details>` : ''}
    ${openNear.length ? `<h3 class="seth">What is open around it</h3>${openNear.map(x => `<a class="arow2" href="/world/${esc(x.id)}" data-go="/world/${esc(x.id)}"><span class="t">${esc(WKIND_ONE[x.kind] || x.kind)}</span><span>${esc(x.name)}</span></a>`).join('')}` : ''}
    ${looks.length ? `<h3 class="seth">What Zetlyn looks after for it</h3><p style="margin:4px 0">${looks.join(' · ')}</p>` : ''}
    <div id="theiragent"></div>`;
  if (t.kind === 'person') {
    try {
      const d = await get('/api/agents');
      const c = d.contacts.find(x => x.person === t.id && !x.revoked);
      const n = c ? d.exchanges.filter(x => x.contact === c.id).length : 0;
      if ($('theiragent')) $('theiragent').innerHTML = c ? `<h3 class="seth">Their agent</h3><p style="margin:4px 0"><a href="/settings/agents/${esc(c.id)}" data-go="/settings/agents/${esc(c.id)}">${esc(c.name)}</a> <span class="k">· connected · ${n} exchange${n === 1 ? '' : 's'}</span></p>` : `<h3 class="seth">Their agent</h3><p class="k" style="margin:4px 0">Not connected. <a href="/settings/agents/new" data-go="/settings/agents/new">Connect their agent</a></p>`;
    } catch {}
  }
}
async function thingPage(id) {
  show('you');
  $('worldtop').hidden = true; $('aboutyou').hidden = true; $('worldhead').hidden = true;
  try { await loadWorld(); } catch (e) { $('worldbody').innerHTML = '<p class="err">' + esc(e.message) + '</p>'; return; }
  const t = WORLD.things.find(x => x.id === id);
  if (!t) { $('worldbody').innerHTML = '<p>This is no longer in your world.</p>'; return; }
  crumbs([{label:'Your world', go:'/world'}, {label:t.name, go:''}], 'a hand-off or a setting');
  let o = {mandates: {}};
  try { o = await get('/api/overview'); } catch {}
  const back = WORLD.things.filter(x => x.links.includes(id));
  const links = t.links.map(l => l.startsWith('mandate:')
    ? (o.mandates[l.slice(8)] ? `<div class="setrow"><div style="flex:1">Mandate <a href="/mandates/${esc(l.slice(8))}" data-go="/mandates/${esc(l.slice(8))}">${esc(o.mandates[l.slice(8)].name)}</a></div><button class="dockx" data-wunlink="${esc(l)}" title="Remove the link">✕</button></div>` : '')
    : thingName(l) ? `<div class="setrow"><div style="flex:1">${esc(WKIND_ONE[(WORLD.things.find(x => x.id === l) || {}).kind] || '')} <a href="/world/${esc(l)}" data-go="/world/${esc(l)}">${esc(thingName(l))}</a></div><button class="dockx" data-wunlink="${esc(l)}" title="Remove the link">✕</button></div>` : '').join('');
  const others = WORLD.things.filter(x => x.id !== id && !t.links.includes(x.id) && x.kind !== 'state');
  const mandOpts = Object.entries(o.mandates || {}).filter(([mid]) => !t.links.includes('mandate:' + mid));
  $('worldbody').innerHTML = `<div class="overline">${esc(WKIND_ONE[t.kind])}${t.sensitive ? ' · 🔒 stays in Personal' : ''}</div>
    <h1 style="margin:4px 0 6px">${esc(t.name)}${t.new ? ' <span class="state you">new</span>' : ''}</h1>
    <p class="lead" style="margin-top:0">${esc([t.note, t.due && (t.kind === 'state' ? 'until ' : 'by ') + t.due, t.condition].filter(Boolean).join(' · ') || ' ')}</p>
    <div id="matterbox"></div>
    ${thingRow(t).replace('<div class="stmt">', '<div class="stmt" style="border:0;padding:0">').replace(/<a href="\/world\/[^"]+" data-go="[^"]+"><b>[^<]*<\/b><\/a>/, '')}
    <div class="acts" style="margin-top:10px">${t.new ? '' : `<button class="small quiet" data-wedit="${esc(t.id)}">Correct</button>`}<button class="small quiet" data-wact="forget" data-wid="${esc(t.id)}">Forget</button></div>
    ${followBox(t)}
    <h3 class="seth">Over time</h3><div id="thinghist">${historyList(t, o, [])}</div>
    <h3 class="seth">Views</h3><div class="acts viewchips">${WORLD.views.map(v => `<button class="vchip ${t.views.includes(v) ? 'on' : ''}" data-wview="${esc(v)}">${esc(v)}</button>`).join('')}</div>
    <h3 class="seth">Who may see it</h3><p class="acts"><select id="warea" style="width:auto" ${t.sensitive ? 'disabled' : ''}>${t.kind === 'person' ? `<option value="" ${!t.area ? 'selected' : ''}>Every area</option>` : ''}${Object.entries(AREAS).map(([aid, a]) => `<option value="${esc(aid)}" ${aid === t.area ? 'selected' : ''}>${esc(a.name)}</option>`).join('')}</select><span class="k">An area decides who may see it; knowing it never makes Zetlyn act.</span></p>
    <h3 class="seth">Linked</h3>${links || '<p class="k">Nothing yet.</p>'}
    ${back.length ? `<div class="k" style="margin-top:6px">Linked from: ${back.map(x => `<a href="/world/${esc(x.id)}" data-go="/world/${esc(x.id)}">${esc(x.name)}</a>`).join(', ')}</div>` : ''}
    <p class="acts" style="margin-top:8px"><select id="wlinkto" style="width:auto;max-width:320px"><option value="">Link to …</option>${mandOpts.length ? `<optgroup label="Mandates (they serve it)">${mandOpts.map(([mid, m]) => `<option value="mandate:${esc(mid)}">${esc(m.name)}</option>`).join('')}</optgroup>` : ''}${others.length ? `<optgroup label="Your world">${others.map(x => `<option value="${esc(x.id)}">${esc(x.name)} (${esc(WKIND_ONE[x.kind])})</option>`).join('')}</optgroup>` : ''}</select><button class="small quiet" id="wlink">Link</button></p>
    <p class="k" style="margin-top:18px">${t.from.kind === 'you' ? 'You told Zetlyn.' : t.from.conversation ? `From what you wrote in <a href="/mandates/${esc(t.from.mandate)}/conversations/${esc(t.from.conversation)}" data-go="/mandates/${esc(t.from.mandate)}/conversations/${esc(t.from.conversation)}">a conversation</a>.` : 'From what you wrote.'} ${esc(day(t.at))}</p>`;
  $('warea').onchange = async () => { try { await post('/api/world/' + encodeURIComponent(id) + '/move', {area: $('warea').value}); say('Saved.'); } catch (err) { say(err.message); thingPage(id); } };
  matterBox(t, o, back);
  // Your earlier decisions about it, from your archive, in the same timeline (MILESTONE M2 2.4).
  get('/api/archive/decisions').then(ds => { const mine = ds.filter(d => d.thing === id); if (mine.length && $('thinghist')) $('thinghist').innerHTML = historyList(t, o, mine); }).catch(() => {});
  if ($('fusave')) $('fusave').onclick = async () => { try { await post('/api/world/' + encodeURIComponent(id) + '/matter', {contact: $('fucontact').value.trim(), wait_days: +$('fuwait').value || 0}); say('Saved.'); } catch (err) { say(err.message); } thingPage(id); };
  $('wlink').onclick = async () => { const to = $('wlinkto').value; if (!to) return; try { await post('/api/world/' + encodeURIComponent(id) + '/link', {to}); } catch (err) { say(err.message); } thingPage(id); };
}
/// A thing over time (MILESTONE M2 2.4): since when and until when it holds, and what happened to it,
/// newest first: found, corrected (old → new), another source's word, your decisions, state, follow-ups,
/// evidence, savings.
function historyList(t, o, decisions) {
  const day = at => new Date(at * 1000).toLocaleDateString(undefined, {day: 'numeric', month: 'short', year: 'numeric'});
  const who = by => by === 'you' ? 'you' : by === 'Zetlyn' ? 'Zetlyn' : (o.mandates[by] ? o.mandates[by].name : by ? 'a mandate' : '');
  const label = {watch: 'You watched it (from your archive)', track: 'You kept track of it (from your archive)', done: 'You said it was done already', not_mine: 'You said it is not yours'};
  const rows = [...(t.history || []).map((h, i) => ({at: h.at, what: h.what, by: who(h.by), i})),
    ...decisions.map((d, i) => ({at: d.at, what: (label[d.decision] || d.decision) + (d.undone_at ? ' · undone' : ''), by: 'you', i: 1000 + i}))].sort((a, b) => b.at - a.at || b.i - a.i);
  const until = t.finished_at ? `until ${day(t.finished_at)}` : t.kind === 'state' && t.due ? `until ${t.due}` : 'still holds';
  return `<p class="k" style="margin:0 0 6px">Since ${day(t.at)} · ${esc(until)}</p>` + (rows.length
    ? `<div class="hist">${rows.map(r => `<div class="setrow"><span class="k" style="min-width:110px">${esc(day(r.at))}</span><div style="flex:1">${esc(r.what)}${r.by ? ` <span class="k">· ${esc(r.by)}</span>` : ''}</div></div>`).join('')}</div>`
    : '<p class="k">Nothing has changed since.</p>');
}
/// What you wait for, to the end (MILESTONE M1 1.1): who a follow-up goes to, how long to wait, the
/// follow-ups (prepared, sent) and what shows it is done.
function followBox(t) {
  const day = x => x ? new Date(x * 1000).toLocaleDateString(undefined, {day: 'numeric', month: 'short'}) : '';
  const ev = (t.evidence || []).map(e => `<div class="arow2"><span class="t">${esc(day(e.at))}</span><span>${e.kind === 'mail' ? 'A mail: ' : ''}${esc(e.what)}${e.link ? ` · <a href="${esc(e.link)}" target="_blank" rel="noopener">open</a>` : ''}</span></div>`).join('');
  if (t.kind !== 'waiting') return ev ? `<h3 class="seth">Done because</h3>${ev}` : '';
  const fus = (t.follow_ups || []).map((f, i) => `<div class="arow2"><span class="t">${esc(day(f.prepared_at))}</span><span>Follow-up ${i + 1}${f.to ? ' to ' + esc(f.to) : ''}: ${f.sent_at ? 'sent ' + esc(day(f.sent_at)) : 'ready, not sent yet'}${f.draft_link ? ` · <a href="${esc(f.draft_link)}" target="_blank" rel="noopener">draft in Gmail</a>` : ''}</span></div>`).join('');
  return `<h3 class="seth">Following up</h3><p class="k" style="margin:0">If it does not come, Zetlyn prepares a follow-up a day after the date it was expected, else after the waiting time; you send it. After two it asks you what now.</p>
    <p class="acts" style="margin-top:8px"><input id="fucontact" class="mini" style="flex:1;min-width:220px" placeholder="Who to ask (an address, for a draft in Gmail)" value="${esc(t.contact || '')}"><input id="fuwait" class="mini" type="number" min="1" max="365" style="width:90px" title="Days to wait" value="${t.wait_days || 7}"><span class="k">days</span><button class="small quiet" id="fusave">Save</button></p>
    ${fus}${ev ? `<h3 class="seth">Done because</h3>${ev}` : ''}`;
}
document.addEventListener('click', async e => {
  const a = e.target.closest('[data-wact]'), ed = e.target.closest('[data-wedit]'), sv = e.target.closest('[data-wsave]'), cc = e.target.closest('[data-wcancel]'), vw = e.target.closest('[data-wview]'), ul = e.target.closest('[data-wunlink]');
  if (!a && !ed && !sv && !cc && !vw && !ul) return;
  const detail = location.pathname.startsWith('/world/') ? decodeURIComponent(location.pathname.split('/')[2]) : null;
  try {
    if (a) {
      if (a.dataset.wact === 'forget' && !confirm('Forget this for good? Its words are erased.')) return;
      a.disabled = true;
      const r = await post('/api/world/' + encodeURIComponent(a.dataset.wid) + '/' + a.dataset.wact, a.dataset.state ? {state: a.dataset.state} : a.dataset.next ? {next: a.dataset.next} : a.dataset.days ? {days: +a.dataset.days} : {});
      say(a.dataset.wact === 'forget' ? 'Forgotten: erased for good.' : a.dataset.wact === 'confirm' ? 'Thanks, noted as right.' : a.dataset.wact === 'sent' ? 'Noted as sent: Zetlyn waits again and follows up if nothing comes.' : a.dataset.wact === 'keep' ? 'Kept: it renews, and Zetlyn reminds you before the next last day to give notice.' : a.dataset.next ? `Later: it comes back on ${arDay(a.dataset.next)}, a week before the last day.` : 'Saved.');
      if (a.dataset.wact === 'forget') { if (detail) return go('/world'); askWhy(r.attention); }
    }
    if (ed) { worldEdit = ed.dataset.wedit; if (current.view !== 'you') return go('/world'); }
    if (cc) worldEdit = null;
    if (sv) {
      const r = await post('/api/world/' + encodeURIComponent(sv.dataset.wsave) + '/correct', {name: $('wname').value, note: $('wnote').value, due: $('wdue') ? $('wdue').value : '', condition: $('wcond') ? $('wcond').value : '', notice: $('wnotice') ? $('wnotice').value : '', every: $('wevery') ? $('wevery').value : ''});
      worldEdit = null; say('Corrected.'); askWhy(r.attention);
    }
    if (vw && detail) {
      const t = WORLD.things.find(x => x.id === detail);
      const views = t.views.includes(vw.dataset.wview) ? t.views.filter(v => v !== vw.dataset.wview) : [...t.views, vw.dataset.wview];
      await post('/api/world/' + encodeURIComponent(detail) + '/views', {views});
    }
    if (ul && detail) await post('/api/world/' + encodeURIComponent(detail) + '/unlink', {to: ul.dataset.wunlink});
  } catch (err) { say(err.message); }
  if (current.view === 'you') { setTimeout(() => detail ? thingPage(detail) : youPage(), 250); } else if (current.view === 'home') setTimeout(renderNeeds, 250); else if (current.view === 'open') setTimeout(openPage, 250); else if (current.view === 'start') setTimeout(() => guidePage($('startbody').dataset.guide), 250);
});
/// About you: what Zetlyn learned about you (statements), by kind.
async function aboutYou() {
  let list;
  try { list = await get('/api/you'); } catch (e) { $('youlist').innerHTML = '<p class="err">' + esc(e.message) + '</p>'; return; }
  const aOf = st => (st.area === 'personal' || !st.area) ? 'default' : st.area;
  list = list.filter(st => inArea(aOf(st)));
  if (!list.length) { $('youlist').innerHTML = '<p class="k" style="margin-top:8px">Nothing yet.</p>'; return 0; }
  const row = st => youEdit === st.id
    ? `<div class="stmt"><textarea id="stmtfix">${esc(st.text)}</textarea><div class="acts" style="margin-top:6px"><button class="small" data-stmtsave="${esc(st.id)}">Save</button><button class="small quiet" data-stmtcancel="1">Cancel</button></div></div>`
    : `<div class="stmt"><div style="flex:1;min-width:0">${st.sensitive ? '<span title="Sensitive: stays in your personal area">🔒 </span>' : ''}${esc(st.text)}${st.state === 'new' ? ' <span class="state you">new</span>' : ''}
        <div class="k" style="margin-top:2px">${esc(areaName(aOf(st)))} · ${st.from.kind === 'you' ? 'you told me' : st.from.conversation ? `from what you wrote in <a href="/mandates/${esc(st.from.mandate)}/conversations/${esc(st.from.conversation)}" data-go="/mandates/${esc(st.from.mandate)}/conversations/${esc(st.from.conversation)}">a conversation</a>` : 'from what you wrote'}${st.certainty === 'implied' ? ' · I read it between the lines' : ''}${st.corrected ? ' · corrected by you' : ''} · ${esc(day(st.at))}</div></div>
        <div class="acts" style="margin:0;flex-wrap:nowrap">${st.sensitive ? '' : `<select data-stmtmove="${esc(st.id)}" title="Move to another area" style="width:auto;min-height:0;padding:4px 6px">${Object.entries(AREAS).map(([id, a]) => `<option value="${esc(id)}" ${id === aOf(st) ? 'selected' : ''}>${esc(a.name)}</option>`).join('')}</select>`}${statementActions(st.id, st.state !== 'new')}</div></div>`;
  $('youlist').innerHTML = Object.entries(YOU_KIND).map(([k, label]) => {
    const g = list.filter(st => st.kind === k);
    return g.length ? `<div class="overline" style="margin:22px 0 4px">${esc(label)} · ${g.length}</div>${g.map(row).join('')}` : '';
  }).join('');
}
$('youlist').addEventListener('change', async e => {
  const m = e.target.closest('[data-stmtmove]'); if (!m) return;
  try { await post('/api/you/' + encodeURIComponent(m.dataset.stmtmove) + '/move', {text: m.value}); say('Moved to ' + areaName(m.value) + '.'); } catch (err) { say(err.message); }
  aboutYou();
});
$('yougo').addEventListener('click', async () => {
  const t = $('youtell').value.trim(); if (!t) return;
  $('yougo').disabled = true; $('youmsg').textContent = 'Noting it…';
  try { const r = await post('/api/you', {text: t, area: curArea || 'default'}); $('youmsg').textContent = r.learned ? `Noted ${r.learned} thing(s); check them below.` : 'Nothing new in it.'; $('youtell').value = ''; youPage(); }
  catch (e) { $('youmsg').textContent = e.message; }
  $('yougo').disabled = false;
});
document.addEventListener('click', async e => {
  const a = e.target.closest('[data-stmt]'), ed = e.target.closest('[data-stmtedit]'), sv = e.target.closest('[data-stmtsave]'), cc = e.target.closest('[data-stmtcancel]');
  if (!a && !ed && !sv && !cc) return;
  if (a) {
    if (a.dataset.act === 'forget' && !confirm('Forget this for good? It is erased from the vault.')) return;
    a.disabled = true;
    try { await post('/api/you/' + encodeURIComponent(a.dataset.stmt) + '/' + a.dataset.act); say(a.dataset.act === 'forget' ? 'Forgotten: erased for good.' : 'Thanks, noted as right.'); }
    catch (err) { say(err.message); }
  }
  if (ed) {
    if (current.view !== 'you') { go('/world'); youEdit = ed.dataset.stmtedit; return; }
    youEdit = ed.dataset.stmtedit;
  }
  if (sv) { try { const r = await post('/api/you/' + encodeURIComponent(sv.dataset.stmtsave) + '/correct', {text: $('stmtfix').value}); say('Corrected.'); youEdit = null; askWhy(r.attention); } catch (err) { say(err.message); } }
  if (cc) youEdit = null;
  if (current.view === 'you') aboutYou(); else if (current.view === 'home') renderNeeds();
});

/* ---------- the morning briefing ---------- */
const hm = t => new Date(t * 1000).toLocaleTimeString(undefined, {hour:'2-digit', minute:'2-digit'});
let briefAll = false;
async function renderBriefing(refresh) {
  let b;
  try { b = await get('/api/briefing?area=' + encodeURIComponent(curArea) + (refresh ? '&refresh=1' : '')); } catch (e) { $('briefing').innerHTML = ''; return; }
  if (current.view !== 'home') return;
  // Reading the briefing: counted once a day, wherever you open it.
  if (localStorage.getItem('zetlyn.briefing.read') !== b.day) { localStorage.setItem('zetlyn.briefing.read', b.day); look('briefing', 'morning briefing ' + b.day, '', null); }
  const hour = new Date().getHours();
  const hello = hour < 11 ? 'Good morning' : hour < 17 ? 'Your day' : 'Good evening';
  const date = new Date(b.day + 'T12:00').toLocaleDateString(undefined, {weekday:'long', day:'numeric', month:'long'});
  const allDay = b.today.filter(e => e.all_day), timed = b.today.filter(e => !e.all_day), todo = b.reminders || [];
  const now = Date.now() / 1000;
  const ev = e => `<div class="bev ${!e.all_day && e.end < now ? 'past' : ''}"><span class="k">${e.all_day ? 'all day' : esc(hm(e.start)) + '–' + esc(hm(e.end))}</span><span>${esc(e.title)}${e.location ? ` <span class="k">· ${esc(e.location)}</span>` : ''}</span></div>`;
  const goals = (b.goals || []).map(g => `<span class="k">${esc(g.name)}: ${g.days_left != null ? esc(g.days_left + ' day(s) left') : ''}</span>`).join(' · ');
  // Calm (2026-12-18): the date, what is still ahead today (at most three), the whole day one
  // click away. The model's sentence repeats the list, so it stays in the notification only.
  const calLine = b.calendar_note ? (/Full Disk Access/.test(b.calendar_note) ? 'The calendar cannot be read: Zetlyn needs Full Disk Access.' : firstSentence(b.calendar_note)) : '';
  const ahead = timed.filter(e => e.end >= now), all = [...allDay, ...timed];
  const soon = briefAll ? all : ahead.slice(0, 3);
  const hidden = all.length - soon.length + (briefAll ? 0 : todo.length);
  const line = !all.length && !todo.length ? (calLine ? '' : 'No appointments today.') : !ahead.length && !briefAll ? 'Nothing more today.' : '';
  $('briefing').innerHTML = `<div class="brief calm"><div class="acts" style="margin:0;justify-content:space-between;align-items:baseline"><div class="overline">Today · ${esc(date)}</div><button class="small quiet" id="brefresh" title="Made at ${esc(hm(b.made_at))}">Refresh</button></div>
    ${soon.length ? `<div class="bevs" style="margin-top:6px">${soon.map(ev).join('')}</div>` : ''}
    ${briefAll && todo.length ? `<div class="bevs" style="margin-top:6px"><div class="overline" style="margin:4px 0">Reminders today</div>${todo.map(e => `<div class="bev"><span class="k">${e.all_day ? '·' : esc(hm(e.start))}</span><span>${esc(e.title)}</span></div>`).join('')}</div>` : ''}
    <div class="k" style="margin-top:6px">${line ? esc(line) + ' ' : ''}${b.tomorrow ? `Tomorrow first: ${esc(hm(b.tomorrow.start))} ${esc(b.tomorrow.title.trim())}. ` : ''}${hidden > 0 || briefAll ? `<a href="#" id="briefall">${briefAll ? 'Less' : 'The whole day' + (todo.length ? `, ${todo.length} reminder(s)` : '')}</a>` : ''}</div>
    ${goals ? `<div style="margin-top:4px">${goals}</div>` : ''}
    ${calLine ? `<div class="k" style="margin-top:4px">${esc(calLine)} <a href="/settings" data-go="/settings">Fix it</a></div>` : ''}
    ${(b.clashes || []).length ? `<div class="k" style="margin-top:4px;color:var(--signal)">Overlapping: ${b.clashes.map(esc).join(' · ')}</div>` : ''}
    ${(b.week || []).length ? `<details style="margin-top:6px"><summary class="k">The coming week · ${b.week.length}</summary><div class="bevs">${b.week.map(w => `<div class="bev"><span class="k">${esc(new Date(w.at * 1000).toLocaleDateString(undefined, {weekday: 'short', day: 'numeric'}))}${w.kind === 'appointment' ? ' ' + esc(w.note) : ''}</span><span>${esc(w.title)}${w.clash ? ` <span class="k" style="color:var(--signal)">· overlaps ${esc(w.clash)}</span>` : ''}</span></div>`).join('')}</div></details>` : ''}</div>`;
  if ($('briefall')) $('briefall').onclick = ev2 => { ev2.preventDefault(); briefAll = !briefAll; renderBriefing(false); };
  $('brefresh').onclick = async () => { $('brefresh').disabled = true; $('brefresh').textContent = 'Making…'; await renderBriefing(true); if (current.view === 'home') renderNeeds(); };
}

/* ---------- needs you: everything that waits for you, from every mandate ---------- */
const NEED_GROUP = {problem: 'Something went wrong', due: 'Due now', follow_up: 'Follow-up ready', stuck: 'Still no answer', closed: 'Closed by a mail', disagree: 'Sources disagree', raise: 'More room?', agent: 'Other agents ask', approve: 'Waiting for your OK', answer: 'Waiting for your answer', proposal: 'Changes I propose', agent_answer: 'Answers from other agents', portrait_message: 'Messages via your portraits', learned: 'I learned about you', ready: 'Ready for more', results: 'New for you', unusual: 'Worth a look', unpaid: 'Not paid yet', recurring: 'Recurring payments', sovereign_failed: 'Check before sending failed', meet: 'Answers to your invitations', shared: 'Changes in shared matters', shared_due: 'Due in shared matters'};
/// Today stays calm (decided 2026-12-18): like things become one card, at most three show,
/// the rest waits behind "Show all". Paths shrink to their last part.
let needsAll = false;
const needsOpen = new Set();
const shortPath = t => String(t || '').replace(/\/(?:[^\s\/;,]+\/)+([^\s\/;,]+)/g, '$1').replace(/`/g, '');
const firstSentence = t => { const m = String(t || '').match(/^.*?[.!?](\s|$)/); return m ? m[0].trim() : String(t || ''); };
function needKey(n) {
  const r = n.refs || {};
  if (n.kind === 'problem') return 'p:' + r.kind + ':' + n.mandate;
  if (n.kind === 'answer') return 'a:' + n.mandate + ':' + (r.sender || r.item);
  // Aggregation: proposed changes per mandate; dates that came, together (an interrupt stays alone).
  if (n.kind === 'agent' || n.kind === 'agent_answer') return 'ag:' + r.exchange;
  if (n.kind === 'portrait_message') return 'pm:' + r.message;
  if (n.kind === 'proposal') return 'pr:' + n.mandate;
  if (n.kind === 'due') return n.level === 'interrupt' ? 'd:' + r.thing : 'd:all';
  if (n.kind === 'follow_up' || n.kind === 'stuck' || n.kind === 'closed') return n.kind + ':' + r.thing;
  if (n.kind === 'disagree') return 'disagree:' + r.key + ':' + r.field;
  if (n.kind === 'raise') return 'raise:' + n.mandate + ':' + r.kind;
  if (n.kind === 'unusual' || n.kind === 'unpaid') return n.kind + ':' + r.key;
  if (n.kind === 'meet') return 'meet:' + r.invitation;
  if (n.kind === 'shared') return 'shared:' + r.matter;
  if (n.kind === 'shared_due') return 'sd:' + r.key;
  return n.kind;
}
/// What kind of thing a card is, as a chip: your decision (coral), something went wrong, for you.
const NEED_CHIP = {problem: ['bad', 'Something went wrong'], results: ['soft', 'New for you'], learned: ['soft', 'I learned about you'], closed: ['soft', 'Done by a mail'], agent_answer: ['soft', 'An answer came'], shared: ['soft', 'In a shared matter'], portrait_message: ['soft', 'A message for you']};
function needChip(n, now) {
  const [k, t] = NEED_CHIP[n.kind] || ['hi', 'Your decision'];
  return `<div class="needchip"><span class="chip ${now ? 'hi' : k}">${esc(now ? 'Now' : t)}</span>${now && n.why ? `<span class="k">${esc(n.why)}</span>` : ''}</div>`;
}
/// Today as the attention interface (PRODUCT.md §7.1): the situation in a sentence, what needs
/// you (at most three, grouped), today, the perspectives to open, the coverage line.
let SIT = null;
async function renderNeeds() {
  let s;
  try { s = await get('/api/situation'); } catch (e) { $('needs').innerHTML = '<p class="err">' + esc(e.message) + '</p>'; return; }
  if (current.view !== 'home') return;
  SIT = s;
  drawLines();
  if (!LOOKED_VISIT) { LOOKED_VISIT = true; SINCE = s.since; post('/api/looked', {}).catch(() => {}); }
  const list = s.needs.filter(n => inArea(n.area));
  const task = n => n.kind === 'due' ? `<a href="/open" data-go="/open" class="k">${esc({you: 'with you', others: 'with others', zetlyn: 'with Zetlyn'}[(n.refs || {}).ball] || 'open')}</a>` : (n.mandate ? `<a href="/mandates/${esc(n.mandate)}" data-go="/mandates/${esc(n.mandate)}" class="k">${esc(n.mandate_name)}</a>` : '<span class="k">Zetlyn</span>');
  const when = n => `<span class="k">${esc(ago(n.at))}</span>`;
  const row = (n, actions, bare) => `<div class="need"><div style="flex:1;min-width:0"><b>${esc(n.kind === 'problem' ? plainProblem((n.refs || {}).kind, n.title) : n.title)}</b>${n.detail ? `<div class="k" style="margin-top:2px">${esc(shortPath(n.detail))}</div>` : ''}${bare ? '' : `<div style="margin-top:3px">${task(n)} · ${when(n)}</div>`}</div><div class="acts" style="margin:0;flex-wrap:nowrap">${actions}</div></div>`;
  const actionsFor = n => {
    const r = n.refs || {};
    if (n.kind === 'agent_answer') return `<button class="small${r.goal === 'find_date' ? ' quiet' : ''}" data-agseen="${esc(r.exchange)}">${r.goal === 'find_date' ? 'Not now' : 'Got it'}</button><button class="small quiet" data-go="/settings/agents/${esc(r.contact)}">Look</button>`;
    if (n.kind === 'agent') return '';
    if (n.kind === 'portrait_message') return `<button class="small" data-pmseen="${esc(r.message)}">Got it</button><button class="small quiet" data-go="/settings/portraits/${esc(r.portrait)}">Look</button>`;
    if (n.kind === 'problem') return `${needsApproval(n.detail) ? '<button class="small" data-go="/settings/tools">Approve</button>' : r.item && ['failed', 'late'].includes(r.kind) ? `<button class="small" data-retryall="${esc((r.items || [r.item]).join(' '))}">Try again</button>` : r.kind === 'model' ? '<button class="small" data-go="/settings/model">Fix it</button>' : r.kind === 'mail' ? '<button class="small" data-go="/settings/connections/macos-mail">Check Mail</button>' : r.kind === 'signin' ? `<button class="small" data-go="/settings/connections/${esc(encodeURIComponent(r.subject || ''))}">Sign in again</button>` : r.kind === 'stale' ? '' : '<button class="small" data-go="/problems">Look</button>'}<button class="small quiet" data-dismiss="${esc(r.problem)}">Set aside</button>`;
    if (n.kind === 'answer') return `<button class="small" data-needanswer="${esc(r.item)}" data-take="1">Take</button><button class="small quiet" data-needanswer="${esc(r.item)}" data-take="0">Not needed</button>${r.sender ? `<button class="small quiet" data-needanswer="${esc(r.item)}" data-take="0" data-always="1" title="Never ask about this sender again">Never from them</button>` : ''}`;
    if (n.kind === 'approve') return `<button class="small" data-go="${esc(r.go || '/settings/tools')}">Look and approve</button>`;
    // What you wait for (MILESTONE M1 1.1): a follow-up ready (you send it), or still nothing after two.
    if (n.kind === 'follow_up') return `${(r.to || '').includes('@') ? `<button class="small" data-sendrem="${esc(r.thing)}" data-to="${esc(r.to)}">Send it</button>` : ''}<button class="small${(r.to || '').includes('@') ? ' quiet' : ''}" data-copytext="${esc(r.text)}">Copy text</button>${r.draft ? `<a class="btn small quiet" href="${esc(r.draft)}" target="_blank" rel="noopener">Open the draft</a>` : ''}<button class="small quiet" data-wact="sent" data-wid="${esc(r.thing)}">I sent it</button><button class="small quiet" data-wact="state" data-state="arrived" data-wid="${esc(r.thing)}">It came</button><button class="small quiet" data-wact="later" data-days="3" data-wid="${esc(r.thing)}">Later</button>`;
    if (n.kind === 'disagree') return pickButtons(r.key, r.field, r.options);
    if (n.kind === 'raise') return `<button class="small" data-raise="${esc(n.mandate)}" data-rkind="${esc(r.kind)}" data-rlevel="${r.level}">Yes, on its own</button><button class="small quiet" data-raiselater="${esc(n.mandate)}" data-rkind="${esc(r.kind)}">Not now</button><button class="small quiet" data-go="/mandates/${esc(n.mandate)}/settings">Look</button>`;
    if (n.kind === 'closed') return `${r.link ? `<a class="btn small quiet" href="${esc(r.link)}" target="_blank" rel="noopener">The mail</a>` : ''}<button class="small" data-wact="seen" data-wid="${esc(r.thing)}">Right</button><button class="small quiet" data-wact="state" data-state="${esc(((STATE_MOVES[r.kind] || []).find(([st]) => !FINISHED.includes(st)) || ['open'])[0])}" data-wid="${esc(r.thing)}">Open again</button>`;
    if (n.kind === 'shared_due') return `${r.done_able ? `<button class="small" data-shnd="${esc(r.matter)}" data-item="${esc(r.item)}" data-act="done">Done</button>` : ''}${r.theirs ? `<button class="small" data-copytext="${esc(r.text)}">Copy a reminder for them</button>` : ''}<button class="small quiet" data-shnd="${esc(r.matter)}" data-key="${esc(r.key)}" data-act="reminded">Got it</button><button class="small quiet" data-go="/start/shared?m=${esc(r.matter)}">Look</button>`;
    if (n.kind === 'shared') return `<button class="small" data-go="/start/shared?m=${esc(r.matter)}">Look</button>`;
    if (n.kind === 'meet') return `<button class="small" data-go="/start/meet">Look and fix the time</button>`;
    if (n.kind === 'sovereign_failed') return `<button class="small" data-sovagain="1">Check again</button><button class="small quiet" data-go="/settings/model">Settings</button>`;
    if (n.kind === 'unusual') return `<button class="small" data-bkdecide="${esc(r.key)}" data-what="fine">That’s right</button><button class="small quiet" data-go="/start/bank">Look</button>`;
    if (n.kind === 'unpaid') return `<button class="small" data-bkdecide="${esc(r.key)}" data-what="paid">Paid already</button><button class="small quiet" data-bkdecide="${esc(r.key)}" data-what="not_mine">Not mine</button><button class="small quiet" data-go="/start/bank">Look</button>`;
    if (n.kind === 'recurring') return `<button class="small" data-go="/start/bank">Look</button>`;
    if (n.kind === 'stuck') return `<button class="small quiet" data-wact="state" data-state="given up" data-wid="${esc(r.thing)}">Give up</button><button class="small quiet" data-wact="later" data-days="7" data-wid="${esc(r.thing)}">Wait a week longer</button><button class="small" data-fuagain="${esc(r.thing)}">Follow up once more</button>`;
    if (n.kind === 'due' && r.kind === 'agreement') return `<button class="small" data-wact="keep" data-wid="${esc(r.thing)}" title="It renews; reminded again before the next last day">Keep it</button><button class="small quiet" data-notice="${esc(r.thing)}">End it…</button><button class="small quiet" data-wact="later" data-wid="${esc(r.thing)}"${r.days > 8 && r.by ? ` data-next="${esc(dayMinus(r.by, 7))}"` : ''}>Later</button><button class="small quiet" data-go="/world/${esc(r.thing)}">Look</button>`;
    if (n.kind === 'due') return `${(STATE_MOVES[r.kind] || []).filter(([st]) => FINISHED.includes(st)).slice(0, 1).map(([st, l]) => `<button class="small" data-wact="state" data-state="${st}" data-wid="${esc(r.thing)}">${esc(l)}</button>`).join('')}<button class="small quiet" data-wact="later" data-wid="${esc(r.thing)}">Later</button><button class="small quiet" data-go="/world/${esc(r.thing)}">Look</button>`;
    if (n.kind === 'learned') return r.thing ? `<button class="small" data-wact="confirm" data-wid="${esc(r.thing)}">Right</button><button class="small quiet" data-go="/world/${esc(r.thing)}">Look</button><button class="small quiet" data-wact="forget" data-wid="${esc(r.thing)}">Forget</button>` : statementActions(r.statement);
    if (n.kind === 'ready') return `<button class="small" data-alone="take" data-mandate="${esc(n.mandate)}" data-block="${esc(r.block)}">Yes, alone from now on</button><button class="small quiet" data-alone="" data-mandate="${esc(n.mandate)}" data-block="${esc(r.block)}">Keep asking</button>`;
    if (n.kind === 'proposal') return `<button class="small" data-needapply="${esc(r.conversation)}" data-msg="${r.message}">Apply</button><button class="small quiet" data-go="/mandates/${esc(n.mandate)}/conversations/${esc(r.conversation)}">Look first</button>`;
    return `<button class="small" data-go="/mandates/${esc(n.mandate)}/results">Look at them</button>`;
  };
  // Like things together, the most pressing kind first (the order of NEED_GROUP).
  const order = Object.keys(NEED_GROUP);
  const clusterOf = l => {
    const byKey = new Map();
    for (const n of l) { const k = needKey(n); if (!byKey.has(k)) byKey.set(k, []); byKey.get(k).push(n); }
    const lv = g => g[0].level === 'interrupt' ? 0 : 1;
    return [...byKey.entries()].sort((x, y) => lv(x[1]) - lv(y[1]) || order.indexOf(x[1][0].kind) - order.indexOf(y[1][0].kind) || Math.max(...y[1].map(n => n.at)) - Math.max(...x[1].map(n => n.at)));
  };
  const clusters = clusterOf(list);
  const names = (g, re) => g.map(n => (String(n.title).match(re) || [])[1]).filter(Boolean);
  const listed = (xs, max = 3) => xs.slice(0, max).join(', ') + (xs.length > max ? ` and ${xs.length - max} more` : '');
  const card = ([key, g]) => {
    const n = g[0], r = n.refs || {}, many = g.length > 1;
    const open = needsOpen.has(key);
    const mandates = [...new Set(g.map(x => x.mandate).filter(Boolean))];
    const meta = mandates.length === 1 ? `${task(n)} · ${when(n)}` : '';
    let title, detail = '', acts = '';
    if (!many) {
      title = n.kind === 'problem' ? plainProblem(r.kind, n.title) : n.title;
      detail = n.kind === 'problem' && r.kind === 'mail' ? 'Zetlyn needs Full Disk Access for the program that started it.' : shortPath(n.kind === 'problem' ? firstSentence(n.detail) : n.detail);
      acts = actionsFor(n);
      if (n.kind === 'follow_up') detail = `${n.detail}\n\n${r.text}`;
      // Finding a date: their free times met with yours; pick one, and the invitation goes.
      if (n.kind === 'agent_answer' && r.goal === 'find_date') {
        const who = n.title.replace(/ answered:.*/, '');
        const slots = r.common || [];
        detail = '';
        return `<div class="need calm"><div style="flex:1;min-width:0"><b>${esc(who)}: when you could meet</b>
          <div class="k" style="margin-top:2px">${!r.calendar ? 'Zetlyn cannot see your calendar, so these are their free times only: ' + esc(n.detail) : slots.length ? 'Your free times and theirs, met here; neither calendar left its device.' : 'No common free time in the next weeks. Their answer: ' + esc(n.detail)}</div>
          ${slots.length ? `<p class="acts" style="margin:8px 0 0">${slots.map(sl => `<button class="small" data-aginvite="${esc(r.exchange)}" data-contact="${esc(r.contact)}" data-slot="${esc(sl)}">Invite for ${esc(sl)}</button>`).join('')}</p><div class="k" style="margin-top:4px">The invitation goes only when you click; nothing is booked.</div>` : ''}</div>
          <div class="acts" style="margin:0;flex-wrap:nowrap">${actionsFor(n)}</div></div>`;
      }
      // Another agent asks: the draft made here, what the check found, and your consent.
      // A date another agent proposes: only you accept; your calendar's hint beside it.
      if (n.kind === 'agent' && r.purpose === 'appointment') {
        return `<div class="need calm" title="${esc(n.why || '')}"><div style="flex:1;min-width:0"><b>${esc(r.who)} proposes a date: ${esc(r.slot || '')}</b>${r.what ? `<div class="k">${esc(r.what)}</div>` : ''}
          ${(r.problems || []).filter(p => !/Only you/.test(p)).map(p => `<div class="k" style="margin-top:2px">${esc(p)}</div>`).join('')}
          <p class="acts" style="margin:8px 0 0"><button class="small" data-agdate="${esc(r.exchange)}" data-accept="1" data-slot="${esc(r.slot || '')}">Yes, that suits me</button><button class="small quiet" data-agdate="${esc(r.exchange)}" data-accept="0" data-slot="${esc(r.slot || '')}">No</button></p>
          <div class="k" style="margin-top:4px">Only you accept a date; nothing is booked by itself.</div></div></div>`;
      }
      if (n.kind === 'agent' && r.purpose === 'shared_matter') {
        return `<div class="need calm" title="${esc(n.why || '')}"><div style="flex:1;min-width:0"><b>${esc(r.who)} invites you to a shared matter${r.what ? ': ' + esc(r.what) : ''}</b>
          <div class="k" style="margin-top:2px">Dates, tasks, notes and documents of several people; everyone in it can change everything. Your Zetlyn keeps a copy; nothing else of yours goes in.</div>
          ${r.link ? `<p class="acts" style="margin:8px 0 0"><input class="field" id="shjn-${esc(r.exchange)}" placeholder="Your name in it" value="${esc(localStorage.getItem('zmeetfrom') || '')}" style="max-width:220px"><button class="small" data-shjoinx="${esc(r.exchange)}" data-link="${esc(r.link)}">Join</button><button class="small quiet" data-agdecline="${esc(r.exchange)}">Decline</button></p>` : '<p class="k">The invitation carries no valid link.</p>'}</div></div>`;
      }
      if (n.kind === 'agent') {
        detail = '';
        const always = r.purpose !== 'question' ? `<label class="opt" style="margin:0"><input type="checkbox" data-agalways="${esc(r.exchange)}"><span>From now on, answer ${esc(r.who)} about this alone</span></label>` : '';
        title = n.title;
        return `<div class="need calm" title="${esc(n.why || '')}"><div style="flex:1;min-width:0"><b>${esc(title)}</b>${n.detail ? `<div class="k" style="margin-top:2px">${esc(n.detail)}</div>` : ''}
          <label class="k" for="ag-${esc(r.exchange)}" style="display:block;margin-top:8px">${r.purpose === 'question' ? 'Your answer' : 'The answer Zetlyn prepared, from only what this purpose may use. Change it as you like.'}</label>
          <textarea id="ag-${esc(r.exchange)}" style="min-height:70px">${esc(r.draft || '')}</textarea>
          ${(r.problems || []).length && r.purpose !== 'question' ? `<div class="k" style="color:var(--signal)">Check: ${(r.problems || []).map(esc).join(' ')}</div>` : ''}
          <p class="acts" style="margin:8px 0 0"><button class="small" data-agsend="${esc(r.exchange)}">Send this answer</button><button class="small quiet" data-agdecline="${esc(r.exchange)}">Decline</button>${always}</p>
          <div class="k" style="margin-top:4px">Nothing goes out until you send it.</div></div></div>`;
      }
    } else if (n.kind === 'problem') {
      const who = names(g, /^(.+?) (?:is \d+ days old|: none there)/);
      title = r.kind === 'stale' ? `${g.length} inputs are old` : `${plainProblem(r.kind, n.title)} · ${g.length} times`;
      detail = r.kind === 'stale' ? `${listed(who, 5)}. Until new files come, the run works with old data.` : shortPath(firstSentence(n.detail));
      acts = `<button class="small quiet" data-dismiss="${esc(g.map(x => x.refs.problem).join(' '))}">Set all aside</button>`;
    } else if (n.kind === 'answer') {
      title = `${g.length} ${r.sender ? 'mails from ' + r.sender : 'questions'}`;
      detail = String(n.detail || '').replace(/^From \S+\.\s*/, '').replace('this mail', 'these mails');
      const ids = esc(g.map(x => x.refs.item).join(' '));
      acts = `<button class="small" data-needanswerall="${ids}" data-take="1">Take all</button><button class="small quiet" data-needanswerall="${ids}" data-take="0">None needed</button>`;
    } else if (n.kind === 'approve') {
      title = `${g.length} programs wait for your OK`;
      detail = listed(names(g, /[“"](.+?)[”"]/)) + '. Nothing runs until you approve.';
      acts = '<button class="small" data-go="/settings/tools">Look and approve</button>';
    } else if (n.kind === 'learned') {
      title = `I learned ${g.length} things`;
      detail = listed(g.map(x => String(x.title).split(':')[0])) + '. Are they right?';
      acts = `<button class="small" data-allright="${esc(g.map(x => x.refs.thing ? 't:' + x.refs.thing : 's:' + x.refs.statement).join(' '))}">All right</button><button class="small quiet" data-go="/world">Look</button>`;
    } else if (n.kind === 'results') {
      const total = g.reduce((s, x) => s + ((x.refs || {}).count || 0), 0);
      title = `${total || g.length} new results`;
      detail = g.map(x => `${(x.refs || {}).count || ''} in <a href="/mandates/${esc(x.mandate)}/results" data-go="/mandates/${esc(x.mandate)}/results">${esc(x.mandate_name)}</a>`).join(' · ');
    } else if (n.kind === 'due') {
      title = `${g.length} dates have come`;
      detail = listed(g.map(x => x.title)) + '.';
    } else if (n.kind === 'proposal') {
      title = `${g.length} changes proposed`;
      detail = listed(g.map(x => x.title)) + '.';
    } else { title = `${g.length} × ${NEED_GROUP[n.kind]}`; }
    const each = many && !['results', 'approve'].includes(n.kind) ? `<button class="small quiet" data-needopen="${esc(key)}">${open ? 'Hide' : 'Show each'}</button>` : '';
    const tip = n.kind === 'learned' && seenFirst('needs') ? firstTip('learned') : '';
    const now = n.level === 'interrupt';
    return `<div class="need calm ${now ? 'now' : n.kind === 'problem' ? 'bad' : ''}" title="${esc(n.why || '')}"><div style="flex:1;min-width:0">${needChip(n, now)}<b>${esc(title)}</b>${detail ? `<div class="k" style="margin-top:2px${n.kind === 'follow_up' ? ';white-space:pre-wrap' : ''}">${n.kind === 'results' ? detail : esc(detail)}</div>` : ''}${meta ? `<div style="margin-top:3px">${meta}</div>` : ''}</div><div class="acts" style="margin:0;flex-wrap:nowrap">${acts}${each}</div></div>${tip}${open ? `<div class="needeach">${g.map(x => row(x, actionsFor(x), true)).join('')}</div>` : ''}`;
  };
  // At most three, but what is due never waits behind "Show all" (MILESTONE M0 0.4: Today never
  // hides anything): a date that came, or one you confirmed, shows even beyond three.
  const TOP = 3;
  const urgent = ([, g]) => g.some(n => n.level === 'interrupt' || n.kind === 'due');
  const few = clusters.filter((c, i) => i < TOP || urgent(c)), rest = clusters.filter(c => !few.includes(c));
  const shown = needsAll ? clusters : few;
  const count = {};
  for (const [, g] of rest) { const k = g[0].kind; count[k] = (count[k] || 0) + (k === 'results' ? g.reduce((s, x) => s + ((x.refs || {}).count || 0), 0) : g.length); }
  const LATER = {problem: 'problem(s)', due: 'due', approve: 'to approve', answer: 'question(s)', proposal: 'change(s) proposed', learned: 'learned', results: 'new result(s)'};
  // Dates close at hand that no card shows yet (promises, notice periods, what you wait for): always
  // shown. Then one line that says what else there is, so you can be sure nothing urgent hides.
  const close = (s.close || []).map(c => `<div class="need calm ${c.overdue ? 'now' : ''}"><div style="flex:1;min-width:0"><div class="overline" style="color:var(--signal)">Close at hand · ${esc(c.overdue ? 'overdue' : c.day)}</div><b>${esc(c.title)}</b>${c.note ? `<div class="k" style="margin-top:2px">${esc(c.note)}</div>` : ''}</div><div class="acts" style="margin:0;flex-wrap:nowrap">${c.go ? `<button class="small quiet" data-go="${esc(c.go)}">Look</button>` : ''}</div></div>`).join('');
  const nd = s.next_date;
  const next = nd ? `Next date ${nd.day}: ${nd.title}${nd.note ? ' (' + nd.note + ')' : ''}.` : (s.close || []).length ? '' : 'No dates ahead.';
  const also = rest.length && !needsAll ? `+${rest.length} more: ${order.filter(k => count[k]).map(k => `${count[k]} ${LATER[k]}`).join(' · ')}; none of them is due.` : (s.close || []).length ? 'Nothing else is due.' : 'Nothing else needs you.';
  const sure = `<div class="needmore" id="needsure"><span class="k">${esc(also + (next ? ' ' + next : ''))}</span>${rest.length ? `<button class="small quiet" id="needsall">${needsAll ? 'Show fewer' : 'Show all'}</button>` : ''}</div>`;
  $('sit').innerHTML = sitHead(s, clusters.length);
  const anything = clusters.length || (s.close || []).length;
  const sov = s.sovereign && s.sovereign.sent ? `<p class="k" style="margin:10px 0 0">Today ${s.sovereign.sent} step(s) went to the verified outside model, each after its check${s.sovereign.test ? ' (a test provider)' : ''}. <a href="/settings/model" data-go="/settings/model">See each</a></p>` : '';
  $('needs').innerHTML = anything ? `<h2 class="sr">Needs you${clusters.length ? ' · ' + clusters.length : ''}</h2>${clusters.length ? firstTip('needs') : ''}${shown.map(card).join('')}${close}${sure}${sov}` : (s.care.mandates ? sure : '') + sov;
  // Next briefing: results and things learned, grouped the same way, behind one line.
  const brief = clusterOf(s.briefing.filter(n => inArea(n.area)));
  void brief;
  if (s.care.mandates) Promise.all([get('/api/archive'), get('/api/archive/suggestions'), get('/api/connections')]).then(([st, sug, c]) => renderArTop(st, sug, c)).catch(() => {});
  const c = s.coverage;
  $('covline').innerHTML = `<a class="covline" href="/coverage" data-go="/coverage"><span class="dot ${c.confirmed ? 'ok' : 'you'}"></span>${esc(c.headline)}${c.confirmed ? '' : ' <span class="k">' + esc(c.reason.length > 90 ? c.reason.slice(0, 88) + '…' : c.reason) + '</span>'}<span class="k"> · What Zetlyn has in view ›</span></a>`;
  // Nothing handed over yet: only what needs you (if anything) above the empty state.
  if (!s.care.mandates) {
    $('persp').innerHTML = ''; $('covline').innerHTML = '';
    if (!list.length) $('sit').innerHTML = '';
  }
}
/// The greeting, the situation in one sentence, and the mode you are in.
function sitHead(s, n) {
  const hour = new Date().getHours(), mode = s.presence.mode, held = s.counts.held_back;
  // Since you last looked (USE-CASES X05): what this visit found new, kept until you leave Today.
  const sn = SINCE || {};
  const sinceBits = [[sn.results, 'new result(s)'], [sn.problems, 'new problem(s)'], [sn.runs, 'run(s) done'], [sn.agents, 'answer(s) from other agents']].filter(([v]) => v);
  const sinceLine = sn.at && sinceBits.length ? `<p class="k" style="margin:6px 0 0">Since you last looked (${esc(ago(sn.at))}): ${sinceBits.map(([v, l]) => v + ' ' + l).join(' · ')}.</p>` : '';
  // Away (USE-CASES X01): what falls into the absence, so nothing is left lying.
  const wa = s.while_away || {};
  const waLine = mode === 'away' && ((wa.items || []).length || (wa.will_ask || []).length) ? `<div class="modenote" style="margin-top:6px"><b>Falls into your absence:</b> ${(wa.items || []).slice(0, 8).map(i => `${esc(new Date(i.at * 1000).toLocaleDateString(undefined, {day: 'numeric', month: 'short'}))} ${esc(i.title)}`).join(' · ') || 'no dates'}${(wa.will_ask || []).length ? `. <span class="k">These will wait for your answer: ${wa.will_ask.map(esc).join(', ')}.</span>` : ''}</div>` : '';
  // Zetlyn was off, or the computer slept (MILESTONE M0 0.3): how long, and what it checked late.
  const wo = s.was_off;
  const offSpan = wo ? (() => { const f = new Date(wo.from * 1000), t = new Date(wo.to * 1000), same = f.toDateString() === t.toDateString(), d = x => x.toLocaleDateString('en-GB', {weekday: 'short', day: 'numeric', month: 'short'}), h = x => x.toLocaleTimeString('en-GB', {hour: '2-digit', minute: '2-digit'}); return same ? `${d(f)}, ${h(f)} – ${h(t)}` : `${d(f)} ${h(f)} – ${d(t)} ${h(t)}`; })() : '';
  const lateBits = wo ? [[wo.runs, 'scheduled runs, made now'], [wo.mail, 'mail, looked at now'], [wo.dates, 'dates that came']].filter(([l]) => (l || []).length).map(([l, what]) => `${what}: ${l.slice(0, 4).map(esc).join(', ')}${l.length > 4 ? ` and ${l.length - 4} more` : ''}`) : [];
  const offLine = wo ? `<div class="modenote" style="margin-top:6px" id="offnote"><b>${wo.kind === 'asleep' ? 'This computer slept' : 'Zetlyn was not running'}: ${esc(offSpan)} (${esc(hrs(wo.to - wo.from))}).</b> ${lateBits.length ? 'Checked late: ' + lateBits.join(' · ') + '.' : 'Nothing was due meanwhile.'}${wo.kind === 'off' ? ' On a computer that should always be on: Settings → About → Keep this computer awake.' : ''} <button class="small quiet" type="button" id="offseen">Got it</button></div>` : '';
  // The warm look (2027-01-02, founder's concept): "All under control." while nothing went wrong;
  // the sentence says how many matters Zetlyn takes care of and how many things need you.
  void hour;
  const bad = s.needs.some(x => x.kind === 'problem' && inArea(x.area));
  const greet = bad ? 'Something needs a look' : 'All under control';
  const appts = s.counts.appointments_today, mc = s.care.mandates;
  const sentence = [mc ? `Zetlyn is taking care of ${mc} matter${mc === 1 ? '' : 's'}.` : '',
    n > 9 ? 'More than nine things need you; the most pressing come first.' : n ? `${n === 1 ? 'One thing needs' : n + ' things need'} you.` : 'You have nothing to do right now.',
    appts ? `${appts} appointment${appts > 1 ? 's' : ''} today.` : '',
    s.coverage.confirmed ? '' : 'Zetlyn cannot confirm everything right now.'].filter(Boolean).join(' ');
  const modes = [['normal', 'Normal day'], ['focus', 'Focused work'], ['away', 'Away']];
  const sel = `<select id="modesel" class="mini" title="Changes only what Today shows, never what Zetlyn does or what is due">${modes.map(([k, l]) => `<option value="${k}" ${k === (mode === 'back' ? 'away' : mode) ? 'selected' : ''}>${l}</option>`).join('')}</select>`;
  let note = '';
  if (mode === 'focus') note = `<div class="modenote"><b>Focused work.</b> Only problems and what is due come through${held ? `; ${held} thing(s) wait until you are done` : ''}. <button class="small quiet" data-mode="normal">Back to a normal day</button></div>`;
  if (mode === 'away') note = `<div class="modenote"><b>Away${s.presence.until ? ' until ' + esc(new Date(s.presence.until + 'T12:00').toLocaleDateString(undefined, {weekday: 'long', day: 'numeric', month: 'long'})) : ''}.</b> Only what cannot wait comes through${held ? `; ${held} thing(s) wait for you` : ''}. Deadlines stay deadlines. <button class="small quiet" data-mode="normal">I am back</button></div>`;
  if (mode === 'back') { const a = s.away || {}; note = `<div class="modenote"><b>Welcome back.</b> While you were away, Zetlyn handled ${a.processed || 0} thing(s), kept ${a.results || 0} result(s) and finished ${a.done || 0} case(s).${(a.next || []).length ? ' Coming up: ' + a.next.slice(0, 3).map(esc).join(' · ') + '.' : ''} <button class="small quiet" data-mode="normal">Got it</button></div>`; }
  return `<div class="acts" style="margin:0;justify-content:space-between;align-items:center"><div class="yourday">${['money', 'mail', 'contracts', 'dates', 'docs', 'home'].map(amark).join('')}<span>Your day</span></div>${sel}</div><h1 class="today-h">${esc(greet)}</h1><p class="lead" style="margin:6px 0 0;max-width:820px">${esc(sentence)}</p>${sinceLine}${offLine}${note}${waLine}<div id="awaypick"></div>`;
}
/// Your archive on Today (MILESTONE M1 1.3, decided 2026-12-28): reading it offered as step one once mail
/// is connected; then the three most pressing findings with their buttons.
function renderArTop(st, sug, c) {
  const box = $('artop'); if (!box) return;
  const mail = (c.connections || []).some(x => x.kind === 'mail' && x.on);
  const later = +(localStorage.getItem('zarlater') || 0) > Date.now();
  // The link under the start tiles: not while step one offers the same, nor once you agreed.
  if ($('aroffer')) $('aroffer').hidden = st.agreed || (mail && !later);
  if (!st.agreed) {
    box.innerHTML = mail && !later ? `<div class="ab-card" style="margin:14px 0"><div class="overline">Step one</div><b>Let me read your mail once</b>
      <p class="k" style="margin:4px 0 10px;max-width:760px">Contracts and their notice dates, bills, what still waits for you: found in your mail, here on this computer. The last two years first: gently while you use the computer, at full speed when you leave it alone; older mail only when it is left alone. What you ask Zetlyn always goes first. Only reading: nothing is sent, moved or changed, and old mail is never acted on. It pauses on battery.</p>
      <p class="acts" style="margin:0"><button class="small" id="arbegin">Read my mail archive</button><button class="small quiet" id="arlater">Not now</button></p></div>` : '';
    if ($('arbegin')) $('arbegin').onclick = async () => { try { await post('/api/archive/start'); say('Reading your mail: the first findings come here as they are found.'); route(); } catch (e) { say(e.message); } };
    if ($('arlater')) $('arlater').onclick = () => { localStorage.setItem('zarlater', String(Date.now() + 30 * 86400e3)); box.innerHTML = ''; };
    return;
  }
  // The three most pressing: the next notice deadline, the newest open request, one offer.
  const d = sug.dates[0], o = sug.open[0], f = sug.offers[0];
  const rows = [];
  if (d) rows.push(`<div class="ar-row"><div class="what"><div class="overline">${esc(d.kind)}${sureMark({sure: d.sure, why: d.sure === 'unsure' ? 'Look at its sources first' : ''})}</div><b>${esc(d.title)}</b><div class="k">${d.deadline ? 'Last day for notice: ' + esc(arDay(d.deadline)) : d.next ? 'Next: ' + esc(arDay(d.next)) : 'No date found'}${d.notice ? ' · ' + esc(d.notice) + ' notice' : ''}</div></div>
    <div class="acts" style="margin:0"><button class="small" data-ardo="${esc(d.key)}" data-arwhat="watch">Watch this</button><button class="small quiet" data-ardo="${esc(d.key)}" data-arwhat="not_mine">Not mine</button></div></div>`);
  if (o) rows.push(`<div class="ar-row"><div class="what"><div class="overline">${o.kind === 'promise' ? 'You promised' : 'Asked of you'}</div><b>${esc(o.title)}</b><div class="k">${[o.from || (o.kind === 'document' ? 'a document you added' : ''), o.by ? 'by ' + arDay(o.by) : ''].filter(Boolean).map(esc).join(' · ')}</div></div>
    <div class="acts" style="margin:0"><button class="small" data-ardo="${esc(o.key)}" data-arwhat="track">Keep track</button><button class="small quiet" data-ardo="${esc(o.key)}" data-arwhat="done">Done already</button></div></div>`);
  if (f) rows.push(`<div class="ar-row"><div class="what"><div class="overline">You could hand over</div><b>${esc(f.seen)}</b><div class="k">“${esc(f.words)}”</div></div>
    <div class="acts" style="margin:0"><button class="small" data-arhand="${esc(f.key)}" data-arwords="${esc(f.words)}">Hand over</button><button class="small quiet" data-ardo="${esc(f.key)}" data-arwhat="not_now">Not now</button></div></div>`);
  const more = sug.dates.length + sug.open.length + sug.offers.length - rows.length;
  box.innerHTML = rows.length ? `<h3 class="seth" style="margin-top:22px">From your mail</h3><div class="ar-rows">${rows.join('')}</div>${more > 0 ? `<p class="k" style="margin:6px 0 0"><a href="/archive" data-go="/archive">${more} more found ›</a></p>` : ''}` : '';
}
/// Ahead, Taken care of, the next briefing: perspectives you open, not lists you have to read.
function renderPersp(s, briefCards) {
  const g = s.care.groups || {}, a = s.ahead || {};
  const careBits = [['running', 'running as agreed'], ['waiting', 'waiting on others'], ['watched', 'watched for you'], ['needs_you', 'need you'], ['paused', 'paused']].filter(([k]) => g[k]);
  const aheadBits = [['overdue', 'overdue'], ['today', 'today'], ['week', 'next 7 days'], ['month', 'next 30 days'], ['later', 'later'], ['undated', 'without a date']].filter(([k]) => a[k]);
  const nb = s.counts.next_briefing;
  $('persp').innerHTML = `<details class="persp" data-persp="care"><summary><b>Everything else is taken care of</b><span class="k">${s.care.mandates} mandate${s.care.mandates === 1 ? '' : 's'} · ${s.care.loops} open matter${s.care.loops === 1 ? '' : 's'} under watch</span></summary>
      <div class="pbody">${careBits.map(([k, l]) => `<a class="prow2" href="/care?group=${k}" data-go="/care?group=${k}"><b>${g[k]}</b> ${l}</a>`).join('') || '<p class="k">Nothing delegated yet.</p>'}<p class="acts" style="margin:8px 0 0"><button class="small quiet" data-go="/care">Taken care of ›</button><button class="small quiet" data-go="/relief">What Zetlyn took off your hands ›</button></p></div></details>
    <details class="persp" data-persp="ahead"><summary><b>Ahead</b><span class="k">${aheadBits.map(([k, l]) => `${a[k]} ${l}`).join(' · ') || 'nothing dated yet'}</span></summary><div class="pbody" id="aheadmini"><p class="k">Loading…</p></div></details>
    ${nb ? `<details class="persp" data-persp="brief"><summary><b>For your next briefing</b><span class="k">${nb} thing${nb === 1 ? '' : 's'} to look at when you have a moment</span></summary><div class="pbody">${briefCards}</div></details>` : ''}
    ${s.relief_day ? `<a class="persp plain" href="/relief" data-go="/relief" id="reliefline"><b>What Zetlyn took off your hands last week</b><span class="k">Responsibilities, time, deadlines kept ›</span></a>` : ''}
    <a class="persp plain" href="/archive" data-go="/archive" id="arline"><b>From your mail</b><span class="k">Contracts, bills and what you could hand over, read once ›</span></a>
    <a class="persp plain" href="/start/cases" data-go="/start/cases"><b>Write to a company</b><span class="k">Cancel, complain, ask: sent after your OK, followed until done ›</span></a>
    <a class="persp plain" href="/start/websites" data-go="/start/websites"><b>Websites</b><span class="k">Portals you log into: documents and values fetched in Zetlyn's own window ›</span></a>
    <a class="persp plain" href="/start/shared" data-go="/start/shared"><b>Shared matters</b><span class="k">With your family: dates, tasks, notes, for everyone in it ›</span></a>
    <a class="persp plain" href="/start/meet" data-go="/start/meet"><b>Find a time</b><span class="k">With people who have no Zetlyn: a link they answer ›</span></a>`;
  // Monday: last week's numbers on the line (MILESTONE M0 0.6).
  if (s.relief_day) get('/api/relief?weeks=2').then(r => { const w = r.weeks[1], l = $('reliefline'); if (!w || !l) return; if (!w.responsibilities.total && !w.deadlines.kept.length && w.time.estimated_seconds <= 0) { l.remove(); return; } l.querySelector('.k').textContent = `${w.responsibilities.reliably} of ${w.responsibilities.total} responsibilities reliably · about ${hrs(w.time.net_seconds)} saved, estimated · ${w.deadlines.kept.length} date${w.deadlines.kept.length === 1 ? '' : 's'} kept ›`; }).catch(() => {});
  // What the archive found, once it is known (the line stays as it is if it cannot be asked).
  Promise.all([get('/api/archive'), get('/api/archive/suggestions'), get('/api/connections')]).then(([st, sug, c]) => {
    renderArTop(st, sug, c);
    const l = $('arline');
    if (!l) return;
    const bits = [[sug.dates.length, 'date', 'dates'], [sug.offers.length, 'thing you could hand over', 'things you could hand over'], [sug.open.length, 'open request', 'open requests']].filter(([n]) => n).map(([n, one, many]) => `${n} ${n === 1 ? one : many}`);
    const k = l.querySelector('.k');
    if (st.status.running) k.textContent = st.status.waiting ? `${st.findings} read so far · waits: ${st.status.waiting} ›` : `Reading ${st.status.source || ''}${st.status.part === 'older' ? ' (older mail)' : ' (the last 24 months)'}… ${st.findings} read so far ›`;
    else if (bits.length) k.textContent = bits.join(' · ') + ' ›';
    else if (st.findings) k.textContent = 'Read: nothing that needs you came up ›';
  }).catch(() => {});
  const ah = $('persp').querySelector('[data-persp="ahead"]');
  ah.addEventListener('toggle', async () => { if (ah.open) $('aheadmini').innerHTML = aheadList(await get('/api/ahead'), true); });
}
document.addEventListener('change', async e => {
  if (e.target.id !== 'modesel') return;
  const m = e.target.value;
  if (m === 'away') { $('awaypick').innerHTML = `<p class="acts" style="margin:8px 0 0"><label class="k" for="awayuntil">Away until</label><input class="field" type="date" id="awayuntil" style="max-width:180px"><button class="small" id="awaygo">Set</button><span class="k">Empty: until you say you are back.</span></p>`; $('awaygo').onclick = () => setMode('away', $('awayuntil').value); return; }
  setMode(m, '');
});
document.addEventListener('click', e => { const b = e.target.closest('[data-mode]'); if (b) setMode(b.dataset.mode, ''); });
async function setMode(mode, until) {
  try { await post('/api/presence', {mode, until}); say({normal: 'A normal day.', focus: 'Focused work: only what is pressing comes through.', away: 'Away: only what cannot wait comes through.'}[mode]); } catch (err) { say(err.message); }
  renderNeeds();
}
$('askform').addEventListener('submit', e => {
  e.preventDefault();
  const t = $('askin').value.trim();
  openDock(!t);
  if (t) { keepDraftEdits(); CUR_THREAD = null; $('tell').value = t; $('askin').value = ''; growTell(); $('f').requestSubmit(); }
});
$('needs').addEventListener('click', async e => {
  const all = e.target.closest('[data-allright]');
  if (all) {
    all.disabled = true;
    for (const x of all.dataset.allright.split(' ').filter(Boolean)) { try { await post((x.startsWith('t:') ? '/api/world/' : '/api/you/') + encodeURIComponent(x.slice(2)) + '/confirm'); } catch {} }
    // The read model catches up a moment after the last confirmation.
    say('Noted as right.'); setTimeout(renderNeeds, 600); return;
  }
  if (e.target.id === 'needsall') { needsAll = !needsAll; renderNeeds(); return; }
  const ct = e.target.closest('[data-copytext]');
  if (ct) { navigator.clipboard?.writeText(ct.dataset.copytext).then(() => say('Copied: paste it into your mail and send it yourself.')); return; }
  const fa = e.target.closest('[data-fuagain]');
  if (fa) { fa.disabled = true; post('/api/matters/' + encodeURIComponent(fa.dataset.fuagain) + '/again', {}).then(() => { say('A follow-up is ready.'); renderNeeds(); }).catch(err => { say(err.message); fa.disabled = false; }); return; }
  if (e.target.id === 'offseen') { post('/api/off/seen', {}).catch(() => {}); const n = $('offnote'); if (n) n.remove(); return; }
  const agdate = e.target.closest('[data-agdate]');
  if (agdate) {
    agdate.closest('.need').querySelectorAll('button').forEach(b => b.disabled = true);
    const yes = agdate.dataset.accept === '1';
    try { await post('/api/exchanges/' + encodeURIComponent(agdate.dataset.agdate) + '/answer', {text: yes ? `Yes, ${agdate.dataset.slot} suits me.` : `No, ${agdate.dataset.slot} does not suit me.`, accept: yes}); say(yes ? 'Accepted; their agent is told.' : 'Declined; their agent is told.'); } catch (err) { say(err.message); }
    renderNeeds(); return;
  }
  const agi = e.target.closest('[data-aginvite]');
  if (agi) {
    agi.disabled = true;
    try {
      // A date together; an agent that does not know the purpose yet gets it as a question.
      try { await post('/api/agents/' + encodeURIComponent(agi.dataset.contact) + '/ask', {purpose: 'appointment', context: {slot: agi.dataset.slot}}); }
      catch { await post('/api/agents/' + encodeURIComponent(agi.dataset.contact) + '/ask', {purpose: 'question', text: `Invitation: ${agi.dataset.slot}. Does this suit you? Nothing is booked yet.`}); }
      await post('/api/exchanges/' + encodeURIComponent(agi.dataset.aginvite) + '/seen');
      say('Invitation sent. Their answer comes here.');
    } catch (err) { say(err.message); }
    renderNeeds(); return;
  }
  const ags = e.target.closest('[data-agsend]'), agd = e.target.closest('[data-agdecline]'), agn = e.target.closest('[data-agseen]');
  if (ags || agd || agn) {
    const id = (ags || agd || agn).dataset.agsend || (ags || agd || agn).dataset.agdecline || (ags || agd || agn).dataset.agseen;
    (ags || agd || agn).disabled = true;
    try {
      if (ags) { const al = document.querySelector(`[data-agalways="${CSS.escape(id)}"]`); await post('/api/exchanges/' + encodeURIComponent(id) + '/answer', {text: $('ag-' + id).value, always: !!(al && al.checked)}); say('Sent: your answer goes to their agent.'); }
      if (agd) { await post('/api/exchanges/' + encodeURIComponent(id) + '/decline'); say('Declined: their agent hears “not shared”.'); }
      if (agn) await post('/api/exchanges/' + encodeURIComponent(id) + '/seen');
    } catch (err) { say(err.message); }
    renderNeeds(); return;
  }
  const op = e.target.closest('[data-needopen]');
  if (op) { const k = op.dataset.needopen; needsOpen.has(k) ? needsOpen.delete(k) : needsOpen.add(k); renderNeeds(); return; }
  const aa = e.target.closest('[data-needanswerall]');
  if (aa) {
    aa.closest('.need').querySelectorAll('button').forEach(b => b.disabled = true);
    const ids = aa.dataset.needanswerall.split(' ').filter(Boolean);
    let n = 0;
    for (const id of ids) { try { await post('/api/items/' + encodeURIComponent(id) + '/answer', {take: aa.dataset.take === '1', always: false}); n++; } catch (err) { say(err.message); } }
    say(`${aa.dataset.take === '1' ? 'Taken' : 'Not needed'}: ${n} of ${ids.length}.`);
    renderNeeds(); return;
  }
  const al = e.target.closest('[data-alone]');
  if (al) {
    al.closest('.need').querySelectorAll('button').forEach(b => b.disabled = true);
    try { await post('/api/mandates/' + encodeURIComponent(al.dataset.mandate) + '/alone', {block: al.dataset.block, answer: al.dataset.alone}); say(al.dataset.alone ? 'From now on it takes them alone and tells you in What I did.' : 'It keeps asking you.'); } catch (err) { say(err.message); }
    renderNeeds(); return;
  }
  const a = e.target.closest('[data-needanswer]'), ap = e.target.closest('[data-needapply]');
  if (a) {
    a.closest('.need').querySelectorAll('button').forEach(b => b.disabled = true);
    try { await post('/api/items/' + encodeURIComponent(a.dataset.needanswer) + '/answer', {take: a.dataset.take === '1', always: !!a.dataset.always}); say(a.dataset.take === '1' ? 'Taken.' : a.dataset.always ? 'Not needed, and never again from this sender.' : 'Not needed.'); }
    catch (err) { say(err.message); }
    renderNeeds();
  }
  if (ap) {
    ap.disabled = true;
    try { const r = await post(`/api/conversations/${encodeURIComponent(ap.dataset.needapply)}/proposals/${ap.dataset.msg}/apply`); say(r.note || 'Applied.'); }
    catch (err) { say(err.message); }
    renderNeeds();
  }
});
function openCard(e) {
  if (e.target.closest('input, textarea, select, button, a, form')) return;
  const c = e.target.closest('.card.open'); if (!c) return;
  if (c.dataset.example) draftExample(EXAMPLES[+c.dataset.example]);
  else go('/mandates/' + encodeURIComponent(c.dataset.id));
}
for (const id of ['mlist', 'examples']) {
  $(id).addEventListener('click', openCard);
  // Only a card that has the focus opens with Enter or Space, never while you type in a field in
  // the list (2026-12-30: the text field on Mandates took no spaces).
  $(id).addEventListener('keydown', e => { if ((e.key === 'Enter' || e.key === ' ') && e.target.matches('.card.open')) { e.preventDefault(); openCard(e); } });
}
document.addEventListener('click', e => { const g = e.target.closest('[data-go]'); if (g) { e.preventDefault(); go(g.dataset.go); } });
$('gear').addEventListener('click', () => go('/settings'));

/* ---------- areas: only who may see what; Zetlyn shows you everything (decided 2026-12-17) ---------- */
let AREAS = {};
const curArea = '';
const AREA_KIND = {personal: 'Personal', family: 'Family', company: 'Company', goal: 'Goal', other: 'Other'};
const areaName = id => (AREAS[id] && AREAS[id].name) || (id === 'default' ? 'Personal' : id);
const inArea = a => !curArea || !a || a === curArea;
async function loadAreas() {
  try { AREAS = (await get('/api/overview')).spaces || {}; } catch { return; }
}
/// "12 days left" for a goal area.
function untilText(a) {
  if (!a || !a.until) return '';
  const days = Math.ceil((new Date(a.until + 'T23:59') - Date.now()) / 86400000);
  return days < 0 ? `ended ${-days} day(s) ago` : days === 0 ? 'ends today' : `${days} day(s) left`;
}

