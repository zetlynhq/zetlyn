/* ---------- the dock: opened by the button at the bottom right, closed again ---------- */
function growTell() {
  const t = $('tell');
  t.style.height = 'auto';
  t.style.height = Math.min(t.scrollHeight, window.innerHeight * 0.4) + 'px';
  t.style.overflowY = t.scrollHeight > window.innerHeight * 0.4 ? 'auto' : 'hidden';
  $('draftdot').hidden = !t.value.trim();
}
function openDock(focus = true) {
  $('dock').hidden = false;
  $('chatbtn').setAttribute('aria-pressed', 'true');
  renderThreads();
  document.body.classList.add('drawer');
  renderDrawer();
  $('dockbtn').parentElement.hidden = true;
  $('bubble').hidden = true;
  growTell();
  if (focus && !$('tell').disabled) $('tell').focus();
}
/// One way to tell Zetlyn, not two (founder, 2026-12-29): while a box on the page is in view (Today,
/// Mandates), it is the panel's field and the floating Tell button steps aside; out of view, or with a
/// draft waiting, the button is there.
var inlineSeen = new Set(), inlineObs = null;
function syncFab() {
  for (const el of [...inlineSeen]) if (!el.isConnected || !el.offsetParent) inlineSeen.delete(el);
  document.body.classList.toggle('inline-tell', inlineSeen.size > 0);
}
function watchInline(el) {
  if (!el) return;
  inlineObs ??= new IntersectionObserver(es => {
    for (const e of es) { if (e.isIntersecting && e.target.offsetParent) inlineSeen.add(e.target); else inlineSeen.delete(e.target); }
    syncFab();
  });
  inlineObs.observe(el);
}
watchInline($('frchat')); watchInline($('askform'));
function closeDock() {
  keepDraftEdits();
  $('dock').hidden = true;
  $('chatbtn').setAttribute('aria-pressed', 'false');
  document.body.classList.remove('drawer');
  $('dockbtn').parentElement.hidden = current.view === 'setup';
  growTell();
  updatePill();
}
/// Put away, the drawer becomes a pill: the open session's title and size, or just "Tell".
function updatePill() {
  syncFab();
  const sid = sessionOf();
  const busy = $('tell').disabled;
  const waits = THREADS.some(threadWaits);
  $('draftdot').hidden = !waits;
  $('chatdot').hidden = !waits;
  $('pilltext').textContent = !sid && !busy ? (waits ? 'Tell · it waits for you' : 'Tell')
    : (current.sessionTitle || 'This session') + (busy ? ' · thinking…' : current.sessionCount ? ` · ${current.sessionCount} message${current.sessionCount > 1 ? 's' : ''}` : '');
  $('dockbtn').title = sid ? 'Back to the session ( / )' : 'Tell Zetlyn something ( / )';
}
/// The panel stays open across pages until you close it (founder, 2026-12-29: opened and closed with
/// the button beside Settings); on a new page it shows what fits there.
function dockFor(open) {
  if (open) openDock(false);
  else if (!$('dock').hidden) {
    // On a mandate's page the panel shows its conversation; your other threads stay in the list.
    if (current.view === 'mandate' && CUR_THREAD) { keepDraftEdits(); CUR_THREAD = null; $('draft').innerHTML = ''; }
    renderThreads(); renderDrawer();
  }
}
$('chatbtn').addEventListener('click', () => { if ($('dock').hidden) openDock(); else closeDock(); });
// A click on the page beside the panel closes it (founder, 2026-12-29); threads and drafts stay.
document.addEventListener('pointerdown', e => {
  if ($('dock').hidden || e.target.closest('#dock, #chatbtn, .fab, dialog, .why')) return;
  closeDock();
});
$('dockbtn').addEventListener('click', () => openDock());
$('dockclose').addEventListener('click', () => closeDock());
$('bubble').addEventListener('click', () => openDock());
$('tell').addEventListener('input', growTell);
$('tell').addEventListener('keydown', e => {
  if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) { e.preventDefault(); $('f').requestSubmit(); }
});
window.addEventListener('resize', growTell);
document.addEventListener('keydown', e => {
  const typing = e.target.closest && e.target.closest('input, textarea, select, [contenteditable]');
  if (e.key === 'Escape' && !$('dock').hidden) { closeDock(); return; }
  if (current.view === 'setup') return;
  if ((e.key === '/' && !typing) || (e.key === 'k' && (e.metaKey || e.ctrlKey))) { e.preventDefault(); openDock(); }
});
// ✕, Esc or the 💬 button closes the panel; "+ New" starts a new thread (or a new session on a mandate).

