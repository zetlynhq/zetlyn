/* ---------- the demo: dinner with three friends, agent to agent ---------- */
const reduced = () => matchMedia('(prefers-reduced-motion: reduce)').matches;
const pause = ms => new Promise(r => setTimeout(r, reduced() ? 0 : ms));
/// Restore Zetlyn from a backup (founder, 2026-12-28): this Zetlyn is replaced by it, as it starts
/// again; what is newer than the backup is lost, which is wanted. Reachable before a model.
async function restorePage() {
  show('calm');
  crumbs([{label: 'Restore from a backup', go: ''}], 'a hand-off or a setting');
  const box = $('calmbody');
  box.innerHTML = `<div class="overline">Your backup</div><h1 style="margin:4px 0 8px">Restore Zetlyn from a backup</h1>
    <p class="lead" style="margin-top:0;max-width:760px">This Zetlyn is replaced by the backup: everything is exactly as it was when the backup was made. What is newer than the backup is lost.</p>
    <div class="setrow line" style="max-width:820px"><div style="flex:1"><b>The backup file</b><p class="acts" style="margin-top:8px"><input id="rsfile" class="mini" style="flex:1;min-width:300px" placeholder="/Volumes/Backup/Zetlyn/zetlyn-backup-….zbk"><button class="small quiet" type="button" id="rspick">Choose…</button></p>
      <b style="display:block;margin-top:12px">Your recovery key</b><div class="k">The one Zetlyn showed you once. Case, spaces and dashes do not matter.</div><p class="acts" style="margin-top:8px"><input id="rskey" class="mini" style="flex:1;min-width:300px" autocomplete="off"></p>
      <label style="display:flex;gap:8px;align-items:flex-start;margin-top:12px"><input type="checkbox" id="rsok"><span>Yes, replace this Zetlyn. What is newer than the backup is lost.</span></label>
      <p class="acts" style="margin-top:12px"><button class="small" type="button" id="rsgo" disabled>Restore</button><button class="small quiet" type="button" data-go="/settings/backups">Not now</button></p><div class="k" id="rsmsg" style="margin-top:8px"></div></div></div>`;
  $('rspick').onclick = async () => { try { const r = await post('/api/pick', {kind: 'file'}); if (r.path) $('rsfile').value = r.path; } catch (e) { say(e.message); } };
  $('rsok').onchange = () => { $('rsgo').disabled = !$('rsok').checked; };
  $('rsgo').onclick = async () => {
    $('rsgo').disabled = true; $('rsmsg').textContent = 'Reading and checking the backup…';
    try {
      const r = await post('/api/backup/restore', {file: $('rsfile').value, key: $('rskey').value, replace: true});
      $('rskey').value = '';
      if (!r.restarts) { $('rsmsg').textContent = 'Checked. Zetlyn has stopped: start it again in this folder, and it starts as the backup.'; return; }
      $('rsmsg').textContent = 'Checked. Zetlyn starts again as the backup…';
      await new Promise(res => setTimeout(res, 4000));
      for (let i = 0; i < 90; i++) { try { await get('/api/overview'); location.href = '/'; return; } catch { await new Promise(res => setTimeout(res, 2000)); } }
      $('rsmsg').textContent = 'Zetlyn has not come back yet: open it again.';
    } catch (e) { $('rsmsg').textContent = e.message; $('rsgo').disabled = !$('rsok').checked; }
  };
}
async function demoPage() {
  show('calm');
  crumbs([{label: 'Today', go: '/'}, {label: 'Demo: dinner with friends', go: ''}], 'a hand-off or a setting');
  const box = $('calmbody');
  const today = new Date(); today.setHours(12, 0, 0, 0);
  const days = [...Array(7)].map((_, i) => { const d = new Date(today); d.setDate(d.getDate() + i + 1); return d; });
  const iso = d => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
  const nice = s => new Date(s + 'T12:00').toLocaleDateString(undefined, {weekday: 'long', day: 'numeric', month: 'long'});
  box.innerHTML = `<div class="overline">Demo · fictional people, real agents</div><h1 style="margin:4px 0 8px">Dinner with three friends</h1>
    <p class="lead" style="margin-top:0;max-width:760px">Anna, Peter and Maria want to have dinner with you. Each has a personal agent. Yours agrees a date and a place with theirs: in signed A2A messages, each saying only what is needed. Nothing goes out without your OK.</p>
    <div class="grid" style="grid-template-columns:repeat(3,minmax(0,1fr));margin-top:10px">${['Anna', 'Peter', 'Maria'].map(n => `<div class="card"><div class="overline">Demo friend</div><b style="font-size:18px">${n}</b><div class="k">Their own agent, own key, own rules. What they tell it stays with it.</div></div>`).join('')}</div>
    <h3 class="seth">Which evenings suit you?</h3><p class="k" style="margin-top:0">Only for the demo. Zetlyn compares them here; they are not sent to anyone.</p>
    <div class="acts viewchips" id="dmdays">${days.map(d => `<button class="vchip ${[5, 6].includes(d.getDay()) ? 'on' : ''}" data-dmday="${iso(d)}">${d.toLocaleDateString(undefined, {weekday: 'short', day: 'numeric'})}</button>`).join('')}</div>
    <p class="acts" style="margin-top:14px"><button id="dmgo">Let my agent arrange it</button></p>
    <div id="dmlog"></div><div id="dmresult"></div>`;
  box.querySelectorAll('[data-dmday]').forEach(b => b.onclick = () => b.classList.toggle('on'));
  $('dmgo').onclick = async () => {
    const evenings = [...box.querySelectorAll('[data-dmday].on')].map(b => b.dataset.dmday);
    $('dmgo').disabled = true;
    $('dmlog').innerHTML = `<h3 class="seth">Between the agents</h3><div class="k" id="dmwait">Your agent connects to theirs (signed cards, keys compared)…</div>`;
    let plan;
    try { plan = await post('/api/demo/plan', {evenings}); } catch (err) { $('dmlog').innerHTML = '<p class="err">' + esc(err.message) + '</p>'; $('dmgo').disabled = false; return; }
    $('dmwait').remove();
    for (const m of plan.messages) {
      $('dmlog').insertAdjacentHTML('beforeend', `<div class="dmmsg out"><span class="k">Your agent → ${esc(m.to)}</span><div>${esc(m.asked)}</div></div>`);
      await pause(450);
      $('dmlog').insertAdjacentHTML('beforeend', `<div class="dmmsg in"><span class="k">${esc(m.to)} → your agent · signed</span><div>${esc(m.answer)}</div></div>`);
      await pause(450);
    }
    if (!plan.day) {
      $('dmresult').innerHTML = `<div class="box" style="max-width:none;margin-top:16px"><b>No evening suits everyone.</b> <span class="k">Choose more evenings, or Zetlyn would ask about the week after (in real life).</span></div>`;
      $('dmgo').disabled = false; return;
    }
    $('dmresult').innerHTML = `<div class="need calm" style="margin-top:18px;border-left:4px solid var(--signal)"><div style="flex:1"><div class="overline" style="color:var(--signal)">Needs you · your OK</div>
      <b style="font-size:18px">${esc(nice(plan.day))}, ${esc(plan.time)} suits everyone.</b>
      <div class="k" style="margin-top:4px">${plan.criteria.map(esc).join(' · ')}</div>
      <div style="margin-top:10px">${plan.places.map((p, i) => `<label class="opt" style="margin:4px 0"><input type="radio" name="dmplace" value="${esc(p.name)}" ${i ? '' : 'checked'}><span><b>${esc(p.name)}</b> <span class="k">· about ${p.price} € · ${esc(p.what)} · a made-up place</span></span></label>`).join('')}</div>
      <p class="acts" style="margin:10px 0 0"><button id="dminvite">Send the invitations</button><span class="k">Goes only to the three demo agents. Nothing is booked.</span></p></div></div>`;
    $('dminvite').onclick = async () => {
      $('dminvite').disabled = true;
      const place = (box.querySelector('[name=dmplace]:checked') || {}).value;
      let r;
      try { r = await post('/api/demo/invite', {day: nice(plan.day), time: plan.time, place}); } catch (err) { say(err.message); $('dminvite').disabled = false; return; }
      for (const a of r.answers) { $('dmlog').insertAdjacentHTML('beforeend', `<div class="dmmsg in"><span class="k">${esc(a.who)}'s agent → your agent · signed</span><div>${esc(a.answer)}</div></div>`); await pause(300); }
      $('dmresult').innerHTML = `<div class="good" style="margin-top:18px"><b>Everyone accepted: ${esc(nice(plan.day))}, ${esc(plan.time)}, ${esc(place)}.</b> In real life this would now sit in Taken care of; nothing more needs you.</div>
        <h3 class="seth">What happened underneath</h3>
        <div class="matter">
          <div><div class="k">Messages</div><div>${plan.messages.length + r.answers.length * 2} signed A2A messages (JSON-RPC <code>SendMessage</code>), each checked against the sender's key from its signed card.</div></div>
          <div><div class="k">What stayed private</div><div>${plan.kept.map(esc).join('<br>')}</div></div>
          <div><div class="k">Who decided</div><div>Your agent arranged; only you sent the invitations. Every step is in the signed log.</div></div>
          <div><div class="k">Where it ran</div><div>On this computer: your agent, the three demo agents, the log. Nothing went to a cloud.</div></div>
        </div>
        <p class="acts" style="margin-top:14px"><button class="small quiet" data-go="/activity?who=agents">See it in Activity</button><button class="small quiet" data-go="/settings/agent">Your agent</button><button class="small quiet" id="dmend">End the demo</button><button class="small" data-go="${modelSet ? '/start/promises' : '/setup'}">${modelSet ? 'Next: what Zetlyn promises' : 'Next: set up the model'}</button></p>`;
      try { await post('/api/onboarding/step', {step: 'demo', outcome: 'done'}); } catch {}
      $('dmend').onclick = async () => { try { await post('/api/demo/end'); say('Demo ended: the demo agents are disconnected; what passed stays in the record.'); } catch (err) { say(err.message); } };
    };
  };
}

