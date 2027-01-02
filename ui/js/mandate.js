/* ---------- mandate ---------- */
function mandateCrumbs() {
  const name = current.mandateName || '…';
  const conv = sessionOf() ? 'session “' + (current.sessionTitle || 'this conversation') + '”'
    : 'a new session' + (current.tab && current.tab !== 'conversations' ? ', from ' + (TABS[current.tab] || current.tab) : '');
  const here = RESULT_MODE[current.mandate] && current.tab === 'overview' ? 'Latest report' : RESULT_MODE[current.mandate] && current.tab === 'results' ? 'Earlier reports' : TABS[current.tab] || current.tab;
  crumbs([{label:'My matters', go:'/mandates'}, {label:name, go:'/mandates/' + encodeURIComponent(current.mandate)}, {label:here, go:''}], name + ' · ' + conv);
}
/// A matter whose point is a recurring result (a daily report, a brief, a digest): its page shows the
/// latest one first (founder, 2027-01-02: "result first"). Every process starts on a schedule, none
/// reads mail or folders, and it keeps results.
const RESULT_MODE = {};
function resultMatter(m, results) {
  const segs = ((m || {}).flow || {}).segments || [];
  if (!segs.length || segs[0].input !== 'tick' || segs.some(sg => ['mail', 'file', 'folder'].includes(sg.input))) return false;
  return results > 0 || segs.some(sg => sg.blocks.some(b => b.type === 'keep'));
}
function tabLabels() {
  const on = RESULT_MODE[current.mandate];
  const b = k => document.querySelector(`.tabs [data-tab="${k}"]`) || document.querySelector(`.tabs [data-group="${k}"]`);
  const ov = b('overview'), rec = b('record');
  if (ov) ov.textContent = on ? 'Latest report' : 'Overview';
  if (rec) { rec.dataset.group = 'record'; rec.dataset.tab = on ? 'results' : 'record'; rec.textContent = on ? 'Earlier reports' : 'What I did'; }
}
async function openMandate(id, t) {
  current.mandate = id; show('mandate');
  $('tell').placeholder = 'Ask this mandate or tell it something';
  crumbs([{label:'My matters', go:'/mandates'}, {label:'…', go:'/mandates/' + encodeURIComponent(id)}, {label:TABS[t] || t, go:''}], 'this mandate');
  $('mname').textContent = ''; $('mgoal').textContent = ''; $('mneeds').innerHTML = '';
  Promise.all([get('/api/overview'), get('/api/connections')]).then(([o, c]) => {
    const m = (o.mandates || {})[id];
    if (m && RESULT_MODE[id] === undefined) { RESULT_MODE[id] = resultMatter(m, 0); tabLabels(); }
    $('mname').textContent = m ? m.name : 'No such mandate';
    current.mandateName = m ? m.name : id;
    mandateCrumbs();
    if (m && Object.keys(o.spaces || {}).length > 1) $('mname').insertAdjacentHTML('beforeend', ` <span class="arealabel" title="Who may see it">${esc(areaName(m.space || 'default'))}</span>`);
    if (m && m.paused) $('mname').insertAdjacentHTML('beforeend', ' <span class="k" style="font:500 13px var(--sans);border:1px solid var(--line-2);padding:3px 8px;vertical-align:middle;color:var(--warn)">Paused</span>');
    $('mgoal').textContent = m ? m.goal : '';
    // The overview says it under "What matters now"; the other tabs keep the banner.
    if (m && current.tab !== 'overview' && m.needs.includes('mail') && !c.connections.some(x => x.kind === 'mail' && x.on)) {
      $('mneeds').innerHTML = `<div class="problem"><b>This matter works from incoming mail.</b> Add a mail connection so it can see new mail. <button class="small" data-go="/settings/connections/new/mail">Add a mail connection</button></div>`;
      hint('Before it can start: add a mail connection.');
    } else hint(m ? 'This is ' + m.name + '.' : '');
  }).catch(() => {});
  tab(t);
}
document.querySelector('.tabs').addEventListener('click', e => { const b = e.target.closest('[data-tab]'); if (b) go('/mandates/' + encodeURIComponent(current.mandate) + '/' + b.dataset.tab); });
$('subnav').addEventListener('click', e => { const b = e.target.closest('[data-tab]'); if (b) go('/mandates/' + encodeURIComponent(current.mandate) + '/' + b.dataset.tab); });
async function tab(t) {
  // Another tab: the dock closes (unless you are writing); a refresh of the same tab leaves it.
  // Talk has its own field on the page (founder, 2027-01-02: the panel beside it is not needed there).
  if (tab.last !== t || current.view !== tab.view) { if (t === 'conversations') { if (!$('dock').hidden) closeDock(); } else dockFor(false); }
  tab.view = current.view;
  tab.last = t;
  current.tab = t;
  const mc = $('crumbs').querySelectorAll('a');
  if (current.view === 'mandate' && mc.length >= 2) mandateCrumbs();
  const grp = groupOfTab(t);
  document.querySelectorAll('.tabs [data-tab]').forEach(b => b.setAttribute('aria-selected', groupOfTab(b.dataset.tab) === grp));
  tabLabels();
  // A result matter: its latest and earlier reports are the page; the log and the rest are under
  // "How it works".
  const views = RESULT_MODE[current.mandate] && ['overview', 'record'].includes(grp) ? [t] : (TAB_GROUPS.find(([g]) => g === grp) || [grp, [grp]])[1];
  $('subnav').innerHTML = views.length > 1 ? views.map(v => `<button class="small ${v === t ? '' : 'quiet'}" data-tab="${v}">${esc(TABS[v])}</button>`).join('') : '';
  const body = $('tabbody');
  const turn = tab.turn = (tab.turn || 0) + 1;
  const slow = setTimeout(() => { if (tab.turn === turn) body.innerHTML = '<p class="k">loading…</p>'; }, 250);
  try {
    if (t === 'documents') {
      const docs = await get('/api/mandates/' + encodeURIComponent(current.mandate) + '/documents');
      const unread = docs.filter(d => !d.read).length;
      const doubtful = docs.filter(d => d.read && d.read.doubts.length).length;
      body.innerHTML = `<p class="k">${docs.length} document(s), newest first.${unread ? ` ${unread} not read yet: the model reads them one by one.` : ''}${doubtful ? ` <span class="you">${doubtful} with doubts: please check.</span>` : ''} Values come from the document's text and are checked against it.</p>` +
        (docs.length ? `<table><thead><tr><th>Arrived</th><th>What</th><th>From</th><th>Found out</th><th>Document</th></tr></thead><tbody>${docs.map(docRow).join('')}</tbody></table>` : '');
      if (unread) later(() => tab('documents'), 5000);
    } else if (t === 'runs') {
      await runsTab(body);
    } else if (t === 'record') {
      await recordTab(body);
    } else if (t === 'knowledge') {
      const facts = await get('/api/mandates/' + encodeURIComponent(current.mandate) + '/knowledge');
      const id = current.mandate;
      body.innerHTML = `<p class="lead" style="margin-top:18px">What this mandate knows because you said so. Zetlyn uses it in every answer. Save something from a conversation with “Save as knowledge”.</p>` +
        (facts.length ? `<table><thead><tr><th>Saved</th><th>Knowledge</th><th></th></tr></thead><tbody>${facts.map(f => `<tr><td>${esc(day(f.at))}</td><td>${esc(f.text)}</td><td class="k">${String(f.conversation).startsWith('result:') ? `<a href="/mandates/${esc(id)}/results" data-go="/mandates/${esc(id)}/results">source: a result you kept</a>` : `<a href="/mandates/${esc(id)}/conversations/${esc(f.conversation)}" data-go="/mandates/${esc(id)}/conversations/${esc(f.conversation)}">source</a>`} · <a href="#" data-forget="${esc(f.id)}">forget</a></td></tr>`).join('')}</tbody></table>` : '<p>Nothing saved yet.</p>');
    } else if (t === 'overview') {
      await overviewTab(body);
    } else if (t === 'conversations') {
      await conversationsTab(body);
    } else if (t === 'results') {
      await resultsTab(body);
    } else if (t === 'flow') {
      await flowTab(body);
    } else if (t === 'description') {
      await descriptionTab(body);
      // The plan card lives here, in the engine room (the warm look, 2027-01-02).
      const plan = await get('/api/mandates/' + encodeURIComponent(current.mandate) + '/plan').catch(() => null);
      if (plan && plan.processes.length && tab.turn === turn) body.insertAdjacentHTML('afterbegin', `<h2 style="margin:18px 0 8px">The plan</h2>${planCard(plan, {run: true, head: false})}<h2 style="margin:28px 0 0">In words</h2>`);
    } else if (t === 'settings') {
      const o = await get('/api/overview');
      const m = (o.mandates || {})[current.mandate];
      if (!m) { body.innerHTML = '<p>This mandate no longer exists.</p>'; return; }
      body.innerHTML = `<div class="box"><h2 style="margin-top:0">About this mandate</h2>
          <p><label class="k" for="sn">Name</label><input class="field" id="sn" value="${esc(m.name)}"></p>
          <p><label class="k" for="sg">Goal: what done or well kept looks like</label><textarea id="sg">${esc(m.goal)}</textarea></p>
          <p><label class="k" for="sarea">Area of life</label><select id="sarea">${Object.entries(AREAS).map(([aid, a]) => `<option value="${esc(aid)}" ${aid === m.space ? 'selected' : ''}>${esc(a.name)}</option>`).join('')}</select> <span class="k" id="samsg"></span></p>
          <p><label class="k" for="sk">Kind</label><select id="sk"><option value="ongoing" ${m.kind === 'ongoing' ? 'selected' : ''}>Keeps running</option><option value="one-off" ${m.kind === 'one-off' ? 'selected' : ''}>Once, until done</option></select></p>
          <p class="acts"><button class="small" id="ssave">Save</button><span class="k" id="smsg"></span></p></div>
        <div class="box" id="slevels"><h2 style="margin-top:0">How much it does on its own</h2><p class="k">Loading…</p></div>
        <div class="box" id="soutcomes"><h2 style="margin-top:0">What came of it</h2><p class="k">Loading…</p></div>
        <div class="box"><h2 style="margin-top:0">Runs</h2>
          <p class="k">Finished runs leave the Runs list after a while, so it stays short. Results, documents and anything still running or waiting for you are never touched, and the signed log keeps every run.</p>
          <p><label class="k" for="skeep">Delete finished runs after</label><select id="skeep" style="width:auto">${[[7, '7 days'], [30, '30 days'], [90, '90 days'], [0, 'never']].map(([d, l]) => `<option value="${d}" ${m.keep_runs_days === d ? 'selected' : ''}>${l}</option>`).join('')}</select> <span class="k" id="skmsg"></span></p></div>
        <div class="box"><h2 style="margin-top:0">Reuse it</h2>
          <p class="k">Save it as a ready start: only how it works (its steps, goal and limits), never what it read or found, your folders or your connections. Use it again under Mandates, or give it to someone as a file.</p>
          <p class="acts"><button class="small quiet" id="sstart" ${m.flow ? '' : 'disabled title="It has no flow yet"'}>Save as a ready start</button><span class="k" id="ssmsg"></span></p></div>
        <div class="box"><h2 style="margin-top:0">${m.paused ? 'Paused' : 'Active'}</h2>
          <p class="k">${m.paused ? 'This mandate takes nothing new: no new mail, no scheduled runs. Nothing is lost; resume it any time.' : 'Pausing stops it from taking anything new (no new mail, no scheduled runs). What is running finishes; nothing is lost.'}</p>
          <p><button class="small ${m.paused ? '' : 'quiet'}" id="spause">${m.paused ? 'Resume' : 'Pause this mandate'}</button></p></div>
        <div class="box" style="border-color:var(--bad)"><h2 style="margin-top:0">Delete</h2>
          <p class="k">Deleting removes the mandate from Zetlyn. Mails that wait for your answer end as not needed, and its documents' files and texts are deleted (unless another mandate keeps the same file). The signed log keeps its history: what happened stays on record, like in an accounting book.</p>
          <p><label class="k" for="sdel">Type <b>${esc(m.name)}</b> to delete it</label><input class="field" id="sdel" autocomplete="off" style="max-width:360px"></p>
          <p class="acts"><button class="small danger" id="sdelete" disabled>Delete this mandate</button><span class="err" id="sdmsg"></span></p></div>`;
      levelsBox($('slevels'), current.mandate);
      outcomesBox($('soutcomes'), current.mandate);
      $('ssave').onclick = async () => {
        try { await post('/api/mandates/' + encodeURIComponent(current.mandate) + '/change', {name: $('sn').value, goal: $('sg').value, kind: $('sk').value}); $('smsg').textContent = 'Saved.'; $('mname').textContent = $('sn').value; $('mgoal').textContent = $('sg').value; }
        catch (e) { $('smsg').textContent = e.message; }
      };
      $('sarea').onchange = async () => {
        try { await post('/api/mandates/' + encodeURIComponent(current.mandate) + '/area', {area: $('sarea').value}); $('samsg').textContent = 'Moved to ' + areaName($('sarea').value) + '.'; }
        catch (e) { $('samsg').textContent = e.message; }
      };
      $('skeep').onchange = async () => {
        try { await post('/api/mandates/' + encodeURIComponent(current.mandate) + '/keep-runs', {days: +$('skeep').value}); $('skmsg').textContent = 'Saved.'; }
        catch (e) { $('skmsg').textContent = e.message; }
      };
      $('sstart').onclick = async () => {
        try { const r = await post('/api/mandates/' + encodeURIComponent(current.mandate) + '/save-start'); $('ssmsg').innerHTML = `Saved as “${esc(r.start.name)}”. <a href="/api/starts/${encodeURIComponent(r.start.id)}/file" download>Save as file</a> · <a href="/mandates" data-go="/mandates">See your ready starts</a>`; }
        catch (e) { $('ssmsg').textContent = e.message; }
      };
      $('spause').onclick = async () => {
        try { await post('/api/mandates/' + encodeURIComponent(current.mandate) + '/pause', {paused: !m.paused}); say(m.paused ? 'Resumed: it takes new work again.' : 'Paused: it takes nothing new.'); openMandate(current.mandate, 'settings'); }
        catch (e) { alert(e.message); }
      };
      const same = v => v.trim().toLowerCase() === m.name.trim().toLowerCase();
      $('sdel').oninput = () => { $('sdelete').disabled = !same($('sdel').value); };
      $('sdelete').onclick = async () => {
        try { const r = await post('/api/mandates/' + encodeURIComponent(current.mandate) + '/delete', {confirm: $('sdel').value}); say(`Deleted "${m.name}"` + (r.files_deleted ? `, with ${r.files_deleted} file(s).` : '.')); go('/mandates'); }
        catch (e) { $('sdmsg').textContent = e.message; }
      };
    } else {
      const items = await get('/api/mandates/' + encodeURIComponent(current.mandate) + '/items?status=waiting');
      {
        body.innerHTML = `<p class="k">What Zetlyn asks you about here. Nothing goes on until you answer; for mail, "always" and "never" decide it for that sender from now on.</p>` +
          (items.length ? table(items, m => `<div class="acts">
            <button class="small" data-d="${esc(m.id)}" data-take="1">Take</button>
            ${m.data.sender ? `<button class="small quiet" data-d="${esc(m.id)}" data-take="1" data-always="1">Always from this sender</button>` : ''}
            <button class="small quiet" data-d="${esc(m.id)}" data-take="0">Not needed</button>
            ${m.data.sender ? `<button class="small quiet" data-d="${esc(m.id)}" data-take="0" data-always="1">Never from this sender</button>` : ''}</div><div class="err" id="e-${esc(m.id)}"></div>`) : '<p>Nothing waits for you.</p>');
      }
    }
  } catch (e) { body.innerHTML = '<p class="err">Could not load: ' + esc(e.message) + '</p>'; }
  finally { clearTimeout(slow); }
}
const KINDS = {invoice:'Invoice', reminder:'Reminder', receipt:'Receipt (paid)', 'credit-note':'Credit note', other:'Other', document:'Document', 'no-text':'No text (scan)', failed:'Could not read'};
function money(cents, cur) {
  try { return new Intl.NumberFormat(undefined, {style:'currency', currency: cur || 'EUR'}).format(cents / 100); }
  catch { return (cents / 100).toFixed(2) + ' ' + (cur || ''); }
}
function fieldValue(k, v) {
  if (v === true) return 'yes';
  if (v === false) return 'no';
  if (typeof v === 'string' && /^\d{4}-\d{2}-\d{2}$/.test(v)) return new Date(v + 'T12:00').toLocaleDateString(undefined, {year:'numeric', month:'short', day:'numeric'});
  if (typeof v === 'string' && /^[A-Z]{2}\d{2}[A-Z0-9]{10,30}$/.test(v)) return v.slice(0, 4) + ' … ' + v.slice(-4);
  return String(v);
}
/// What came of a mandate's actions (MILESTONE M2 2.2): whether what it did worked out.
async function outcomesBox(box, mid) {
  let all;
  try { all = await get('/api/outcomes?' + new URLSearchParams({mandate: mid})); } catch (e) { box.innerHTML = '<h2 style="margin-top:0">What came of it</h2><p class="err">' + esc(e.message) + '</p>'; return; }
  const o = all[mid]; if (!o) { box.hidden = true; return; }
  const n = (v, one, many) => `${v} ${v === 1 ? one : many}`;
  const lines = [];
  const d = o.decide; if (d.accepted + d.declined + d.alone) lines.push(['Decisions', [d.accepted && `${d.accepted} taken as suggested`, d.declined && `${d.declined} not needed`, d.alone && `${d.alone} taken on its own`].filter(Boolean).join(' · ')]);
  const w = o.world; if (w.kept + w.waiting + w.not_wanted) lines.push(['Your world', [w.kept && n(w.kept, 'thing kept', 'things kept'), w.waiting && `${w.waiting} waiting for your OK`, w.not_wanted && `${w.not_wanted} not wanted`].filter(Boolean).join(' · ')]);
  const r = o.drafts; if (r.made) lines.push(['Drafts', [n(r.made, 'draft', 'drafts'), r.copied && `${r.copied} copied`, r.into_gmail && `${r.into_gmail} into Gmail`, r.sent_as_drafted && `${r.sent_as_drafted} sent as drafted`, r.edited && `${r.edited} edited before sending`, r.rewritten && `${r.rewritten} rewritten`].filter(Boolean).join(' · ')]);
  const m = o.matters; if (m.open + m.closed_by_mail + m.closed_by_you + m.given_up) lines.push(['Open matters', [m.open && `${m.open} open`, m.closed_by_mail && `${m.closed_by_mail} closed by a mail`, m.closed_by_you && `${m.closed_by_you} closed by you`, m.given_up && `${m.given_up} given up`, m.days_to_close != null && `${m.days_to_close.toFixed(1)} days to close on average`, m.follow_ups && n(m.follow_ups, 'follow-up', 'follow-ups')].filter(Boolean).join(' · ')]);
  if (o.saved) lines.push(['Saved', money(Math.round(o.saved * 100))]);
  box.innerHTML = `<h2 style="margin-top:0">What came of it</h2><p class="k" style="max-width:760px">Whether what it did worked out: from its steps, Your world, your sent mail (only how close your reply was to the draft is kept) and what you confirmed. It is what trust per kind of action will be built on.</p>
    ${lines.length ? `<table><tbody>${lines.map(([k, v]) => `<tr><td><b>${esc(k)}</b></td><td>${esc(v)}</td></tr>`).join('')}</tbody></table>` : '<p class="k">Nothing came of it yet: it has not done anything that could work out or not.</p>'}`;
}
/// How much a mandate does on its own, per kind of action (MILESTONE M2 2.1): a level each; sending,
/// paying, signing and deleting never past "After your OK".
async function levelsBox(box, mid) {
  let r;
  try { r = await get('/api/mandates/' + encodeURIComponent(mid) + '/levels'); } catch (e) { box.innerHTML = '<h2 style="margin-top:0">How much it does on its own</h2><p class="err">' + esc(e.message) + '</p>'; return; }
  const trustOf = t => t ? `<div class="k" title="Since its flow or the model last changed">Trust ${Math.round(t.share * 100)}% · ${t.good} of ${t.of} ${esc(t.what)}</div>` : '';
  const row = l => `<tr><td><b>${esc(l.label)}</b><div class="k">${esc(l.means)}</div>${trustOf(l.trust)}</td><td>${l.min === l.max
      ? `<span class="k">${esc(r.names[l.level])}${l.kind === 'keep' ? ' · stays on your computer' : ' · always'}</span>`
      : `<select data-level="${esc(l.kind)}" style="width:auto">${l.levels.map(x => `<option value="${x.level}" ${x.level === l.level ? 'selected' : ''}>${esc(x.label)}</option>`).join('')}</select>${l.yours ? '' : ' <span class="k">as before</span>'}`}</td></tr>`;
  box.innerHTML = `<h2 style="margin-top:0">How much it does on its own</h2>
    <p class="k" style="max-width:760px">Per kind of action: Watch only · Suggest · Prepare · After your OK · On its own (you are told) · Only exceptions (told only when something is unusual). Sending needs your OK every time; paying, signing and deleting are never done alone.</p>
    ${r.levels.length ? `<table><tbody>${r.levels.map(row).join('')}</tbody></table>` : '<p class="k">This mandate has no steps yet.</p>'}<p class="k" id="lvmsg"></p>`;
  box.querySelectorAll('[data-level]').forEach(sel => sel.onchange = async () => {
    try { await post('/api/mandates/' + encodeURIComponent(mid) + '/levels', {kind: sel.dataset.level, level: +sel.value}); say('Saved: ' + sel.options[sel.selectedIndex].text + '.'); levelsBox(box, mid); }
    catch (e) { $('lvmsg').textContent = e.message; $('lvmsg').className = 'err'; }
  });
}
document.addEventListener('click', async e => {
  const y = e.target.closest('[data-raise]'), l = e.target.closest('[data-raiselater]');
  if (!y && !l) return;
  try {
    if (y) { await post('/api/mandates/' + encodeURIComponent(y.dataset.raise) + '/levels', {kind: y.dataset.rkind, level: +y.dataset.rlevel}); say('Done: it does this on its own now and tells you each time. Lower it again on its Settings.'); }
    if (l) { await post('/api/mandates/' + encodeURIComponent(l.dataset.raiselater) + '/raise/later', {kind: l.dataset.rkind}); say('Not now: it asks again in a month at the earliest.'); }
  } catch (err) { say(err.message); return; }
  route();
});
/// One button per value two sources give, each opening where it comes from too (MILESTONE M1 1.2).
function pickButtons(key, field, options) {
  return (options || []).map(o => { const go = '/source?' + new URLSearchParams({archive: o.source.key, mark: o.source.passage || ''});
    return `<span class="pickopt"><button class="small" data-arpick="${esc(key)}" data-arfield="${esc(field)}" data-arvalue="${esc(JSON.stringify(o.value))}" title="From “${esc(o.source.title)}”${o.source.passage ? ': ' + esc(o.source.passage) : ''}">${esc(o.label)}</button><a class="k" href="${esc(go)}" data-go="${esc(go)}" style="margin:0 10px 0 4px">source</a></span>`; }).join('');
}
document.addEventListener('click', async e => {
  const b = e.target.closest('[data-arpick]'); if (!b) return;
  b.disabled = true;
  try { const r = await post('/api/archive/pick', {key: b.dataset.arpick, field: b.dataset.arfield, value: JSON.parse(b.dataset.arvalue)}); say(`Kept: ${r.picked.label}. Zetlyn uses it from now on.`); }
  catch (err) { say(err.message); b.disabled = false; return; }
  route();
});
/// How sure a value is, by the checks (MILESTONE M1 1.2): checked, or unsure with why.
function sureMark(src) {
  if (!src || !src.sure) return '';
  if (src.sure === 'you') return `<span class="sure ok" title="Corrected by you">yours</span>`;
  return src.sure === 'checked'
    ? `<span class="sure ok" title="${esc(src.passage ? 'Found as written: “' + src.passage + '”' : 'Checked')}">checked</span>`
    : `<span class="sure un" title="${esc(src.why || 'Not found as written')}">unsure</span>`;
}
/// A value's passage, with the link that opens the whole text with it marked.
function srcLine(src, go) {
  if (!src) return '';
  return `<div class="srcline">${src.passage ? `<q>${esc(src.passage)}</q> ` : ''}${src.sure === 'unsure' && src.why ? `<span class="you">${esc(src.why)}</span> ` : ''}${go ? `<a href="${esc(go)}" data-go="${esc(go)}">Open</a>` : ''}</div>`;
}
/// The whole text of a mail or document, the passage marked (MILESTONE M1 1.2).
async function sourcePage(q) {
  show('calm');
  crumbs([{label: 'Today', go: '/'}, {label: 'Where it comes from', go: ''}], null);
  const box = $('calmbody');
  box.innerHTML = '<p class="k">Loading…</p>';
  let t;
  try { t = q.get('doc') ? await get('/api/documents/' + encodeURIComponent(q.get('doc')) + '/text') : await get('/api/archive/text?' + new URLSearchParams({key: q.get('archive') || ''})); }
  catch (e) { box.innerHTML = '<p class="err">' + esc(e.message) + '</p>'; return; }
  const field = q.get('field');
  const src = field && t.sources ? t.sources[field] : null;
  const passage = (q.get('mark') || (src && src.passage) || '').replace(/^… |\s…$/g, '').trim();
  let html = esc(t.text || '');
  let marked = false;
  if (passage) {
    const words = passage.split(/\s+/).map(w => esc(w).replace(/[.*+?^${}()|[\]\\]/g, '\\$&'));
    const re = new RegExp(words.join('\\s+'));
    html = html.replace(re, m => { marked = true; return `<mark id="srcmark">${m}</mark>`; });
  }
  box.innerHTML = `<p class="overline">Where it comes from</p><h1 style="margin:4px 0 6px">${esc(t.title || '')}</h1>
    <p class="k" style="margin-top:0">${[t.from, t.at ? new Date(t.at * 1000).toLocaleDateString(undefined, {day: 'numeric', month: 'short', year: 'numeric'}) : '', t.kind === 'document' ? 'document' : 'mail'].filter(Boolean).map(esc).join(' · ')}</p>
    ${src ? `<p>${esc(field.replace(/_/g, ' '))}${t.fields && t.fields[field] != null ? ': <b>' + esc(fieldValue(field, t.fields[field])) + '</b>' : ''}${sureMark(src)}${src.why ? ` <span class="k">${esc(src.why)}</span>` : ''}</p>
      ${q.get('doc') ? `<form class="acts" id="srcfix" style="margin:0 0 14px"><label class="k" for="srcval">Wrong? Your value:</label><input class="field" id="srcval" style="max-width:260px" value="${esc(t.fields && t.fields[field] != null ? String(t.fields[field]) : '')}"><button class="small">Correct it</button><span class="k" id="srcmsg">Kept for this sender: a later reading that differs is marked unsure.</span></form>` : ''}` : ''}
    ${passage && !marked ? '<p class="you">The passage is not in this text word for word.</p>' : ''}
    <div class="srctext">${html}</div>${q.get('doc') ? `<p class="k"><a href="/api/documents/${esc(q.get('doc'))}" target="_blank" rel="noopener">Open the file itself</a></p>` : ''}`;
  const m = $('srcmark'); if (m) m.scrollIntoView({block: 'center'});
  const fix = $('srcfix');
  if (fix) fix.onsubmit = async e => {
    e.preventDefault();
    try { await post('/api/documents/' + encodeURIComponent(q.get('doc')) + '/correct', {field, value: $('srcval').value}); say('Corrected: kept as yours.'); sourcePage(q); }
    catch (err) { $('srcmsg').textContent = err.message; $('srcmsg').className = 'err'; }
  };
}
function docRow(d) {
  const r = d.read, f = (r && r.fields) || {};
  const what = !r ? '<span class="k">reading…</span>' : `${esc(KINDS[r.kind] || r.kind)}${f.what ? `<div class="k">${esc(f.what)}</div>` : ''}`;
  const from = f.sender ? `${esc(f.sender)}<div class="k">${esc(d.source.sender)}</div>` : `${esc(d.source.sender_name || d.source.sender)}<div class="k">${esc(d.source.subject)}</div>`;
  // An amount with its currency first, then every other field the flow found out.
  const srcs = (r && r.sources) || {};
  const at = k => srcs[k] ? `<a href="/source?doc=${esc(d.sha256)}&field=${esc(k)}" data-go="/source?doc=${esc(d.sha256)}&field=${esc(k)}" style="text-decoration:none">${sureMark(srcs[k])}</a>` : '';
  const amount = typeof f.amount === 'number' ? `<b>${esc(money(Math.round(f.amount * 100), f.currency))}</b>${at('amount')}` : '';
  const rest = Object.entries(f).filter(([k]) => !['amount', 'currency', 'sender', 'what'].includes(k)).map(([k, v]) => `<div class="k">${esc(k.replace(/_/g, ' '))}: ${esc(fieldValue(k, v))}${at(k)}</div>`).join('');
  const doubts = r && (r.doubts.length || r.error) ? `<div class="you" style="font-size:12.5px;margin-top:4px">${[...r.doubts, ...(r.error ? [r.error] : [])].map(esc).join('<br>')}</div>` : '';
  return `<tr><td>${esc(day(d.source.received))}</td><td>${what}${doubts}</td><td>${from}</td><td>${amount}${rest}</td><td><a href="/api/documents/${esc(d.sha256)}" target="_blank" rel="noopener">${esc(d.name)}</a><div class="k">${esc(size(d.size))}</div></td></tr>`;
}
/* ---------- conversations with the mandate, and its knowledge ---------- */
/// Talk's own field, at the foot of the conversation.
const TALKBAR = `<form class="talkbar" id="talkf"><label for="talkin" class="sr">Your message</label><textarea id="talkin" rows="2" placeholder="Ask about this matter, or tell me what should change"></textarea><button>Send</button></form>`;
/// A message from Talk's own field: into this conversation (a new one if none is open), answered
/// here on the page.
async function talkSend(text) {
  const id = current.mandate, box = $('pending');
  if (box) box.innerHTML = `<div class="msg mine"><div class="who">You</div><div class="body">${esc(text)}</div></div><div class="msg"><div class="who">Zetlyn</div><div class="body k">thinking…</div></div>`;
  if ($('talkin')) { $('talkin').value = ''; $('talkin').disabled = true; }
  const page = null;
  try {
    const r = await post('/api/mandates/' + encodeURIComponent(id) + '/ask', {conversation: current.conversation || null, text, page});
    current.session = r.conversation; current.sessionMandate = id; current.conversation = r.conversation;
    if (current.view === 'mandate' && current.mandate === id) await go('/mandates/' + encodeURIComponent(id) + '/conversations/' + encodeURIComponent(r.conversation));
    $('talkin')?.focus();
  } catch (e) { if (box) box.innerHTML = `<p class="err">${esc(e.message)}</p>`; if ($('talkin')) { $('talkin').disabled = false; $('talkin').value = text; } }
}
async function conversationsTab(body) {
  const id = current.mandate;
  if (!Object.keys(CATALOGUE).length) { try { CATALOGUE = Object.fromEntries((await get('/api/blocks')).catalogue.map(b => [b.kind, b])); } catch {} }
  const list = await get('/api/mandates/' + encodeURIComponent(id) + '/conversations');
  let conv = null;
  if (current.conversation) { try { conv = await get('/api/conversations/' + encodeURIComponent(current.conversation)); } catch { current.conversation = null; } }
  current.conversationTitle = conv ? conv.title : null;
  mandateCrumbs();
  const side = `<div><button class="small ${current.conversation ? 'quiet' : ''}" id="newconv">+ New conversation</button>
      <div class="clist" style="margin-top:8px">${list.map(c => `<a href="/mandates/${esc(id)}/conversations/${esc(c.id)}" data-go="/mandates/${esc(id)}/conversations/${esc(c.id)}" class="${c.id === current.conversation ? 'on' : ''}">${esc(c.title)}<div class="k">${esc(day(c.at))} · ${c.messages} message(s)</div></a>`).join('') || '<p class="k">No conversations yet.</p>'}</div>
</div>`;
  const thread = conv
    ? `<div><div class="acts" style="margin:0;justify-content:space-between;align-items:flex-start"><h2 style="margin-top:0;font-size:18px">${esc(conv.title)}</h2><button class="small quiet" data-convdel="${esc(conv.id)}" title="Erases what was written in it for good">Delete conversation</button></div>${conv.messages.map((m, i) => msgHtml(m, i, 'page')).join('')}<div id="pending"></div>${TALKBAR}</div>`
    : `<div><p class="lead">Ask about this matter, or tell me what should change. I answer from what I know and propose changes you apply with one click.</p>
        <div class="overline" style="color:var(--muted);margin-top:18px">Try</div>
        <div class="acts">${[['Propose how to do it', 'Set up the flow for this mandate.'], ['Do it now', 'Start a run now.'], ['Check every hour', 'Check every hour, please.'], ['What did you find?', 'What did you find so far?']].map(([l, x]) => `<button class="small quiet" data-suggest="${esc(x)}">${esc(l)}</button>`).join('')}</div><div id="pending"></div>${TALKBAR}</div>`;
  body.innerHTML = `<div class="conv">${side}${thread}</div>`;
  const del = body.querySelector('[data-convdel]');
  if (del) del.onclick = async () => {
    if (!confirm('Delete this conversation for good? What you and Zetlyn wrote in it is erased from the vault; what Zetlyn learned about you from it stays on the page "You" until you forget it there.')) return;
    try { await post('/api/conversations/' + encodeURIComponent(del.dataset.convdel) + '/delete'); say('Deleted for good.'); current.conversation = null; go('/mandates/' + encodeURIComponent(id) + '/conversations'); }
    catch (e) { say(e.message); }
  };
  $('newconv').onclick = async () => { current.conversation = null; current.session = null; await go('/mandates/' + encodeURIComponent(id) + '/conversations'); $('talkin')?.focus(); };
  const f = $('talkf'), inp = $('talkin');
  f.onsubmit = e => { e.preventDefault(); const t = inp.value.trim(); if (t) talkSend(t); };
  inp.onkeydown = e => { if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) { e.preventDefault(); f.requestSubmit(); } };
  if (conv) { const last = body.querySelector('.msg:last-of-type'); if (last) last.scrollIntoView({block:'nearest'}); }
}
$('tabbody').addEventListener('click', async e => {
  const r = e.target.closest('[data-remember]'), f = e.target.closest('[data-forget]');
  if (r) {
    const i = +r.dataset.remember, slot = $('rem-' + i);
    const text = r.closest('.msg').querySelector('.body').textContent;
    slot.innerHTML = `<div class="box" style="margin-top:6px;padding:12px"><div class="k">Save as knowledge of this mandate. Shorten it to what should be kept:</div><textarea id="remtext-${i}">${esc(text)}</textarea><p class="acts"><button class="small" id="remsave-${i}">Save</button><button class="small quiet" id="remcancel-${i}">Cancel</button><span class="err" id="remerr-${i}"></span></p></div>`;
    $('remcancel-' + i).onclick = () => { slot.innerHTML = ''; };
    $('remsave-' + i).onclick = async () => {
      try { await post('/api/mandates/' + encodeURIComponent(current.mandate) + '/knowledge', {text: $('remtext-' + i).value, conversation: current.conversation, message: i}); say('Saved as knowledge of this mandate.'); tab('conversations'); }
      catch (err) { $('remerr-' + i).textContent = err.message; }
    };
  }
  if (f) {
    e.preventDefault();
    if (confirm('Forget this? It is no longer used in answers; the log keeps that it was known.')) { try { await post('/api/knowledge/' + encodeURIComponent(f.dataset.forget) + '/forget'); tab(current.tab); } catch (err) { alert(err.message); } }
  }
});
/// The session in the drawer (decided 2026-12-16): your first message from any page of a mandate starts
/// it, with that page as context; follow-ups continue it across tabs; "New" or another mandate ends it.
function sessionOf() { return current.view === 'mandate' && current.session && current.sessionMandate === current.mandate ? current.session : null; }
function msgHtml(m, i, where) {
  return `<div class="msg ${m.from === 'you' ? 'mine' : ''}"><div class="who">${m.from === 'you' ? 'You' : 'Zetlyn' + (m.model ? ' · ' + esc(m.model) : '')} · ${esc(new Date(m.at * 1000).toLocaleString(undefined, {dateStyle:'medium', timeStyle:'short'}))}${m.page ? ' · asked on: ' + esc(m.page) : ''}</div><div class="body">${esc(m.text)}</div>${m.proposal ? proposalCard(m, i) : ''}${renderSources(m.sources)}${m.calls && m.calls.length ? `<details class="dbg"><summary>Details: how it searched and what the model got and gave (${m.calls.length} call${m.calls.length > 1 ? 's' : ''})</summary>${renderSearch(m.search)}${m.calls.map((c, n) => renderCall(c, n)).join('')}</details>` : ''}${m.from === 'zetlyn' && where === 'page' ? `<div class="acts" style="margin-top:6px"><button class="small quiet" data-remember="${i}">Save as knowledge</button></div><div id="rem-${i}"></div>` : ''}</div>`;
}
/// What the drawer shows: the session's conversation, or what you can do here.
async function renderDrawer() {
  if ($('dock').hidden) return;
  const box = $('dmsgs');
  $('dnew').hidden = !sessionOf();
  if (current.view === 'mandate') mandateCrumbs();
  const sid = sessionOf();
  if (!sid) {
    box.innerHTML = current.view === 'mandate'
      ? `<p class="dintro">Ask about this mandate, or say what to change. Your first message starts a session; it knows you are on <b>${esc(TABS[current.tab] || current.tab)}</b>. You stay on this page: answers and proposals come here, and what you apply shows on the page.</p>`
      : ['home', 'mandates'].includes(current.view) ? '<p class="dintro">Say what you want taken care of, or what to set up (an area, a mailbox), in your own words. Zetlyn first shows what it understood and what you have; a mandate starts only when you hand it over.</p>' : '';
    return;
  }
  let conv;
  try { conv = await get('/api/conversations/' + encodeURIComponent(sid)); } catch { current.session = null; return renderDrawer(); }
  current.sessionTitle = conv.title;
  current.sessionCount = conv.messages.length;
  if (current.view === 'mandate') mandateCrumbs();
  box.innerHTML = conv.messages.map((m, i) => msgHtml(m, i, 'drawer')).join('') + '<div id="dpending"></div>';
  box.scrollTop = box.scrollHeight;
}
$('dnew').addEventListener('click', () => { current.session = null; current.sessionTitle = null; current.sessionCount = 0; renderDrawer(); $('tell').focus(); });
// Apply or discard a proposal in the drawer: the page you are on updates in place.
$('dmsgs').addEventListener('click', async e => {
  const a = e.target.closest('[data-apply]'), d = e.target.closest('[data-discard]');
  if (!(a || d) || !sessionOf()) return;
  const n = (a || d).dataset.apply ?? (a || d).dataset.discard;
  (a || d).disabled = true;
  try {
    const r = await post(`/api/conversations/${encodeURIComponent(sessionOf())}/proposals/${n}/${a ? 'apply' : 'discard'}`);
    say(a ? (r.note || 'Applied.') : 'Not applied.');
    if (d) askWhy(r.attention);
    await renderDrawer();
    if (current.view === 'mandate') tab(current.tab);
  } catch (err) { (a || d).disabled = false; const s = (a || d).closest('.msg').querySelector('.err'); if (s) s.textContent = err.message; }
});
async function askMandate(text) {
  // The page you are on goes with every message: "this" means it.
  const page = current.view === 'mandate' && current.tab && current.tab !== 'conversations' ? {view: current.tab, label: TABS[current.tab] || current.tab} : null;
  const sid = sessionOf();
  openDock(false);
  const pend = $('dpending') || $('dmsgs');
  if (!sid) $('dmsgs').innerHTML = '<div id="dpending"></div>';
  ($('dpending') || pend).innerHTML = `<div class="msg mine"><div class="who">You</div><div class="body">${esc(text)}</div></div><div class="msg"><div class="who">Zetlyn</div><div class="body k">thinking…</div></div>`;
  $('dmsgs').scrollTop = $('dmsgs').scrollHeight;
  say('Thinking about it…');
  const r = await post('/api/mandates/' + encodeURIComponent(current.mandate) + '/ask', {conversation: sid, text, page});
  if (r.conversation !== current.session) { current.sessionTitle = null; current.sessionCount = 0; }
  current.session = r.conversation; current.sessionMandate = current.mandate;
  current.sessionCount = (current.sessionCount || 0) + 2;
  say('Answered.');
  await renderDrawer();
  if (current.view === 'mandate' && current.tab === 'conversations') tab('conversations');
}