/* ---------- threads in the panel (founder, 2026-12-29): several at once, each keeps its state ---------- */
/// What you started in the panel outside a mandate's session: an area, a connection, a draft, a
/// question. Kept on this computer (the page's storage) until handed over, made, discarded or closed.
var THREADS = [], CUR_THREAD = null;
try { THREADS = JSON.parse(localStorage.getItem('zetlyn.threads') || '[]').filter(t => t && t.id && !t.done); } catch { THREADS = []; }
function saveThreads() { try { localStorage.setItem('zetlyn.threads', JSON.stringify(THREADS.map(t => ({...t, busy: false})))); } catch {} }
function threadOf(id) { return THREADS.find(t => t.id === id); }
/// A draft's fields as you changed them, kept when you switch threads.
function keepDraftEdits() {
  const t = threadOf(CUR_THREAD);
  if (t && t.kind === 'draft' && $('dn')) { t.d = {...t.d, name: $('dn').value, goal: $('dg').value, kind: $('dk').value, area: $('darea').value}; saveThreads(); }
}
/// Waits for you: a draft or an offer to decide; an answer only (the intent "other") does not.
/// Waits for you: a draft, an offer (an area, a connection) or a proposed hand-off; a conversation alone does not.
function threadWaits(t) { return !t.done && !t.busy && (t.kind === 'draft' || (t.kind === 'meant' && t.m && ['area', 'connect', 'tool'].includes(t.m.intent)) || (t.kind === 'talk' && !!t.offer)); }
/// The conversation of a thread: yours and Zetlyn's messages (older threads kept only yours).
function msgsOf(t) { return t.msgs || (t.said || [t.text]).map(x => ({from: 'you', text: x})); }
function renderThreads() {
  const box = $('dthreads');
  if (!box) return;
  const inSession = current.view === 'mandate';
  const rows = THREADS.map(t => `<div class="dthr ${t.id === CUR_THREAD ? 'on' : ''}" data-thr="${esc(t.id)}" title="${esc(t.text || t.title)}">${threadWaits(t) ? '<i></i>' : ''}<span>${esc(t.title)}</span><button type="button" class="dthx" data-thrx="${esc(t.id)}" aria-label="Close this thread" title="Close">×</button></div>`).join('');
  box.innerHTML = (inSession ? `<div class="dthr ${CUR_THREAD ? '' : 'on'}" data-thr=""><span>${esc(current.mandateName || 'This mandate')} · conversation</span></div>` : '')
    + rows + `<button type="button" class="dthnew" id="dthnew" title="Start a new thread">+ New</button>`;
  box.hidden = !THREADS.length && !inSession;
  $('dmsgs').hidden = !!CUR_THREAD;
}
/// Shows one thread (or, with null, the mandate's conversation or what you can do here).
function openThread(id) {
  keepDraftEdits();
  THREADS = THREADS.filter(t => !t.done || t.id === id);
  CUR_THREAD = id && threadOf(id) ? id : null;
  const t = threadOf(CUR_THREAD);
  $('draft').innerHTML = '';
  $('dsaid').innerHTML = t ? msgsOf(t).map(x => `<div class="msg ${x.from === 'you' ? 'mine' : ''}"><div class="who">${x.from === 'you' ? 'You' : 'Zetlyn'}</div><div class="body">${esc(x.text)}</div></div>`).join('') + (t.busy ? '<div class="msg"><div class="who">Zetlyn</div><div class="body k">thinking…</div></div>' : '') : '';
  $('tell').placeholder = t && !t.done ? 'Reply in this thread, or + New for another' : current.view === 'mandate' ? 'Ask this mandate or tell it something' : 'Tell me what you want taken care of';
  if (t && t.done) $('draft').innerHTML = t.doneHtml || '';
  else if (t && t.kind === 'draft') showDraft(t.d, true);
  else if (t && t.kind === 'meant') showMeant(t.m, t.text, true);
  else if (t && t.kind === 'talk' && t.offer) {
    $('draft').innerHTML = `<div class="box"><div class="k">To hand over</div><p style="margin:6px 0 10px">${esc(t.offer)}</p><p class="acts" style="margin:0"><button id="tdraft">Draft a mandate from this</button></p></div>`;
    const tid = t.id;
    $('tdraft').onclick = () => { const x = threadOf(tid); if (x) draftInto(x, x.offer); };
  }
  if (t) $('dthread').scrollTop = $('dthread').scrollHeight;
  // The line above the field speaks of this thread, not the last one.
  hint(!t ? '' : t.busy ? 'Thinking…' : t.done ? 'Done.' : t.kind === 'draft' ? 'A draft: change what is wrong, then hand it over, or tell me.' : t.m?.intent === 'area' ? 'A new area: create it, or tell me what to change.' : t.m?.intent === 'connect' ? 'Here is what is connected.' : t.m?.intent === 'tool' ? 'An MCP server: add it, then approve it.' : '');
  saveThreads(); renderThreads(); updatePill();
}
function newThread(text) {
  keepDraftEdits();
  const t = {id: 't' + Date.now().toString(36) + Math.random().toString(36).slice(2, 6), title: text.length > 48 ? text.slice(0, 46) + '…' : text, text, msgs: [], kind: 'talk', at: Date.now()};
  THREADS.unshift(t); THREADS = THREADS.slice(0, 12);
  CUR_THREAD = t.id;
  return t;
}
/// A thread finished: handed over, discarded or not wanted; with html, it shows that once more.
function endThread(id, html) {
  const t = threadOf(id);
  if (!t) return;
  if (html) { t.done = true; t.doneHtml = html; }
  else { THREADS = THREADS.filter(x => x.id !== id); if (CUR_THREAD === id) { CUR_THREAD = null; return openThread(null); } }
  saveThreads(); renderThreads(); updatePill();
}
document.addEventListener('click', e => {
  const x = e.target.closest('[data-thrx]');
  if (x) { e.stopPropagation(); endThread(x.dataset.thrx); return; }
  const r = e.target.closest('[data-thr]');
  if (r) { openThread(r.dataset.thr || null); if (!r.dataset.thr) renderDrawer(); return; }
  // A new thread starts empty (founder, 2026-12-29): nothing of the one before stays in view.
  if (e.target.id === 'dthnew') { if (current.view === 'mandate') { current.session = null; current.sessionTitle = null; current.sessionCount = 0; } openThread(null); renderDrawer(); $('tell').focus(); }
});
/// The panel's width, set with the handle on its edge and kept.
(function dockWidth() {
  const set = w => { const v = Math.max(340, Math.min(window.innerWidth - 60, w)); $('dock').style.width = v + 'px'; return v; };
  const saved = +localStorage.getItem('zetlyn.dockw');
  if (saved) set(saved);
  const grip = $('dgrip');
  grip.addEventListener('pointerdown', e => {
    e.preventDefault(); grip.setPointerCapture(e.pointerId); document.body.classList.add('dresizing');
    const move = ev => set(window.innerWidth - ev.clientX);
    const up = ev => { grip.releasePointerCapture(ev.pointerId); grip.removeEventListener('pointermove', move); grip.removeEventListener('pointerup', up); document.body.classList.remove('dresizing'); try { localStorage.setItem('zetlyn.dockw', parseInt($('dock').style.width)); } catch {} };
    grip.addEventListener('pointermove', move); grip.addEventListener('pointerup', up);
  });
  grip.addEventListener('dblclick', () => { $('dock').style.width = ''; try { localStorage.removeItem('zetlyn.dockw'); } catch {} });
})();