/* ---------- What I could take off your hands: the archive (2026-12-27) ---------- */
let ARTIMER = null;
const dayMinus = (d, n) => { const x = new Date(d + 'T12:00'); x.setDate(x.getDate() - n); return x.toISOString().slice(0, 10); };
const arDay = d => d ? new Date(d + 'T12:00').toLocaleDateString(undefined, {day: 'numeric', month: 'short', year: 'numeric'}) : '';
const arDays = d => d ? Math.round((new Date(d + 'T12:00') - new Date()) / 86400000) : null;
const arIn = d => { if (!d) return ''; const n = Math.round((new Date(d + 'T12:00') - new Date()) / 86400000); return n < 0 ? `${-n} days ago` : n === 0 ? 'today' : n === 1 ? 'tomorrow' : n < 60 ? `in ${n} days` : n < 730 ? `in ${Math.round(n / 30)} months` : `in ${Math.round(n / 365)} years`; };
async function archivePage(which) {
  show('calm');
  clearTimeout(ARTIMER);
  crumbs(which === 'decisions' ? [{label: 'Today', go: '/'}, {label: 'From your mail', go: '/archive'}, {label: 'Decisions', go: ''}] : [{label: 'Today', go: '/'}, {label: 'From your mail', go: ''}], 'a hand-off or a setting');
  const box = $('calmbody');
  if (which === 'decisions') return archiveDecisions(box);
  let st, sug;
  try { [st, sug] = await Promise.all([get('/api/archive'), get('/api/archive/suggestions')]); } catch (e) { box.innerHTML = `<p class="err">${esc(e.message)}</p>`; return; }
  const s = st.status, read = st.findings;
  const pct = s.left != null && s.read + s.left > 0 ? Math.round(100 * s.read / (s.read + s.left)) : null;
  const state = s.running
    ? `<div class="grow"><b>${s.paused ? 'Pausing…' : s.waiting ? 'Waiting' : `Reading ${esc(s.source || '…')}${s.part === 'older' ? ' · older mail' : s.part ? ' · the last 24 months' : ''}`}</b>${s.waiting ? ` <span class="k">· ${esc(s.waiting)}</span>` : ''} <span class="k">· ${s.read} read${s.left != null ? ` · ${s.left} left` : ''}${s.failed ? ` · ${s.failed} could not be read` : ''}</span>${pct != null ? `<div class="ar-bar"><i style="width:${pct}%"></i></div>` : ''}</div><button class="small quiet" id="arpause">Pause</button>`
    : read
      ? `<div class="grow"><b>${read} mails and documents read</b> <span class="k">· ${st.obligations} obligations, ${st.bills} bills, ${st.requests} requests found${st.errors ? ` · ${st.errors} could not be read` : ''}${s.note ? ' · stopped: ' + esc(s.note) : ''}</span></div><button class="small" id="arstart">Read what is new</button>`
      : `<div class="grow"><b>Read your mail archive once</b><div class="k">Every mail of your mail connections, here on this computer: nothing is sent, moved or changed, and new mail keeps its own rules. It can take a few nights for a large mailbox; you can pause it.</div></div><button id="arstart">Read my mail archive</button>`;
  const drop = `<div class="ar-drop" id="ardrop"><div class="grow"><b>Add documents: contracts, policies, bills, letters</b><div class="k">PDFs or photos, dropped here or chosen. Read once on this computer, the same way as your mail${st.documents ? ` · ${st.documents} added so far` : ''}.</div><div class="k" id="armsg"></div></div><label class="btn small" for="arfiles">Choose files…</label><input type="file" id="arfiles" multiple accept="application/pdf,image/png,image/jpeg,image/tiff" hidden></div>`;
  const date = d => `<div class="ar-date"><div class="top"><span>${esc(d.kind)}</span><span class="${d.deadline && arDays(d.deadline) >= 0 && arDays(d.deadline) <= 30 ? 'soon' : ''}">${d.deadline ? 'notice ' + esc(arIn(d.deadline)) : d.next ? esc(arIn(d.next)) : ''}</span></div>
    <b>${esc(d.title)}</b>
    <div>${d.missed ? `Renews ${esc(arDay(d.next))}: the notice for it ended ${esc(arDay(d.missed))}` : d.deadline ? `Last day for notice: ${esc(arDay(d.deadline))} <span class="k">· renews ${esc(arDay(d.next))}</span>` : d.next ? `Next: ${esc(arDay(d.next))}` : 'No date found'}</div>
    ${d.missed ? `<div>Next chance to end it: ${esc(arDay(d.deadline))}</div>` : ''}
    <div class="k">${[d.amount != null ? `${Number.isInteger(d.amount) ? d.amount : d.amount.toFixed(2)} ${d.currency || ''}${d.period === 'monthly' ? ' a month' : d.period === 'yearly' ? ' a year' : ''}` : '', d.notice ? d.notice + ' notice' : '', d.every ? (d.term_assumed ? 'renews ' + d.every.replace('every ', 'for ') + ' (assumed)' : 'renews ' + d.every.replace('every ', 'for ')) : ''].filter(Boolean).map(esc).join(' · ')}</div>
    <div class="k">Found in ${d.found_in} ${d.found_in === 1 ? 'mail or document' : 'mails and documents'}${sureMark({sure: d.sure, passage: '', why: d.sure === 'unsure' ? 'A value below is not found as written, or the renewal term is assumed.' : ''})}</div>
    ${(d.disagree || []).map(x => `<div class="gd-doubt" style="margin:6px 0"><b>Two sources disagree · ${esc(x.label)}:</b> ${x.options.map(o => `${esc(o.label)} <span class="k">(“${esc(o.source.title)}”)</span>`).join(' or ')}<div class="acts" style="margin:6px 0 0">${pickButtons(d.key, x.field, x.options)}</div></div>`).join('')}
    ${(d.against_you || []).map(x => `<div class="srcline you">${esc(x)}</div>`).join('')}
    ${[['end', 'Date'], ['notice', 'Notice'], ['amount', 'Amount']].filter(([k]) => d.sources && d.sources[k]).map(([k, label]) => { const x = d.sources[k]; const go = '/source?' + new URLSearchParams({archive: x.key, mark: x.passage || ''}); return `<div class="srcline"><b>${label}</b>${sureMark(x)} ${x.passage ? `<q>${esc(x.passage)}</q>` : `<span class="you">${esc(x.why || '')}</span>`} <a href="${esc(go)}" data-go="${esc(go)}">Open</a></div>`; }).join('')}
    <p class="acts" style="margin:6px 0 0"><button class="small" data-ardo="${esc(d.key)}" data-arwhat="watch">Watch this</button><button class="small quiet" data-ardo="${esc(d.key)}" data-arwhat="not_mine">Not mine</button></p></div>`;
  const offer = o => `<div class="ar-row"><div class="what"><b>${esc(o.seen)}</b><div class="k">${esc(o.detail)}</div></div><div class="words">“${esc(o.words)}”</div>
    <div class="acts" style="margin:0"><button class="small" data-arhand="${esc(o.key)}" data-arwords="${esc(o.words)}">Hand over</button><button class="small quiet" data-ardo="${esc(o.key)}" data-arwhat="not_now">Not now</button></div></div>`;
  const open = o => `<div class="ar-row"><div class="what"><b>${esc(o.title)}</b><div class="k">${o.kind === 'promise' ? `You promised${o.from ? ' ' + esc(o.from) : ''}` : esc(o.from || (o.kind === 'document' ? 'a document you added' : ''))} · ${esc(new Date(o.at * 1000).toLocaleDateString(undefined, {day: 'numeric', month: 'short'}))}${o.by ? ` · ${o.kind === 'promise' ? 'by' : 'answer by'} ${esc(arDay(o.by))}` : ''}</div></div>
    <div class="acts" style="margin:0"><button class="small" data-ardo="${esc(o.key)}" data-arwhat="track" title="${o.kind === 'promise' ? 'Into Your world as your promise; closed when your mail shows it done or you say so' : 'Into Your world as something you promised; closed when you reply or say so'}">Keep track</button><button class="small quiet" data-ardo="${esc(o.key)}" data-arwhat="done">Done already</button></div></div>`;
  const nothing = read && !s.running && !sug.dates.length && !sug.offers.length && !sug.open.length;
  box.innerHTML = `<div class="overline">From your mail · read once, on this computer</div>
    <h1>What I could take off your hands</h1>
    <p class="lead" style="margin-top:0;max-width:800px">Dates you are bound to, work that comes again and again, what still waits for you: only what changes something. Nothing is sent or changed, and old mail is never acted on.</p>
    <div class="ar-drop" style="border-style:solid">${state}</div>
    ${drop}
    ${sug.dates.length ? `<h2 style="margin-top:32px">Dates that would otherwise surprise you</h2><p class="k" style="margin:0">Watched ones go into Ahead, with the last day for notice.</p><div class="ar-dates">${sug.dates.map(date).join('')}</div>` : ''}
    ${sug.offers.length ? `<h2 style="margin-top:32px">What I could take over</h2><p class="k" style="margin:0">Work that comes again and again. Handed over, it becomes a mandate you see and change.</p><div class="ar-rows">${sug.offers.map(offer).join('')}</div>` : ''}
    ${sug.open.length ? `<h2 style="margin-top:32px">Still open</h2><p class="k" style="margin:0">Asked of you, or promised by you, in the last 60 days; what your sent mail already answered is left out.</p><div class="ar-rows">${sug.open.map(open).join('')}</div>` : ''}
    ${nothing ? '<p class="k" style="margin-top:24px">Nothing that needs you came up. When new documents or mail come, read again.</p>' : ''}
    ${read ? `<h2 style="margin-top:32px">Ask about your mail</h2><form class="askbox" id="araskf" style="margin-top:10px"><label for="arask" style="position:absolute;width:1px;height:1px;overflow:hidden">Ask about your mail</label><input class="field" id="arask" placeholder="When does my home insurance renew?" autocomplete="off"><button>Ask</button></form><div id="aranswer"></div><p class="k" style="margin:6px 0 0">Answered by the model on this computer, from the mails and documents read here.</p>` : ''}
    <p class="acts" style="margin-top:32px;justify-content:space-between"><span class="k">Each decision can be changed or undone.</span><a href="/archive/decisions" data-go="/archive/decisions">Decisions ›</a></p>`;
  if ($('arstart')) $('arstart').onclick = async () => { try { await post('/api/archive/start'); } catch (e) { say(e.message); } archivePage(); };
  if ($('arpause')) $('arpause').onclick = async () => { await post('/api/archive/pause'); archivePage(); };
  const dz = $('ardrop');
  const upload = async files => {
    const list = [...files];
    let added = 0, known = 0;
    for (const [i, f] of list.entries()) {
      $('armsg').textContent = `Adding ${i + 1} of ${list.length}: ${f.name}…`;
      try {
        const r = await fetch('/api/archive/documents', {method: 'POST', headers: {'X-Zetlyn': '1', 'X-Name': encodeURIComponent(f.name), 'Content-Type': f.type || 'application/octet-stream'}, body: f});
        const text = await r.text();
        let j = {};
        try { j = JSON.parse(text); } catch {}
        if (!r.ok) { $('armsg').textContent = j.error || text; continue; }
        if (j.new) added++; else known++;
      } catch (e) { $('armsg').textContent = e.message; }
    }
    say(`${added} document${added === 1 ? '' : 's'} added${known ? `, ${known} known already` : ''}. Reading them now.`);
    if (added) await post('/api/archive/start').catch(() => {});
    archivePage();
  };
  $('arfiles').onchange = () => upload($('arfiles').files);
  dz.ondragover = e => { e.preventDefault(); dz.classList.add('over'); };
  dz.ondragleave = () => dz.classList.remove('over');
  dz.ondrop = e => { e.preventDefault(); dz.classList.remove('over'); upload(e.dataTransfer.files); };
  if ($('araskf')) $('araskf').onsubmit = async e => {
    e.preventDefault();
    const q = $('arask').value.trim();
    if (!q) return;
    clearTimeout(ARTIMER);
    $('aranswer').innerHTML = '<p class="k">Looking through your mail…</p>';
    try {
      const r = await post('/api/archive/ask', {question: q});
      $('aranswer').innerHTML = `<div class="ar-rows" style="padding:14px 18px"><p style="margin:0">${esc(r.answer)}</p>${(r.sources || []).length ? `<div class="k" style="margin-top:8px">From: ${r.sources.map(x => `${esc(x.title)} (${esc(x.from || (x.kind === 'document' ? 'a document' : ''))}, ${esc(new Date(x.at * 1000).toLocaleDateString(undefined, {day: 'numeric', month: 'short', year: 'numeric'}))})`).join(' · ')}</div>` : ''}</div>`;
    } catch (err) { $('aranswer').innerHTML = `<p class="err">${esc(err.message)}</p>`; }
  };
  // While it reads, the page follows; not while you are asking.
  if (s.running) ARTIMER = setTimeout(() => { if (location.pathname === '/archive' && !($('arask') && $('arask').value)) archivePage(); }, 3000);
}
document.addEventListener('click', async e => {
  const d = e.target.closest('[data-ardo]'), h = e.target.closest('[data-arhand]'), u = e.target.closest('[data-arundo]');
  if (!d && !h && !u) return;
  try {
    if (d) { const r = await post('/api/archive/decide', {key: d.dataset.ardo, decision: d.dataset.arwhat}); say({track: 'Kept track of: it is in Your world until you reply or say it is done.', watch: 'Watched: it is in Ahead now.', not_mine: 'Not yours: it will not come back.', not_now: 'Not now: asked again in 3 months.', done: 'Done.'}[d.dataset.arwhat] || 'Saved.'); void r; }
    if (h) { await post('/api/archive/decide', {key: h.dataset.arhand, decision: 'handover'}); openDock(); $('tell').value = h.dataset.arwords; growTell(); }
    if (u) { await post('/api/archive/undo', {id: u.dataset.arundo}); say('Undone.'); }
  } catch (err) { say(err.message); return; }
  if (!location.pathname.startsWith('/archive')) return route();
  archivePage(location.pathname === '/archive/decisions' ? 'decisions' : undefined);
});
let ARTAB = 'all';
async function archiveDecisions(box) {
  let list;
  try { list = await get('/api/archive/decisions'); } catch (e) { box.innerHTML = `<p class="err">${esc(e.message)}</p>`; return; }
  const groups = {all: ['All', () => true], watch: ['Watched', d => d.decision === 'watch'], handover: ['Handed over', d => d.decision === 'handover'], no: ['Not mine or not now', d => ['not_mine', 'not_now'].includes(d.decision)], done: ['Done', d => d.decision === 'done']};
  const label = {watch: 'Watched', handover: 'Handed over', not_mine: 'Not mine', not_now: 'Not now', done: 'Done already'};
  const effect = d => ({watch: 'in Ahead, with its dates', handover: 'became a mandate when you handed it over', not_mine: 'not suggested again', not_now: 'suggested again after 3 months', done: 'no longer open'}[d.decision] || '');
  const row = d => `<div class="ar-row${d.undone_at ? ' undone' : ''}"><div class="what"><div class="overline">${esc(label[d.decision] || d.decision)}</div><b>${esc(d.words || d.what)}</b><div class="k">${d.undone_at ? 'undone' : esc(effect(d))} · ${esc(new Date(d.at * 1000).toLocaleDateString(undefined, {day: 'numeric', month: 'short'}))}</div></div>
    <div class="acts" style="margin:0">${d.undone_at ? '' : `<button class="small quiet" data-arundo="${esc(d.id)}">Undo</button>`}</div></div>`;
  const shown = list.filter(groups[ARTAB][1]);
  box.innerHTML = `<div class="overline">From your mail</div><h1>Decisions</h1>
    <p class="lead" style="margin-top:0;max-width:800px">What you decided about the suggestions from your mail and documents. Undo any of it: a watched date leaves Ahead, a suggestion comes back. A mandate you made from one stays; you stop it on its page.</p>
    <p class="acts">${Object.entries(groups).map(([k, [l, f]]) => `<button class="small ${k === ARTAB ? '' : 'quiet'}" data-artab="${k}" aria-pressed="${k === ARTAB}">${l} ${list.filter(f).length}</button>`).join('')}</p>
    ${shown.length ? `<div class="ar-rows">${shown.map(row).join('')}</div>` : '<p class="k">No decisions yet.</p>'}`;
  box.querySelectorAll('[data-artab]').forEach(b => b.onclick = () => { ARTAB = b.dataset.artab; archiveDecisions(box); });
}
/* ---------- perspectives: Ahead, Taken care of, Coverage, Week in review, What I did ---------- */
const BUCKETS = [['overdue', 'Overdue'], ['today', 'Today'], ['week', 'In the next 7 days'], ['month', 'In the next 30 days'], ['later', 'Later'], ['undated', 'Without a date yet']];
function aheadList(list, mini) {
  const when = a => a.at ? (a.kind === 'appointment' ? (a.when === 'today' ? a.note : new Date(a.at * 1000).toLocaleDateString(undefined, {weekday: 'short', day: 'numeric', month: 'short'}) + (a.note === 'all day' ? '' : ' ' + a.note)) : new Date(a.at * 1000).toLocaleDateString(undefined, {day: 'numeric', month: 'short'})) : '';
  const row = a => `<${a.go ? `a href="${esc(a.go)}" data-go="${esc(a.go)}"` : 'div'} class="arow2"><span class="t">${esc(when(a))}</span><span style="flex:1">${esc(a.title)} <span class="k">· ${esc(a.kind === 'appointment' || a.kind === 'reminder' ? a.kind : a.note)}</span></span></${a.go ? 'a' : 'div'}>`;
  const body = BUCKETS.map(([k, l]) => { const xs = list.filter(a => a.when === k); if (!xs.length) return '';
    const max = mini ? 4 : 999;
    return `<h3 ${k === 'overdue' ? 'style="color:var(--signal)"' : ''}>${l} <span class="k">· ${xs.length}</span></h3>${xs.slice(0, max).map(row).join('')}${xs.length > max ? `<div class="k" style="padding:4px 0">and ${xs.length - max} more</div>` : ''}`; }).join('');
  return `<div class="ahead">${body || '<p class="k">Nothing ahead that Zetlyn knows of.</p>'}</div>${mini ? '<p class="acts" style="margin:10px 0 0"><button class="small quiet" data-go="/ahead">Ahead ›</button></p>' : ''}`;
}
const CARE_GROUPS = [['needs_you', 'Needs you'], ['running', 'Running as agreed'], ['waiting', 'Waiting on others'], ['watched', 'Watched for you'], ['paused', 'Paused']];
async function calmPage(which) {
  show('calm');
  const titles = {ahead: 'Ahead', care: 'Taken care of', coverage: 'What Zetlyn has in view', relief: 'What Zetlyn took off your hands', did: 'What I did', activity: 'Activity'};
  crumbs(which === 'activity' ? [{label: 'Activity', go: '/activity'}] : [{label: 'Today', go: '/'}, {label: titles[which], go: ''}], 'a hand-off or a setting');
  if (which === 'activity') document.querySelectorAll('.mainnav a').forEach(a => a.classList.toggle('on', a.dataset.nav === 'activity'));
  const box = $('calmbody');
  box.innerHTML = '<p class="k">Loading…</p>';
  const q = new URLSearchParams(location.search);
  try {
    if (which === 'ahead') {
      const list = await get('/api/ahead');
      box.innerHTML = `<h1>Ahead</h1><p class="lead" style="margin-top:0">What is coming: appointments, dates you keep, what you wait for, results Zetlyn will bring. Not only a calendar: also what has no date yet.</p>${aheadList(list, false)}`;
    }
    if (which === 'care') {
      const [list] = await Promise.all([get('/api/care'), loadWorld()]);
      const by = q.get('by') === 'view' ? 'view' : 'state', only = q.get('group');
      const row = m => `<a class="setrow line" href="${esc(m.go)}" data-go="${esc(m.go)}" style="text-decoration:none"><span class="k" style="min-width:120px">${esc(m.what)}</span><b>${esc(m.title)}</b><span class="k fact">${esc(m.state)} · ${esc(m.next)}</span><span class="chev" aria-hidden="true">›</span></a>`;
      const groups = by === 'view'
        ? [...WORLD.views.map(v => [v, v, list.filter(m => m.views.includes(v))]), ['', 'In no view', list.filter(m => !m.views.length)]]
        : CARE_GROUPS.filter(([k]) => !only || k === only).map(([k, l]) => [k, l, list.filter(m => m.group === k)]);
      const tabs = `<div class="acts viewchips"><button class="vchip ${by === 'state' ? 'on' : ''}" data-go="/care">By state</button><button class="vchip ${by === 'view' ? 'on' : ''}" data-go="/care?by=view">By life view</button>${only ? `<button class="vchip on" data-go="/care">${esc((CARE_GROUPS.find(([k]) => k === only) || ['', only])[1])} ✕</button>` : ''}</div>`;
      box.innerHTML = `<h1>Taken care of</h1><p class="lead" style="margin-top:0">${list.length} delegated matter${list.length === 1 ? '' : 's'}: what you no longer have to keep in your head. Each has its next step; nothing disappears because you looked at it.</p>${tabs}
        ${groups.filter(([, , xs]) => xs.length).map(([, l, xs]) => `<h3 class="seth">${esc(l)} <span class="k" style="font-weight:400">· ${xs.length}</span></h3>${xs.map(row).join('')}`).join('') || '<p class="k">Nothing here.</p>'}
        ${by === 'view' ? '<p class="k" style="margin-top:14px">Life views only group; who may see what is still decided by areas.</p>' : ''}`;
    }
    if (which === 'coverage') {
      const c = await get('/api/coverage');
      const ago2 = t => t ? ago(t) : 'not yet';
      const tile = (n, l, warn) => `<div><div class="count" ${warn ? 'style="color:var(--signal)"' : ''}>${n}</div><div class="k">${esc(l)}</div></div>`;
      box.innerHTML = `<h1>${esc(c.headline)}</h1><p class="lead" style="margin-top:0">${c.confirmed ? 'Every source was checked recently and every scheduled run ran on time.' : esc(c.reason) + ' Zetlyn does not say “all fine” when it only lacks news.'}</p>
        <div class="ladder3" style="margin-top:14px">${tile(`${c.mandates.working} of ${c.mandates.total}`, 'mandates working')}${tile(c.loops, 'open matters under watch')}${tile(c.late.length, 'late checks', c.late.length)}${tile(c.problems, 'open problems', c.problems)}</div>
        <h3 class="seth">Sources</h3>${c.sources.map(x => `<div class="setrow line" style="cursor:default"><span class="dot ${x.status === 'ok' ? 'ok' : x.status === 'unused' ? '' : 'you'}"></span><b>${esc(x.name)}</b><span class="k fact">${x.last ? 'checked ' + esc(ago2(x.last)) + ' · ' : ''}${esc(x.note)}</span></div>`).join('')}
        ${c.late.length ? `<h3 class="seth">Late</h3>${c.late.map(l => `<a class="setrow line" href="/mandates/${esc(l.mandate)}" data-go="/mandates/${esc(l.mandate)}"><b>${esc(l.name)}</b><span class="k fact">should have run ${esc(ago2(l.since))}</span></a>`).join('')}` : ''}
        ${c.mandates.paused.length ? `<p class="k" style="margin-top:12px">Paused on purpose: ${c.mandates.paused.map(esc).join(', ')}.</p>` : ''}
        <p class="acts" style="margin-top:16px"><button class="small quiet" data-go="/settings/connections">Connections</button><button class="small quiet" data-go="/problems">Problems</button></p>`;
    }
    if (which === 'relief') {
      // What Zetlyn took off your hands (MILESTONE M0 0.6): by what you no longer had to do.
      const r = await get('/api/relief?weeks=6');
      const pick = Math.min(Math.max(0, parseInt(q.get('week') || (r.weeks[0].complete ? '0' : (new Date().getDay() === 1 ? '1' : '0')), 10) || 0), r.weeks.length - 1);
      const w = r.weeks[pick];
      const dd = s => new Date(s + 'T12:00').toLocaleDateString('en-GB', {day: 'numeric', month: 'short'});
      const money = m => Object.entries(m || {}).map(([c, a]) => `${Math.round(a).toLocaleString('en-GB')} ${c}`).join(' + ') || '—';
      const tile = (n, l, sub) => `<div><div class="count">${n}</div><div class="k">${esc(l)}</div>${sub ? `<div class="k" style="font-size:12.5px">${esc(sub)}</div>` : ''}</div>`;
      const t = w.taken_over, rs = w.responsibilities;
      const weeks = r.weeks.map((x, i) => `<button class="vchip ${i === pick ? 'on' : ''}" data-go="/relief?week=${i}">${i === 0 ? 'This week' + (x.complete ? '' : ' so far') : i === 1 ? 'Last week' : esc(dd(x.monday))}</button>`).join('');
      const savable = w.deadlines.kept.filter(k => k.kind === 'agreement' && !k.saving);
      box.innerHTML = `<h1>What Zetlyn took off your hands</h1><p class="lead" style="margin-top:0">${esc(dd(w.monday))} – ${esc(dd(w.sunday))}: measured by what you no longer had to do yourself, not by how much Zetlyn ran.</p>
        <div class="acts viewchips">${weeks}</div>
        <div class="ladder3" style="margin-top:14px">${tile(`${rs.reliably} of ${rs.total}`, 'responsibilities taken reliably', 'mandates and dates Zetlyn watches')}${tile(hrs(w.time.net_seconds), 'time saved, estimated', `${hrs(w.time.estimated_seconds)} minus ${hrs(w.cost.seconds)} it cost you`)}${tile(w.deadlines.kept.length, 'dates kept', w.deadlines.missed.length ? `${w.deadlines.missed.length} missed` : 'none missed')}${tile(w.cost.decisions + w.cost.interruptions, 'questions to you', `${w.cost.decisions} decision(s), ${w.cost.interruptions} interruption(s)`)}</div>
        <div class="ladder3" style="margin-top:10px">${tile(money(w.money.proven), 'money saved, confirmed by you')}${tile(money(w.money.estimated), 'money saved, estimated', 'yearly fees of contracts whose notice date was kept')}</div>
        <h3 class="seth">Taken over</h3><div class="arow2">${[[t.mails, 'mail(s) handled'], [t.documents, 'document(s) handled'], [t.runs, 'scheduled run(s)'], [t.results, 'result(s) kept'], [t.set_aside, 'set aside as not relevant'], [t.closed, 'matter(s) closed']].filter(([n]) => n).map(([n, l]) => `${n} ${l}`).join(' · ') || 'Nothing yet this week.'}${t.failed ? ` · <span style="color:var(--signal)">${t.failed} failed</span>` : ''}</div>
        ${w.deadlines.missed.length ? `<h3 class="seth">Dates missed</h3>${w.deadlines.missed.map(m => `<a class="setrow line" href="/world/${esc(m.id)}" data-go="/world/${esc(m.id)}"><b>${esc(m.title)}</b><span class="k fact">${esc(m.why)}</span></a>`).join('')}` : ''}
        ${savable.length ? `<h3 class="seth">Saved money with a contract?</h3><p class="k">You kept the notice date of these. If you cancelled or changed one, say how much it saves a year: that counts as confirmed.</p>${savable.map(k => `<div class="setrow line"><div style="flex:1"><b>${esc(k.title)}</b>${k.cost && k.cost.amount ? `<span class="k"> · ${esc(String(k.cost.amount))} ${esc(k.cost.currency)}${k.cost.per ? ' a ' + esc(k.cost.per) : ''}</span>` : ''}</div><input class="mini" style="width:110px" placeholder="per year" data-svamount="${esc(k.id)}"><select class="mini" data-svhow="${esc(k.id)}"><option value="cancelled">cancelled</option><option value="changed">changed</option></select><button class="small quiet" data-svok="${esc(k.id)}">Confirm</button></div>`).join('')}` : ''}
        <h3 class="seth">Responsibilities · ${rs.total}</h3>${rs.list.length ? rs.list.map(x => `<a class="setrow line" href="${esc(x.go)}" data-go="${esc(x.go)}"><span class="dot ${x.reliably ? 'ok' : 'you'}"></span><b>${esc(x.name)}</b><span class="k fact">${x.kind === 'mandate' ? 'mandate' : 'date watched'}${x.why ? ' · ' + esc(x.why) : ''}</span></a>`).join('') : '<p class="k">Nothing handed over yet.</p>'}
        ${pick === 0 || pick === 1 ? `<h3 class="seth">What matters next week</h3>${(r.next || []).length ? r.next.map(x => `<div class="arow2">${esc(x)}</div>`).join('') : '<p class="k">Nothing dated.</p>'}${(r.hand_over || []).length ? `<h3 class="seth">What you could hand over</h3>${r.hand_over.map(x => `<div class="arow2">${esc(x)}</div>`).join('')}` : ''}` : ''}
        <details style="margin-top:16px"><summary class="k">How the time is estimated</summary><div class="bevs">${w.time.estimates.map(e => `<div class="bev"><span class="k">${e.minutes} min</span><span>${esc(e.what)} <span class="k">· ${e.count} this week</span></span></div>`).join('')}</div><p class="k">What Zetlyn cost you (questions, interruptions, reading) is subtracted. An estimate, never a measurement.</p></details>`;
      box.querySelectorAll('[data-svok]').forEach(b => b.onclick = async () => { const id = b.dataset.svok; try { await post('/api/world/' + id + '/saving', {amount: box.querySelector(`[data-svamount="${id}"]`).value, how: box.querySelector(`[data-svhow="${id}"]`).value, currency: 'EUR'}); say('Counted as saved, confirmed by you.'); calmPage('relief'); } catch (e) { say(e.message); } });
    }
    if (which === 'review') {
      const r = await get('/api/review?days=7');
      const tile = (n, l) => `<div><div class="count">${n}</div><div class="k">${esc(l)}</div></div>`;
      const sect = (t, xs, empty) => `<h3 class="seth">${t}</h3>${xs.length ? xs.map(x => `<div class="arow2">${esc(x)}</div>`).join('') : `<p class="k">${empty}</p>`}`;
      box.innerHTML = `<h1>Your week in review</h1><p class="lead" style="margin-top:0">This week Zetlyn handled ${r.processed} thing(s) and finished ${r.done} case(s). You made ${r.decisions} decision(s).</p>
        <div class="ladder3" style="margin-top:14px">${tile(r.done, 'finished')}${tile(r.results, 'results kept')}${tile(r.decisions, 'decisions')}${tile(r.problems, 'open problems')}</div>
        ${sect('What changed', r.changed, 'Nothing new.')}${sect('What matters next week', r.next, 'Nothing dated.')}${sect('What you could hand over', r.hand_over, 'Nothing you checked by hand again and again.')}${sect('Still open without a date', r.still_open, 'Nothing has been open long without a date.')}
        <p class="k" style="margin-top:16px">Optional: every mandate keeps running by its rules whether you read this or not.</p>`;
    }
    if (which === 'activity') {
      const who = ['zetlyn', 'you', 'agents'].includes(q.get('who')) ? q.get('who') : 'all';
      const [days, ov] = await Promise.all([get('/api/activity?days=14' + (who === 'all' ? '' : '&who=' + who)), get('/api/overview').catch(() => ({}))]);
      // Handed over but not run yet: the empty card says what comes next (first-hour walkthrough).
      const handed = Object.keys(ov.mandates || {}).length;
      const chip = (k, l) => `<button class="vchip ${who === k ? 'on' : ''}" data-go="/activity${k === 'all' ? '' : '?who=' + k}">${l}</button>`;
      const WHO = {zetlyn: 'Zetlyn', you: 'You', agents: 'Agents'};
      const row = e => `<${e.go ? `a href="${esc(e.go)}" data-go="${esc(e.go)}"` : 'div'} class="setrow line act"><span class="who ${esc(e.who)}">${WHO[e.who] || ''}</span><b>${esc(e.title)}</b><span class="k fact">${e.surprise ? 'a surprise: its content stays out of the briefing · open to see' : esc(e.detail || '')}</span>${e.at ? `<span class="k">${esc(new Date(e.at * 1000).toLocaleTimeString(undefined, {hour: '2-digit', minute: '2-digit'}))}</span>` : ''}</${e.go ? 'a' : 'div'}>`;
      box.innerHTML = `<h1>Activity</h1><p class="lead" style="margin-top:0">What happened in the last two weeks: what Zetlyn did, what you decided, and what passed between your agent and other people's agents.</p>
        <div class="acts viewchips">${chip('all', 'All')}${chip('zetlyn', 'Zetlyn')}${chip('you', 'You')}${chip('agents', 'Agents')}</div>
        ${days.map(d => `<h3 class="tl-h">${esc(new Date(d.day + 'T12:00').toLocaleDateString(undefined, {weekday: 'long', day: 'numeric', month: 'long'}))} <span class="k" style="font-weight:400">· ${d.entries.length}</span></h3><div class="ab-card ag-hist">${d.entries.map(row).join('')}</div>`).join('')
          // Nothing yet (2026-12-22, founder: empty pages say so clearly): a card with where things start.
          || (who === 'all' ? `<section class="ab-card mn-empty"><div class="mn-ehead"><svg viewBox="0 0 512 512" aria-hidden="true">${frMark()}</svg><div><h2>Nothing has happened yet</h2>
              <p>Here you will see, day by day, what Zetlyn did for your mandates, what you decided, and what passed between your agent and other people’s agents. ${handed ? 'Your mandates have not run yet: what they do shows here from their first run.' : 'It starts once you hand something over.'}</p></div></div>
              <p class="acts" style="margin:18px 0 0"><button data-go="/mandates">${handed ? 'Your mandates' : 'Hand something over'}</button><button class="quiet" data-go="/world">Tell Zetlyn about your world</button></p></section>`
            : `<p class="k" style="margin-top:14px">${who === 'agents' ? 'No agent has asked yet, and you have asked none. Connect one under Settings → Connections.' : who === 'you' ? 'You have decided nothing here yet.' : 'Zetlyn has done nothing yet.'}</p>`)}`;
    }
    if (which === 'did') {
      const days = await get('/api/did?days=14');
      box.innerHTML = `<h1>What I did</h1><p class="lead" style="margin-top:0">The last two weeks, across every mandate. Each line leads to that mandate's full record.</p>
        ${days.map(d => `<h3 class="seth">${esc(new Date(d.day + 'T12:00').toLocaleDateString(undefined, {weekday: 'long', day: 'numeric', month: 'long'}))}</h3>${d.entries.map(e => `<a class="setrow line" href="/mandates/${esc(e.mandate)}/record" data-go="/mandates/${esc(e.mandate)}/record"><span class="dot ${e.failed ? 'you' : 'ok'}"></span><b>${esc(e.name)}</b><span class="k fact">${esc(e.text)}${e.titles.length ? ' · ' + e.titles.map(esc).join(' · ') : ''}</span><span class="chev">›</span></a>`).join('')}`).join('') || '<p class="k">Nothing yet.</p>'}`;
    }
  } catch (err) { box.innerHTML = '<p class="err">' + esc(err.message) + '</p>'; }
}