/* ---------- proposals: changes Zetlyn suggests, applied by you ---------- */
const KIND_LABEL = {flow:'New flow', settings:'Name and goal', pause:'Pause', resume:'Resume', run_now:'Run now', build_block:'Build a block with Claude Code', program:'Add a program'};
function flowChips(flow) {
  return flow.segments.map((seg, si) => {
    const start = seg.input === 'mail' ? 'Each new mail' : seg.input === 'folder' ? 'Each new file in ' + (seg.folder || 'a folder') : seg.input === 'tick' ? schedText(seg).replace(/^./, c => c.toUpperCase()) : (seg.input === 'file' ? '⇉ each PDF goes on' : seg.input === 'each' ? '⇉ for each value' : seg.input === 'all' ? '⇇ when all are done' : '⇉ each thing found goes on');
    return `<div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;margin:6px 0"><span class="overline" style="color:var(--muted);margin:0 6px 0 0">${esc(start)}</span>${seg.blocks.map(b => `<span style="border:1px solid var(--line-2);background:var(--paper);padding:3px 9px;font-size:13.5px">${esc(blockName(b.type))}${b.settings && b.settings.question ? ` <span class="k">“${esc(b.settings.question)}”</span>` : ''}${b.type === 'run_program' && b.settings ? ` <span class="k">${esc(b.settings.program || '')}</span>` : ''}${b.type === 'for_each' && b.settings ? ` <span class="k">${esc(b.settings.name || '')}: ${esc(b.settings.values || '')}</span>` : ''}${b.type === 'keep_files' && b.settings ? ` <span class="k">${esc(b.settings.files || '')}</span>` : ''}</span>`).join('<span aria-hidden="true" class="k">→</span>')}</div>`;
  }).join('');
}
let CATALOGUE = {};
function blockName(kind) { if (kind === 'skill') return 'Skill'; return (CATALOGUE[kind] && CATALOGUE[kind].name) || (Object.keys(CATALOGUE).length ? kind + ' (waits for approval)' : kind); }
function proposalCard(m, i) {
  const p = m.proposal;
  const body = p.kind === 'flow' && p.flow ? flowChips(p.flow)
    : p.kind === 'settings' ? `${p.name ? `<div>Name: <b>${esc(p.name)}</b></div>` : ''}${p.goal ? `<div>Goal: ${esc(p.goal)}</div>` : ''}`
    : p.kind === 'build_block' ? `<div class="k">What the block should do:</div><div style="font-size:14px">${esc(p.wish || '')}</div>`
    : p.kind === 'program' && p.program ? `<div>${esc(p.program.title)} <span class="k">${esc(p.program.name)}</span></div><div class="k">in <code>${esc(p.program.folder)}</code>: <code>${esc(p.program.command.join(' '))}</code></div><div class="k">Applying adds it; it runs only after you approve it in Settings → Building blocks & tools → Programs.</div>` : '';
  const state = m.resolved === 'applied' ? `<div class="good" style="margin-top:10px">Applied. ${esc(m.resolved_note || '')}</div>`
    : m.resolved === 'discarded' ? `<div class="k" style="margin-top:8px">Not applied.</div>`
    : `<div class="acts" style="margin-top:10px"><button class="small" data-apply="${i}">Apply</button><button class="small quiet" data-discard="${i}">Discard</button><span class="err" id="perr-${i}"></span></div>`;
  const tip = p.kind === 'flow' && !m.resolved ? firstTip('flow') : '';
  return `${tip}<div class="box" style="margin:8px 0 0;padding:14px 16px;border-color:var(--ink)"><div class="overline">Proposed · ${esc(KIND_LABEL[p.kind] || p.kind)}</div>${body}${state}</div>`;
}
$('tabbody').addEventListener('click', async e => {
  const a = e.target.closest('[data-apply]'), d = e.target.closest('[data-discard]'), sg = e.target.closest('[data-suggest]'), su = e.target.closest('[data-setup]');
  if (a || d) {
    const n = (a || d).dataset.apply ?? (a || d).dataset.discard;
    (a || d).disabled = true;
    try {
      const r = await post(`/api/conversations/${encodeURIComponent(current.conversation)}/proposals/${n}/${a ? 'apply' : 'discard'}`);
      say(a ? (r.note || 'Applied.') : 'Not applied.');
      if (d) askWhy(r.attention);
      tab('conversations');
    } catch (err) { (a || d).disabled = false; $('perr-' + n).textContent = err.message; }
  }
  if (sg) { if (current.tab === 'conversations') talkSend(sg.dataset.suggest); else { $('tell').value = sg.dataset.suggest; $('f').requestSubmit(); } }
  if (su) { current.conversation = null; current.session = null; $('tell').value = 'Set up the flow for this mandate.'; $('f').requestSubmit(); }
});