/* ---------- drafting a mandate ---------- */
$('f').addEventListener('submit', async e => {
  e.preventDefault();
  const text = $('tell').value.trim(); if (!text) return;
  // A reply in the thread you are in (founder, 2026-12-29): it continues there, no new thread.
  const cur = threadOf(CUR_THREAD);
  if (cur && !cur.done) {
    if (cur.busy) return;
    $('tell').value = ''; growTell();
    return talkIn(cur, text);
  }
  if (current.view === 'mandate' && !CUR_THREAD) {
    $('tell').disabled = true; $('tellbtn').disabled = true;
    try { $('tell').value = ''; growTell(); await askMandate(text); }
    catch (err) { $('tell').value = text; say('That did not work: ' + err.message); }
    $('tell').disabled = false; $('tellbtn').disabled = false; $('tell').focus(); updatePill();
    return;
  }
  // A conversation first (founder, 2026-12-29): Zetlyn answers, and proposes a step only when you
  // want one. Each new topic is a thread of its own; you stay where you are.
  openDock(false);
  const t = newThread(text);
  $('tell').value = ''; growTell();
  talkIn(t, text);
});
/// Not a hand-off (founder, 2026-12-29): first what exists and where, then the step, right here.
async function showMeant(m, text) {
  const tid = CUR_THREAD;
  const box = inner => { if (CUR_THREAD === tid) $('draft').innerHTML = `<div class="box">${inner}</div>`; };
  const anyway = `<button class="quiet small" id="mdraft">Hand it over as a mandate instead</button>`;
  if (m.intent === 'area') {
    await loadAreas();
    const list = Object.entries(AREAS);
    const names = list.map(([, a]) => `<b>${esc(a.name)}</b> <span class="k">(${esc(AREA_KIND[a.kind] || a.kind || '')})</span>`).join(', ');
    const same = list.find(([, a]) => (a.name || '').trim().toLowerCase() === (m.name || '').trim().toLowerCase());
    const kinds = Object.entries(AREA_KIND).map(([k, l]) => `<option value="${k}" ${k === (m.kind || 'other') ? 'selected' : ''}>${esc(l)}</option>`).join('');
    box(`<div class="k">A new area</div>
      <p style="margin:6px 0">You have ${list.length === 1 ? 'one area' : list.length + ' areas'}: ${names || 'none yet'}. Areas are under <a href="/settings/areas" data-go="/settings/areas">Settings → Areas</a>, where you also change or remove them. Each area keeps its own mandates, mail, calendars and what Zetlyn knows.</p>
      ${same ? `<p style="margin:6px 0">“${esc(same[1].name)}” is one of them already.</p><p class="acts"><button class="small" data-go="/settings/areas">Open Settings → Areas</button></p>`
        : `<p><label class="k" for="maname">Name</label><input class="field" id="maname" value="${esc(m.name || '')}"></p>
      <p><label class="k" for="makind">Kind</label><select id="makind">${kinds}</select></p>
      <p class="acts" style="margin-top:10px"><button id="mago">Create the area</button><button class="quiet" id="max">Not now</button><span class="err" id="maerr"></span></p>`}
      <p style="margin:8px 0 0">${anyway}</p>`);
    if ($('mago')) $('mago').onclick = async () => {
      const name = $('maname').value.trim();
      if (!name) { $('maerr').textContent = 'Give it a name.'; return; }
      $('mago').disabled = true;
      try {
        await post('/api/areas', {name, kind: $('makind').value, goal: '', until: ''});
        await loadAreas();
        const done = `<div class="box"><p style="margin:0">Area added: <b>${esc(name)}</b>. Next, if you like: put its mailbox and calendar under it (Settings → Connections, then pick this area), and hand over what Zetlyn should take care of there.</p>
          <p class="acts" style="margin-top:10px"><button class="small" data-go="/settings/connections">Settings → Connections</button><button class="small quiet" data-go="/settings/areas">Settings → Areas</button></p></div>`;
        if (CUR_THREAD === tid) $('draft').innerHTML = done;
        endThread(tid, done);
        say(`Area added: ${name}.`);
      } catch (err) { $('mago').disabled = false; $('maerr').textContent = err.message; }
    };
    if ($('max')) $('max').onclick = () => { endThread(tid); say('Nothing changed.'); };
  } else if (m.intent === 'connect') {
    let cs = [];
    try { const r = await get('/api/connections'); cs = Array.isArray(r) ? r : (r.connections || []); } catch {}
    const what = c => `<b>${esc(c.name || c.type)}</b> <span class="k">(${esc(c.kind)}${c.area && AREAS[c.area] ? ', ' + esc(AREAS[c.area].name) : ''}${c.on === false ? ', off' : ''})</span>`;
    box(`<div class="k">Connect mail or a calendar</div>
      <p style="margin:6px 0">${cs.length ? `Connected now: ${cs.map(what).join(', ')}.` : 'Nothing is connected yet.'} Connections are under <a href="/settings/connections" data-go="/settings/connections">Settings → Connections</a>; each belongs to one area.</p>
      <p class="acts" style="margin-top:10px"><button class="small" data-go="/settings/connections/new/mail">Connect a mailbox</button><button class="small quiet" data-go="/settings/connections/new/calendar">Connect a calendar</button></p>
      <p style="margin:8px 0 0">${anyway}</p>`);
  } else if (m.intent === 'tool') {
    box(`<div class="k">Add an MCP server</div>
      <p style="margin:6px 0">Address: <code>${esc(m.url)}</code>. Tools are under <a href="/settings/tools" data-go="/settings/tools">Settings → Tools</a>. If the server wants a sign-in, its page opens in your browser: you sign in there yourself, Zetlyn never sees a password. A mandate may use it only after you approved it.</p>
      <p><label class="k" for="mtname">Name</label><input class="field" id="mtname" value="${esc(m.name || '')}" style="max-width:220px"></p>
      <p class="acts" style="margin-top:10px"><button id="mtgo">Add and sign in</button><button class="quiet" id="mtx">Not now</button></p><p class="k" id="mtmsg" style="margin:6px 0 0"></p>`);
    if ($('mtgo')) $('mtgo').onclick = async () => {
      const name = $('mtname').value.trim().toLowerCase(), msg = $('mtmsg');
      if (!/^[a-z0-9-]+$/.test(name)) { msg.textContent = 'Name: lowercase letters, digits and -.'; return; }
      $('mtgo').disabled = true;
      try {
        if (!(await mcpSignIn(name, m.url, msg))) { $('mtgo').disabled = false; return; }
        msg.textContent = 'Asking it for its tools…';
        const r = await post('/api/mcp', {name, command: [m.url]});
        msg.textContent = '';
        const holder = document.createElement('div'); $('mtgo').closest('.box').replaceChildren(holder);
        const how = await mcpOffer(holder, name, r.tools || []);
        const page = `/settings/tools/mcp/${esc(encodeURIComponent(name))}`;
        const done = how === 'approved'
          ? `<div class="box"><p style="margin:0"><b>${esc(name)}</b> is added, signed in and approved: a mandate's step may use its tools now.</p><p class="acts" style="margin-top:10px"><button class="small quiet" data-go="${page}">Its page</button></p></div>`
          : `<div class="box"><p style="margin:0"><b>${esc(name)}</b> is added and signed in; it waits for your approval under Settings → Tools.</p><p class="acts" style="margin-top:10px"><button class="small" data-go="${page}">Look and approve</button></p></div>`;
        if (CUR_THREAD === tid) $('draft').innerHTML = done;
        endThread(tid, done);
        say(how === 'approved' ? `${name} is approved.` : `${name} waits for your approval.`);
      } catch (err) { $('mtgo').disabled = false; msg.textContent = err.message; }
    };
    if ($('mtx')) $('mtx').onclick = () => { endThread(tid); say('Nothing changed.'); };
  } else {
    box(`<p style="margin:0">I did not take that as something to hand over. Here you hand things over to Zetlyn and set things up. What is open is under <a href="/open" data-go="/open">What is open</a>, what Zetlyn takes care of under <a href="/mandates" data-go="/mandates">Mandates</a>, areas and connections under <a href="/settings" data-go="/settings">Settings</a>.</p>
      <p style="margin:8px 0 0">${anyway}</p>`);
  }
  if ($('mdraft')) $('mdraft').onclick = () => { const t = threadOf(tid); if (t) draftInto(t, text); };
  updatePill();
  say(m.intent === 'area' ? 'A new area: here is what you have.' : m.intent === 'connect' ? 'Here is what is connected.' : m.intent === 'tool' ? 'An MCP server: add it here.' : 'Not something to hand over, I think.');
}
/// A message in a thread: Zetlyn answers from what it knows and may propose a step (an area, a
/// connection, a hand-off). A changed draft is written again; an area takes its new name or kind.
async function talkIn(t, text) {
  keepDraftEdits();
  // An area's name and kind as you may have changed them in the fields.
  if (t.kind === 'meant' && t.m && t.m.intent === 'area' && $('maname') && CUR_THREAD === t.id) t.m = {...t.m, name: $('maname').value.trim() || t.m.name, kind: $('makind').value};
  t.msgs = [...msgsOf(t), {from: 'you', text}];
  t.busy = true; saveThreads();
  if (CUR_THREAD === t.id) openThread(t.id); else renderThreads();
  say('Thinking about it…');
  const currentCard = t.kind === 'draft' && t.d ? {kind: 'draft', name: t.d.name, goal: t.d.goal}
    : t.kind === 'meant' && t.m?.intent === 'area' ? {kind: 'area', name: t.m.name, area_kind: t.m.kind} : null;
  try {
    const r = await post('/api/talk', {said: t.msgs, current: currentCard});
    t.busy = false;
    if (r.reply) t.msgs.push({from: 'zetlyn', text: r.reply});
    if (r.step === 'area' && r.area) { t.kind = 'meant'; t.m = {intent: 'area', name: r.area.name, kind: r.area.kind}; t.offer = null; }
    else if (r.step === 'connect') { t.kind = 'meant'; t.m = {intent: 'connect'}; t.offer = null; }
    else if (r.step === 'tool' && r.tool) { t.kind = 'meant'; t.m = {intent: 'tool', name: r.tool.name, url: r.tool.url}; t.offer = null; }
    else if (r.step === 'handover' && r.handover_text) {
      if (t.kind === 'draft') { saveThreads(); return await draftInto(t, r.handover_text); }
      if (!(t.kind === 'meant' && t.m)) { t.kind = 'talk'; t.offer = r.handover_text; }
    }
    saveThreads();
    if (CUR_THREAD === t.id) openThread(t.id); else renderThreads();
    say(CUR_THREAD === t.id ? 'Answered.' : 'An answer waits in the panel.');
  } catch (err) {
    t.busy = false; t.msgs.pop(); saveThreads();
    if (!t.msgs.length) endThread(t.id); else if (CUR_THREAD === t.id) openThread(t.id);
    $('tell').value = text; growTell(); say('That did not work: ' + err.message);
  }
}
/// A mandate draft from your words, in its thread in the panel where you are (founder, 2026-12-29).
async function draftInto(t, text) {
  keepDraftEdits();
  t.busy = true;
  if (CUR_THREAD === t.id) { openThread(t.id); $('draft').innerHTML = '<div class="box"><p class="k">The model is writing a draft from what you said…</p></div>'; }
  say('Let me draft that…');
  try {
    const d = await post('/api/mandates/draft', {text});
    t.busy = false; t.kind = 'draft'; t.d = d; t.m = null; t.offer = null; saveThreads();
  } catch (err) { t.busy = false; saveThreads(); say('That did not work: ' + err.message); }
  if (CUR_THREAD === t.id) openThread(t.id); else renderThreads();
  if (t.kind === 'draft') say(CUR_THREAD === t.id ? 'Here is a draft. Change what is wrong, then hand it over.' : 'A draft waits in the panel.');
}

