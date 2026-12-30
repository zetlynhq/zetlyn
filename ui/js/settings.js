/* ---------- space settings ---------- */
/// A model in Settings: one line (what it is for, which model, its state, one action), the rest under More.
/// Settings → Models (2026-12-22, founder: "improve this area too"): the language model large, then
/// the three abilities as in the setup, each with its example, its state and what you can do.
let modelsPoll = null;
async function modelsPage() {
  clearTimeout(modelsPoll);
  if ($('settings').hidden || !$('modelspage')) return;
  let d, st, no;
  try { [d, st, no] = await Promise.all([get('/api/model'), abilityStates(), get('/api/normalize')]); } catch (e) { $('modelspage').innerHTML = '<p class="err">' + esc(e.message) + '</p>'; return; }
  cloudNow(d);
  const sp = d.space, s = d.status;
  const cloud = sp && CLOUD[sp.provider];
  const ready = sp ? modelReady(d) : {ok: false, why: 'No language model yet.'};
  const mname = sp ? ((s.builtin?.models || []).find(x => x.id === sp.model)?.name || sp.model.replace(/^[a-z]+\//, '')) : 'None yet';
  $('modelssub').innerHTML = cloud ? `<b class="ab-warn">Your language model is in the cloud, at ${esc(cloud)}: what Zetlyn reads goes there.</b> The abilities run on this computer.` : 'All run on this computer; nothing you hand over leaves it.';
  const state = (x, size) => x.here ? '<span class="fr-ok">here ✓</span>' : x.failed ? `<span class="err">stopped: ${esc(x.failed)}</span>` : x.busy ? `<span class="k">downloading${x.pct ? ` · ${x.pct}%` : '…'}</span>` : `<span class="k">not here · ${esc(size)}</span>`;
  const act = {
    search: st.search.here || st.search.busy ? '' : `<button class="small" type="button" data-mget="search">${st.search.failed ? 'Try again' : 'Get it'}</button>`,
    ocr: st.ocr.here || st.ocr.busy ? '' : '<button class="small" type="button" data-mget="ocr">Get it</button>',
    spell: !no.downloaded ? (st.spell.busy ? '' : `<button class="small" type="button" data-mget="spell">${no.from_ollama ? 'Use Ollama’s copy' : 'Get it'}</button>`) : `<button class="small ${no.on ? 'quiet' : ''}" type="button" id="mspell">${no.on ? 'Switch off' : 'Switch on'}</button>`,
  };
  const spellState = no.downloaded ? (no.on ? '<span class="fr-ok">on ✓</span>' : '<span class="k">off</span>') : state(st.spell, 'about 640 MB');
  $('modelspage').innerHTML = `
    <section class="ab-card mm-main">
      <div class="mm-top"><div><h3>Language model</h3><b class="mm-name">${esc(mname)}</b>
        <span class="k">${sp ? (cloud ? `<em class="ab-warn">in the cloud, ${esc(cloud)}</em>` : sp.provider === 'builtin' ? 'built into Zetlyn' : 'through Ollama') : ''}</span></div>
        <div class="mm-acts"><button class="small quiet" type="button" id="mretest" ${sp ? '' : 'disabled'}>Test again</button><button class="small" type="button" data-go="/settings/model">Change</button></div></div>
      <div class="ab-figs mm-figs">
        <div><b class="${ready.ok ? 'fr-ok' : 'err'}">${ready.ok ? '✓ Works' : 'Does not work'}</b><span>${ready.ok ? (sp ? 'tested ' + esc(day(sp.tested_at)) : '') : esc(ready.why || '')}</span></div>
        ${sp && !cloud ? `<div><b>${esc(String(sp.tokens_per_second))}</b><span>tokens per second</span></div>` : ''}
      </div>
      <p class="k" id="mretestmsg" style="margin:6px 0 0">Reads, sorts, answers and drafts for every mandate.</p>
    </section>
    <h3 class="mm-h">Abilities</h3>
    ${ABILITIES.map(([k, name, size, ex, why]) => `<section class="ab-card mm-ab"><div class="fr-ahead"><b>${esc(name)}</b><span class="mm-state">${k === 'spell' ? spellState : state(st[k], size)}${act[k]}</span></div>
      <div class="fr-ex">${ex}</div><p class="fr-why">${esc(why)}</p>
      ${k === 'spell' && no.downloaded ? `<details class="mm-try"><summary>Try it with your own words</summary><textarea id="normtry" placeholder="Write something with typos, a link or an amount"></textarea><p class="acts"><button class="small quiet" type="button" id="normgo">Correct it</button><span class="k" id="normmsg"></span></p><div id="normout"></div></details>` : ''}</section>`).join('')}
    <p class="k" style="margin-top:18px"><button class="small quiet" type="button" data-go="/setup">Run the setup again</button></p>`;
  const box = $('modelspage');
  $('mretest').onclick = async () => {
    $('mretest').disabled = true; $('mretestmsg').textContent = 'Reading the sample bill…';
    let t;
    try { t = await post('/api/model/use', {model: sp.model, consent: !!cloud}); } catch (e) { t = {ok: false, error: e.message}; }
    const msg = t.ok ? `It read the sample bill right in ${t.seconds.toFixed(1)} s.` : `The test did not pass: ${t.error}`;
    say(msg); modelsPage().then(() => { if ($('mretestmsg')) $('mretestmsg').textContent = msg; });
  };
  box.querySelectorAll('[data-mget]').forEach(x => x.onclick = async () => {
    x.disabled = true;
    try { if (x.dataset.mget === 'search') await post('/api/search/model/download'); else if (x.dataset.mget === 'ocr') await post('/api/ocr/download'); else await frPull(no.model); } catch (e) { say(e.message); }
    modelsPage();
  });
  if ($('mspell')) $('mspell').onclick = async () => { try { await post('/api/normalize', {on: !no.on}); say(no.on ? 'The spelling helper is off.' : 'The spelling helper is on.'); } catch (e) { say(e.message); } modelsPage(); };
  if ($('normgo')) $('normgo').onclick = async () => {
    $('normgo').disabled = true; $('normmsg').textContent = 'Correcting…';
    try { const n = await post('/api/normalize/try', {text: $('normtry').value}); $('normmsg').textContent = ''; $('normout').innerHTML = normView(n); }
    catch (e) { $('normmsg').textContent = e.message; }
    $('normgo').disabled = false;
  };
  if (st.search.busy || st.ocr.busy || st.spell.busy) modelsPoll = setTimeout(modelsPage, 1500);
}

/// How a text correction ended, in words (lost 2026-12-22 with the Models redesign, back 2026-12-30).
const NORM_OUTCOME = {corrected: 'Corrected', unchanged: 'Nothing to correct', original: 'Kept as written', skipped: 'Nothing to correct', off: 'Off'};
function normView(n) {
  return `<div style="margin-top:8px"><div class="k">${esc(NORM_OUTCOME[n.outcome] || n.outcome)}${n.note ? ': ' + esc(n.note) : ''} · ${n.ms} ms${n.tokens_in || n.tokens_out ? ` · ${(n.tokens_in || 0) + (n.tokens_out || 0)} tokens` : ''}${(n.protected || []).length ? ` · protected: ${esc([...new Set(n.protected)].join(', '))}` : ''}</div>
    ${n.outcome === 'corrected' ? `<pre style="white-space:pre-wrap">${esc(n.text)}</pre>${(n.changes || []).length ? `<div class="k">${n.changes.map(([a, b]) => `<s>${esc(a)}</s> → ${esc(b)}`).join(' · ')}</div>` : ''}` : ''}</div>`;
}
/// Areas of life in Settings: each with its kind (and for a goal what and by when), and the mail
/// accounts and calendars that belong to it, assigned right here.
let areaEdit = null, areaConn = null;
/// Settings → Areas (2026-12-22, founder: improve it, as Models): one card per area with its kind,
/// what is in it (mandates, mail, calendars) and its connections; adding one is the last card.
const AREA_ICON = {
  personal: '<circle cx="12" cy="8" r="3.5"/><path d="M5 20c0-4 3-6.5 7-6.5s7 2.5 7 6.5"/>',
  family: '<circle cx="8" cy="8" r="3"/><circle cx="16.5" cy="9" r="2.5"/><path d="M2.5 20c0-3.6 2.4-6 5.5-6s5.5 2.4 5.5 6M13 20c.3-3 1.6-5 3.5-5s3.5 2 3.5 5"/>',
  company: '<rect x="4" y="4" width="10" height="16"/><path d="M14 9h6v11h-6M7 8h4M7 12h4M7 16h4"/>',
  goal: '<path d="M6 21V4M6 4h11l-2.5 4L17 12H6"/>',
  other: '<circle cx="12" cy="12" r="7.5"/><path d="M8.5 12h7"/>',
};
async function areasCard() {
  let o = {mandates: {}};
  try { [areaConn, o] = await Promise.all([get('/api/connections'), get('/api/overview')]); } catch { areaConn = areaConn || {connections: []}; }
  const form = (id, a) => `<div class="ar-form">
      <p><label class="k" for="an">Name</label><input class="field" id="an" value="${esc(a.name || '')}" placeholder="e.g. Family, Company A, Move to Munich"></p>
      <p><label class="k" for="ak">Kind</label><select id="ak">${Object.entries(AREA_KIND).map(([k, l]) => `<option value="${k}" ${k === (a.kind || 'other') ? 'selected' : ''}>${l}</option>`).join('')}</select></p>
      <div id="agoal" ${(a.kind || 'other') === 'goal' ? '' : 'hidden'}><p><label class="k" for="ag">The goal</label><input class="field" id="ag" value="${esc(a.goal || '')}" placeholder="e.g. Moved to Munich, with a flat and the kids in school"></p>
      <p><label class="k" for="au">By when</label><input class="field" type="date" id="au" value="${esc(a.until || '')}" style="max-width:200px"></p></div>
      <p class="k" id="afam" ${(a.kind || 'other') === 'family' ? '' : 'hidden'}>Sharing with your family comes later: by invitation link, each signing in with a passkey.</p>
      <p class="acts"><button class="small" id="asave" data-area="${esc(id || '')}">${id ? 'Save' : 'Add area'}</button><button class="small quiet" id="acancel">Cancel</button><span class="err" id="amsg"></span></p></div>`;
  const conns = areaConn.connections || [];
  const mandates = Object.values(o.mandates || {});
  const card = (id, a) => {
    const mine = conns.filter(c => c.area === id);
    const k = a.kind || 'other', kind = AREA_KIND[k] || k;
    const fig = (n, label) => `<div><b>${n}</b><span>${label}</span></div>`;
    const nm = mandates.filter(m => m.space === id).length, mail = mine.filter(c => c.kind === 'mail').length, cal = mine.filter(c => c.kind !== 'mail').length;
    if (areaEdit === id) return `<section class="ab-card ar-card"><div class="ar-head"><svg viewBox="0 0 24 24" aria-hidden="true">${AREA_ICON[k] || AREA_ICON.other}</svg><div><b class="ar-name">${esc(a.name)}</b><span class="k">${esc(kind)}</span></div></div>${form(id, a)}</section>`;
    return `<section class="ab-card ar-card ar-k-${k}">
      <div class="ar-head"><svg viewBox="0 0 24 24" aria-hidden="true">${AREA_ICON[k] || AREA_ICON.other}</svg><div><b class="ar-name">${esc(a.name)}</b><span class="k">${[kind.toLowerCase() === String(a.name).toLowerCase() ? '' : kind, a.until ? untilText(a) : ''].filter(Boolean).map(esc).join(' · ')}</span></div>
        <button class="small quiet" type="button" data-areaedit="${esc(id)}">Change</button></div>
      ${a.goal ? `<p class="ar-goal">${esc(a.goal)}</p>` : ''}
      <div class="ab-figs ar-figs">${fig(nm, nm === 1 ? 'mandate' : 'mandates')}${fig(mail, 'mail')}${fig(cal, cal === 1 ? 'calendar' : 'calendars')}</div>
      ${mine.length ? `<div class="ar-conns">${mine.map(c => `<a href="/settings/connections/${esc(c.id)}" data-go="/settings/connections/${esc(c.id)}"><span class="k">${c.kind === 'mail' ? 'Mail' : 'Calendar'}</span> ${esc(c.name)}${c.on ? '' : ' <span class="k">(off)</span>'}</a>`).join('')}</div>`
        : `<p class="k ar-none">No connection yet. <a href="/settings/connections" data-go="/settings/connections">Add mail or a calendar</a></p>`}
      ${k === 'personal' ? '<p class="ar-note">Health and feelings always stay here, whatever area a mandate belongs to.</p>' : ''}
    </section>`;
  };
  const add = areaEdit === '' ? `<section class="ab-card ar-card"><div class="ar-head"><svg viewBox="0 0 24 24" aria-hidden="true">${AREA_ICON.other}</svg><div><b class="ar-name">A new area</b><span class="k">who may see what</span></div></div>${form('', {kind: 'other'})}</section>`
    : `<button class="ar-add" type="button" data-areaedit=""><b>+ Add an area</b><span>Family, a company, a goal like “Move to Munich”: each keeps its mandates, mail, calendars and what Zetlyn knows apart.</span></button>`;
  $('areas').innerHTML = `<div class="ar-grid">${Object.entries(AREAS).map(([id, a]) => card(id, a)).join('')}${add}</div>`;
}
$('areas').addEventListener('click', async e => {
  const ed = e.target.closest('[data-areaedit]');
  if (ed) { areaEdit = ed.dataset.areaedit; areasCard(); return; }
  if (e.target.id === 'acancel') { areaEdit = null; areasCard(); return; }
  if (e.target.id === 'asave') {
    const id = e.target.dataset.area, body = {name: $('an').value, kind: $('ak').value, goal: $('ag') ? $('ag').value : '', until: $('au') ? $('au').value : ''};
    if (body.kind !== 'goal') { body.goal = ''; body.until = ''; }
    try { await post(id ? '/api/areas/' + encodeURIComponent(id) : '/api/areas', body); say(id ? 'Saved.' : 'Area added.'); areaEdit = null; await loadAreas(); areasCard(); }
    catch (err) { $('amsg').textContent = err.message; }
  }
});
$('areas').addEventListener('change', e => { if (e.target.id === 'ak') { $('agoal').hidden = e.target.value !== 'goal'; $('afam').hidden = e.target.value !== 'family'; } });
const SETTINGS = [['connections', 'Connections'], ['agent', 'Your agent'], ['portraits', 'Public agent'], ['tools', 'Tools'], ['areas', 'Areas'], ['models', 'Models'], ['phone', 'Your phone'], ['backups', 'Backups'], ['notifications', 'Notifications'], ['about', 'About']];
/// Old addresses still lead somewhere (2026-12-18: Access → Connections and Tools, Advanced → Models and About).
const SETTINGS_ALIAS = {access: 'connections', blocks: 'tools', advanced: 'models'};
/// Settings: one section at a time, each with its own address (/settings/<section>).
async function settings(sec) {
  sec = SETTINGS_ALIAS[sec] || sec;
  sec = SETTINGS.some(([k]) => k === sec) || sec === 'tool' || sec === 'conn' ? sec : 'connections';
  show('settings');
  settings.sec = sec;
  const label = sec === 'tool' ? 'Tools' : sec === 'conn' ? 'Connections' : Object.fromEntries(SETTINGS)[sec];
  crumbs([{label:'Settings', go:'/settings'}, {label, go:'/settings/' + sec}], 'a hand-off or a setting');
  $('tell').placeholder = 'Something new to take care of? It becomes a new mandate';
  hint('Settings · ' + label + '.');
  $('setnav').innerHTML = SETTINGS.map(([k, l]) => `<a href="/settings/${k}" data-go="/settings/${k}" class="${k === sec || (sec === 'tool' && k === (['mail', 'calendar', 'files', 'web'].includes(location.pathname.split('/')[3]) ? 'connections' : 'tools')) || (sec === 'conn' && k === 'connections') ? 'on' : ''}">${esc(l)}</a>`).join('');
  document.querySelectorAll('#settings [data-sec]').forEach(d => { d.hidden = !(d.dataset.sec === sec || (sec === 'tools' && d.dataset.sec === 'blocks')); });
  if (sec !== 'connections') $('wizard').innerHTML = '';
  if (sec === 'areas') return areasCard();
  if (sec === 'connections') return connList();
  if (sec === 'agent') return myAgent();
  if (sec === 'portraits') return portraitsPage(location.pathname.split('/')[3]);
  if (sec === 'tools') { loadBlocks(); return toolsCard(); }
  if (sec === 'models') return modelsPage();
  if (sec === 'about') return aboutCard();
  if (sec === 'notifications') return notifCard();
  if (sec === 'backups') return backupCard();
  if (sec === 'phone') return phoneCard();
}
/// Settings → Your phone (MILESTONE M0 0.5b): pair a phone with a QR code, allow it to watch or to
/// decide, see and remove phones, and say whether messages wait while this computer is off.
let PHONE_QR = null, PHONE_POLL = null;
async function phoneCard() {
  const box = $('phonecard');
  let st;
  try { st = await get('/api/devices'); } catch (e) { box.innerHTML = '<p class="err">' + esc(e.message) + '</p>'; return; }
  if (settings.sec !== 'phone') { clearInterval(PHONE_POLL); PHONE_POLL = null; return; }
  const seen = t => t ? new Date(t * 1000).toLocaleString('en-GB', {day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit'}) : 'not yet';
  const asking = st.asking.map(d => `<div class="setrow line" style="border:2px solid var(--signal)"><div style="flex:1"><b>“${esc(d.name)}” asks to be paired</b><div class="k">Only allow a phone you just scanned the code with. Watching, it sees Today, what Zetlyn took off your hands and Ahead; deciding, it may also mark dates done, put them off and answer questions. Never pay, sign or delete.</div>
      <p class="acts" style="margin-top:8px"><button class="small" data-phallow="${esc(d.key)}" data-mode="watch">Allow to watch</button><button class="small" data-phallow="${esc(d.key)}" data-mode="decide">Allow to decide</button><button class="small quiet" data-phrefuse="${esc(d.key)}">Refuse</button></p></div></div>`).join('');
  const qr = PHONE_QR && st.pairing_until ? `<div class="setrow line"><div style="flex:1"><b>Scan this with your phone's camera</b><div class="k">Valid until ${esc(new Date(st.pairing_until * 1000).toLocaleTimeString('en-GB', {hour: '2-digit', minute: '2-digit'}))}, for one phone. It opens Zetlyn's page on zetlyn.com, where the phone makes its own keys; you allow it here.</div><div style="background:#fff;display:inline-block;padding:8px;margin-top:8px">${PHONE_QR.svg}</div></div></div>` : '';
  const devices = st.devices.map(d => `<div class="setrow"><div style="flex:1"><b>${esc(d.name)}</b><div class="k">paired ${esc(seen(d.paired_at))} · last seen ${esc(seen(d.last_seen))}</div></div><select class="mini" data-phmode="${esc(d.key)}"><option value="watch" ${d.mode === 'watch' ? 'selected' : ''}>may watch</option><option value="decide" ${d.mode === 'decide' ? 'selected' : ''}>may decide</option></select><button class="small quiet" data-phremove="${esc(d.key)}">Remove</button></div>`).join('');
  box.innerHTML = `${asking}
    <div class="setrow line"><div style="flex:1"><b>Pair a phone</b><div class="k">Your phone talks to this Zetlyn through ${esc(st.relay.replace(/^https?:\/\//, ''))}: everything end to end encrypted, sealed to this Zetlyn or to that phone and signed by it. The relay sees only that a phone and this Zetlyn talk, when and how much.</div>
      <p class="acts" style="margin-top:8px"><button class="small" id="phpair" ${st.devices.length >= 10 ? 'disabled' : ''}>Show a pairing code</button></p></div></div>
    ${qr}
    ${devices ? `<h3 class="seth">Paired · ${st.devices.length}</h3>${devices}<p class="acts" style="margin-top:8px"><button class="small quiet" id="phwake">Send a test notification</button></p>` : ''}
    <div class="setrow line"><div style="flex:1"><b>While this computer is off</b>
      <label style="display:flex;gap:8px;margin-top:6px"><input type="radio" name="phkeep" value="live" ${st.keep === 'live' ? 'checked' : ''}><span>Your phone reaches Zetlyn only while it runs: a message waits two minutes, then it is gone.</span></label>
      <label style="display:flex;gap:8px;margin-top:4px"><input type="radio" name="phkeep" value="keep" ${st.keep === 'keep' ? 'checked' : ''}><span>Messages wait, encrypted, up to seven days at the relay, and Zetlyn takes them when it is back.</span></label></div></div>
    <div class="setrow line"><div class="k">Notifications on your phone carry no content (“Zetlyn: something is waiting”); they come when something cannot wait, as Settings → Notifications says.</div></div>`;
  $('phpair').onclick = async () => { try { PHONE_QR = await post('/api/devices/pair', {}); } catch (e) { say(e.message); } phoneCard(); };
  if ($('phwake')) $('phwake').onclick = async () => { try { const r = await post('/api/devices/wake', {}); say(r.sent ? `Sent to ${r.sent} phone(s).` : 'No phone has notifications switched on yet.'); } catch (e) { say(e.message); } };
  box.querySelectorAll('[data-phallow]').forEach(b => b.onclick = async () => { try { await post('/api/devices/' + encodeURIComponent(b.dataset.phallow) + '/allow', {mode: b.dataset.mode}); PHONE_QR = null; say('Paired.'); } catch (e) { say(e.message); } phoneCard(); });
  box.querySelectorAll('[data-phrefuse]').forEach(b => b.onclick = async () => { try { await post('/api/devices/' + encodeURIComponent(b.dataset.phrefuse) + '/refuse', {}); } catch (e) { say(e.message); } phoneCard(); });
  box.querySelectorAll('[data-phremove]').forEach(b => b.onclick = async () => { if (!confirm('Remove this phone? It can no longer reach Zetlyn.')) return; try { await post('/api/devices/' + encodeURIComponent(b.dataset.phremove) + '/remove', {}); } catch (e) { say(e.message); } phoneCard(); });
  box.querySelectorAll('[data-phmode]').forEach(sel => sel.onchange = async () => { try { await post('/api/devices/' + encodeURIComponent(sel.dataset.phmode) + '/mode', {mode: sel.value}); say(sel.value === 'decide' ? 'This phone may decide.' : 'This phone may only watch.'); } catch (e) { say(e.message); } phoneCard(); });
  box.querySelectorAll('input[name=phkeep]').forEach(r => r.onchange = async () => { try { await post('/api/devices/keep', {keep: r.value}); } catch (e) { say(e.message); } phoneCard(); });
  // While a code is shown, the phone that scans it appears here by itself.
  clearInterval(PHONE_POLL); PHONE_POLL = null;
  if (st.pairing_until && PHONE_QR) PHONE_POLL = setInterval(async () => { if (settings.sec !== 'phone') { clearInterval(PHONE_POLL); return; } const s2 = await get('/api/devices').catch(() => null); if (s2 && (s2.asking.length || !s2.pairing_until)) { clearInterval(PHONE_POLL); phoneCard(); } }, 2000);
}
/// Settings → Backups (MILESTONE M0 0.1; founder, 2026-12-28: three things, nothing else): back up
/// now into a folder you pick; a daily backup into a folder; restore from a file, which replaces this
/// Zetlyn. The recovery key is made the first time it is needed and shown once.
let BK_KEY = '', BK_MARK = '', BK_THEN = null;
async function backupCard() {
  const box = $('backupcard');
  let b;
  try { b = await get('/api/backup'); } catch (e) { box.innerHTML = '<p class="err">' + esc(e.message) + '</p>'; return; }
  const when = t => { const d = new Date(t * 1000); return (new Date().toDateString() === d.toDateString() ? 'today' : d.toLocaleDateString('en-GB', {weekday: 'short', day: 'numeric', month: 'short'})) + ', ' + d.toLocaleTimeString('en-GB', {hour: '2-digit', minute: '2-digit'}); };
  const size = n => n >= 1e9 ? (n / 1e9).toFixed(1) + ' GB' : Math.max(1, Math.round((n || 0) / 1e6)) + ' MB';
  // The recovery key, the moment it is made: shown this once, then on to what you were doing.
  if (BK_KEY) {
    box.innerHTML = `<div class="setrow line" style="border:2px solid var(--signal);padding:16px"><div style="flex:1"><b>Your recovery key</b>
      <p style="font:600 18px var(--mono);letter-spacing:.04em;margin:10px 0;word-break:break-all">${esc(BK_KEY)}</p>
      <div class="k">Its mark, to label it: ${esc(BK_MARK)}. Every backup is encrypted to this key: without it no backup can be read or restored, by anyone, Zetlyn included. Write it down or put it in your password manager now; Zetlyn shows it only this once.</div>
      <p class="acts" style="margin-top:10px"><button class="small quiet" type="button" id="bkcopy">Copy</button><button class="small" type="button" id="bkstored">I have stored it, go on</button></p></div></div>`;
    $('bkcopy').onclick = () => navigator.clipboard?.writeText(BK_KEY).then(() => say('Copied. Paste it into your password manager.'));
    $('bkstored').onclick = async () => { BK_KEY = ''; const then = BK_THEN; BK_THEN = null; if (then) await then(); backupCard(); };
    return;
  }
  // First the key (if there is none yet), then what you asked for.
  const withKey = async then => {
    if (b.key) return then();
    try { const r = await post('/api/backup/key', {}); BK_KEY = r.recovery_key; BK_MARK = r.fingerprint; BK_THEN = then; backupCard(); } catch (e) { say(e.message); }
  };
  const pickInto = (btn, input, kind) => { $(btn).onclick = async () => { try { const r = await post('/api/pick', {kind}); if (r.path) $(input).value = r.path; } catch (e) { say(e.message); } }; };
  const field = (id, value, ph, pick) => `<p class="acts" style="margin-top:8px"><input id="${id}" class="mini" style="flex:1;min-width:260px" value="${esc(value || '')}" placeholder="${esc(ph)}"><button class="small quiet" type="button" id="${pick}">Choose…</button></p>`;
  const l = b.last;
  const daily = !b.daily
    ? `<div class="k">Off. Once set up, Zetlyn backs up every day into the folder you choose and keeps the newest of each of the last 7 days and of the 4 weeks before them. An external disk or a NAS is best.</div>
       ${field('bkdfolder', b.last_folder, '/Volumes/Backup/Zetlyn', 'bkdpick')}
       <p class="acts" style="margin-top:8px"><button class="small" type="button" id="bkdon">Set up the daily backup</button></p>`
    : `<div class="k">Into ${esc(b.folder)}${b.reachable ? '' : ' · <span style="color:var(--signal)">not reachable now: is the disk connected?</span>'}</div>
       <div class="k" style="margin-top:4px;${l && !l.ok && !b.running ? 'color:var(--signal)' : ''}">${b.running ? 'Backing up now…' : !l ? 'The first one comes within the next half hour.' : l.ok ? `Last: ${esc(when(l.at))} · ${esc(size(l.bytes))} · next: ${esc(when(b.next))}` : `The last one failed ${esc(when(l.at))}: ${esc(l.note)}. Zetlyn tries again within the hour.`}</div>
       ${b.backups.length ? `<details style="margin-top:6px"><summary class="k">${b.backups.length} backup${b.backups.length === 1 ? '' : 's'} there</summary><div class="bevs">${b.backups.map(x => `<div class="bev"><span class="k">${esc(when(x.at))}</span><span>${esc(x.name)} <span class="k">· ${esc(size(x.bytes))}</span></span></div>`).join('')}</div></details>` : ''}
       <p class="acts" style="margin-top:8px"><button class="small quiet" type="button" id="bkdoff">Turn off</button></p>`;
  box.innerHTML = `
    <div class="setrow line"><div style="flex:1"><b>Back up now</b><div class="k">Everything Zetlyn keeps, in one encrypted file, into the folder you choose. Any time.</div>
      ${field('bknfolder', b.last_folder, '/Volumes/USB', 'bknpick')}
      <p class="acts" style="margin-top:8px"><button class="small" type="button" id="bknow" ${b.running ? 'disabled' : ''}>${b.running ? 'Backing up…' : 'Back up now'}</button></p></div></div>
    <div class="setrow line"><div style="flex:1"><b>Daily backup${b.daily ? ' · on' : ''}</b>${daily}</div></div>
    <div class="setrow line"><div style="flex:1"><b>Restore from a backup</b><div class="k">This Zetlyn is replaced by the backup: everything is as it was when the backup was made. What is newer than the backup is lost.</div>
      <p class="acts" style="margin-top:8px"><button class="small quiet" type="button" data-go="/restore">Restore…</button></p></div></div>
    ${b.key ? `<div class="setrow"><div style="flex:1"><b>Recovery key</b><div class="k">Its mark: ${esc(b.fingerprint)}. Lost it? A new one: backups from then on need the new key, older ones still the old.</div></div><button class="small quiet" type="button" id="bknew">New recovery key</button></div>` : ''}`;
  pickInto('bknpick', 'bknfolder', 'folder');
  // The folder is taken now: the key, if it comes first, replaces the page for a moment.
  $('bknow').onclick = () => { const folder = $('bknfolder').value; withKey(async () => {
    say('Backing up…');
    try { const r = await post('/api/backup/run', {folder}); say(`Backed up: ${r.file}, ${size(r.bytes)}.`); } catch (e) { say(e.message); }
    if (settings.sec === 'backups') backupCard();
  }); };
  if (b.daily) {
    $('bkdoff').onclick = async () => { try { await post('/api/backup/daily', {off: true}); say('The daily backup is off.'); } catch (e) { say(e.message); } backupCard(); };
  } else {
    pickInto('bkdpick', 'bkdfolder', 'folder');
    $('bkdon').onclick = () => { const folder = $('bkdfolder').value; withKey(async () => { try { await post('/api/backup/daily', {folder}); say('Zetlyn backs up there every day.'); } catch (e) { say(e.message); } }); };
  }
  if ($('bknew')) $('bknew').onclick = async () => { if (!confirm('Make a new recovery key? Backups from now on need the new key; older ones still need the old one.')) return; try { const r = await post('/api/backup/key', {renew: true}); BK_KEY = r.recovery_key; BK_MARK = r.fingerprint; backupCard(); } catch (e) { say(e.message); } };
}
/// Daily: the morning briefing's time and notification.
/// Settings → Notifications (2026-12-22): one switch for what cannot wait. The morning briefing is
/// a mandate; its notification is a setting of its step.
async function notifCard() {
  let n;
  try { n = await get('/api/notifications'); } catch (e) { $('notifcard').innerHTML = '<p class="err">' + esc(e.message) + '</p>'; return; }
  const brief = EXAMPLES.findIndex(x => x.template === 'briefing');
  $('notifcard').innerHTML = `<div class="setrow"><div style="flex:1"><b>When something cannot wait</b><div class="k">A notification on this computer, once, when something reaches “interrupt now”: a deadline today, an answer someone waits for. Never for the rest.</div></div>
      <button class="small ${n.urgent ? 'quiet' : ''}" type="button" id="nurgent">${n.urgent ? 'Switch off' : 'Switch on'}</button></div>
    <div class="setrow"><div style="flex:1"><b>Morning briefing</b><div class="k">${n.briefing_time ? `A mandate you handed over: every morning at ${esc(n.briefing_time)}. Its time and notification are on its page.` : 'Not handed over: no briefing is made on its own. Hand it over as a mandate, and it comes each morning with a notification.'}</div></div>
      ${n.briefing_time ? '<button class="small quiet" type="button" data-go="/mandates">Open Mandates</button>' : `<button class="small quiet" type="button" data-go="/start/day">Set it up</button>`}</div>`;
  $('nurgent').onclick = async () => { try { await post('/api/notifications', {urgent: !n.urgent}); say(n.urgent ? 'No more notifications.' : 'Zetlyn tells you when something cannot wait.'); } catch (e) { say(e.message); } notifCard(); };
}
/// About Zetlyn: where its things are, its version.
/// Settings → About (2026-12-22, founder: "terribly ugly, other information missing"): Zetlyn at a
/// glance, in cards: the model and abilities, this computer, your data and what to back up, what
/// runs, update and remove, open source and legal.
const INSTALL_LINE = 'curl -fsSL https://zetlyn.com/install.sh | sh';
const INSTALL_LINE_WINDOWS = 'irm https://zetlyn.com/install.ps1 | iex';
const REMOVE_LINE_WINDOWS = '& ([scriptblock]::Create((irm https://zetlyn.com/install.ps1))) uninstall';
async function aboutCard() {
  let a = {}, d = null, st = null;
  try { [a, d] = await Promise.all([get('/api/about'), get('/api/model')]); } catch {}
  try { st = await abilityStates(); } catch {}
  cloudNow(d);
  const day = s => s ? new Date(s * 1000).toLocaleDateString('en-GB', {day: 'numeric', month: 'long', year: 'numeric'}) : '';
  const since = s => { if (!s) return ''; const t = new Date(s * 1000), today = new Date().toDateString() === t.toDateString(); return (today ? 'today, ' : day(s) + ', ') + t.toLocaleTimeString('en-GB', {hour: '2-digit', minute: '2-digit'}); };
  const size = b => b >= 1e9 ? (b / 1e9).toFixed(1) + ' GB' : Math.max(1, Math.round((b || 0) / 1e6)) + ' MB';
  const home = p => String(p || '').replace(/^\/Users\/[^/]+/, '~');
  const sp = d?.space, s = d?.status || {};
  const cloud = sp && CLOUD[sp.provider];
  const mname = sp ? ((s.builtin?.models || []).find(x => x.id === sp.model)?.name || sp.model.replace(/^[a-z]+\//, '')) : 'none yet';
  const row = (ok, name, text, act = '') => `<div class="ab-row"><i class="${ok ? 'ok' : ''}">${ok ? '✓' : '–'}</i><div><b>${name}</b><span>${text}</span></div>${act}</div>`;
  const linux = a.os === 'linux', windows = a.os === 'windows';
  const reveal = (what, label = windows ? 'Show in Explorer' : linux ? 'Show in folder' : 'Show in Finder') => `<button class="small quiet" type="button" data-reveal="${what}">${label}</button>`;
  const copy = (id, text) => `<div class="ab-cmd"><code id="${id}">${esc(text)}</code><button class="small quiet" type="button" data-copy="${id}">Copy</button></div>`;
  const cards = [
    ['Language model and abilities', `
      ${row(!!sp, esc(mname), sp ? (cloud ? `<em class="ab-warn">in the cloud, ${esc(cloud)}: what Zetlyn reads goes there</em>` : `${sp.provider === 'builtin' ? 'built into Zetlyn' : 'through Ollama'} · ${esc(String(sp.tokens_per_second))} tokens per second`) : 'not set up', '<button class="small quiet" type="button" data-go="/settings/model">Change</button>')}
      ${row(st?.search.here, 'Search by meaning', st?.search.here ? 'finds things by what they mean' : 'not here: searches by words')}
      ${row(st?.ocr.here, 'Text recognition', st?.ocr.here ? 'reads scans and photos' : 'not here: scans stay unread')}
      ${row(st?.spell.here, 'Spelling helper', st?.spell.here ? 'corrects typos first' : 'off')}
      <p class="ab-more"><a href="/settings/models" data-go="/settings/models">Settings → Models</a></p>`],
    ['This computer', `
      <div class="ab-figs"><div><b>${esc(s.chip || '–')}</b><span>chip</span></div><div><b>${esc(String(s.memory_gb ?? '–'))} GB</b><span>memory</span></div><div><b>${esc(a.system || '–')}</b><span>${linux || windows ? 'system' : 'macOS'}</span></div><div><b>${esc(String(s.free_disk_gb ?? '–'))} GB</b><span>free</span></div></div>
      ${s.memory_gb && s.memory_gb < 16 ? '<p class="ab-note">The language model works best with 16 GB of memory; here it may be slow.</p>' : ''}`],
    ['Your data', `
      <div class="ab-line"><div><b>Working folder</b><code>${esc(home(a.folder))}</code></div>${reveal('folder')}</div>
      <div class="ab-figs"><div><b>${size(a.bytes?.data)}</b><span>your data</span></div><div><b>${size(a.bytes?.models)}</b><span>models${a.bytes?.models_linked ? ', plus Ollama’s copy' : ''}</span></div></div>
      <p class="ab-note"><b>Backups:</b> <a href="/settings/backups" data-go="/settings/backups">Settings → Backups</a> makes one every day, complete and checked, encrypted to your recovery key. Copying the folder by hand while Zetlyn runs can catch its records halfway. Never replace the key <code>instance.key</code>.</p>
      <p class="acts" style="margin:8px 0 0">${reveal('data', 'Show data')}${reveal('key', 'Show the key')}</p>`],
    ['Running', `
      ${row(true, 'Zetlyn ' + esc(a.version || ''), 'running since ' + esc(since(a.started_at)))}
      ${row(true, 'Kernel', `${esc(a.kernable || 'kernable')}${a.kernel_ui ? ` · <a href="${esc(a.kernel_ui)}" target="_blank" rel="noopener">its dashboard ↗</a>` : ''}`)}
      ${a.installed ? row(a.autostart, 'Start at login', a.autostart ? 'on: starts when you log in' : (windows ? 'off: starts when you open Zetlyn from the Start menu' : linux ? 'off: starts when you run the install command or systemctl --user start zetlyn' : 'off: starts when you open Zetlyn'), `<button class="small quiet" type="button" id="autosw">${a.autostart ? 'Switch off' : 'Switch on'}</button>`)
        + row(true, 'Restart', linux || windows ? 'ends Zetlyn and starts it again' : 'for example after you gave it Full Disk Access', '<button class="small quiet" type="button" id="restartz">Restart</button>') : ''}
      ${row(a.awake && a.awake.on, 'Keep this computer awake', a.awake && a.awake.on ? (a.awake.holding ? 'on: it does not go to sleep by itself while Zetlyn runs (the screen may still turn off)' : 'on, but this computer cannot be held awake: check its energy settings') : 'off: the computer sleeps as its energy settings say, and Zetlyn checks late what fell into that time. On a computer that should always be on, switch it on', `<button class="small quiet" type="button" id="awakesw">${a.awake && a.awake.on ? 'Switch off' : 'Switch on'}</button>`)}
      ${row(true, 'Stop', windows && a.installed ? 'ends Zetlyn until you open it again from the Start menu' : a.installed && !linux ? 'ends Zetlyn until you open the Zetlyn app again' : 'ends Zetlyn until you start it again', '<button class="small quiet" type="button" id="stopz">Stop</button>')}
      ${a.log ? row(true, 'Log', 'what Zetlyn writes while it runs', reveal('log')) : ''}`],
    ['Update and remove', a.installed ? `
      <p class="ab-note" style="margin-top:0">Get the newest version: run this in ${windows ? 'PowerShell' : linux ? 'a terminal' : 'Terminal'}. Your data stays.</p>${copy('abinstall', windows ? INSTALL_LINE_WINDOWS : INSTALL_LINE)}
      <p class="ab-note">Remove Zetlyn and its ${windows ? 'Start menu entry' : linux ? 'service' : 'login item'}. Your data stays in the working folder.</p>${copy('abremove', windows ? REMOVE_LINE_WINDOWS : INSTALL_LINE + ' -s uninstall')}` : `
      <p class="ab-note" style="margin-top:0">This Zetlyn was built from its source. Update it there: <code>git pull</code>, then <code>cargo build --release</code>.</p>
      <p class="ab-note">To install it as an app instead:</p>${copy('abinstall', windows ? INSTALL_LINE_WINDOWS : INSTALL_LINE)}`],
    ['Open source and legal', `
      <p class="ab-note" style="margin-top:0">Zetlyn is open source: MIT licence, no warranty. Built on kernable and llama.cpp.</p>
      <p class="ab-links"><a href="/licenses" target="_blank" rel="noopener">Open-source licences</a><a href="https://github.com/zetlynhq/zetlyn" target="_blank" rel="noopener">Source on GitHub</a><a href="https://github.com/zetlynhq/zetlyn/issues" target="_blank" rel="noopener">Report a problem</a><a href="https://zetlyn.com/legal" target="_blank" rel="noopener">Legal notice</a><a href="https://zetlyn.com/privacy" target="_blank" rel="noopener">Privacy</a></p>
      <details class="leaves ab-leaves"><summary>What leaves this computer</summary>${leavesBox()}</details>`],
  ];
  $('aboutcard').innerHTML = `<div class="ab">
    <div class="ab-head"><svg viewBox="0 0 512 512" aria-hidden="true">${frMark()}</svg><div><h2>Zetlyn ${esc(a.version || '')} <span>pre-alpha</span></h2><p>Give it to Zetlyn. Get on with your life.${a.built_at ? ` · Built ${esc(day(a.built_at))}` : ''}</p></div></div>
    <div class="ab-grid">${cards.map(([t, body]) => `<section class="ab-card"><h3>${t}</h3>${body}</section>`).join('')}</div></div>`;
  const box = $('aboutcard');
  box.querySelectorAll('[data-reveal]').forEach(x => x.onclick = async () => { try { await post('/api/about/reveal', {what: x.dataset.reveal}); } catch (e) { say(e.message); } });
  box.querySelectorAll('[data-copy]').forEach(x => x.onclick = async () => {
    const t = $(x.dataset.copy).textContent;
    try { await navigator.clipboard.writeText(t); x.textContent = 'Copied'; setTimeout(() => { x.textContent = 'Copy'; }, 1500); }
    catch { const r = document.createRange(); r.selectNodeContents($(x.dataset.copy)); const sel = getSelection(); sel.removeAllRanges(); sel.addRange(r); say('Selected: press ⌘C to copy.'); }
  });
  if ($('awakesw')) $('awakesw').onclick = async () => { try { await post('/api/awake', {on: !(a.awake && a.awake.on)}); } catch (e) { say(e.message); } aboutCard(); };
  if ($('autosw')) $('autosw').onclick = async () => { try { await post('/api/autostart', {on: !a.autostart}); } catch (e) { say(e.message); } aboutCard(); };
  if ($('restartz')) $('restartz').onclick = () => restartZetlyn();
  if ($('stopz')) $('stopz').onclick = () => stopZetlyn(a.installed, a.service, windows);
}
/// Stops Zetlyn (2026-12-24, founder): asks first; once it is gone the page says how to start it.
async function stopZetlyn(installed, service, windows) {
  if (!confirm('Stop Zetlyn? Until you start it again nothing runs: no mail or calendar is read, no mandate works, other people’s agents get no answer.')) return;
  try { await post('/api/stop'); } catch (e) { say(e.message); return; }
  say('Zetlyn stops…');
  for (let i = 0; i < 60; i++) {
    await new Promise(r => setTimeout(r, 500));
    try { await get('/api/overview'); } catch {
      document.body.innerHTML = `<main style="max-width:560px;margin:18vh auto;padding:0 24px;font-family:inherit"><h1 style="font-size:24px">Zetlyn is stopped.</h1>
        <p>${windows && installed ? 'Open Zetlyn from the Start menu to start it again.' : service ? `Start it again with <code>systemctl --user start ${esc(service)}</code>, or with the install command.` : installed ? 'Open the Zetlyn app to start it again (Finder → Applications, or Spotlight).' : 'Start it again where you started it, e.g. <code>zetlyn</code> in its working folder.'} Nothing was lost: your mandates go on where they were.</p></main>`;
      return;
    }
  }
  say('Zetlyn is still running a minute later. Try again, or quit it from Activity Monitor.');
}
/// Zetlyn as installed: macOS ends it and starts it again; the page waits and reloads.
async function restartZetlyn() {
  try { await post('/api/restart'); } catch (e) { say(e.message); return; }
  say('Zetlyn restarts…');
  await new Promise(r => setTimeout(r, 2500));
  for (let i = 0; i < 120; i++) {
    try { await get('/api/overview'); location.reload(); return; } catch { await new Promise(r => setTimeout(r, 500)); }
  }
  say('Zetlyn did not come back within a minute. Open the Zetlyn app.');
}

/* ---------- connections: any number of Mail and Calendar connections (2026-12-18) ---------- */
let CONN = null;
const EVERY_LABEL = m => m === 60 ? 'every hour' : `every ${m} min`;
function connFact(c) {
  if (!c.on) return 'off';
  if (c.ok === false && c.problems && c.problems[0]) return /Full Disk Access|full-disk/i.test(c.problems[0].code + c.problems[0].message) ? 'cannot read: Full Disk Access is missing' : firstSentence(c.problems[0].message).replace(/^the provider/i, c.google ? 'Google' : 'the provider');
  const area = areaName(c.area);
  if (c.type === 'imap') return `${c.server ? c.server.user : 'mail account'} · ${area} · ${EVERY_LABEL(c.every_minutes)}`;
  if (c.type === 'ics') return `${c.link ? `“${c.link.title || 'calendar'}”, ${c.link.events} event${c.link.events === 1 ? '' : 's'}` : 'calendar link'} · ${area} · read when needed`;
  if (c.type === 'gmail') return `${c.google && c.google.account || 'Google account'} · Gmail · ${area} · ${EVERY_LABEL(c.every_minutes)}`;
  if (c.type === 'outlook') return `${c.google && c.google.account || 'Microsoft account'} · Outlook · ${area} · ${EVERY_LABEL(c.every_minutes)}`;
  if (c.kind === 'mail') {
    const acc = c.accounts.map(a => a.name);
    if (acc.length > 1) return `${acc.length} accounts in one area: keep one, add the others as their own connections`;
    return `${acc[0] || 'no account'} · ${area} · ${EVERY_LABEL(c.every_minutes)}`;
  }
  if ((c.type === 'google-calendar' || c.type === 'outlook-calendar')) return `${c.google && c.google.account || (c.type === 'outlook-calendar' ? 'Microsoft account' : 'Google account')} · ${c.calendars.length} calendar${c.calendars.length === 1 ? '' : 's'} · ${area} · read when needed`;
  return `${c.calendars.length} calendar${c.calendars.length === 1 ? '' : 's'} · ${area} · when needed`;
}
/// Settings → Connections (2026-12-22, founder: improve it as the others): each connection a card,
/// adding one the last card of its group; what else Zetlyn reads; other people's agents in short.
const CONN_ICON = {
  mail: '<rect x="3" y="5.5" width="18" height="13" rx="1"/><path d="M3.5 6.5l8.5 7 8.5-7"/>',
  calendar: '<rect x="4" y="5" width="16" height="15" rx="1"/><path d="M4 9.5h16M8.5 3v4M15.5 3v4"/>',
  files: '<path d="M3.5 7a1.5 1.5 0 0 1 1.5-1.5h4.5l2 2H19a1.5 1.5 0 0 1 1.5 1.5v8.5A1.5 1.5 0 0 1 19 19H5a1.5 1.5 0 0 1-1.5-1.5z"/>',
  web: '<circle cx="12" cy="12" r="8.5"/><path d="M3.5 12h17M12 3.5c2.5 2.5 3.5 5.5 3.5 8.5s-1 6-3.5 8.5M12 3.5c-2.5 2.5-3.5 5.5-3.5 8.5s1 6 3.5 8.5"/>',
  agents: '<circle cx="8" cy="8" r="3"/><circle cx="16" cy="8" r="3"/><path d="M3 20c0-3 2-5 5-5s5 2 5 5m-2-5c1-.6 2-1 3-1 3 0 5 2 5 5"/>',
};
async function connList() {
  let d, tools = [];
  try { [d, tools] = await Promise.all([get('/api/connections'), get('/api/tools').catch(() => [])]); } catch (e) { $('connlist').innerHTML = '<p class="err">' + esc(e.message) + '</p>'; return; }
  const kindName = c => c.type === 'imap' ? 'Mail account (IMAP)' : c.type === 'gmail' ? 'Google account (Gmail)' : c.type === 'outlook' ? 'Microsoft account (Outlook)' : c.type === 'ics' ? 'Calendar link' : c.type === 'google-calendar' ? 'Google account' : c.type === 'outlook-calendar' ? 'Microsoft account (Outlook calendar)' : c.kind === 'mail' ? 'Mail app on this Mac' : 'Calendar app on this Mac';
  const card = c => {
    const out = c.google && c.google.signed_out;
    const bad = c.on && (c.ok === false || out);
    return `<section class="ab-card tl-card cn-card${c.on ? '' : ' off'}" data-conn="${esc(c.id)}" tabindex="0" role="button">
      <div class="ar-head"><svg viewBox="0 0 24 24" aria-hidden="true">${CONN_ICON[c.kind] || CONN_ICON.mail}</svg><div><b class="ar-name">${esc(c.name)}</b><span class="k">${esc(kindName(c))}${c.type === 'gmail' || c.type === 'google-calendar' ? ` <span class="cn-badge${c.access === 'write' ? ' w' : ''}" style="font-size:10.5px;padding:1px 6px;margin-left:4px">${c.access === 'write' ? 'read and write' : 'read only'}</span>` : ''}</span></div><span class="chev" aria-hidden="true">›</span></div>
      <p class="cn-fact">${esc(connFact(c))}</p>
      <div class="cn-foot"><span class="tl-state"><span class="dot ${!c.on ? '' : bad ? 'you' : 'ok'}"></span>${!c.on ? 'off: reads nothing' : out ? '<b style="color:var(--bad)">signed out at Google: sign in again</b>' : bad ? 'cannot read: open it' : 'on: reads'}</span>
        <button class="small quiet" type="button" data-connon="${esc(c.id)}" data-on="${c.on ? '0' : '1'}">${c.on ? 'Switch off' : 'Switch on'}</button></div></section>`;
  };
  const group = (kind, add, what) => {
    const cs = d.connections.filter(c => c.kind === kind);
    return `<div class="ar-grid">${cs.map(card).join('')}
      <button class="ar-add" type="button" data-go="/settings/connections/new/${kind}"><b>+ ${esc(add)}</b><span>${esc(what)}</span></button></div>`;
  };
  const tool = id => tools.find(t => t.id === id);
  const other = ['files', 'web'].map(tool).filter(Boolean).map(t => { const [dot] = toolState(t);
    return `<section class="ab-card tl-card" data-tool="${esc(t.id)}" tabindex="0" role="button"><div class="ar-head"><svg viewBox="0 0 24 24" aria-hidden="true">${CONN_ICON[t.id]}</svg><div><b class="ar-name">${esc(t.name)}</b><span class="k">set per mandate</span></div><span class="chev" aria-hidden="true">›</span></div>
      <p class="tl-state"><span class="dot ${dot}"></span>${t.uses.length ? `used by ${t.uses.length} mandate${t.uses.length > 1 ? 's' : ''}` : 'not used yet'}${t.last ? ' · last ' + esc(at(t.last.at)) : ''}</p></section>`; }).join('');
  let ag = null;
  try { ag = await get('/api/agents'); } catch {}
  const live = ag ? ag.contacts.filter(c => !c.revoked).length : 0;
  const agents = ag ? `<div class="ar-grid">
      <a class="ab-card pt-card" href="/settings/agent" data-go="/settings/agent"><div class="ar-head"><svg viewBox="0 0 24 24" aria-hidden="true">${CONN_ICON.agents}</svg><div><b class="ar-name">${live} connected</b><span class="k">your agent: ${esc(ag.me.name)}</span></div><span class="chev" aria-hidden="true">›</span></div>
        <p class="cn-fact">Who may ask your agent what, its rules and its history are under Your agent.</p></a>
      <button class="ar-add" type="button" data-go="/settings/agents/new"><b>+ Connect an agent</b><span>A friend’s or a company’s agent: you check its key, then decide per purpose what it may ask.</span></button></div>` : '';
  // One tab per kind (2026-12-24, founder): Mail, Calendar, other people's agents, what else Zetlyn reads.
  const n = k => d.connections.filter(c => c.kind === k).length;
  const tabs = [['mail', 'Mail', n('mail')], ['calendar', 'Calendar', n('calendar')], ['agents', 'Other people’s agents', ag ? live : null], ['other', 'Also reads', null]];
  const want = location.pathname.split('/')[3];
  const tab = tabs.some(([k]) => k === want) ? want : 'mail';
  const body = {
    mail: () => group('mail', 'Add a mail connection', (d.platform && d.platform !== 'macos' ? 'Your Google account (Gmail)' : 'The Mail app on this Mac, your Google account (Gmail)') + ', or an account through IMAP with an app password. Read only.'),
    calendar: () => group('calendar', 'Add a calendar', (d.platform && d.platform !== 'macos' ? 'Your Google account' : 'The Calendar app on this Mac, your Google account') + ', or a calendar’s secret link. Read only.'),
    agents: () => agents || '<p class="k">Other people’s agents cannot be shown right now.</p>',
    other: () => `<p class="k" style="margin:0 0 10px">Set per mandate: the folders a mandate starts from and the feeds or pages it reads.</p><div class="ar-grid">${other}</div>`,
  }[tab]();
  $('connlist').innerHTML = `<div class="fr-tabs cn-tabs" role="tablist" aria-label="Kinds of connection">${tabs.map(([k, l, c]) =>
    `<button role="tab" type="button" data-conntab="${k}" aria-selected="${k === tab}" class="${k === tab ? 'on' : ''}">${esc(l)}${c === null ? '' : `<span class="n">${c}</span>`}</button>`).join('')}</div><div role="tabpanel">${body}</div>`;
  $('connlist').querySelectorAll('[data-conntab]').forEach(b => b.onclick = () => go(connTab(b.dataset.conntab), true));
}
/// The Connections page on the tab of a kind (mail, calendar, agents).
/// A tab of Connections has its own address (2026-12-30): /settings/connections/calendar; Mail is the first.
const CONN_TABS = ['mail', 'calendar', 'agents', 'other'];
const connTab = kind => '/settings/connections' + (kind && kind !== 'mail' ? '/' + kind : '');
document.addEventListener('click', async e => {
  const on = e.target.closest('[data-connon]');
  if (on) {
    e.stopPropagation();
    on.disabled = true;
    try {
      const d = await get('/api/connections');
      const c = d.connections.find(x => x.id === on.dataset.connon);
      await post('/api/connections/' + encodeURIComponent(c.id), connBody({...c, on: on.dataset.on === '1'}));
      say(on.dataset.on === '1' ? `${c.name} is on.` : `${c.name} is off: it reads nothing until you turn it on.`);
    } catch (err) { say(err.message); }
    return connList();
  }
  const r = e.target.closest('[data-conn]');
  if (r && !e.target.closest('button')) go('/settings/connections/' + encodeURIComponent(r.dataset.conn));
}, true);
/// What the server keeps of a connection.
const connBody = c => ({kind: c.kind, type: c.type, name: c.name, area: c.area, on: !!c.on, every_minutes: c.kind === 'mail' ? c.every_minutes : 0,
  accounts: c.kind === 'mail' && c.type !== 'imap' ? c.accounts : [], calendars: c.kind === 'calendar' && c.type !== 'ics' ? c.calendars : [],
  ...(c.type === 'imap' ? {server: c.server} : {}), ...(c.secret ? {secret: c.secret} : {}), ...(c.sign_in ? {sign_in: c.sign_in} : {}),
  ...((c.type === 'gmail' || c.type === 'google-calendar') && c.access === 'write' ? {access: 'write'} : {})});
/// One connection (2026-12-23, founder: structured, not one long page). New: steps, each opening
/// when the one before is done: how it reads, which account or calendars, which area, name and
/// details. One that exists: a card per part, each changed on its own.
async function connPage(id, kind, opt = {}) {
  // opt.box: drawn there (a guide on Start), opt.done: what follows a save.
  const box = opt.box || $('conndetail');
  box.innerHTML = '<p class="k">Loading…</p>';
  let d;
  try { d = await get('/api/connections'); } catch (e) { box.innerHTML = '<p class="err">' + esc(e.message) + '</p>'; return; }
  const old = id ? d.connections.find(c => c.id === id) : null;
  if (id && !old) { box.innerHTML = '<p>This connection no longer exists. <a href="/settings/connections" data-go="/settings/connections">All connections</a></p>'; return; }
  kind = old ? old.kind : kind === 'calendar' ? 'calendar' : 'mail';
  const types = d.types.filter(t => t.kind === kind), avail = types.filter(t => t.available);
  const c = old ? clone(old) : {kind, type: avail.length === 1 ? avail[0].type : '', name: '', area: 'default', on: true, every_minutes: 5, accounts: [], calendars: [], server: null};
  CONN = {id, old, c, kind, types, every: d.mail_every, gwrite: !!d.google_write, others: d.connections.filter(x => x.kind === kind && x.id !== id), box, done: opt.done, inline: !!opt.box,
    src: null, secret: '', tried: old && (old.type === 'imap' || old.type === 'ics') ? 'kept' : '', open: {acc: !!old && old.accounts.length > 1}, named: !!old};
  // The kind as a step of its own and, for Google, the level at the end (2026-12-25, founder): two
  // connections of the same account never look alike.
  const lvl = old && (old.type === 'gmail' || old.type === 'google-calendar') ? (old.access === 'write' ? ' · read and write' : ' · read only') : '';
  if (!opt.box) crumbs([{label:'Settings', go:'/settings'}, {label:'Connections', go:'/settings/connections'}, {label: kind === 'mail' ? 'Mail' : 'Calendar', go: connTab(kind)}, {label: old ? old.name + lvl : 'New connection', go:''}], 'a hand-off or a setting');
  box.onchange = connChange; box.onclick = connClick;
  box.oninput = e => { if (e.target.id === 'cname') CONN.named = true; };
  box.onfocusout = connBlur;
  connDraw();
}
/// A connection's heading names its kind first: "artur@…" alone did not say whether it was the mail
/// or the calendar of that account (2026-12-27, founder).
function connHead(kind, name) {
  const k = kind === 'mail' ? 'Mail' : 'Calendar';
  return new RegExp('^' + k + '\\b', 'i').test(name) ? esc(name) : `<span class="k" style="font:inherit">${k} ·</span> ${esc(name)}`;
}
const connApp = t => t === 'macos-mail' || t === 'macos-calendar';
/// The step "which account or calendars" is done.
function connAccDone() {
  const {c} = CONN;
  if ((c.type === 'google-calendar' || c.type === 'outlook-calendar')) return !!(CONN.gsign || CONN.old) && c.calendars.length > 0;
  if (c.type === 'gmail' || c.type === 'outlook') return !!(CONN.gsign || CONN.old);
  return c.type === 'macos-mail' ? c.accounts.length === 1 : c.type === 'macos-calendar' ? c.calendars.length > 0 : !!CONN.tried;
}
/// What the Mail app or the Calendar app offers, read once a type is chosen (not before).
async function connSource() {
  const {c} = CONN;
  if (CONN.src && CONN.src.type === c.type) return;
  const src = CONN.src = {type: c.type, list: [], problems: ''};
  if (c.type === 'macos-mail') {
    let ch = null;
    try { ch = await post('/api/connections/macos-mail/check'); } catch (e) { src.problems = '<p class="err">' + esc(e.message) + '</p>'; }
    if (ch && !ch.ok) src.problems = ch.problems.map(p => problem(p, ch.started_by)).join('');
    src.list = (ch && ch.ok ? ch.accounts : []).map(a => ({id: a.id, name: a.name, addresses: a.addresses}));
    for (const a of c.accounts) if (!src.list.some(k => k.id === a.id)) src.list.push(a);
  } else if ((c.type === 'google-calendar' || c.type === 'outlook-calendar')) {
    // The account's calendars: of the sign-in just finished, else of the connection.
    let r = null;
    try { r = await get((c.type === 'outlook-calendar' ? '/api/microsoft/calendars?' : '/api/google/calendars?') + new URLSearchParams(CONN.gsign ? {sign_in: CONN.gsign.id} : {connection: CONN.id})); } catch (e) { src.problems = '<p class="err">' + esc(e.message) + '</p>'; }
    src.list = (r ? r.calendars : []).map(x => ({id: x.id, title: x.title, account: x.account}));
    for (const x of c.calendars) if (!src.list.some(k => k.id === x.id)) src.list.push(x);
  } else {
    let cal = null;
    try { cal = await get('/api/calendars'); } catch (e) { src.problems = '<p class="err">' + esc(e.message) + '</p>'; }
    if (cal && !cal.ok) src.problems = `<div class="problem">${/Full Disk Access/.test(cal.problem || '') ? 'The calendar cannot be read: the program that starts Zetlyn needs Full Disk Access (System Settings → Privacy &amp; Security).' : esc(firstSentence(cal.problem || 'The calendar cannot be read.'))}</div>`;
    src.list = (cal && cal.ok ? cal.calendars : []).map(x => ({id: x.id, title: x.title, account: x.account, events: x.events}));
    for (const x of c.calendars) if (!src.list.some(k => k.id === x.id)) src.list.push(x);
  }
}
/// The inputs into CONN, before anything is drawn again.
function connRead() {
  const {c, box} = CONN, v = id => box.querySelector('#' + id);
  if (v('cname')) c.name = v('cname').value.trim();
  if (v('con')) c.on = v('con').checked;
  if (v('csecret')) CONN.secret = v('csecret').value.trim();
  if (v('cuser')) c.server = {host: v('chost').value.trim(), port: +v('cport').value || 993, user: v('cuser').value.trim()};
  if (v('cevery')) c.every_minutes = +v('cevery').value;
  if (v('carea') && v('carea').value !== '+') c.area = v('carea').value;
}
const connSel = (id, opts, val) => `<select id="${id}" style="width:auto">${opts.map(([v, l]) => `<option value="${esc(v)}" ${String(v) === String(val) ? 'selected' : ''}>${esc(l)}</option>`).join('')}</select>`;
const connWhat = () => CONN.kind === 'mail' ? 'mail' : 'appointments';
function connTypeBody() {
  const {c, types, old, kind} = CONN;
  if (old) { const t = types.find(x => x.type === c.type); return `<p class="k" style="margin:0">${esc(t ? t.name : c.type)}. To read another way, add a new connection.</p>`; }
  // First where it is, as cards; then, only where Zetlyn may also write (Google), what it may do
  // (2026-12-27, founder: one list of every way and level looked restless, and more providers come;
  // Microsoft and Apple show as coming). Neutral marks, not the companies' logos.
  const ico = d => `<svg viewBox="0 0 24 24" width="26" height="26" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${d}</svg>`;
  const mono = t => `<span class="pv-mono" aria-hidden="true">${t}</span>`;
  const ICON = {
    'macos-mail': ico('<rect x="3" y="4" width="18" height="12" rx="1.5"/><path d="M8 20h8M12 16v4"/>'),
    'macos-calendar': ico('<rect x="3" y="4" width="18" height="12" rx="1.5"/><path d="M8 20h8M12 16v4"/>'),
    gmail: mono('G'), 'google-calendar': mono('G'), microsoft: mono('M'), outlook: mono('M'), 'outlook-calendar': mono('M'),
    icloud: ico('<path d="M7 18h10a4 4 0 0 0 .5-7.97A6 6 0 0 0 6.2 9.5 4.25 4.25 0 0 0 7 18z"/>'),
    imap: ico('<circle cx="12" cy="12" r="4"/><path d="M16 8v5a3 3 0 0 0 6 0v-1a10 10 0 1 0-4 8"/>'),
    ics: ico('<path d="M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1"/><path d="M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1"/>'),
    caldav: ico('<rect x="4" y="4" width="16" height="6" rx="1"/><rect x="4" y="14" width="16" height="6" rx="1"/><path d="M8 7h.01M8 17h.01"/>'),
  };
  const SHORT = {
    'macos-mail': ['Mail app on this Mac', 'Every account set up in the Mail app'],
    'macos-calendar': ['Calendar app on this Mac', 'Every calendar set up in the Calendar app'],
    gmail: ['Google', 'Gmail, with your Google sign-in'],
    outlook: ['Microsoft', 'Outlook.com, Microsoft 365, with your Microsoft sign-in'],
    'outlook-calendar': ['Microsoft', 'Outlook calendar, Microsoft 365, with your Microsoft sign-in'],
    'google-calendar': ['Google', 'Google Calendar, with your Google sign-in'],
    imap: ['Other mail account', 'Any provider, with an app password (IMAP)'],
    ics: ['Calendar link', 'A calendar’s secret iCal address'],
    caldav: ['Calendar server', 'Straight from a CalDAV server'],
  };
  const google = t => t.type === 'gmail' || t.type === 'google-calendar';
  const signed = t => google(t) || t.type === 'outlook' || t.type === 'outlook-calendar';
  const card = (value, icon, name, desc, on, avail) => `<label class="pv${on ? ' on' : ''}${avail ? '' : ' off'}"><input type="radio" name="ctype" value="${esc(value)}" ${on ? 'checked' : ''} ${avail ? '' : 'disabled'}><span class="pv-i">${icon}</span><b>${esc(name)}</b><span class="k">${esc(desc)}</span>${avail ? '' : '<span class="pv-soon">coming</span>'}</label>`;
  const mine = t => card(t.type, ICON[t.type] || '', (SHORT[t.type] || [t.name])[0], (SHORT[t.type] || [, t.description])[1], t.type === c.type, t.available);
  const app = types.filter(t => t.type.startsWith('macos-')), goo = types.filter(signed), rest = types.filter(t => !t.type.startsWith('macos-') && !signed(t));
  // Microsoft mail is there (M2 2.5a); its calendar comes next.
  const soon = [card('', ICON.icloud, 'iCloud', kind === 'mail' ? 'iCloud Mail' : 'iCloud Calendar', false, false)];
  const grid = `<div class="pvg">${[...app.map(mine), ...goo.map(mine), ...soon, ...rest.map(mine)].join('')}</div>`;
  const t = types.find(x => x.type === c.type);
  if (!t) return grid;
  if (!google(t)) return grid + `<p class="k pv-about">${esc(t.description)}</p>`;  // Outlook: read only, nothing to choose
  const mail = kind === 'mail', w = c.access === 'write';
  const level = (value, name, desc, on, avail, note) => `<label class="cw-lv${on ? ' on' : ''}${value ? ' w' : ''}${avail ? '' : ' off'}"><input type="radio" name="clevel" value="${value}" ${on ? 'checked' : ''} ${avail ? '' : 'disabled'}><span><b>${name}</b>${note || ''}<span class="k">${desc}</span></span></label>`;
  return grid + `<div class="cw-lvh">What Zetlyn may do in ${mail ? 'Gmail' : 'your Google calendars'}</div><div class="cw-lvg">
    ${level('', 'Read only', mail ? 'Reads your Gmail. No password is kept; you can withdraw it at any time.' : 'Reads the calendars you pick. No password is kept; you can withdraw it at any time.', !w, true)}
    ${level('write', 'Read and write', mail ? 'Also puts a reply draft into your Gmail drafts, each time only when you press “Save as draft in Gmail”. Never sends, changes or deletes a mail.' : 'Also adds an appointment to a calendar you picked, each time only when you press “Add to calendar”. Never changes or deletes one.', w, CONN.gwrite, CONN.gwrite ? '' : ' <span class="k">· not offered by this build</span>')}</div>
    <details class="pv-why"><summary class="k">Why read only stays read only</summary><p class="k">Zetlyn has two separate apps at Google: one with only reading permissions, one that may also write. A read-only connection signs in through the first. Even if Zetlyn, a fault in it, or anyone who got hold of this computer tried to create, change, send or delete something through it, Google refuses it: that app was never given the permission. Read and write is another connection with its own sign-in; one cannot become the other.</p></details>`;
}
function connAccBody() {
  const {c, src, others, old} = CONN;
  const tryBtn = (label, ph) => `<p class="acts" style="margin-top:6px"><button class="small" type="button" id="ctry">${label}</button><span class="k" id="ctrynote">${CONN.tried && CONN.tried !== 'kept' ? '✓ ' + esc(CONN.tried) : ''}</span></p>`;
  if (c.type === 'macos-mail') {
    const taken = a => others.find(o => o.accounts.some(x => x.id === a.id));
    return (src ? src.problems : '') + (c.accounts.length > 1 ? `<div class="problem">It reads ${c.accounts.length} accounts in one area. Keep one here, and add the others as their own connections, each in its own area.</div>` : '')
      + (src && src.list.length ? src.list.map(a => { const o = taken(a);
        return `<label class="opt${o ? ' off' : ''}" style="margin:4px 0"><input type="radio" name="cacc" value="${esc(a.id)}" ${c.accounts.length === 1 && c.accounts[0].id === a.id ? 'checked' : ''} ${o ? 'disabled' : ''}><span><b>${esc(a.name)}</b> <span class="k">${esc(a.addresses.join(', '))}${o ? ' · read by “' + esc(o.name) + '”' : ''}</span></span></label>`; }).join('')
        + (src.list.length > 1 && !old ? '<p class="k">One account here. Add a connection for each other account, each in its own area.</p>' : '')
      : src && !src.problems ? '<p class="k">No account found in the Mail app.</p>' : '');
  }
  if (c.type === 'outlook' || (c.type === 'outlook-calendar' && !(CONN.gsign || (old && old.google && old.google.account)))) {
    const who = CONN.gsign ? CONN.gsign.account : old && old.google && old.google.account;
    const btn = `<p class="acts" style="margin-top:8px"><button class="small${who ? ' quiet' : ''}" type="button" id="cgsign">${who ? 'Sign in again' : 'Sign in with Microsoft'}</button><span class="k" id="cgnote">${esc(CONN.gnote || '')}${CONN.glink ? ` <a href="${esc(CONN.glink)}" target="_blank" rel="noopener">Open the sign-in</a>` : ''}</span></p>`;
    if (!who) return `<p class="k" style="margin-top:0">Microsoft opens in a new tab: sign in there (Outlook.com, Hotmail or your work account) and allow Zetlyn to <b>${c.type === 'outlook' ? 'read your mail' : 'read your calendars'}</b>. Zetlyn asks for nothing else: no sending, no changes.</p>` + btn;
    return `<p style="margin:0">Signed in as <b>${esc(who)}</b> <span class="k">· Outlook, read only</span></p>` + btn;
  }
  if (c.type === 'google-calendar' || c.type === 'gmail') {
    const who = CONN.gsign ? CONN.gsign.account : old && old.google && old.google.account;
    const mail = c.type === 'gmail';
    const writes = c.access === 'write';
    const btn = `<p class="acts" style="margin-top:8px"><button class="small${who ? ' quiet' : ''}" type="button" id="cgsign">${who ? 'Sign in again' : 'Sign in with Google'}</button><span class="k" id="cgnote">${esc(CONN.gnote || '')}${CONN.glink ? ` <a href="${esc(CONN.glink)}" target="_blank" rel="noopener">No tab? Open Google’s page</a>` : ''}</span></p>`;
    if (!who) return `<p class="k" style="margin-top:0">Google opens in a new tab: sign in there and allow Zetlyn to <b>${mail ? (writes ? 'read your email and manage drafts' : 'read your email messages') : (writes ? 'view and edit events on your calendars' : 'view your calendars')}</b>. No password is kept, and you can withdraw it at any time in your Google account. Then come back to this page.</p>` + btn;
    if (mail) return `<p style="margin:0">Signed in as <b>${esc(who)}</b> <span class="k">· Gmail, ${writes ? 'read and write (drafts only after your OK)' : 'read only'}</span></p>` + btn;
    if (!src) return `<p style="margin:0">Signed in as <b>${esc(who)}</b></p>` + btn;
  }
  if (c.type === 'macos-calendar' || (c.type === 'google-calendar' || c.type === 'outlook-calendar')) {
    const taken = x => others.find(o => o.calendars.some(y => y.id === x.id));
    const byAcc = {};
    for (const x of (src ? src.list : [])) (byAcc[x.account || 'Other'] = byAcc[x.account || 'Other'] || []).push(x);
    return (src ? src.problems : '') + (Object.entries(byAcc).map(([acc, xs]) => `<div class="k" style="margin:10px 0 2px">${esc(acc)}</div>` + xs.map(x => { const o = taken(x);
      return `<label class="opt${o ? ' off' : ''}" style="margin:2px 0"><input type="checkbox" data-ccal="${esc(x.id)}" ${c.calendars.some(y => y.id === x.id) ? 'checked' : ''} ${o ? 'disabled' : ''}><span>${esc(x.title)}${x.events ? ` <span class="k">· ${x.events} in 60 days</span>` : ''}${o ? ` <span class="k">· read by “${esc(o.name)}”</span>` : ''}</span></label>`; }).join('')).join('')
      || (src && !src.problems ? `<p class="k">No calendar found ${c.type === 'macos-calendar' ? 'in the Calendar app' : 'in this account'}.</p>` : ''))
      + '<p class="k">Each calendar belongs to one connection, and so to one area: a family calendar in your own account can go to Family.</p>'
      + ((c.type === 'google-calendar' || c.type === 'outlook-calendar') ? `<p class="k" style="margin:10px 0 0">Signed in as <b>${esc(CONN.gsign ? CONN.gsign.account : old && old.google && old.google.account || '')}</b></p><p class="acts" style="margin-top:6px"><button class="small quiet" type="button" id="cgsign">Sign in again</button><span class="k" id="cgnote">${esc(CONN.gnote || '')}</span></p>` : '');
  }
  if (c.type === 'imap') return `<p class="k" style="margin-top:0">Your address and an <b>app password</b>, not your normal password: Gmail (<a href="https://myaccount.google.com/apppasswords" target="_blank" rel="noopener">make one ↗</a>, needs 2-step verification), iCloud (<a href="https://account.apple.com" target="_blank" rel="noopener">account.apple.com ↗</a> → App-Specific Passwords), Outlook, GMX, web.de give one too. It stays on this computer, sealed, and is never shown again. Zetlyn only reads: it cannot send, move, delete or mark mail as read.</p>
      <p><label class="k" for="cuser">Address</label><input class="field" id="cuser" autocomplete="off" value="${esc(c.server ? c.server.user : '')}" placeholder="you@gmail.com" style="max-width:360px"></p>
      <p><label class="k" for="csecret">App password</label><input class="field" id="csecret" type="password" autocomplete="new-password" placeholder="${old ? 'kept sealed · type a new one to change it' : 'e.g. abcd efgh ijkl mnop'}" style="max-width:360px"></p>
      <p><label class="k" for="chost">Server</label><input class="field" id="chost" value="${esc(c.server ? c.server.host : '')}" placeholder="filled in from the address" style="max-width:260px"> <input class="field" id="cport" value="${esc(c.server ? c.server.port : 993)}" style="max-width:80px" inputmode="numeric"> <span class="k" id="chostnote"></span></p>
      ${tryBtn('Try the login')}`;
  if (c.type === 'ics') return `<p class="k" style="margin-top:0">The calendar's <b>secret iCal address</b>: Google Calendar → the calendar's settings → “Secret address in iCal format”; iCloud → share the calendar as a public calendar; Outlook → Settings → Shared calendars → Publish. It can only be read from. It stays on this computer, sealed, and is never shown again.</p>
      <p><label class="k" for="csecret">Secret iCal address</label><input class="field" id="csecret" type="password" autocomplete="off" placeholder="${old ? 'kept sealed · paste a new one to change it' : 'https://… or webcal://…'}" style="max-width:520px"></p>
      ${tryBtn('Read it')}`;
  return '';
}
function connAreaBody() {
  const {c} = CONN;
  return `${CONN.old ? `<p class="k" style="margin-top:0">Its ${connWhat()} belong to this area: only its mandates see them.</p>` : ''}${connSel('carea', [...Object.entries(AREAS).map(([k, a]) => [k, a.name]), ['+', '+ New area…']], c.area)}
    <div class="cn-newarea" id="cnewarea" hidden><input class="field" id="cnan" placeholder="e.g. Company A, Family, Club" style="max-width:260px"> <select id="cnak" style="width:auto">${Object.entries(AREA_KIND).filter(([k]) => k !== 'goal').map(([k, l]) => `<option value="${k}" ${k === 'other' ? 'selected' : ''}>${l}</option>`).join('')}</select> <button class="small" type="button" id="cnaadd">Add area</button> <button class="small quiet" type="button" id="cnacancel">Cancel</button> <span class="err" id="cnamsg"></span></div>`;
}
function connDetailBody() {
  const {c, old, kind} = CONN;
  const name = `<p style="margin-top:0"><label class="k" for="cname">Name</label><input class="field" id="cname" value="${esc(c.name)}" style="max-width:360px" placeholder="${kind === 'mail' ? 'e.g. Company mail, Private invoices' : 'e.g. Family calendars'}"></p>`;
  const on = old ? `<p><label class="opt" style="margin:0"><input type="checkbox" id="con" ${c.on ? 'checked' : ''}><span>On: it reads${kind === 'mail' ? ' new mail' : ' appointments'}</span></label></p>` : '';
  if (kind !== 'mail') return name + on + `<p class="k">${c.type === 'ics' || c.type === 'google-calendar' || c.type === 'outlook-calendar' ? 'Read when something needs its appointments (Today, Ahead, the briefing, finding a date, a mandate), at most every 15 minutes; kept in memory only.' : 'Read when needed: for the morning briefing, and before Zetlyn answers in its area.'}</p>`;
  const sum = `${EVERY_LABEL(c.every_minutes)}`;
  if (!CONN.open.det) return name + on + `<p class="cw-sum"><span>${esc(sum)}</span> <button class="small quiet" type="button" id="cdet">Change</button></p>`;
  return name + on + connMailFields() + `<p class="k" style="margin-top:12px">For every mail connection: <a href="/start/mail" data-go="/start/mail">which mail it may read, and senders it never looks at</a>.</p>`;
}
/// A mail connection's details: how often it looks. Which mail and how far back are each task's
/// (its start), not the connection's (2026-12-27, founder: a connection is only the access).
function connMailFields() {
  const {c} = CONN;
  return `<p style="margin-top:0"><label class="k" for="cevery">How often it looks</label>${connSel('cevery', CONN.every.map(m => [m, EVERY_LABEL(m)]), c.every_minutes)}</p>
    <p class="k" style="margin:6px 0 0">Which mail and how far back each task decides at its start: a connection only gives access, it takes nothing by itself.</p>`;
}
/// The account part of a connection that exists, in short.
function connAccSum() {
  const {c, old} = CONN;
  if (c.type === 'macos-mail') return c.accounts.length ? c.accounts.map(a => `${a.name} (${a.addresses.join(', ')})`).join(', ') : 'no account';
  if (c.type === 'macos-calendar') return c.calendars.map(x => x.title).join(', ') || 'no calendar';
  if (c.type === 'imap') return `${c.server ? c.server.user + ' · ' + c.server.host : ''}, password sealed`;
  if ((c.type === 'google-calendar' || c.type === 'outlook-calendar')) return `${old && old.google && old.google.account || (CONN.gsign && CONN.gsign.account) || 'not signed in'} · ${c.calendars.map(x => x.title).join(', ') || 'no calendar'}`;
  if (c.type === 'outlook') return `${old && old.google && old.google.account || (CONN.gsign && CONN.gsign.account) || 'not signed in'} · Outlook, read only`;
  if (c.type === 'gmail') return `${old && old.google && old.google.account || 'not signed in'} · Gmail, ${old && old.access === 'write' && old.google && old.google.level === 'write' ? 'read and write' : 'read only'}`;
  return old && old.link ? `“${old.link.title || 'calendar'}”, ${old.link.events} event${old.link.events === 1 ? '' : 's'}, link sealed` : 'link sealed';
}
async function connDraw() {
  const {c, old, box, kind} = CONN;
  if ((connApp(c.type) && (!old || CONN.open.acc)) || ((c.type === 'google-calendar' || c.type === 'outlook-calendar') && (CONN.gsign || (old && CONN.open.acc)))) {
    if (!CONN.src || CONN.src.type !== c.type) { box.querySelector('.cw-wait') || box.insertAdjacentHTML('beforeend', '<p class="k cw-wait">Looking…</p>'); await connSource(); }
  }
  const accTitle = kind === 'mail' ? (c.type === 'imap' ? 'Mail account' : 'Which account') : (c.type === 'ics' ? 'The calendar link' : 'Which calendars');
  const acts = `<p class="acts" style="margin-top:18px"><button type="button" id="csave" ${old || connAccDone() ? '' : 'disabled'}>${old ? 'Save' : 'Add connection'}</button>${CONN.inline ? '' : `<button class="quiet" type="button" data-go="${connTab(kind)}">Cancel</button>`}${old ? '<span style="flex:1"></span><button class="quiet" type="button" id="cremove">Remove</button>' : ''}<span class="err" id="cmsg"></span></p>`;
  let html;
  if (old && !CONN.inline) {
    // One connection (2026-12-24, founder: clearer): name and level on top, then how far it read,
    // then its settings as rows; where the data sits folded away.
    const google = c.type === 'gmail' || c.type === 'google-calendar';
    const writes = old.access === 'write';
    const t = CONN.types.find(x => x.type === c.type);
    const badge = google ? `<span class="cn-badge${writes ? ' w' : ''}">${writes ? 'read and write' : 'read only'}</span>` : '';
    const lvNote = !google ? '' : writes && old.google && old.google.level === 'read'
      ? `<p class="k cn-lv"><b style="color:var(--bad)">Google granted reading only at the last sign-in:</b> this connection cannot write until you sign in again (Calendars or Account → Change) and allow writing.</p>`
      : writes
      ? `<p class="k cn-lv">Signed in through Zetlyn’s second Google app, the one that may also write. Zetlyn ${c.type === 'gmail' ? 'puts a reply draft into your Gmail drafts' : 'adds an appointment to a calendar you picked'} only when you press the button for it; it never sends, changes or deletes. A read-only connection is another connection.</p>`
      : `<p class="k cn-lv">Signed in through Zetlyn’s Google app that has only reading permissions: even if Zetlyn, a fault in it or anyone else tried to create, change, send or delete something through it, Google refuses it. Writing would be another connection, with its own sign-in.</p>`;
    // `edit` is a function: a row's form is only built when the row is open.
    const row = (key, label, value, edit, btn) => `<div class="cn-row"><span class="k">${label}</span><span>${value}</span>${btn !== undefined ? btn : CONN.open[key] ? '<span></span>' : `<button class="small quiet" type="button" data-cwopen="${key}">Change</button>`}${CONN.open[key] && edit ? `<div class="cn-edit">${edit()}</div>` : ''}</div>`;
    const accLabel = kind === 'mail' ? 'Account' : c.type === 'ics' ? 'Calendar link' : 'Calendars';
    const tryBtn = c.type === 'imap' || c.type === 'ics' ? ` <button class="small quiet" type="button" id="ccheck">${c.type === 'imap' ? 'Try the login' : 'Read it now'}</button> <span class="k" id="cchecknote"></span>` : '';
    const mailSum = `${EVERY_LABEL(c.every_minutes)}`;
    const editing = ['acc', 'area', 'name', 'det'].some(k => CONN.open[k]) || CONN.gsign;
    html = `<div class="cn-top"><div><h2>${connHead(kind, old.name)}</h2><div class="k"><span class="dot ${!old.on ? '' : old.ok === false || (old.google && old.google.signed_out) ? 'you' : 'ok'}"></span>${esc(t ? t.name : c.type)} · area ${esc(areaName(old.area))} · ${!old.on ? 'off' : old.google && old.google.signed_out ? '<b style="color:var(--bad)">signed out: reads nothing</b>' : 'on'}</div></div>${badge}</div>${lvNote}
      ${google && old.google && old.google.signed_out ? `<div class="cn-out" role="alert"><h3>Signed out at Google</h3><p>${esc(firstSentence(old.google.signed_out).replace(/: sign in again\.?$/, '').replace(/^the provider/i, 'Google').replace(/^./, x => x.toUpperCase()))}. Zetlyn reads nothing from this connection until you sign in again${writes ? ' (and can write nothing)' : ''}.</p>
        ${CONN.gsign ? `<p><b>✓ Signed in as ${esc(CONN.gsign.account)}.</b> ${old.google && old.google.account === CONN.gsign.account ? 'Saving…' : 'This is another account: pick its calendars, then press Save below.'}</p>` : `<p class="acts" style="margin:0"><button type="button" id="cgsign">Sign in with Google again</button><span class="k" id="cgnote">${esc(CONN.gnote || '')}${CONN.glink ? ` <a href="${esc(CONN.glink)}" target="_blank" rel="noopener">No tab? Open Google’s page</a>` : ''}</span></p>`}</div>` : ''}
      <section class="ab-card cn-status" id="cactivity"><p class="k" style="margin:0">Loading…</p></section>
      <section class="ab-card cn-set"><h3>Settings</h3>
        ${row('acc', accLabel, esc(connAccSum()) + tryBtn, connAccBody)}
        ${row('area', 'Area', esc(areaName(c.area)), connAreaBody)}
        ${row('name', 'Name', esc(c.name), () => `<input class="field" id="cname" value="${esc(c.name)}" style="max-width:360px">`)}
        ${kind === 'mail' ? row('det', 'How it looks', esc(mailSum), connMailFields) : ''}
        ${row('on', 'Reads', old.on ? `on · ${kind === 'mail' ? EVERY_LABEL(c.every_minutes) : 'when needed'}` : 'off: reads nothing', null, `<button class="small quiet" type="button" id="conoff">${old.on ? 'Switch off' : 'Switch on'}</button>`)}
      </section>
      <details class="cn-more"><summary>Where the data sits and whom Zetlyn asks</summary><div id="cdetails"><p class="k">…</p></div></details>
      <p class="acts" style="margin-top:18px">${editing ? '<button type="button" id="csave">Save</button><button class="quiet" type="button" id="ccancel">Cancel</button>' : ''}<span style="flex:1"></span><button class="quiet" type="button" id="cremove">Remove</button><span class="err" id="cmsg"></span></p>`;
  } else if (old) {
    const part = (title, right, body) => `<section class="ab-card cw-part"><div class="cw-ph"><h3>${title}</h3>${right || ''}</div>${body}</section>`;
    const t = CONN.types.find(x => x.type === c.type);
    html = `<div class="k"${CONN.inline ? ' hidden' : ''}><span class="dot ${!old.on ? '' : old.ok === false ? 'you' : 'ok'}"></span>${esc(connFact(old))}</div>
      ${CONN.inline ? '' : `<h2 style="margin:4px 0 4px">${connHead(kind, old.name)}</h2>`}
      ${part(accTitle.replace('Which ', '').replace(/^./, x => x.toUpperCase()), CONN.open.acc ? '' : '<button class="small quiet" type="button" data-cwopen="acc">Change</button>',
        `<p class="k" style="margin:0 0 6px">${esc(t ? t.name : c.type)}</p>` + (CONN.open.acc ? connAccBody() : `<p style="margin:0">${esc(connAccSum())}</p>${c.type === 'imap' || c.type === 'ics' ? `<p class="acts" style="margin-top:6px"><button class="small quiet" type="button" id="ccheck">${c.type === 'imap' ? 'Try the login now' : 'Read it now'}</button><span class="k" id="cchecknote"></span></p>` : ''}`))}
      ${part('Area', '', connAreaBody())}
      ${part(kind === 'mail' ? 'Name and details' : 'Name', '', connDetailBody())}
      ${acts}`;
  } else {
    const done = connAccDone();
    // A step done folds into one line with Change; picking calendars stays open (several at once).
    const st = (n, title, lead, state, body, sum) => { const fold = state === 'done' && sum && CONN.step !== n;
      return `<section class="ab-card gd-step ${state}"><div class="gd-head"><span class="gd-n">${state === 'done' ? '✓' : CONN.inline ? 'abcd'[n - 1] : n}</span><div><h3>${title}</h3><p>${fold ? `<b class="cw-done">${esc(sum)}</b>` : lead}</p></div>${fold ? `<button class="small quiet" type="button" data-cwstep="${n}">Change</button>` : ''}</div>${state === 'later' || fold ? '' : `<div class="gd-body">${body}</div>`}</section>`; };
    const tname = ((CONN.types.find(x => x.type === c.type) || {}).name || '') + (c.type === 'gmail' || c.type === 'google-calendar' ? (c.access === 'write' ? ' · read and write' : ' · read only') : '');
    const sum2 = c.type === 'macos-mail' && c.accounts[0] ? `${c.accounts[0].name} · ${c.accounts[0].addresses.join(', ')}` : c.type === 'imap' ? `${c.server ? c.server.user : ''} · ${CONN.tried}` : c.type === 'ics' ? CONN.tried : '';
    const lead2 = c.type === 'imap' ? 'Your address and an app password; the login is tried right away.' : c.type === 'ics' ? 'Paste the link; Zetlyn reads it right away.' : c.type === 'macos-calendar' ? 'Pick the calendars; each belongs to one connection only.' : c.type === 'google-calendar' ? 'Sign in at Google, then pick the calendars.' : c.type === 'gmail' ? 'Sign in at Google; Zetlyn may then read your mail, nothing else.' : c.type === 'outlook' ? 'Sign in at Microsoft; Zetlyn may then read your mail, nothing else.' : c.type === 'outlook-calendar' ? 'Sign in at Microsoft, then pick the calendars.' : kind === 'mail' ? 'One account per connection: its mail belongs to one area.' : 'Pick how it reads first; then its calendars.';
    html = `${CONN.inline ? '' : `<h2 style="margin:4px 0 0">New ${kind} connection</h2>`}
      <div class="gd-steps">
      ${st(1, 'How Zetlyn reads it', kind === 'mail' ? 'Pick where your mail is; for Google, also what Zetlyn may do.' : 'Pick where your calendars are; for Google, also what Zetlyn may do.', c.type ? 'done' : 'now', connTypeBody(), tname)}
      ${st(2, accTitle, lead2, !c.type ? 'later' : done ? 'done' : 'now', connAccBody(), sum2)}
      ${st(3, 'Which area', `Only the mandates of this area see its ${connWhat()}.`, done ? 'now' : 'later', connAreaBody())}
      ${st(4, kind === 'mail' ? 'Name and details' : 'Name', kind === 'mail' ? 'Sensible defaults: change them if you like.' : 'How it shows in Zetlyn.', done ? 'now' : 'later', connDetailBody() + acts)}
      </div>`;
  }
  box.innerHTML = `<div class="cw${CONN.inline ? ' cw-nested' : ''}">${html}</div>`;
  if ($('csecret') && CONN.secret) $('csecret').value = CONN.secret;
  if ($('cactivity')) connActivity(old);
}
/// How a connection is doing (2026-12-24, founder: only when it last read and how much it has, as a
/// percentage with a bar; no log): last access, next read, synchronised. Where its data sits and
/// whom Zetlyn asks are in the folded details. Refreshed every 30 seconds while shown.
async function connActivity(c) {
  const box = $('cactivity');
  if (!box) return;
  clearTimeout(connActivity.t);
  let a;
  try { a = await get('/api/connections/' + encodeURIComponent(c.id) + '/activity'); }
  catch (e) { box.innerHTML = '<p class="err" style="margin:0">' + esc(e.message) + '</p>'; return; }
  if (!document.body.contains(box)) return;
  const L = a.live, last = L.last, lastAt = Math.max(last ? last.at : 0, L.used || 0);
  const failed = last && !last.ok;
  const access = lastAt ? `<b>${esc(ago(lastAt))}</b> <span class="k">(${esc(at(lastAt))})${last && last.at === lastAt && last.ok && last.note ? ' · ' + esc(last.note) : L.used === lastAt ? ' · used for the briefing, an answer or Ahead' : ''}</span>`
    : `<span class="k">${c.type === 'macos-calendar' ? 'not used yet since Zetlyn started: it reads when needed' : 'not yet since Zetlyn started'}</span>`;
  const next = !c.on ? '<span class="k">never: the connection is off</span>' : L.idle ? `<span class="k">not now: ${esc(L.idle.replace(/^not read: /, ''))}</span>` : L.next ? `${esc(at(L.next))} <span class="k">· ${c.kind === 'mail' ? EVERY_LABEL(c.every_minutes) : 'if something still needs it'}</span>` : c.kind === 'calendar' ? '<span class="k">when needed: Today, Ahead, the briefing, an answer</span>' : '<span class="k">—</span>';
  const p = L.progress, pct = p && p.total ? Math.round(100 * p.done / p.total) : null;
  const sync = failed ? `<span class="err">${esc(last.note)}</span><div class="cn-bar bad"><i style="width:${pct || 0}%"></i></div>`
    : pct === null ? '<span class="k">nothing read yet since Zetlyn started</span>'
    : `<b>${pct} %</b>${p.what ? ` <span class="k">· ${esc(p.what)}</span>` : ''}<div class="cn-bar" role="progressbar" aria-valuenow="${pct}" aria-valuemin="0" aria-valuemax="100"><i style="width:${pct}%"></i></div>`;
  box.innerHTML = `<div class="cn-srow"><span class="k">Last access</span><span>${access}</span><span class="k">Next read</span><span>${next}</span><span class="k">Synchronised</span><span>${sync}</span></div>`;
  const det = $('cdetails');
  if (det) det.innerHTML = `<p style="margin:8px 0 2px"><b>What it holds</b></p><ul>${a.holds.map(h => `<li>${esc(h)}</li>`).join('')}</ul>
    <p style="margin:8px 0 2px"><b>Where it sits</b></p><ul>${a.where.map(w => `<li>${esc(w)}</li>`).join('')}</ul>
    <p style="margin:8px 0 2px"><b>Whom Zetlyn asks</b></p><p style="margin:0;font-size:14px">${esc(a.outside)}</p>`;
  connActivity.t = setTimeout(() => connActivity(c), 30000);
}
/// The name follows the account, calendars or address until you type your own.
function connAutoName() {
  const {c} = CONN;
  if (CONN.named) return;
  if (c.type === 'macos-mail') c.name = c.accounts[0] ? c.accounts[0].name : '';
  else if (c.type === 'macos-calendar') c.name = c.calendars.slice(0, 3).map(x => x.title).join(', ') + (c.calendars.length > 3 ? ` +${c.calendars.length - 3}` : '');
  else if (c.type === 'imap') c.name = c.server && c.server.user || '';
  else if (c.type === 'ics') c.name = c.name || 'Calendar';
  else if (c.type === 'google-calendar' || c.type === 'gmail' || c.type === 'outlook' || c.type === 'outlook-calendar') c.name = CONN.gsign ? CONN.gsign.account : c.name;
}
/// Sign in with Google: the tab opens at once (a later one would be blocked), then Zetlyn waits
/// until the browser is back and lists the account's calendars.
async function connGoogle() {
  const me = CONN, {old} = me;
  const who = me.gsign ? me.gsign.account : old && old.google && old.google.account;
  const tab = window.open('about:blank', '_blank');
  let r;
  const ms = me.c.type === 'outlook' || me.c.type === 'outlook-calendar', pname = ms ? 'Microsoft' : 'Google';
  try { r = await post('/api/oauth/start', {provider: ms ? 'microsoft' : 'google', purpose: me.c.kind === 'mail' ? 'mail' : 'calendar', level: me.c.access === 'write' ? 'write' : 'read', ...(who ? {hint: who} : {})}); }
  catch (err) { if (tab) tab.close(); me.gnote = err.message; return connDraw(); }
  // Google's page gets no hold on this one.
  if (tab) { tab.opener = null; tab.location = r.url; } else window.open(r.url, '_blank', 'noopener');
  me.gnote = `Waiting for ${pname}: sign in in the new tab…`; me.glink = r.url;
  connDraw();
  let i = 0, again = false;
  for (; i < 400 && CONN === me; i++) {
    await new Promise(f => setTimeout(f, 1500));
    let st;
    try { st = await get('/api/oauth/' + encodeURIComponent(r.id)); } catch (err) { me.gnote = err.message; break; }
    if (st.state === 'waiting') continue;
    if (st.state === 'done') {
      const other = me.gsign && me.gsign.account !== st.account || (old && old.google && old.google.account !== st.account);
      if (other) me.c.calendars = [];
      me.gsign = {id: r.id, account: st.account}; me.gnote = ''; me.src = null; me.step = 0;
      connAutoName();
      // Signed in again to a connection that exists, with its account: nothing is left to decide,
      // so it is saved at once (2026-12-27, founder: "Press Save" was missed, it stayed signed out).
      again = !!old && !other && !me.inline;
    } else me.gnote = st.note;
    break;
  }
  me.glink = '';
  // As long as a sign-in may take at Google (10 minutes).
  if (i >= 400) me.gnote = 'The sign-in took too long: sign in again.';
  if (CONN !== me) return;
  connDraw();
  if (again) await connSave();
}
function connChange(e) {
  const t = e.target, {c} = CONN;
  if (t.name === 'clevel') { connRead(); CONN.step = 1; c.access = t.value === 'write' ? 'write' : ''; CONN.gsign = null; CONN.src = null; c.accounts = []; c.calendars = []; if (!CONN.named) c.name = ''; return connDraw(); }
  if (t.name === 'ctype') { connRead(); const [ty, lv] = t.value.split('|'); c.type = ty;
    // Google: the step stays open, so what Zetlyn may do is in view beside the sign-in.
    CONN.step = ty === 'gmail' || ty === 'google-calendar' || ty === 'outlook' || ty === 'outlook-calendar' ? 1 : 0; c.access = lv === 'write' ? 'write' : ''; CONN.gsign = null; CONN.src = null; c.accounts = []; c.calendars = []; CONN.tried = ''; CONN.secret = ''; if (!CONN.named) c.name = ''; return connDraw(); }
  if (t.name === 'cacc') { connRead(); CONN.step = 0; const a = CONN.src.list.find(x => x.id === t.value); c.accounts = a ? [{id: a.id, name: a.name, addresses: a.addresses}] : []; connAutoName(); return connDraw(); }
  if (t.dataset.ccal !== undefined) { connRead(); c.calendars = CONN.src.list.filter(x => CONN.box.querySelector(`[data-ccal="${CSS.escape(x.id)}"]`)?.checked).map(x => ({id: x.id, title: x.title})); connAutoName(); return connDraw(); }
  if (t.id === 'csecret' || t.id === 'cuser' || t.id === 'chost' || t.id === 'cport') {
    // What was tried no longer holds: try again.
    if (CONN.tried && CONN.tried !== 'kept') { connRead(); CONN.tried = ''; return connDraw(); }
  }
  if (t.id === 'carea') {
    if (t.value === '+') { $('cnewarea').hidden = false; $('cnan').focus(); }
    else { c.area = t.value; $('cnewarea').hidden = true; }
  }
}
async function connBlur(e) {
  if (e.target.id !== 'cuser') return;
  const a = $('cuser').value.trim();
  if (!a.includes('@') || $('chost').value.trim()) return;
  try { const r = await post('/api/connections/imap-server', {address: a}); if (r.known) { $('chost').value = r.host; $('cport').value = r.port; $('chostnote').textContent = 'known server'; } else $('chostnote').textContent = 'give your provider\'s IMAP server'; } catch {}
}
async function connClick(e) {
  if (e.target.id === 'ccancel') return connPage(CONN.id);
  if (e.target.id === 'conoff') {
    e.target.disabled = true;
    try { await post('/api/connections/' + encodeURIComponent(CONN.id), connBody({...CONN.old, on: !CONN.old.on})); say(CONN.old.on ? `${CONN.old.name} is off: it reads nothing until you switch it on.` : `${CONN.old.name} is on.`); } catch (err) { say(err.message); }
    return connPage(CONN.id);
  }
  const t = e.target, {c, id, old} = CONN;
  const step = t.closest('[data-cwstep]');
  if (step) { connRead(); CONN.step = +step.dataset.cwstep; return connDraw(); }
  const open = t.closest('[data-cwopen]');
  if (open) { connRead(); CONN.open[open.dataset.cwopen] = true; return connDraw(); }
  if (t.id === 'cdet') { connRead(); CONN.open.det = true; return connDraw(); }
  if (t.id === 'cnacancel') { $('cnewarea').hidden = true; $('carea').value = c.area; return; }
  if (t.id === 'cnaadd') {
    const name = $('cnan').value.trim();
    if (!name) { $('cnamsg').textContent = 'Give it a name.'; return; }
    try { const r = await post('/api/areas', {name, kind: $('cnak').value, goal: '', until: ''}); await loadAreas(); connRead(); c.area = r.id; say(`Area added: ${name}.`); return connDraw(); }
    catch (err) { $('cnamsg').textContent = err.message; }
    return;
  }
  if (t.id === 'ctry') {
    connRead();
    if (!CONN.secret && old) { $('ctrynote').textContent = ' type the new one first'; return; }
    $('ctrynote').textContent = c.type === 'imap' ? ' trying…' : ' reading…';
    connAutoName();
    try { const r = await post('/api/connections/try', connBody({...c, name: c.name || 'probe', secret: CONN.secret})); CONN.tried = r.note; CONN.step = 0; return connDraw(); }
    catch (err) { CONN.tried = ''; $('ctrynote').textContent = ' ' + err.message; }
    return;
  }
  if (t.id === 'ccheck') {
    $('cchecknote').textContent = ' trying…';
    try { const r = await post('/api/connections/' + encodeURIComponent(id) + '/check'); $('cchecknote').textContent = ' ' + r.note; } catch (err) { $('cchecknote').textContent = ' ' + err.message; }
    return;
  }
  if (t.id === 'cgsign') { connRead(); return connGoogle(); }
  if (t.id === 'cremove') {
    if (!confirm(`Remove “${old.name}”? It reads nothing more; mandates that name it read from their area's other connections.${old.type === 'google-calendar' || old.type === 'gmail' ? ' Zetlyn\'s access to your Google account is withdrawn too, unless another connection reads the same account.' : old.type === 'outlook' || old.type === 'outlook-calendar' ? ' Zetlyn forgets its access here; withdraw it in your Microsoft account too (account.microsoft.com → Privacy → Apps and services).' : ''}`)) return;
    try { const r = await post('/api/connections/' + encodeURIComponent(id) + '/remove'); say(r.note ? 'Removed. ' + r.note : 'Removed.'); go(connTab(CONN.kind)); } catch (err) { $('cmsg').textContent = err.message; }
    return;
  }
  if (t.id === 'csave') return connSave();
}
async function connSave() {
  const {id, c} = CONN;
  connRead();
  if ($('carea') && $('carea').value === '+') { $('cmsg').textContent = 'Add the new area first, or pick one.'; return; }
  if (!connAccDone() && (c.on || !id)) { $('cmsg').textContent = c.type === 'macos-mail' ? 'Pick the account it reads.' : c.type === 'macos-calendar' ? 'Pick a calendar.' : 'Try it first.'; return; }
  if (!c.name) connAutoName();
  if (!c.name) { $('cmsg').textContent = 'Give it a name.'; return; }
  // Also when saved by itself (signed in again), before the page has drawn its button.
  const btn = $('csave'), msg = t => $('cmsg') ? $('cmsg').textContent = t : say(t);
  if (btn) btn.disabled = true;
  if (CONN.secret) $('cmsg').textContent = c.type === 'imap' ? 'Trying the login…' : 'Reading the calendar…';
  try {
    const r = await post(id ? '/api/connections/' + encodeURIComponent(id) : '/api/connections/new', connBody({...c, secret: CONN.secret, sign_in: CONN.gsign ? CONN.gsign.id : ''}));
    CONN.secret = '';
    say(r.note || (id ? 'Saved.' : `Added: ${c.name}.`));
    if (CONN.done) return CONN.done(r);
    // A connection that exists stays on its page; a new one leads to its kind's tab.
    if (id && !CONN.inline) return connPage(id);
    go(connTab(CONN.kind));
  } catch (err) { msg(err.message); if (btn) btn.disabled = false; }
}