/* ---------- overview: what it does, what it needs from you, what came ---------- */
/// What a mandate is for: its form of support (the five jobs), its views, what in your world it serves.
function forBox(id) {
  const f = WORLD.frames[id] || {job: '', guess: '', views: []};
  const job = f.job || '';
  const serves = WORLD.things.filter(t => t.links.includes('mandate:' + id));
  const can = WORLD.things.filter(t => ['project', 'responsibility', 'commitment'].includes(t.kind) && !t.links.includes('mandate:' + id) && !FINISHED.includes(t.state));
  return `<div class="box" style="max-width:none"><div class="overline" style="color:var(--muted)">What it is for</div>
    <p class="acts" style="margin:6px 0"><select id="fjob" style="width:auto"><option value="" ${job ? '' : 'selected'}>${f.guess ? esc((WORLD.jobs.find(([k]) => k === f.guess) || ['', ''])[1]) + ' (Zetlyn’s guess)' : 'What kind of help?'}</option>${WORLD.jobs.map(([k, l]) => `<option value="${k}" ${k === job ? 'selected' : ''}>${esc(l)}</option>`).join('')}</select></p>
    <div class="acts viewchips" style="margin:6px 0">${WORLD.views.map(v => `<button class="vchip ${(f.views || []).includes(v) ? 'on' : ''}" data-fview="${esc(v)}">${esc(v)}</button>`).join('')}</div>
    <div class="k" style="margin-top:8px">${serves.length ? 'It serves: ' + serves.map(t => `<a href="/world/${esc(t.id)}" data-go="/world/${esc(t.id)}">${esc(t.name)}</a>`).join(', ') : 'Not linked to anything in your world yet.'}</div>
    ${can.length ? `<p class="acts" style="margin-top:6px"><select id="fserve" style="width:auto;max-width:260px"><option value="">It serves …</option>${can.map(t => `<option value="${esc(t.id)}">${esc(t.name)} (${esc(WKIND_ONE[t.kind])})</option>`).join('')}</select></p>` : ''}
    <p class="k" style="margin:6px 0 0">Ending this mandate never ends what it serves.</p></div>`;
}
$('tabbody').addEventListener('change', async e => {
  if (current.tab !== 'overview') return;
  const id = current.mandate, f = (WORLD.frames[id] || {});
  try {
    if (e.target.id === 'fjob') { await post('/api/mandates/' + encodeURIComponent(id) + '/frame', {job: e.target.value, views: f.views || []}); say('Saved.'); }
    if (e.target.id === 'fserve' && e.target.value) { await post('/api/world/' + encodeURIComponent(e.target.value) + '/link', {to: 'mandate:' + id}); say('Linked.'); }
  } catch (err) { say(err.message); }
  setTimeout(() => tab('overview'), 250);
});
$('tabbody').addEventListener('click', async e => {
  const v = e.target.closest('[data-fview]'); if (!v || current.tab !== 'overview') return;
  const id = current.mandate, f = (WORLD.frames[id] || {});
  const views = (f.views || []).includes(v.dataset.fview) ? f.views.filter(x => x !== v.dataset.fview) : [...(f.views || []), v.dataset.fview];
  try { await post('/api/mandates/' + encodeURIComponent(id) + '/frame', {job: f.job || '', views}); } catch (err) { say(err.message); }
  setTimeout(() => tab('overview'), 250);
});
/// A problem in plain words: what it means for you, not what broke inside.
const PLAIN = {failed: 'Something could not be done', late: 'It is stuck: a step did not answer in time', stale: 'An input is old', model: 'Zetlyn cannot think right now', mail: 'Mail cannot be read', block_app: 'A building block does not start'};
function plainProblem(kind, title) { return PLAIN[kind] || title; }
const needsApproval = d => /approv/.test(d || '');
async function overviewTab(body) {
  const id = current.mandate;
  const [o, f, c, items, docs, convs, desc] = await Promise.all([
    get('/api/overview'), get('/api/mandates/' + encodeURIComponent(id) + '/flow'), get('/api/connections'),
    get('/api/mandates/' + encodeURIComponent(id) + '/results'), get('/api/mandates/' + encodeURIComponent(id) + '/documents'),
    get('/api/mandates/' + encodeURIComponent(id) + '/conversations'), get('/api/mandates/' + encodeURIComponent(id) + '/description'), loadWorld()]);
  const plan = await get('/api/mandates/' + encodeURIComponent(id) + '/plan').catch(() => null);
  const m = (o.mandates || {})[id];
  if (!m) { body.innerHTML = '<p>This mandate no longer exists.</p>'; return; }
  CATALOGUE = Object.fromEntries(f.catalogue.map(b => [b.kind, b]));
  const next = [];
  const waitingBlocks = [...new Set(f.segments.flatMap(s => s.blocks.map(b => b.type)).filter(k => k !== 'skill' && !CATALOGUE[k]))];
  if (waitingBlocks.length) next.push(`<b>It needs a building block that waits for your OK.</b> Nothing happens until you approve it. <div style="margin-top:8px"><button class="small" data-go="/settings/blocks">Look at it</button></div>`);
  // A proposal already waits (Today shows it): this page leads to it instead of asking for another
  // (first-hour walkthrough 2026-12-25: "Propose how" made a second, same conversation).
  const waiting = !f.segments.length ? ((await get('/api/situation').catch(() => ({}))).needs || []).find(n => n.kind === 'proposal' && n.mandate === id) : null;
  if (waiting) next.push(`<b>Zetlyn proposed how to do it.</b> ${esc(waiting.title)} <div class="acts" style="margin-top:8px"><button class="small" data-go="/mandates/${encodeURIComponent(id)}/conversations/${encodeURIComponent(waiting.refs.conversation)}">Look at it</button></div>`);
  else if (!f.segments.length) next.push(`<b>It does not know yet how to do this.</b> Let Zetlyn propose how, then change it by talking. <div class="acts" style="margin-top:8px"><button class="small" data-setup="1">Propose how</button></div>`);
  const mailFlow = m.needs.includes('mail') || (m.flow && m.flow.segments[0] && m.flow.segments[0].input === 'mail');
  const mailOn = c.connections.some(x => x.kind === 'mail' && x.on);
  if (mailFlow && !mailOn) next.push(`<b>It works from your mail</b>, and no mail connection is on yet. <div style="margin-top:8px"><button class="small" data-go="/settings/connections/new/mail">Add a mail connection</button></div>`);
  if (m.paused) next.push(`<b>It is paused</b> and takes on nothing new. <div style="margin-top:8px"><button class="small quiet" data-go="/mandates/${esc(id)}/settings">Resume it</button></div>`);
  if (m.waiting) next.push(`<b class="you">${m.waiting} wait for your answer.</b> <div style="margin-top:8px"><button class="small" data-go="/mandates/${esc(id)}/waiting">Answer them</button></div>`);
  try {
    const probs = await get('/api/problems?mandate=' + encodeURIComponent(id));
    for (const p of probs.slice(0, 3)) next.push(`<b style="color:var(--bad)">${esc(plainProblem(p.kind, p.title))}</b>${p.times > 1 ? ` <span class="k">(${p.times} times)</span>` : ''}<div class="k">${esc(p.detail)}</div><div class="acts" style="margin-top:8px">${needsApproval(p.detail) ? '<button class="small" data-go="/settings/tools">Approve</button>' : p.item ? `<button class="small" data-retryall="${esc((p.items || [p.item]).join(' '))}">Try again</button>` : ''}<button class="small quiet" data-dismiss="${esc(p.id)}">Set aside</button></div>`);
  } catch {}
  if (m.new_results) next.push(`<b>${m.new_results} new</b> you have not looked at yet. <div style="margin-top:8px"><button class="small" data-go="/mandates/${esc(id)}/results">Look at them</button></div>`);
  const works = f.segments.length && !m.paused && !(mailFlow && !mailOn) && !waitingBlocks.length;
  // What it does, in the plain sentences of its description (made from what really runs).
  const plainStep = t => String(t).replace(/^Skill [^:]+: /, '');
  const lines = (desc.lines || []).map(l => l.id.startsWith('when:') ? `<div style="margin-top:10px"><b>${esc(l.text)}</b></div>` : `<div class="ov-step">${esc(plainStep(l.text))}</div>`).join('');
  const results = items.slice(0, 5);
  const latest = results.length
    ? `<table><tbody>${results.map(r => `<tr><td>${esc(day(r.at))}</td><td>${esc(r.title)}<div class="k">${esc(r.why || '')}</div></td><td><span class="state ${r.state === 'new' ? 'you' : ''}">${esc(RESULT_STATES[r.state])}</span></td></tr>`).join('')}</tbody></table><p class="k"><a href="/mandates/${esc(id)}/results" data-go="/mandates/${esc(id)}/results">All of it</a></p>`
    : docs.length
      ? `<table><tbody>${docs.slice(0, 5).map(d => `<tr><td>${esc(day(d.source.received))}</td><td>${esc(d.name)}<div class="k">${esc(d.source.sender)}</div></td></tr>`).join('')}</tbody></table><p class="k"><a href="/mandates/${esc(id)}/documents" data-go="/mandates/${esc(id)}/documents">All documents</a></p>`
      : '<p class="k">Nothing yet.</p>';
  if (resultMatter(m, items.length)) {
    if (!RESULT_MODE[id]) { RESULT_MODE[id] = true; tabLabels(); }
    $('subnav').innerHTML = '';
    // The report is right here, so "N new you have not looked at" would only repeat it.
    return resultOverview(body, id, m, {items, desc, plan, next: next.filter(x => !x.includes('you have not looked at yet')), works, waitingBlocks});
  }
  // The four questions a matter answers (the warm look, 2027-01-02, founder's concept): what I take
  // care of, what matters now, what I did, what I may do alone. The plan is under "How it works".
  void plan; void convs;
  const levels = await get('/api/mandates/' + encodeURIComponent(id) + '/levels').catch(() => null);
  const alone = levels && levels.levels.length ? levels.levels.map(l => `<div class="ov-lv"><span>${esc(l.label)}</span><b>${esc(levels.names[l.level])}</b></div>`).join('') : '<p class="k" style="margin:0">It has no steps yet.</p>';
  body.innerHTML = firstTip('mandate') + `<div class="ov-cols">
    <div>
      <section class="ov-q"><div class="ov-state ${works ? 'ok' : ''}"><i></i>${works ? 'Works on its own' : 'Not working yet'}${waitingBlocks.length ? ' · after you approve the building block' : m.paused ? ' · paused' : ''}</div>
        <h2>What I take care of</h2>${lines || '<p class="k">Nothing yet.</p>'}
        <p class="k" style="margin:12px 0 0">Something to change? Just tell me, e.g. “only on weekdays” or “only tell me about bills over €500”. <a href="/mandates/${esc(id)}/description" data-go="/mandates/${esc(id)}/description">How it works ›</a></p></section>
      <section class="ov-q"><h2>What I did</h2>${latest}<p class="k" style="margin:6px 0 0"><a href="/mandates/${esc(id)}/record" data-go="/mandates/${esc(id)}/record">Everything I did ›</a></p></section>
    </div>
    <div>
      <section class="ov-q ${next.length ? 'wants' : ''}"><h2>What matters now</h2>${next.length ? next.map(x => `<div class="ov-next">${x}</div>`).join('') : '<p class="k" style="margin:0">Nothing for you to do. I tell you when something needs you.</p>'}</section>
      <section class="ov-q"><h2>What I may do alone</h2>${alone}<p class="k" style="margin:10px 0 0">Sending needs your OK every time; paying, signing and deleting I never do alone. <a href="/mandates/${esc(id)}/settings" data-go="/mandates/${esc(id)}/settings">Change ›</a></p></section>
      <details class="ov-q ov-for"><summary>What it is for</summary>${forBox(id)}</details>
    </div></div>`;
}