/// An example as a draft: its own thread in the panel, the panel open (2026-12-30: an example's draft
/// went into the closed panel, so clicking one seemed to do nothing).
function draftExample(x) {
  const t = newThread(x.name || x.job);
  t.kind = 'draft'; t.d = x; saveThreads();
  openDock(false);
  openThread(t.id);
  say('Here is a draft. Change what is wrong, then hand it over.');
}

function showDraft(d) {
  const tid = CUR_THREAD;
  const warn = (d.warnings || []).length ? `<div class="problem" style="margin:8px 0"><b>This draft names ${d.warnings.map(esc).join(', ')}.</b> Zetlyn never does that alone, whatever a mandate says; such words often come from pasted or forwarded text. Take them out unless you meant them.</div>` : '';
  $('draft').innerHTML = firstTip('draft') + `<div class="box"><div class="k">Draft · check it, change what is wrong, then hand it over</div>${warn}
    <p><label class="k" for="dn">Name</label><input class="field" id="dn" value="${esc(d.name)}"></p>
    <p><label class="k" for="dg">Goal: what done or well kept looks like</label><textarea id="dg">${esc(d.goal)}</textarea></p>
    <p><label class="k" for="darea">Area: who may see it</label><select id="darea">${Object.entries(AREAS).map(([id, a]) => `<option value="${esc(id)}" ${id === (d.area || curArea || 'default') ? 'selected' : ''}>${esc(a.name)}</option>`).join('')}</select></p>
    <p><label class="k" for="dk">Kind</label><select id="dk"><option value="ongoing" ${d.kind === 'ongoing' ? 'selected' : ''}>Keeps running</option><option value="one-off" ${d.kind === 'one-off' ? 'selected' : ''}>Once, until done</option></select></p>
    ${(d.limits || []).map(l => `<p class="k" style="margin:6px 0;border-left:3px solid var(--line-2);padding-left:8px">${esc(l)}</p>`).join('')}
    ${d.first_steps?.length ? `<div class="k">First steps I would take</div><ol>${d.first_steps.map(s => `<li>${esc(s)}</li>`).join('')}</ol>` : ''}
    ${d.questions?.length ? `<div class="k" style="margin-top:10px">I will ask you first</div><ul>${d.questions.map(s => `<li>${esc(s)}</li>`).join('')}</ul>` : ''}
    ${d.needs?.includes('mail') ? '<p class="k">Works from incoming mail: after handing over, connect the Mail app.</p>' : ''}
    <p class="acts" style="margin-top:14px"><button id="handover">Hand over</button><button class="quiet" id="discard">Discard</button><span class="err" id="derr"></span></p></div>`;
  $('draft').dataset.needs = JSON.stringify(d.needs || []);
  $('draft').dataset.template = d.template || '';
  $('draft').dataset.feed = d.feed || '';
  $('discard').onclick = () => { endThread(tid); say('Discarded.'); };
  $('handover').onclick = async () => {
    $('handover').disabled = true;
    try {
      const r = await post('/api/mandates', {name: $('dn').value, goal: $('dg').value, kind: $('dk').value, area: $('darea').value, needs: JSON.parse($('draft').dataset.needs), template: $('draft').dataset.template || null, feed: $('draft').dataset.feed || null});
      const tmpl = $('draft').dataset.template;
      endThread(tid);
      go('/mandates/' + encodeURIComponent(r.id) + (tmpl ? '' : '/conversations'));
      if (!tmpl) { current.conversation = null; current.session = null; $('tell').value = 'Set up the flow for this mandate.'; setTimeout(() => $('f').requestSubmit(), 300); }
    } catch (err) { $('handover').disabled = false; $('derr').textContent = err.message; }
  };
  $('draft').scrollTop = 0;
  updatePill();
}