/// The latest report first (founder, 2027-01-02): one sentence, the report itself with "Something
/// wrong in it?", earlier ones, how reliable it is, the matter's own rules.
async function resultOverview(body, id, m, {items, desc, plan, next, works, waitingBlocks}) {
  const when = (desc.lines || []).find(l => l.id.startsWith('when:'));
  const latest = items[0];
  const today = latest && new Date(latest.at * 1000).toDateString() === new Date().toDateString();
  const at = latest ? new Date(latest.at * 1000).toLocaleString(undefined, today ? {hour: '2-digit', minute: '2-digit'} : {weekday: 'short', day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit'}) : '';
  const earlier = items.slice(1, 6).map(r => `<a href="/mandates/${esc(id)}/results" data-go="/mandates/${esc(id)}/results">${esc(new Date(r.at * 1000).toLocaleDateString(undefined, {weekday: 'short', day: 'numeric', month: 'short'}))}</a>`).join(' · ');
  const reach = plan ? (plan.holds.length ? `Before I ${esc(plan.holds.join(', '))}, I ask you.` : 'Nothing I do goes out.') : '';
  body.innerHTML = firstTip('mandate') + `<div class="rm">
    <p class="rm-gist"><span class="ov-state ${works ? 'ok' : ''}" style="display:inline-flex;margin:0 10px 0 0"><i></i>${works ? 'Works on its own' : 'Not working yet'}${waitingBlocks.length ? ' · after you approve the building block' : m.paused ? ' · paused' : ''}</span><span id="rmsentence">${esc(when ? when.text.replace(/:$/, '') : '')}</span></p>
    ${next.length ? `<section class="ov-q wants"><h2>What matters now</h2>${next.map(x => `<div class="ov-next">${x}</div>`).join('')}</section>` : ''}
    <section class="ov-q rm-latest"><div class="rm-head"><h2>${today ? 'Today’s report' : 'Latest report'}</h2><span class="k">${latest ? (today ? 'ready at ' + esc(at) : esc(at)) : ''}</span></div>
      ${latest ? `${latest.title ? `<div class="k" style="margin:-4px 0 10px">${esc(latest.title)}</div>` : ''}<div class="rm-body">${esc(latest.summary || latest.why || '').replace(/\*\*([^*\n]+)\*\*/g, '<b>$1</b>')}</div>${latest.url ? `<p class="k"><a href="${esc(latest.url)}" target="_blank" rel="noopener">Open it</a></p>` : ''}
        <div class="acts" style="margin-top:12px">${latest.item ? `<button class="small quiet" data-repairask="" data-item="${esc(latest.item)}">Something wrong in it?</button>` : ''}</div>` : `<p class="k" style="margin:0">None yet. ${when ? esc(when.text.replace(/:$/, '')) + ' it comes.' : ''}</p>`}
      <div id="repairbox"></div></section>
    <div class="rm-facts">
      <div><span class="k">Earlier reports</span><span>${earlier || 'none yet'}</span></div>
      <div><span class="k">Reliable</span><span>${esc(plan ? reliabilityLine(plan.reliability) : '')}${plan && plan.reliability && plan.reliability.runs ? ` <a href="/mandates/${esc(id)}/runs" data-go="/mandates/${esc(id)}/runs">Runs ›</a>` : ''}</span></div>
      <div><span class="k">My rules here</span><span id="rmrules">${reach} I never pay, sign or delete alone.</span></div>
    </div>
    <p class="k" style="margin:14px 0 0">Something to change? Just tell me, e.g. “only on weekdays”. <a href="/mandates/${esc(id)}/description" data-go="/mandates/${esc(id)}/description">How it works ›</a></p></div>`;
  refreshRepairs();
  // The sentence and the rules the goal states: written once by the local model, then kept.
  get('/api/mandates/' + encodeURIComponent(id) + '/gist').then(g => {
    if (current.view !== 'mandate' || current.mandate !== id) return;
    if (g.sentence && $('rmsentence')) $('rmsentence').textContent = g.sentence;
    const aboutSending = (g.rules || []).some(r => /send/i.test(r));
    if ((g.rules || []).length && $('rmrules')) $('rmrules').textContent = [...g.rules.map(r => r.replace(/\.?$/, '.')), aboutSending ? '' : reach.replace(/<[^>]+>/g, ''), 'I never pay, sign or delete alone.'].filter(Boolean).join(' ');
  }).catch(() => {});
}

/* ---------- attention: what Zetlyn cost you ---------- */
let attDays = 7;
const mins = s => s < 60 ? `${s} s` : `${Math.round(s / 60)} min`;
async function attentionPage() {
  show('attention');
  crumbs([{label:'Today', go:'/'}, {label:'Your attention', go:'/attention'}], 'a hand-off or a setting');
  hint('What Zetlyn cost you.');
  let a;
  try { a = await get('/api/attention?days=' + attDays); } catch (e) { $('attbody').innerHTML = '<p class="err">' + esc(e.message) + '</p>'; return; }
  const t = a.total;
  const asSuggested = t.confirmed + t.changed ? `${t.confirmed} of ${t.confirmed + t.changed} as Zetlyn suggested` : 'no decision with a suggestion yet';
  const row = c => `<td class="n">${c.interruptions}</td><td class="n">${c.decisions}</td><td class="n">${c.reading}</td><td class="n"><b>${mins(c.seconds)}</b></td><td class="n">${c.confirmed + c.changed ? `${c.confirmed} / ${c.confirmed + c.changed}` : '–'}</td>`;
  const head = first => `<thead><tr><th>${first}</th><th>Interruptions</th><th>Decisions</th><th>Reading</th><th>About</th><th>As suggested</th></tr></thead>`;
  $('attbody').innerHTML = `<div class="acts" style="margin:6px 0 14px">${[1, 7, 30].map(d => `<button class="small ${attDays === d ? '' : 'quiet'}" data-attdays="${d}">${d === 1 ? 'Today' : 'Last ' + d + ' days'}</button>`).join('')}</div>
    <div class="box" style="max-width:none;margin-top:0"><div class="overline">${attDays === 1 ? 'Last 24 hours' : 'Last ' + attDays + ' days'}</div>
      <h2 style="margin:4px 0 6px">About ${mins(t.seconds)} of you</h2>
      <p class="k" style="margin:0">${t.interruptions} interruption(s) · ${t.decisions} decision(s) · ${t.reading} thing(s) to read · ${esc(asSuggested)}</p></div>
    <h3 class="seth">Per mandate</h3>
    ${a.tasks.length ? `<table class="atttab">${head('Mandate')}<tbody>${a.tasks.map(x => `<tr><td>${x.task ? `<a href="/mandates/${esc(x.task)}" data-go="/mandates/${esc(x.task)}">${esc(x.name)}</a>` : esc(x.name)}<div class="k">${esc(x.area)}</div></td>${row(x.counts)}</tr>`).join('')}</tbody></table>` : '<p class="k">Nothing counted yet.</p>'}
    <h3 class="seth">Per kind of ask</h3>
    ${a.asks.length ? `<table class="atttab">${head('Kind')}<tbody>${a.asks.map(x => `<tr><td>${esc(x.label)}<div class="k">${esc(x.kind)} · counted as ${mins(x.estimate)} each</div></td>${row(x.counts)}</tr>`).join('')}</tbody></table>` : '<p class="k">Nothing counted yet.</p>'}
    <h3 class="seth">Your reasons</h3>
    ${a.reasons.length ? a.reasons.map(x => `<div class="prow"><b>${esc(x.reason)}</b><div class="k">${esc(at(x.at))} · ${esc(x.task)}${x.what ? ' · ' + esc(x.what) : ''}</div></div>`).join('') : '<p class="k">None yet. When you go against a suggestion, Zetlyn asks why, if you like.</p>'}
    <h3 class="seth">Latest</h3>
    ${a.recent.length ? `<table class="atttab"><tbody>${a.recent.slice(0, 40).map(x => `<tr><td class="k">${esc(at(x.at))}</td><td>${esc(x.label)}${x.what ? ` <span class="k">· ${esc(x.what)}</span>` : ''}<div class="k">${esc(x.task)}${x.verdict ? ' · ' + (x.verdict === 'confirmed' ? 'as suggested' : 'changed') : ''}${x.reason ? ' · “' + esc(x.reason) + '”' : ''}</div></td><td class="n k">${mins(x.seconds)}</td></tr>`).join('')}</tbody></table>` : '<p class="k">Nothing yet.</p>'}
    <details style="margin-top:16px"><summary class="k">How it is counted</summary><table class="atttab"><tbody>${a.estimates.map(x => `<tr><td>${esc(x.label)}</td><td class="k">${esc(x.kind)}</td><td class="n">${mins(x.seconds)}</td></tr>`).join('')}</tbody></table></details>`;
}
document.addEventListener('click', e => { const d = e.target.closest('[data-attdays]'); if (d) { attDays = +d.dataset.attdays; attentionPage(); } });

/* ---------- problems: what went wrong, across all mandates ---------- */
const PROBLEM_KIND = {failed: 'Failed', late: 'Late', block_app: 'Block app', model: 'Model', mail: 'Mail', stale: 'Old input', signin: 'Signed out'};
function since(t) { return ago(t); }
function problemRow(p, names, compact) {
  const where = p.mandate ? `<a href="/mandates/${esc(p.mandate)}/runs" data-go="/mandates/${esc(p.mandate)}/runs">${esc(names[p.mandate] || p.mandate)}</a>` : 'the space';
  const fix = p.kind === 'model' ? `<button class="small" data-go="/settings/model">Fix the model</button>`
    : p.kind === 'mail' ? `<button class="small" data-go="/settings/connections/macos-mail">Check Mail</button>`
    : p.kind === 'signin' ? `<button class="small" data-go="/settings/connections/${esc(encodeURIComponent(p.subject || ''))}">Sign in again</button>`
    : p.kind === 'block_app' ? `<button class="small" data-go="/settings/tools">Open Building blocks</button>`
    : /approve it again|waits for your approval/.test(p.detail || '') ? `<button class="small" data-go="/settings/tools">Open Programs</button>`
    : p.kind === 'stale' ? '<span class="k">Closes by itself at the next run after a new one is there.</span>'
    : p.item ? `<button class="small" data-retryall="${esc((p.items || [p.item]).join(' '))}">Try ${(p.items || []).length > 1 ? 'all ' + p.items.length : 'it'} again</button><button class="small quiet" data-go="/mandates/${esc(p.mandate)}/runs/${esc(p.item)}">See the last one</button>` : '';
  return `<div class="prob"><div style="flex:1;min-width:0"><b>${esc(plainProblem(p.kind, p.title))}</b>
      <div class="k" style="margin-top:3px">${where} · since ${esc(since(p.since))}${p.times > 1 ? ` · ${p.times} times` : ''}</div>
      ${!compact && p.detail ? `<div class="k" style="margin-top:4px">${esc(p.detail)}</div>` : ''}</div>
    ${compact ? '' : `<div class="acts" style="margin:0">${fix}<button class="small quiet" data-dismiss="${esc(p.id)}" title="It opens again if the cause comes back">Set aside</button></div>`}</div>`;
}
async function problemsPage() {
  show('problems');
  look('problems', 'the problems page', '', new Date().toISOString().slice(0, 13));
  crumbs([{label:'Today', go:'/'}, {label:'What went wrong', go:'/problems'}], 'a hand-off or a setting');
  hint('What went wrong, across all mandates.');
  const [list, o] = await Promise.all([get('/api/problems'), get('/api/overview')]);
  const names = Object.fromEntries(Object.entries(o.mandates || {}).map(([id, m]) => [id, m.name]));
  $('problemlist').innerHTML = list.length ? list.map(p => problemRow(p, names, false)).join('') : '<div class="good" style="margin-top:14px"><b>No problems.</b> Everything runs.</div>';
  if (list.length) later(problemsPage, 15000);
}
document.addEventListener('click', async e => {
  const one = e.target.closest('[data-retry]'), many = e.target.closest('[data-retryall]');
  if (!one && !many) return;
  e.stopPropagation();
  (one || many).disabled = true;
  try {
    if (one) { const r = await post('/api/items/' + encodeURIComponent(one.dataset.retry) + '/retry'); say('Tried again: a new attempt runs.'); runSel = r.attempt; }
    else {
      const r = await post('/api/items/retry', {ids: many.dataset.retryall.split(' ').filter(Boolean)});
      say(`Tried ${r.tried} again${r.skipped.length ? `; ${r.skipped.length} skipped (${r.skipped[0].why})` : ''}.`);
    }
  } catch (err) { say(err.message); }
  if (current.view === 'problems') problemsPage(); else if (current.view === 'mandate') tab(current.tab); else route();
}, true);
document.addEventListener('click', async e => {
  const d = e.target.closest('[data-dismiss]');
  if (!d) return;
  d.disabled = true;
  try { for (const id of d.dataset.dismiss.split(' ').filter(Boolean)) await post('/api/problems/' + encodeURIComponent(id) + '/dismiss'); say('Set aside. It opens again if the cause comes back.'); }
  catch (err) { say(err.message); }
  if (current.view === 'problems') problemsPage(); else route();
});

/* ---------- what I did: one record of what Zetlyn did, decided and kept ---------- */
let recordFilter = 'all';
async function recordTab(body) {
  const id = current.mandate;
  const [items, results, docs] = await Promise.all([get('/api/mandates/' + encodeURIComponent(id) + '/items'), get('/api/mandates/' + encodeURIComponent(id) + '/results'), get('/api/mandates/' + encodeURIComponent(id) + '/documents')]);
  const resultOf = Object.fromEntries(results.map(r => [r.item, r]));
  const ev = [];
  for (const i of items) {
    const reason = runReason(i);
    const title = runTitle(i);
    if (i.kind === 'tick' && i.data.found != null) ev.push({at: i.at, kind: 'looked', text: `Looked for new things: ${i.data.found} found`, detail: '', go: `/mandates/${id}/runs/${i.id}`});
    else if (i.status === 'sorted out') ev.push({at: i.at, kind: 'sorted', text: `Sorted out “${title}”`, detail: reason, go: `/mandates/${id}/runs/${i.id}`, undo: `<button class="small quiet" data-reskeep="${esc(i.id)}">Keep anyway</button>`});
    else if (i.status === 'failed' || i.status === 'late') ev.push({at: i.at, kind: 'problem', text: `${i.status === 'late' ? 'Waited in vain for' : 'Could not finish'} “${title}”`, detail: reason, go: `/mandates/${id}/runs/${i.id}`, undo: `<button class="small quiet" data-retry="${esc(i.id)}">Try again</button>`});
    else if (i.status === 'held back' && i.data.held) ev.push({at: i.at, kind: 'held', text: `Held back “${title}”`, detail: i.data.held.why, go: `/mandates/${id}/runs/${i.id}`, undo: i.data.held.can_allow ? `<button class="small quiet" data-allow="${esc(i.id)}" data-what="${esc(effectWords(i.data.held.effects))}">Allow this once</button>` : ''});
    else if (i.status === 'declined') ev.push({at: i.at, kind: 'answered', text: `Left out “${title}”`, detail: reason, go: `/mandates/${id}/runs/${i.id}`});
    for (const st of i.history || []) if (st.outcome === -1 && /^taken by/.test(st.note)) ev.push({at: st.at / 1000, kind: 'answered', text: `Took “${title}”`, detail: st.note, go: `/mandates/${id}/runs/${i.id}`});
  }
  for (const r of results) ev.push({at: r.at, kind: 'kept', text: `Kept “${r.title}” as a result`, detail: r.why, go: `/mandates/${id}/results`, undo: r.state === 'dismissed' ? '' : `<button class="small quiet" data-resmark="${esc(r.id)}" data-state="dismissed">Dismiss</button>`});
  for (const d of docs) ev.push({at: d.source.received, kind: 'document', text: `Kept the document “${d.name}”`, detail: d.read ? `${KINDS[d.read.kind] || d.read.kind}${d.read.fields && typeof d.read.fields.amount === 'number' ? ' · ' + money(Math.round(d.read.fields.amount * 100), d.read.fields.currency) : ''}${d.read.doubts.length ? ' · ' + d.read.doubts.length + ' doubt(s)' : ''}` : 'being read', go: `/mandates/${id}/documents`});
  const KIND = {kept: ['Kept', 'var(--good)'], document: ['Documents', 'var(--good)'], sorted: ['Sorted out', 'var(--muted)'], answered: ['Your answers', 'var(--signal)'], held: ['Held back', 'var(--signal)'], problem: ['Problems', 'var(--bad)'], looked: ['Looked', 'var(--line-2)']};
  const counts = {};
  for (const e of ev) counts[e.kind] = (counts[e.kind] || 0) + 1;
  const shown = ev.filter(e => recordFilter === 'all' || e.kind === recordFilter).sort((a, b) => b.at - a.at).slice(0, 300);
  const byDay = {};
  for (const e of shown) (byDay[day(e.at)] = byDay[day(e.at)] || []).push(e);
  const chips = [['all', 'All', ev.length], ...Object.entries(KIND).filter(([k]) => counts[k]).map(([k, [l]]) => [k, l, counts[k]])].map(([k, l, n]) => `<button class="small ${recordFilter === k ? '' : 'quiet'}" data-recfilter="${k}">${esc(l)} ${n}</button>`).join('');
  body.innerHTML = `<p class="k" style="margin-top:14px">Everything this mandate did, decided and kept, newest first, with the reason. Where it can be undone, the button is right there.</p>
    <div class="acts" style="margin:10px 0">${chips}</div>
    ${Object.entries(byDay).map(([d, list]) => `<div class="overline" style="margin:16px 0 4px;color:var(--muted)">${esc(d)}</div>${list.map(e => `<div class="rec"><i class="rdot" style="background:${KIND[e.kind][1]}"></i><div style="flex:1;min-width:0"><a href="${esc(e.go)}" data-go="${esc(e.go)}" class="recl">${esc(e.text)}</a>${e.detail ? `<div class="k">${esc(e.detail)}</div>` : ''}</div><span class="k">${esc(new Date(e.at * 1000).toLocaleTimeString(undefined, {hour:'2-digit', minute:'2-digit'}))}</span>${e.undo ? `<div class="acts" style="margin:0">${e.undo}</div>` : ''}</div>`).join('')}`).join('') || '<p>Nothing yet.</p>'}`;
}
$('tabbody').addEventListener('click', async e => {
  if (current.tab !== 'record') return;
  const f = e.target.closest('[data-recfilter]'), keep = e.target.closest('[data-reskeep]'), m = e.target.closest('[data-resmark]');
  if (f) { recordFilter = f.dataset.recfilter; tab('record'); }
  if (keep) { keep.disabled = true; try { const r = await post('/api/items/' + encodeURIComponent(keep.dataset.reskeep) + '/keep', {remember: false}); say('Kept as a result.'); askWhy(r.attention); } catch (err) { say(err.message); } tab('record'); }
  if (m) { m.disabled = true; try { await markResult(m.dataset.resmark, m.dataset.state); say('Dismissed.'); } catch (err) { say(err.message); } tab('record'); }
});

/* ---------- results: what the mandate keeps, with how you marked it ---------- */
/// The Results page's view: what it shows, kept in the address (?state=…&q=…&page=…).
const RES_DEFAULT = {state: 'new', q: '', since: 'all', run: '', sort: 'found', page: 1};
let resView = {...RES_DEFAULT}, resultNote = null, resSel = new Set(), resForMandate = null;
const RESULT_STATES = {new: 'New', seen: 'Seen', pursue: 'Pursue', dismissed: 'Dismissed'};
const RES_PAGE = 25;
function resFromUrl() {
  const q = new URLSearchParams(location.search);
  resView = {...RES_DEFAULT};
  for (const k of Object.keys(RES_DEFAULT)) if (q.has(k)) resView[k] = k === 'page' ? Math.max(1, +q.get(k) || 1) : q.get(k);
}
function resToUrl() {
  const q = new URLSearchParams();
  for (const [k, v] of Object.entries(resView)) if (String(v) !== String(RES_DEFAULT[k])) q.set(k, v);
  const url = location.pathname + (q.toString() ? '?' + q : '');
  if (url !== location.pathname + location.search) history.replaceState({}, '', url);
}
/// When a run happened and what it was called: "Run now · by you · 16 Dec, 07:27".
function runLabel(r, runs) {
  if (!r.run) return '';
  const run = runs[r.run];
  if (!run) return `found on ${esc(day(r.at))}`;
  const when = new Date(run.at * 1000).toLocaleString(undefined, {day:'numeric', month:'short', hour:'2-digit', minute:'2-digit'});
  return `found <a href="/mandates/${esc(current.mandate)}/runs/${esc(r.item)}" data-go="/mandates/${esc(current.mandate)}/runs/${esc(r.item)}" title="How it was found (How it works)">${esc(when)}</a>`;
}
async function resultsTab(body) {
  const id = current.mandate;
  if (resForMandate !== id) { resFromUrl(); resSel.clear(); resForMandate = id; }
  const [all, items, gw] = await Promise.all([get('/api/mandates/' + encodeURIComponent(id) + '/results'), get('/api/mandates/' + encodeURIComponent(id) + '/items'), googleWriters()]);
  const runs = Object.fromEntries(items.filter(i => !i.parent).map(i => [i.id, i]));
  const sorted = items.filter(i => i.status === 'sorted out');
  const counts = {};
  for (const r of all) counts[r.state] = (counts[r.state] || 0) + 1;
  const v = resView;
  // New is the place to start; with nothing new, all.
  if (v.state === 'new' && !counts.new && all.length && !location.search.includes('state=')) v.state = 'all';
  const q = v.q.trim().toLowerCase();
  const since = {today: 86400, '7d': 7 * 86400, '30d': 30 * 86400}[v.since];
  const now = Date.now() / 1000;
  const sortedOut = v.state === 'sorted';
  const pub = x => { const t = Date.parse((x.data || {}).published || (x.data || {}).date || ''); return isNaN(t) ? 0 : t; };
  let list = sortedOut
    ? sorted.map(i => ({sortedOut: true, keptAnyway: all.some(r => r.item === i.id), id: i.id, item: i.id, run: i.parent, title: runTitle(i), url: i.data.url || '', summary: i.data.summary || i.data.brief || '', why: i.data.why || runReason(i), data: i.data, at: i.at, state: 'sorted', note: ''}))
    : all.filter(r => v.state === 'all' || r.state === v.state);
  list = list.filter(r => (!q || [r.title, r.summary, r.why, r.note, r.url, (r.data || {}).sender, (r.data || {}).sender_name, (r.data || {}).label, (r.data || {}).draft].join(' ').toLowerCase().includes(q)) && (!since || now - r.at < since) && (!v.run || r.run === v.run));
  const order = {pursue: 0, new: 1, seen: 2, dismissed: 3, sorted: 4};
  list.sort(v.sort === 'title' ? (a, b) => a.title.localeCompare(b.title) : v.sort === 'published' ? (a, b) => pub(b) - pub(a) : v.sort === 'state' ? (a, b) => order[a.state] - order[b.state] || b.at - a.at : (a, b) => b.at - a.at);
  const pages = Math.max(1, Math.ceil(list.length / RES_PAGE));
  v.page = Math.min(v.page, pages);
  const page = list.slice((v.page - 1) * RES_PAGE, v.page * RES_PAGE);
  resToUrl();
  for (const x of [...resSel]) if (!all.some(r => r.id === x)) resSel.delete(x);
  const chips = ['new', 'pursue', 'seen', 'dismissed', 'all', 'sorted'].map(k => `<button class="small ${v.state === k ? '' : 'quiet'}" data-resset="state" data-val="${k}">${k === 'all' ? 'All ' + all.length : k === 'sorted' ? 'Sorted out ' + sorted.length : RESULT_STATES[k] + (counts[k] ? ' ' + counts[k] : '')}</button>`).join('');
  const runOpts = Object.values(runs).filter(r => all.some(x => x.run === r.id) || sorted.some(x => x.parent === r.id)).sort((a, b) => b.at - a.at)
    .map(r => `<option value="${esc(r.id)}" ${v.run === r.id ? 'selected' : ''}>${esc(runTitle(r))} · ${esc(new Date(r.at * 1000).toLocaleString(undefined, {day:'numeric', month:'short', hour:'2-digit', minute:'2-digit'}))}</option>`).join('');
  const sel = (name, opts) => `<select data-resset="${name}" style="width:auto;min-height:0;padding:5px 8px">${opts.map(([val, label]) => `<option value="${val}" ${v[name] === val ? 'selected' : ''}>${label}</option>`).join('')}</select>`;
  const act = (r, state, label, quiet) => r.state === state ? '' : `<button class="small ${quiet ? 'quiet' : ''}" data-resmark="${esc(r.id)}" data-state="${state}">${label}</button>`;
  // A long text (a report) is cut in the list; "Show all" opens all of it, with its lines and **bold**.
  const resSummary = s => {
    s = String(s || '');
    if (!s) return '';
    const rich = x => esc(x).replace(/\*\*([^*\n]+)\*\*/g, '<b>$1</b>');
    if (s.length <= 300 && !s.includes('\n')) return `<div class="k" style="margin-top:4px">${rich(s)}</div>`;
    return `<details class="ressum" style="margin-top:4px"><summary class="k">${esc(s.slice(0, 300).replace(/\s+/g, ' '))}${s.length > 300 ? '…' : ''} <b>Show all</b></summary><div style="white-space:pre-wrap;margin-top:6px;font-size:14px">${rich(s)}</div></details>`;
  };
  const row = r => {
    const link = r.url && String(r.url).startsWith('http') ? `<a href="${esc(r.url)}" target="_blank" rel="noopener noreferrer" data-resopen="${esc(r.id)}">${esc(r.title || r.url)}</a>` : esc(r.title);
    const d = r.data || {};
    const fromMail = d.message != null;
    const files = (d.files || []).length ? `<div class="k" style="margin-top:4px">${d.files.map(f => `<a href="/api/files?key=${encodeURIComponent(f.key)}" target="_blank" rel="noopener" data-resopen="${esc(r.id)}">${esc(f.path)}</a>`).join(' · ')}</div>` : '';
    const warns = (d.warnings || []).length ? `<div class="you" style="margin-top:4px">⚠ ${esc(d.warnings.join('; '))}</div>` : '';
    const mailLine = fromMail ? `<div class="k" style="margin-top:3px">${esc(d.sender_name || d.sender || '')}${d.sender ? ' · ' + esc(d.sender) : ''}${d.label ? ` · <span class="state">${esc(d.label)}</span>` : ''}${String(r.url).startsWith('message://') && d.message >= 0 ? ` · <a href="${esc(r.url)}" data-resopen="${esc(r.id)}" title="Opens the mail in Mail; nothing changes">Open in Mail</a>` : ''}${String(d.gmail_link || '').startsWith('https://mail.google.com/') ? ` · <a href="${esc(d.gmail_link)}" target="_blank" rel="noopener noreferrer" data-resopen="${esc(r.id)}" title="Opens the mail in Gmail, in its account; nothing changes">Open in Gmail ↗</a>` : ''}</div>` : '';
    const warn = (d.draft_promises || []).length ? `<div class="you" style="margin-top:4px">⚠ This draft promises ${esc(d.draft_promises.join(' and '))}: only you decide that. Change it before you use it.</div>` : '';
    const draft = d.draft ? `<details class="draft" style="margin-top:8px" ${warn ? 'open' : ''}><summary><b>Reply draft</b> <span class="k">· not sent: copy it if you want it</span></summary>${warn}<pre id="draft-${esc(r.id)}">${esc(d.draft)}</pre><button class="small quiet" data-copydraft="draft-${esc(r.id)}">Copy</button>${!r.sortedOut && gw.mail.some(c => c.id === d.connection) ? ` <button class="small" data-gdraft="${esc(r.id)}" data-to="${esc(d.sender || '')}" data-subject="${esc(d.subject || '')}">Save as draft in Gmail</button>` : ''}</details>` : '';
    const addCal = fromMail && !r.sortedOut && gw.cal.length ? `<button class="small quiet" data-addcal="1" data-title="${esc(d.subject || r.title || '')}" data-day="">Add to calendar</button>` : '';
    const p = pub(r);
    const date = p ? `<span class="k"> · published ${esc(new Date(p).toLocaleDateString(undefined, {day:'numeric', month:'short', year:'numeric'}))}</span>` : '';
    const actions = r.keptAnyway ? '<span class="k">✓ Kept anyway: it is among the results now.</span>' : r.sortedOut
      ? `<button class="small" data-reskeep="${esc(r.id)}">Keep anyway</button><button class="small quiet" data-reskeep="${esc(r.id)}" data-reslearn="1" title="Also saved as knowledge, so the model keeps things like it next time">Keep and remember</button>`
      : `${addCal}${act(r, 'pursue', 'Pursue', false)}${act(r, 'seen', 'Seen', true)}${act(r, 'dismissed', 'Dismiss', true)}${r.state !== 'new' ? act(r, 'new', 'Back to new', true) : ''}${r.note === 'Zetlyn judged it wrong' ? '' : `<button class="small quiet" data-reswrong="${esc(r.id)}" data-item="${esc(r.item || '')}" data-title="${esc(r.title || '')}" title="Zetlyn should not have kept this: it judged wrong">That was wrong</button>`}<button class="small quiet" data-resnoteopen="${esc(r.id)}">${r.note ? 'Edit note' : 'Note'}</button>${r.item ? `<button class="small quiet" data-repairask="" data-item="${esc(r.item)}" title="Say what is wrong: Zetlyn has it repaired">Something wrong?</button>` : ''}`;
    return `<div class="res ${r.state}">
      <div class="reshead">${r.sortedOut ? '' : `<input type="checkbox" class="rescheck" data-ressel="${esc(r.id)}" ${resSel.has(r.id) ? 'checked' : ''} aria-label="Select">`}
        <div style="flex:1;min-width:0"><span class="state ${r.state === 'new' ? 'you' : ''}">${esc(r.keptAnyway ? 'Kept anyway' : r.sortedOut ? 'Sorted out' : RESULT_STATES[r.state])}</span> ${link}${date}
        ${mailLine}${warns}${files}
        ${resSummary(r.summary)}${draft}
        ${r.why ? `<div class="k" style="margin-top:4px"><b>${r.sortedOut ? 'Why sorted out' : 'Why kept'}:</b> ${esc(r.why)}</div>` : ''}
        ${r.note && resultNote !== r.id ? `<div style="margin-top:6px;font-size:14px">📝 ${esc(r.note)}</div>` : ''}
        <div class="k" style="margin-top:4px;font-size:12.5px">${runLabel(r, runs)}</div></div>
        <div class="k" style="white-space:nowrap;text-align:right">found ${esc(day(r.at))}</div></div>
      ${resultNote === r.id ? `<div style="margin-top:8px"><textarea id="resnote" placeholder="A note for yourself">${esc(r.note)}</textarea><div class="acts" style="margin-top:6px"><button class="small" data-resnotesave="${esc(r.id)}" data-state="${esc(r.state)}">Save note</button><button class="small quiet" data-resnotecancel="1">Cancel</button></div></div>` : ''}
      <div class="acts" style="margin-top:8px">${actions}</div></div>`;
  };
  const pager = pages < 2 ? '' : `<div class="acts" style="margin-top:14px;justify-content:center">${v.page > 1 ? `<button class="small quiet" data-respage="${v.page - 1}">← Previous</button>` : ''}${Array.from({length: pages}, (_, k) => k + 1).filter(n => n === 1 || n === pages || Math.abs(n - v.page) <= 2).map((n, k, arr) => `${k && n - arr[k - 1] > 1 ? '<span class="k">…</span>' : ''}<button class="small ${n === v.page ? '' : 'quiet'}" data-respage="${n}">${n}</button>`).join('')}${v.page < pages ? `<button class="small quiet" data-respage="${v.page + 1}">Next →</button>` : ''}</div>`;
  const pageIds = page.filter(r => !r.sortedOut).map(r => r.id);
  const bulk = sortedOut ? '' : `<div class="resbulk"><label class="k" style="display:flex;gap:6px;align-items:center"><input type="checkbox" data-resselall="1" ${pageIds.length && pageIds.every(x => resSel.has(x)) ? 'checked' : ''}> this page</label>
      ${resSel.size ? `<b>${resSel.size} selected</b><button class="small" data-resbulk="pursue">Pursue</button><button class="small quiet" data-resbulk="seen">Seen</button><button class="small quiet" data-resbulk="dismissed">Dismiss</button><button class="small quiet" data-resbulk="new">Back to new</button><button class="small quiet" data-resselclear="1">Clear</button>` : '<span class="k">Select results to mark several at once.</span>'}
      ${v.state === 'new' && pageIds.length ? `<span style="flex:1"></span><button class="small quiet" data-resallseen="1">Mark this page as seen</button>` : ''}</div>`;
  body.innerHTML = `<div id="repairbox">${repairHtml()}</div><p class="k" style="margin-top:14px">${sortedOut ? 'What the flow sorted out, with the reason. If one fits after all, keep it; “Keep and remember” also tells the mandate, so it keeps things like it next time. Sorted-out entries leave with their runs (Settings → Runs).' : 'What this mandate kept. Results stay when runs are deleted or cleaned up. Mark what you looked at; “Pursue” is what you follow up.'}</p>
    <div class="acts" style="margin:10px 0">${chips}</div>
    <div class="acts" style="margin:0 0 12px;gap:8px">
      <input class="field" id="ressearch" placeholder="Search titles, reasons, notes" value="${esc(v.q)}" style="max-width:280px;min-height:0;padding:6px 10px">
      ${sel('since', [['all', 'Any time'], ['today', 'Today'], ['7d', 'Last 7 days'], ['30d', 'Last 30 days']])}
      <select data-resset="run" style="width:auto;max-width:280px;min-height:0;padding:5px 8px"><option value="">Any time it looked</option>${runOpts}</select>
      <span style="flex:1"></span><span class="k">Sort</span>${sel('sort', [['found', 'Newest found'], ['published', 'Newest published'], ['title', 'Title A–Z'], ['state', 'State']])}</div>
    ${bulk}
    <p class="k" style="margin:6px 0">${list.length ? `${(v.page - 1) * RES_PAGE + 1}–${Math.min(v.page * RES_PAGE, list.length)} of ${list.length}` : ''}</p>
    ${page.length ? page.map(row).join('') : `<p>${all.length || sorted.length ? 'None here.' : 'No results yet.'}</p>`}${pager}`;
  refreshRepairs();
}
// Repair in Zetlyn (2026-12-31): you say what is wrong (or Zetlyn noticed it); you see exactly what
// goes to Claude Code and send it; a repair that passes its tests is applied by itself, with Undo.
let rep = {mandate: null, repairs: [], noticed: [], item: null, ask: null, busy: false};
function repairHtml() {
  if (rep.mandate !== current.mandate) return '';
  const draft = rep.repairs.find(r => r.state === 'draft');
  const live = rep.repairs.find(r => r.state === 'working' || r.state === 'testing');
  const recent = rep.repairs.filter(r => ['applied', 'failed', 'undone'].includes(r.state) && Date.now() / 1000 - r.at < 7 * 86400).slice(0, 3);
  const parts = [];
  // Zetlyn noticed something in the latest run, and nothing is being done about it yet.
  if (rep.noticed.length && !rep.ask && !draft && !live && !rep.repairs.some(r => r.item === rep.item && r.state !== 'undone')) {
    parts.push(`<div class="you"><b>Zetlyn noticed in the last run:</b><ul style="margin:4px 0 6px 18px">${rep.noticed.map(n => `<li>${esc(n)}</li>`).join('')}</ul>
      <button class="small" data-repairask="" data-item="${esc(rep.item || '')}" data-noticed="1">Have this repaired</button></div>`);
  }
  if (rep.ask) {
    parts.push(`<div class="card" style="margin:8px 0"><b>What is wrong${rep.ask.step ? ' with step ' + esc(rep.ask.step) : ''}?</b>
      <textarea id="repairtext" placeholder="In a sentence or two, e.g. “The note says selling pressure, but a low put/call value means the opposite.”" style="margin-top:6px">${esc(rep.ask.text || '')}</textarea>
      <div class="acts" style="margin-top:6px"><button class="small" data-repairprep="1">Show what goes to Claude Code</button><button class="small quiet" data-repairnot="1">Cancel</button><span class="err" id="repairerr"></span></div></div>`);
  }
  if (draft) {
    parts.push(`<div class="card" style="margin:8px 0"><b>This goes to Claude Code (Anthropic), nothing else</b>
      <div class="k" style="margin-top:2px">Your words, how the run's steps ended and the instructions of its model steps, as below; and the code of: ${esc(draft.files.join(', ') || 'no block')}. No data of the run, no settings with your data.</div>
      <pre style="max-height:320px;overflow:auto;white-space:pre-wrap">${esc(draft.outgoing)}</pre>
      <div class="k">If the repair passes its tests and reaches nothing new, Zetlyn applies it by itself and tells you; you can undo it.</div>
      <div class="acts" style="margin-top:6px"><button class="small" data-repairsend="${esc(draft.id)}">Send to Claude Code</button><button class="small quiet" data-repaircancel="${esc(draft.id)}">Cancel</button><span class="err" id="repairerr"></span></div></div>`);
  }
  if (live) {
    parts.push(`<div class="card" style="margin:8px 0"><b>Being repaired</b> <span class="k">· ${esc(live.state === 'testing' ? 'Zetlyn builds and tests' : 'Claude Code works on it')}</span>
      <div class="k" style="margin-top:4px">“${esc(live.complaint)}”</div>
      <ul class="k" style="margin:4px 0 0 18px">${live.progress.slice(-5).map(s => `<li>${esc(s)}</li>`).join('')}</ul></div>`);
  }
  for (const r of recent) {
    const what = (r.changes || []).map(c => (c.kind === 'block' ? `${c.target} version ${c.after.version}` : c.kind === 'skill' ? `skill ${c.target} version ${c.after.version}` : `step ${c.target}`) + (c.after && c.after.tests_added ? ` · ${c.after.tests_added} new test${c.after.tests_added > 1 ? 's' : ''}` : '')).join(', ');
    parts.push(`<div class="card" style="margin:8px 0">${r.state === 'applied' ? `<b>Repaired</b>${what ? ` <span class="k">· ${esc(what)}</span>` : ''}` : r.state === 'undone' ? '<b>Repair undone</b>' : '<b>Not repaired</b>'}
      <div class="k" style="margin-top:4px">“${esc(r.complaint)}”</div>
      ${r.summary && r.state !== 'failed' ? `<div style="margin-top:4px;font-size:14px">${esc(r.summary)}</div>` : ''}
      ${r.cost && r.cost.turns ? `<div class="k" style="margin-top:2px">The builder: ${r.cost.turns} turns${r.cost.usd ? `, about $${r.cost.usd.toFixed(2)} of your Claude plan` : ''}</div>` : ''}
      ${r.error ? `<div class="err" style="margin-top:4px">${esc(r.error)}</div>` : ''}
      ${r.state === 'applied' ? `<div class="acts" style="margin-top:6px"><button class="small quiet" data-repairundo="${esc(r.id)}">Undo</button><span class="err" id="repairerr-${esc(r.id)}"></span></div>` : ''}</div>`);
  }
  return parts.join('');
}
function drawRepairs() {
  const box = document.getElementById('repairbox');
  if (!box) return;
  // What you are typing stays.
  const ta = document.getElementById('repairtext');
  if (ta && rep.ask) rep.ask.text = ta.value;
  box.innerHTML = repairHtml();
}
async function refreshRepairs() {
  const m = current.mandate;
  try {
    const r = await get('/api/mandates/' + encodeURIComponent(m) + '/repairs');
    if (current.mandate !== m) return;
    // A question opened for another matter goes; one opened here stays, even if this list left
    // before it was opened (a first load answering after the click).
    if (rep.ask && rep.ask.mandate !== m) rep.ask = null;
    Object.assign(rep, {mandate: m, repairs: r.repairs, noticed: r.noticed, item: r.item});
    if (!(document.activeElement && document.activeElement.id === 'repairtext')) drawRepairs();
    if (r.repairs.some(x => x.state === 'working' || x.state === 'testing')) setTimeout(() => { if (document.getElementById('repairbox')) refreshRepairs(); }, 3000);
  } catch (e) { /* the page works without it */ }
}
document.addEventListener('click', async e => {
  const t = e.target;
  const ask = t.closest('[data-repairask]'), prep = t.closest('[data-repairprep]'), not = t.closest('[data-repairnot]');
  const send = t.closest('[data-repairsend]'), cancel = t.closest('[data-repaircancel]'), undo = t.closest('[data-repairundo]');
  if (!(ask || prep || not || send || cancel || undo)) return;
  e.preventDefault();
  const err = (m, id) => { const el = document.getElementById(id || 'repairerr'); if (el) el.textContent = m; else say(m); };
  if (ask) {
    rep.ask = {mandate: current.mandate, step: ask.dataset.repairask || null, item: ask.dataset.item || null, text: ask.dataset.noticed ? rep.noticed.join('\n') : ''};
    if (!document.getElementById('repairbox')) return;
    drawRepairs();
    const box = document.getElementById('repairbox'); box.scrollIntoView({block: 'start', behavior: 'smooth'});
    const ta = document.getElementById('repairtext'); if (ta) ta.focus();
    return;
  }
  if (not) { rep.ask = null; drawRepairs(); return; }
  if (prep) {
    const text = (document.getElementById('repairtext') || {}).value || '';
    prep.disabled = true;
    try {
      await post('/api/mandates/' + encodeURIComponent(current.mandate) + '/repair/prepare', {complaint: text, step: rep.ask.step, item: rep.ask.item});
      rep.ask = null;
      await refreshRepairs();
    } catch (x) { err(x.message); prep.disabled = false; }
    return;
  }
  if (send) {
    send.disabled = true;
    try { await post('/api/repairs/' + encodeURIComponent(send.dataset.repairsend) + '/send'); await refreshRepairs(); }
    catch (x) { err(x.message); send.disabled = false; }
    return;
  }
  if (cancel) {
    try { await post('/api/repairs/' + encodeURIComponent(cancel.dataset.repaircancel) + '/cancel'); await refreshRepairs(); } catch (x) { err(x.message); }
    return;
  }
  if (undo) {
    undo.disabled = true;
    try { await post('/api/repairs/' + encodeURIComponent(undo.dataset.repairundo) + '/undo'); say('Undone: the flow works as before the repair.'); await refreshRepairs(); }
    catch (x) { err(x.message, 'repairerr-' + undo.dataset.repairundo); undo.disabled = false; }
  }
});
async function markResult(rid, state, note) {
  await post('/api/results/' + encodeURIComponent(rid) + '/mark', note == null ? {state} : {state, note});
}
$('tabbody').addEventListener('click', async e => {
  if (current.tab !== 'results') return;
  const t = e.target;
  const set = t.closest('button[data-resset]'), pg = t.closest('[data-respage]'), m = t.closest('[data-resmark]'), open = t.closest('[data-resopen]');
  const no = t.closest('[data-resnoteopen]'), ns = t.closest('[data-resnotesave]'), nc = t.closest('[data-resnotecancel]');
  const keep = t.closest('[data-reskeep]'), bulk = t.closest('[data-resbulk]'), clear = t.closest('[data-resselclear]'), allseen = t.closest('[data-resallseen]');
  if (set) { resView[set.dataset.resset] = set.dataset.val; resView.page = 1; resSel.clear(); tab('results'); }
  if (pg) { resView.page = +pg.dataset.respage; tab('results'); window.scrollTo(0, 0); }
  if (m) { m.disabled = true; try { await markResult(m.dataset.resmark, m.dataset.state); } catch (err) { say(err.message); } tab('results'); }
  if (open) {
    // Opening a new result's link counts as having seen it.
    const row = open.closest('.res');
    if (row && row.classList.contains('new')) markResult(open.dataset.resopen, 'seen').then(() => setTimeout(() => tab('results'), 300)).catch(() => {});
  }
  if (no) { resultNote = no.dataset.resnoteopen; tab('results'); }
  if (nc) { resultNote = null; tab('results'); }
  if (ns) { try { await markResult(ns.dataset.resnotesave, ns.dataset.state, $('resnote').value); resultNote = null; } catch (err) { say(err.message); } tab('results'); }
  if (keep) {
    keep.disabled = true;
    try { const r = await post('/api/items/' + encodeURIComponent(keep.dataset.reskeep) + '/keep', {remember: !!keep.dataset.reslearn}); say(keep.dataset.reslearn ? 'Kept, and the mandate remembers it (Knowledge).' : 'Kept as a result.'); askWhy(r.attention); }
    catch (err) { say(err.message); }
    tab('results');
  }
  if (bulk || allseen) {
    const ids = allseen ? [...document.querySelectorAll('#tabbody [data-ressel]')].map(x => x.dataset.ressel) : [...resSel];
    try { const r = await post('/api/results/mark', {ids, state: allseen ? 'seen' : bulk.dataset.resbulk}); say(`Marked ${r.marked} result(s).`); resSel.clear(); }
    catch (err) { say(err.message); }
    tab('results');
  }
  if (clear) { resSel.clear(); tab('results'); }
});
document.addEventListener('click', async e => {
  const w = e.target.closest('[data-reswrong]'); if (!w) return;
  w.disabled = true;
  try { const r = await post('/api/results/' + encodeURIComponent(w.dataset.reswrong) + '/wrong'); say('Noted: Zetlyn judged this wrong. Say what is wrong and it gets repaired, with a test so it stays right.'); askWhy(r.attention); }
  catch (err) { say(err.message); w.disabled = false; return; }
  // A correction becomes a repair, and the repair's test keeps it right (2027-01-01).
  if (w.dataset.item) rep.ask = {mandate: current.mandate, step: null, item: w.dataset.item, text: `This result is wrong (“${w.dataset.title}”): `};
  if (current.view === 'mandate') { await tab(current.tab); const ta = document.getElementById('repairtext'); if (ta) { ta.focus(); ta.setSelectionRange(ta.value.length, ta.value.length); } }
});
document.addEventListener('click', async e => {
  const c = e.target.closest('[data-copydraft]'); if (!c) return;
  look('draft', 'copied a reply draft', current.mandate || '', c.dataset.copydraft);
  // What came of the draft (MILESTONE M2 2.2): used.
  post('/api/results/' + encodeURIComponent(c.dataset.copydraft.replace(/^draft-/, '')) + '/used', {how: 'copied'}).catch(() => {});
  try { await navigator.clipboard.writeText($(c.dataset.copydraft).textContent); say('Copied. Nothing was sent.'); } catch { say('Select the text and copy it.'); }
});
$('tabbody').addEventListener('change', e => {
  if (current.tab !== 'results') return;
  const t = e.target;
  if (t.matches('select[data-resset]')) { resView[t.dataset.resset] = t.value; resView.page = 1; tab('results'); }
  if (t.matches('[data-ressel]')) { t.checked ? resSel.add(t.dataset.ressel) : resSel.delete(t.dataset.ressel); tab('results'); }
  if (t.matches('[data-resselall]')) { document.querySelectorAll('[data-ressel]').forEach(x => t.checked ? resSel.add(x.dataset.ressel) : resSel.delete(x.dataset.ressel)); tab('results'); }
});
let resSearchTimer = null;
$('tabbody').addEventListener('input', e => {
  if (e.target.id !== 'ressearch') return;
  resView.q = e.target.value; resView.page = 1;
  clearTimeout(resSearchTimer);
  resSearchTimer = setTimeout(async () => {
    await tab('results');
    const box = $('ressearch');
    if (box) { box.focus(); box.setSelectionRange(box.value.length, box.value.length); }
  }, 250);
});

/* ---------- runs: every case of the flow, with its steps ---------- */
let runSel = null, runFilter = 'all', runBlock = null;
const RUN_STATUS = {running:'Running', waiting:'Waits for you', done:'Done', split:'Split', 'sorted out':'Sorted out', declined:'Not needed', failed:'Failed', late:'Late', stopped:'Stopped', retried:'Tried again', 'held back':'Held back'};
/// A step the never-alone gate held back: why, and "Allow this once" where you may.
function heldBox(i, blockName) {
  const h = i.data.held;
  return `<div class="box" style="max-width:none;border-color:var(--signal);margin-top:10px"><div class="overline">Held back · ${esc(blockName)}</div>
    <p style="margin:4px 0">Zetlyn did not do this step: ${esc(h.why)}.</p>
    ${h.effects && h.effects.length ? `<p class="k" style="margin:0">What the step does: ${esc(effectWords(h.effects))}.</p>` : ''}
    <div class="acts" style="margin-top:8px">${h.can_allow ? `<button class="small" data-allow="${esc(i.id)}" data-what="${esc(effectWords(h.effects))}">Allow this once</button><span class="k">for exactly this content; if it changes, it is held again</span>` : `<button class="small quiet" data-retry="${esc(i.id)}">Try again</button>`}</div></div>`;
}
document.addEventListener('click', async e => {
  const a = e.target.closest('[data-allow]'); if (!a) return;
  if (!confirm(`Allow this once? Zetlyn then does this step (it ${a.dataset.what}) for exactly this content, as a new attempt.`)) return;
  a.disabled = true;
  try { const r = await post('/api/items/' + encodeURIComponent(a.dataset.allow) + '/allow'); say('Allowed once: a new attempt runs.'); runSel = r.attempt; }
  catch (err) { say(err.message); a.disabled = false; return; }
  if (current.view === 'mandate') tab(current.tab);
});
function runTitle(i) {
  const d = i.data || {};
  const n = d.attempt ? ` · attempt ${d.attempt}` : '';
  if (i.kind === 'tick') return (d.by === 'you' ? 'Run now · by you' : 'Scheduled run') + n;
  return (d.title || d.subject || d.name || i.id) + n;
}
/// Cards you opened or closed (id → open); the others follow the defaults.
let runOpen = new Map(), runMore = new Set(), runSearch = '';
/// Outcomes in the order they matter to you, with their colour.
const RUN_GROUPS = [
  ['waiting', 'Waits for you', 'var(--signal)'], ['running', 'Running', 'var(--warn)'], ['failed', 'Failed', 'var(--bad)'], ['late', 'Late', 'var(--bad)'], ['held back', 'Held back', 'var(--signal)'],
  ['done', 'Kept', 'var(--good)'], ['sorted out', 'Sorted out', 'var(--muted)'], ['declined', 'Not needed', 'var(--muted)'], ['unanswered', 'Not answered', 'var(--muted)'], ['stopped', 'Stopped', 'var(--line-2)'], ['retried', 'Tried again', 'var(--line-2)'],
];
const groupOf = i => i.status === 'split' ? 'done' : i.status;
/// The last thing a step said about an item: the model's reason, a rule, a count.
function runReason(i) {
  const d = i.data || {};
  if (d.why) return d.why;
  const last = [...(i.history || [])].reverse().find(st => st.note);
  return last ? last.note : '';
}
/// What items cost: model calls, tokens, the model's seconds, and how long they took (first start
/// to last step).
function usage(items) {
  const u = {calls: 0, tin: 0, tout: 0, model: 0, start: Infinity, end: 0};
  for (const i of items) {
    u.start = Math.min(u.start, i.at * 1000);
    for (const st of i.history || []) {
      if (st.at) u.end = Math.max(u.end, st.at);
      for (const c of (st.debug && st.debug.calls) || []) { u.calls++; u.tin += c.tokens_in || 0; u.tout += c.tokens_out || 0; u.model += c.seconds || 0; }
    }
  }
  u.wall = u.end > u.start ? (u.end - u.start) / 1000 : 0;
  return u;
}
function dur(sec) {
  if (sec < 1) return Math.round(sec * 1000) + ' ms';
  if (sec < 60) return (sec < 10 ? sec.toFixed(1) : Math.round(sec)) + ' s';
  if (sec < 3600) return Math.floor(sec / 60) + ' min ' + String(Math.round(sec % 60)).padStart(2, '0') + ' s';
  return Math.floor(sec / 3600) + ' h ' + Math.round(sec % 3600 / 60) + ' min';
}
const num = n => n.toLocaleString(undefined);
function usageLine(u, wall = true) {
  const parts = [];
  if (wall && u.wall) parts.push(dur(u.wall));
  if (u.calls) parts.push(`${num(u.tin + u.tout)} tokens`, `${num(u.calls)} model call${u.calls > 1 ? 's' : ''} (${dur(u.model)})`);
  return parts.join(' · ');
}
/// Seconds as people say them: "3 h 40 min", "25 min", "0 min" (never below zero).
function hrs(secs) {
  const m = Math.max(0, Math.round((secs || 0) / 60)), h = Math.floor(m / 60);
  return h ? `${h} h ${m % 60} min` : `${m} min`;
}
function ago(t) {
  const s = Math.round(Date.now() / 1000 - t);
  if (s < 90) return 'just now';
  if (s < 3600) return Math.round(s / 60) + ' min ago';
  if (s < 86400) return Math.round(s / 3600) + ' h ago';
  return new Date(t * 1000).toLocaleDateString(undefined, {day:'numeric', month:'short'});
}
async function runsTab(body) {
  const id = current.mandate;
  const [items, f] = await Promise.all([get('/api/mandates/' + encodeURIComponent(id) + '/items'), get('/api/mandates/' + encodeURIComponent(id) + '/flow')]);
  CATALOGUE = Object.fromEntries(f.catalogue.map(b => [b.kind, b]));
  const blockKind = Object.fromEntries(f.segments.flatMap(s => s.blocks.map(b => [b.id, b.type])));
  // A step that uses a skill is named by its skill.
  const skillOf = Object.fromEntries(f.segments.flatMap(s => s.blocks.filter(b => b.type === 'skill').map(b => [b.id, (b.settings || {}).skill])));
  const name = blockId => skillOf[blockId] ? 'Skill: ' + skillOf[blockId] : blockName(blockKind[blockId] || blockId);
  const byId = Object.fromEntries(items.map(i => [i.id, i]));
  const byParent = {};
  for (const i of items) if (i.parent) (byParent[i.parent] = byParent[i.parent] || []).push(i);
  const below = i => (byParent[i.id] || []).flatMap(k => [k, ...below(k)]);
  const roots = items.filter(i => !i.parent || !byId[i.parent]).sort((a, b) => b.at - a.at);
  const fromMail = f.segments[0] && f.segments[0].input === 'mail';
  const q = runSearch.trim().toLowerCase();
  const byBlock = i => !runBlock || i.history.some(st => st.block === runBlock) || i.block === runBlock;
  const match = i => byBlock(i) && (runFilter === 'all' || groupOf(i) === runFilter) && (!q || (runTitle(i) + ' ' + runReason(i)).toLowerCase().includes(q));
  // What a run brought: its items (for a mail without split-off items, the mail itself).
  const things = r => { const b = below(r); return b.length ? b : (r.kind === 'tick' ? [] : [r]); };
  const all = roots.flatMap(things);
  const total = {};
  for (const i of all) total[groupOf(i)] = (total[groupOf(i)] || 0) + 1;
  // The summary: last run, next one, what came of everything.
  const ticks = items.filter(i => i.kind === 'tick');
  const last = roots[0];
  const mrow = (await get('/api/overview')).mandates[id] || {};
  const every = f.segments[0] && f.segments[0].input === 'tick' ? ((mrow.flow || {segments: [{}]}).segments[0].every_minutes || 360) : null;
  const keep = mrow.keep_runs_days;
  const lastTick = ticks.reduce((m, t) => Math.max(m, t.at), 0);
  const next = every && lastTick ? lastTick + every * 60 : null;
  const week = usage(items.filter(i => Date.now() / 1000 - i.at < 7 * 86400));
  const sumParts = RUN_GROUPS.filter(([k]) => total[k]).map(([k, label, c]) => `<span><i class="rdot" style="background:${c}"></i>${total[k]} ${esc(label.toLowerCase())}</span>`).join('');
  const summary = `<div class="rsum">
      <div><div class="overline">Last ${fromMail ? 'mail' : 'run'}</div><b>${last ? esc(ago(last.at)) : 'none yet'}</b></div>
      <div><div class="overline">Next</div><b>${fromMail ? 'checks mail every 5 min' : next ? esc(next * 1000 < Date.now() ? 'within a minute' : new Date(next * 1000).toLocaleString(undefined, {weekday:'short', hour:'2-digit', minute:'2-digit'})) : 'when you start it'}</b></div>
      <div style="flex:2"><div class="overline">So far</div><div class="rparts">${sumParts || '<span class="k">nothing yet</span>'}</div></div>
      ${week.calls ? `<div title="${esc(num(week.tin))} tokens in, ${esc(num(week.tout))} out"><div class="overline">Last 7 days</div><b>${esc(num(week.tin + week.tout))} tokens</b><div class="k">${esc(num(week.calls))} model calls · ${esc(dur(week.model))} of model time</div></div>` : ''}
      <div class="acts" style="margin:0">${f.segments.length ? '<button class="small" data-runnow="1">Run now</button>' : ''}${items.some(i => !['running', 'waiting'].includes(i.status)) ? '<button class="small quiet" data-rundelall="1">Delete finished</button>' : ''}</div>
      <div class="k" style="flex-basis:100%;margin-top:-8px">${keep ? `Finished runs leave this list after ${keep} days; results stay.` : 'Finished runs stay in this list until you delete them.'} <a href="/mandates/${esc(id)}/settings" data-go="/mandates/${esc(id)}/settings">Change</a></div></div>`;
  const chips = [['all', 'All', null], ...RUN_GROUPS.filter(([k]) => total[k])].map(([k, label]) => `<button class="small ${runFilter === k ? '' : 'quiet'}" data-runfilter="${esc(k)}">${esc(label)}${k === 'all' ? '' : ' ' + total[k]}</button>`).join('');
  // One card per run (a schedule run, a mail): its counts, a bar, its items by outcome.
  const first = roots.find(r => things(r).length);
  const cards = roots.map(r => {
    const t = things(r);
    const shown = t.filter(match);
    if ((q || runFilter !== 'all' || runBlock) && !shown.length && !match(r)) return '';
    const counts = {};
    for (const i of t) counts[groupOf(i)] = (counts[groupOf(i)] || 0) + 1;
    const when = new Date(r.at * 1000).toLocaleString(undefined, {day:'numeric', month:'short', hour:'2-digit', minute:'2-digit'});
    const head = r.kind === 'tick' ? runTitle(r) : (fromMail ? (r.data.sender_name || r.data.sender || 'Mail') : runTitle(r));
    const fresh = t.filter(i => !(i.data && i.data.attempt) && i.parent === r.id).length;
    const sub = r.kind === 'tick' ? (r.data.found != null ? `${r.data.found} found · ${fresh} new` : '') : (fromMail ? r.data.subject || '' : '');
    const rootState = ['running', 'waiting', 'failed', 'late', 'stopped', 'held back'].includes(r.status) ? `<span class="state ${r.status === 'waiting' ? 'you' : ''}">${esc(RUN_STATUS[r.status] || r.status)}</span>` : '';
    // A mail that split off nothing (yet): one line with its state and the last word on it.
    if (r.kind !== 'tick' && !below(r).length) {
      return `<div class="rcard"><div class="rhead ${runSel === r.id ? 'on' : ''}" data-run="${esc(r.id)}"><span class="rcaret"></span>
        <div style="flex:1;min-width:0"><b>${esc(head)}</b> <span class="k">· ${esc(when)}</span>${sub ? `<div class="k" style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap">${esc(sub)}</div>` : ''}${runReason(r) ? `<div class="k">${esc(runReason(r))}</div>` : ''}</div>
        <span class="state ${r.status === 'waiting' ? 'you' : ''}">${esc(RUN_STATUS[r.status] || r.status)}</span></div></div>`;
    }
    // A run that brought nothing new is one quiet line.
    if (!t.length && !rootState) {
      return {quiet: true, html: `<b>${esc(head)}</b> · ${esc(when)} · ${r.data.found != null ? esc(r.data.found + ' found · ') : ''}nothing new`, id: r.id};
    }
    const open = !!(q || runFilter !== 'all') || (runOpen.has(r.id) ? runOpen.get(r.id) : (r === first || (runSel && t.some(i => i.id === runSel)) || t.some(i => i.status === 'waiting')));
    const bar = RUN_GROUPS.filter(([k]) => counts[k]).map(([k, , c]) => `<i style="flex:${counts[k]};background:${c}" title="${counts[k]} ${esc(k)}"></i>`).join('');
    const line = RUN_GROUPS.filter(([k]) => counts[k]).map(([k, label]) => `${counts[k]} ${esc(label.toLowerCase())}`).join(' · ');
    const groups = !open ? '' : RUN_GROUPS.map(([k, label, c]) => {
      const g = shown.filter(i => groupOf(i) === k);
      if (!g.length) return '';
      const key = r.id + '|' + k, many = g.length > 12 && !runMore.has(key);
      const again = ['failed', 'late', 'stopped'].includes(k) ? ` <button class="small quiet" style="min-height:0;padding:2px 8px;margin-left:8px" data-retryall="${esc(g.map(i => i.id).join(' '))}">Try ${g.length > 1 ? 'all ' + g.length : 'it'} again</button>` : '';
      return `<div class="rgroup"><div class="overline" style="color:${c}">${esc(label)} · ${g.length}${again}</div>${(many ? g.slice(0, 10) : g).map(i => `<div class="ritem ${runSel === i.id ? 'on' : ''}" data-run="${esc(i.id)}"><div>${esc(runTitle(i))}</div>${runReason(i) ? `<div class="k">${esc(runReason(i))}</div>` : ''}</div>`).join('')}${many ? `<button class="small quiet" data-runmore="${esc(key)}" style="margin-top:6px">Show all ${g.length}</button>` : ''}</div>`;
    }).join('');
    return `<div class="rcard ${open ? 'open' : ''}" data-open="${open ? 1 : 0}">
      <div class="rhead" data-runcard="${esc(r.id)}"><span class="rcaret">${open ? '▾' : '▸'}</span>
        <div style="flex:1;min-width:0"><b>${esc(head)}</b> <span class="k" style="white-space:nowrap">· ${esc(when)}</span>${sub ? `<div class="k" style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap">${esc(sub)}</div>` : ''}</div>
        ${rootState}<div class="k" style="text-align:right;max-width:46%">${line}${(u => usageLine(u) ? `<div title="${esc(num(u.tin))} tokens in, ${esc(num(u.tout))} out">${esc(usageLine(u))}</div>` : '')(usage([r, ...below(r)]))}</div><button class="small quiet" data-run="${esc(r.id)}" title="Its steps">Steps</button></div>
      ${bar ? `<div class="rbar">${bar}</div>` : ''}${groups}</div>`;
  }).filter(Boolean).reduce((out, c) => {
    // Runs in a row that brought nothing new: one line, the newest, with how many more.
    const prev = out[out.length - 1];
    if (c.quiet && prev && prev.quiet) { prev.more = (prev.more || 0) + 1; return out; }
    out.push(c);
    return out;
  }, []).map(c => !c.quiet ? c : `<div class="rquiet" data-run="${esc(c.id)}">${c.html}${c.more ? ` <span class="k">(and ${c.more} more run${c.more > 1 ? 's' : ''} before it with nothing new)</span>` : ''}</div>`);
  const sel = items.find(i => i.id === runSel);
  const detail = sel ? runDetail(sel, items, name) : '<div class="k" style="padding:14px">Click an item or "Steps" to see its steps, with exactly what went into each block and what came out.</div>';
  body.innerHTML = `<div id="repairbox">${repairHtml()}</div>` + summary + `<div class="acts" style="margin:12px 0">${runBlock ? `<button class="small" data-runblock="">Block: ${esc(name(runBlock))} ×</button>` : ''}${chips}<span style="flex:1"></span><input class="field" id="runsearch" placeholder="Search titles and reasons" value="${esc(runSearch)}" style="max-width:260px;min-height:0;padding:6px 10px"></div>
    <div class="fwrap" style="grid-template-columns:minmax(0,1.3fr) minmax(0,1fr)"><div>${cards.length ? cards.join('') : '<p>No runs here.</p>'}</div>
    <aside class="fpanel">${detail}</aside></div>`;
  refreshRepairs();
}
function runDetail(i, items, name) {
  const parent = items.find(x => x.id === i.parent);
  const kids = items.filter(x => x.parent === i.id);
  let prev = i.at * 1000;
  const steps = i.history.map(st => {
    const took = st.at && st.at >= prev ? (st.at - prev) / 1000 : 0;
    if (st.at) prev = st.at;
    const calls = (st.debug && st.debug.calls) || [];
    const what = st.outcome < 0 ? esc(st.note) : `${esc(['passed', 'sorted out', 'split', 'failed', 'asks you'][st.outcome] || '')}${st.note ? ' · ' + esc(st.note) : ''}`;
    const cu = usage([{at: 0, history: [st]}]);
    const cost = [took && st.outcome >= 0 ? 'took ' + dur(took) : '', cu.calls ? `${num(cu.tin + cu.tout)} tokens` : ''].filter(Boolean).join(' · ');
    return `<details class="run"><summary><b>${esc(name(st.block))}</b> <span class="k">· ${st.at ? esc(new Date(st.at).toLocaleTimeString(undefined, {timeStyle:'medium'})) : ''}${cost ? ' · ' + esc(cost) : ''}</span><div class="k">${what}</div></summary>
      ${st.input && st.input !== null ? `<div class="k" style="margin-top:6px">Input</div><pre>${pretty(st.input)}</pre>` : ''}
      ${st.output && Object.keys(st.output || {}).length ? `<div class="k">Output</div><pre>${pretty(st.output)}</pre>` : ''}
      ${calls.map((c, n) => renderCall(c, n)).join('')}
      <div class="acts" style="margin-top:6px"><button class="small quiet" data-repairask="${esc(st.block)}" data-item="${esc(i.id)}">Something wrong with this step?</button></div></details>`;
  }).join('');
  return `<div class="overline">${esc(i.kind)} · ${esc(RUN_STATUS[i.status] || i.status)}</div>
    <h2 style="margin:4px 0 6px">${esc(runTitle(i))}</h2>
    <div class="k">Case <code>${esc(i.id)}</code>${parent ? ` · split off from <a href="#" data-run="${esc(parent.id)}">${esc(runTitle(parent))}</a>` : ''}</div>
    ${i.data && i.data.retried_as ? `<div class="k" style="margin-top:4px">Tried again: <a href="#" data-run="${esc(i.data.retried_as)}">the next attempt</a></div>` : ''}
    ${(items.find(x => x.data && x.data.retried_as === i.id)) ? `<div class="k" style="margin-top:4px">Previous attempt: <a href="#" data-run="${esc(items.find(x => x.data && x.data.retried_as === i.id).id)}">${esc(runTitle(items.find(x => x.data && x.data.retried_as === i.id)))}</a></div>` : ''}
    ${kids.length ? `<div class="k" style="margin-top:4px">Split into: ${kids.map(k => `<a href="#" data-run="${esc(k.id)}">${esc(runTitle(k))}</a>`).join(', ')}</div>` : ''}
    ${i.status === 'running' && i.block ? `<p class="k">Now at: <b>${esc(name(i.block))}</b></p>` : ''}
    ${(look('run', runTitle(i), current.mandate, i.id), '')}
    ${i.status === 'held back' && i.data.held ? heldBox(i, name(i.data.held.block)) : ''}
    ${(u => usageLine(u) ? `<div class="k" style="margin-top:4px">This one: ${esc(usageLine(u))}${kids.length ? ` · with what it split off: ${esc(usageLine(usage([i, ...items.filter(x => x.parent === i.id)])))}` : ''}</div>` : '')(usage([i]))}
    <div class="acts" style="margin-top:10px">
      ${i.status === 'waiting' ? `<button class="small" data-go="/mandates/${esc(current.mandate)}/waiting">Answer it</button>` : ''}
      ${['failed', 'late', 'stopped'].includes(i.status) ? `<button class="small" data-retry="${esc(i.id)}">Try again</button>` : ''}
      ${['running', 'waiting'].includes(i.status) ? `<button class="small danger" data-runstop="${esc(i.id)}">Stop this run</button>` : `<button class="small quiet" data-rundel="${esc(i.id)}">Delete from the list</button>`}
      ${i.parent ? '' : `<button class="small quiet" data-repairask="" data-item="${esc(i.id)}">Something wrong?</button>`}
      <span class="err" id="runerr"></span></div>
    <h3 style="margin:16px 0 6px;font-size:14px">Steps</h3>${steps || '<p class="k">No step yet.</p>'}
    <details style="margin-top:12px"><summary class="k">The run’s data now</summary><pre>${pretty(i.data)}</pre></details>`;
}
$('tabbody').addEventListener('click', async e => {
  const rn = e.target.closest('[data-runnow]');
  if (rn) {
    rn.disabled = true;
    try { const r = await post('/api/mandates/' + encodeURIComponent(current.mandate) + '/run' + (rn.dataset.process ? '?process=' + encodeURIComponent(rn.dataset.process) : '')); say(r.note); runFilter = 'all'; setTimeout(() => go('/mandates/' + encodeURIComponent(current.mandate) + '/runs'), 400); }
    catch (err) { say(err.message); rn.disabled = false; }
    return;
  }
  const stop = e.target.closest('[data-runstop]'), del = e.target.closest('[data-rundel]'), delall = e.target.closest('[data-rundelall]');
  if (stop && confirm('Stop this run? It ends at once, and so does what it split off that is still going.')) {
    try { const r = await post('/api/items/' + encodeURIComponent(stop.dataset.runstop) + '/stop'); say(`Stopped ${r.stopped} run(s).`); tab('runs'); } catch (err) { $('runerr').textContent = err.message; }
    return;
  }
  if (del && confirm('Delete this run from the list, with what it split off? The log keeps it; documents it kept stay.')) {
    try { const r = await post('/api/mandates/' + encodeURIComponent(current.mandate) + '/runs/delete', {ids: [del.dataset.rundel]}); say(`Deleted ${r.deleted} run(s) from the list.`); runSel = null; history.replaceState({}, '', '/mandates/' + encodeURIComponent(current.mandate) + '/runs'); tab('runs'); } catch (err) { $('runerr').textContent = err.message; }
    return;
  }
  if (delall && confirm('Delete every finished run from the list? Runs still going stay. The log keeps them; documents stay.')) {
    try { const r = await post('/api/mandates/' + encodeURIComponent(current.mandate) + '/runs/delete', {ids: []}); say(`Deleted ${r.deleted} run(s) from the list.`); runSel = null; tab('runs'); } catch (err) { say(err.message); }
    return;
  }
  const rb = e.target.closest('[data-runblock]');
  if (rb) { runBlock = null; tab('runs'); return; }
  const card = e.target.closest('[data-runcard]'), more = e.target.closest('[data-runmore]');
  if (more) { runMore.add(more.dataset.runmore); tab('runs'); return; }
  if (card && !e.target.closest('[data-run]')) {
    runOpen.set(card.dataset.runcard, card.parentElement.dataset.open !== '1');
    tab('runs'); return;
  }
  const r = e.target.closest('[data-run]'), fl = e.target.closest('[data-runfilter]');
  if (r) { e.preventDefault(); runSel = r.dataset.run; history.replaceState({}, '', '/mandates/' + encodeURIComponent(current.mandate) + '/runs/' + encodeURIComponent(runSel)); tab('runs'); }
  if (fl) { runFilter = fl.dataset.runfilter; tab('runs'); }
});

let runSearchTimer = null;
$('tabbody').addEventListener('input', e => {
  if (e.target.id !== 'runsearch') return;
  runSearch = e.target.value;
  clearTimeout(runSearchTimer);
  runSearchTimer = setTimeout(async () => {
    await tab('runs');
    const box = $('runsearch');
    if (box) { box.focus(); box.setSelectionRange(box.value.length, box.value.length); }
  }, 250);
});

