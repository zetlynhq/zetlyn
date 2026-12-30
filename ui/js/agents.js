/* ---------- your public agent via the relay (PRODUCT.md §4, §7.4) ---------- */
document.addEventListener('click', async e => {
  const b = e.target.closest('[data-pmseen]');
  if (!b) return;
  e.stopPropagation();
  try { await post('/api/portrait-messages/' + encodeURIComponent(b.dataset.pmseen) + '/seen'); } catch (err) { say(err.message); }
  if (current.view === 'home') renderNeeds(); else if (current.view === 'settings') settings('portraits');
}, true);
let PORTRAIT = null;
/// Your public profiles: what each shows, the check before it goes, publishing, withdrawing, messages.
async function portraitsPage(id) {
  const box = $('portraitbody');
  let d;
  try { d = await get('/api/portraits'); } catch (e) { box.innerHTML = '<p class="err">' + esc(e.message) + '</p>'; return; }
  if (!id) {
    const state = p => p.published ? `published · ${p.published.entries} piece${p.published.entries === 1 ? '' : 's'} · as of ${esc(day(p.published.at))}` : p.withdrawn_at ? 'withdrawn' : 'not published';
    // The overview (2026-12-22, founder: improve it as the others): how it works, the profiles as
    // cards, the messages left on them.
    const url = p => `${String(p.server || '').replace(/\/$/, '')}/p/${p.handle}`;
    const unseen = d.messages.filter(m => !m.seen).length;
    const step = (icon, title, text) => `<div class="pt-step"><svg viewBox="0 0 24 24" aria-hidden="true">${icon}</svg><b>${title}</b><span>${text}</span></div>`;
    box.innerHTML = `<h2 style="margin:0 0 6px">Your public agent</h2>
      <p class="k" style="max-width:760px;margin:0">A profile on a relay such as zetlyn.com makes your own agent reachable for people and their agents. It answers from this computer, never without you.</p>
      <div class="pt-how">${step('<circle cx="12" cy="8" r="3.5"/><path d="M5 20c0-4 3-6.5 7-6.5s7 2.5 7 6.5"/>', 'Someone asks', 'on your profile page, or their agent sends a request')}<i aria-hidden="true">→</i>
        ${step('<rect x="5" y="10" width="14" height="10" rx="1.5"/><path d="M8 10V7a4 4 0 0 1 8 0v3"/>', 'The relay keeps it sealed', 'only this computer can open it; the relay sees who and when, never what')}<i aria-hidden="true">→</i>
        ${step('<path d="M5 12.5l4 4 10-10"/>', 'You decide', 'your agent drafts the answer; it goes out with your consent')}</div>
      <h3 class="tl-h">Your profiles</h3>
      <div class="ar-grid">${d.portraits.map(p => `<a class="ab-card pt-card" href="/settings/portraits/${esc(p.id)}" data-go="/settings/portraits/${esc(p.id)}">
          <div class="ar-head"><svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="8" r="3.5"/><path d="M5 20c0-4 3-6.5 7-6.5s7 2.5 7 6.5"/></svg><div><b class="ar-name">${esc(p.name)}</b><span class="k">${p.audience === 'public' ? 'public: listed in the directory' : 'by link only'}</span></div><span class="chev" aria-hidden="true">›</span></div>
          <p class="pt-url">${esc(url(p).replace(/^https?:\/\//, ''))}</p>
          <p class="tl-state"><span class="dot ${p.published ? 'ok' : ''}"></span>${p.published ? `published · ${p.published.entries} piece${p.published.entries === 1 ? '' : 's'} · as of ${esc(day(p.published.at))}` : p.withdrawn_at ? 'withdrawn' : 'not published yet'}</p>
        </a>`).join('')}
        <button class="ar-add" type="button" data-go="/settings/portraits/new"><b>+ New public profile</b><span>Your name, an address on the relay, a few sentences, and only what you choose to show. Nothing goes out before you publish.</span></button></div>
      <h3 class="tl-h">Messages left on your profile pages ${unseen ? `<span class="pt-new">${unseen} new</span>` : ''}</h3>
      ${d.messages.length ? `<div class="pt-msgs">${d.messages.map(m => `<div class="ab-card pt-msg${m.seen ? '' : ' new'}"><div class="pt-mhead"><b>${esc(m.from || 'Someone')}</b><span class="k">${esc(ago(m.at))}</span></div><p>${esc(m.text)}</p>${m.seen ? '' : `<button class="small quiet" data-pmseen="${esc(m.id)}">Got it</button>`}</div>`).join('')}</div>`
        : '<p class="k">None yet. Requests from other agents arrive in Needs you and under Your agent.</p>'}
      <p class="k pt-foot">${d.portraits.some(p => p.published) ? '<button class="small quiet" id="pfetch">Look at the relay now</button> ' : ''}Fetched by this computer every half minute, sealed on the way. Signing key of your profiles: <code>${esc(d.fingerprint)}</code></p>`;
    if ($('pfetch')) $('pfetch').onclick = async () => { try { const r = await post('/api/portraits/fetch'); say(r.new ? `${r.new} new message(s) or request(s).` : 'Nothing new.'); } catch (err) { say(err.message); } portraitsPage(); };
    return;
  }
  const old = id === 'new' ? null : d.portraits.find(p => p.id === id);
  if (id !== 'new' && !old) { box.innerHTML = '<p>No such profile. <a href="/settings/portraits" data-go="/settings/portraits">Your public agent</a></p>'; return; }
  const p = old ? clone(old) : {name: '', handle: '', audience: 'public', intro: '', server: d.server, released: []};
  PORTRAIT = {id: old ? old.id : null, p, d};
  crumbs([{label:'Settings', go:'/settings'}, {label:'Public agent', go:'/settings/portraits'}, {label: old ? old.name : 'New public profile', go:''}], 'a hand-off or a setting');
  const has = (k, i) => p.released.some(r => r.kind === k && r.id === i);
  // Long lists stay short: what is ticked, then the first 8; a search and "Show all" for the rest.
  const group = (title, list, note) => {
    const sorted = [...list].sort((a, b) => has(b.kind, b.id) - has(a.kind, a.id));
    const g = title.replace(/\W+/g, '');
    const rows = sorted.map((x, i) => `<label class="opt" style="margin:2px 0;padding:6px 10px" data-relrow="${g}" data-reltext="${esc((x.title + ' ' + x.group).toLowerCase())}" ${i >= 8 && !has(x.kind, x.id) ? 'hidden' : ''}><input type="checkbox" data-rel="${esc(x.kind)}" data-relid="${esc(x.id)}" ${has(x.kind, x.id) ? 'checked' : ''}><span>${esc(x.title)} <span class="k">· ${esc(x.group)}${x.area ? ' · ' + esc(areaName(x.area)) : ''}${x.sensitive ? ' · <b>sensitive</b>' : ''}</span></span></label>`).join('');
    const more = list.length > 8 ? `<p class="acts" style="margin:4px 0"><input class="field" data-relfilter="${g}" placeholder="Search ${list.length}…" style="max-width:260px"><button class="small quiet" data-relall="${g}">Show all ${list.length}</button></p>` : '';
    return `<h3 class="seth">${title} <span class="k" style="font-weight:400">· ${list.length}</span></h3>${note ? `<p class="k" style="margin-top:0">${note}</p>` : ''}${more}${rows || '<p class="k">Nothing here yet.</p>'}`;
  };
  const msgs = old ? d.messages.filter(m => m.portrait === old.id) : [];
  box.innerHTML = `<div class="k"><span class="dot ${old && old.published ? 'ok' : ''}"></span>${old ? (old.published ? `Published · as of ${esc(day(old.published.at))} · ${old.published.entries} piece${old.published.entries === 1 ? '' : 's'}` : old.withdrawn_at ? 'Withdrawn' : 'Not published') : 'New'}</div>
    <h2 style="margin:4px 0 12px">${esc(old ? old.name : 'New public profile')}</h2>
    <div class="connform pt-edit"><section class="ab-card pt-sec"><h3>The profile</h3>
    <p><label class="k" for="pname">Name, as visitors see it</label><input class="field" id="pname" value="${esc(p.name)}" style="max-width:360px" placeholder="e.g. Alex Morgan"></p>
    <p><label class="k" for="phandle">Its address</label><input class="field" id="phandle" value="${esc(p.handle)}" style="max-width:240px" placeholder="e.g. alex" ${old && old.published ? 'disabled' : ''}> <span class="k">a–z, 0–9 and -; the page is …/p/<i>address</i></span></p>
    <p><label class="k">For whom</label></p><label class="opt" style="margin:2px 0"><input type="radio" name="paud" value="public" ${p.audience === 'public' ? 'checked' : ''}><span>Public: listed in the relay's directory, so people and agents can find you</span></label><label class="opt" style="margin:2px 0"><input type="radio" name="paud" value="link" ${p.audience === 'link' ? 'checked' : ''}><span>By link only: not listed; whoever has the address can still reach your agent</span></label>
    <p style="margin-top:12px"><label class="k" for="pintro">Introduction</label><textarea class="field" id="pintro" rows="3" style="max-width:720px" placeholder="A few sentences in your own words: who you are, what people may ask you about">${esc(p.intro)}</textarea></p>
    <p><label class="k" for="pserver">Relay</label><input class="field" id="pserver" value="${esc(p.server)}" style="max-width:360px" placeholder="https://zetlyn.com"></p>
    <p><label class="k" for="pdomain">Your own website (optional): proves the profile is yours</label><input class="field" id="pdomain" value="${esc(p.domain || '')}" style="max-width:360px" placeholder="example.com"></p>
    <p class="k" style="margin-top:0;max-width:760px">Put a file at <code>https://<i>your-domain</i>/.well-known/zetlyn-agent.txt</code> with this one line: <code style="user-select:all">${esc(d.key || '')}</code>. The relay checks it when you publish; the directory then shows ✓ your domain beside your name.</p>
    </section><section class="ab-card pt-sec"><h3>What the profile shows</h3><p class="k" style="margin-top:0">Only what you tick is shown on the profile page, as text; nothing else, ever. It can be nothing. Your agent itself answers from this computer, with your consent. Sensitive things are marked: think twice.</p>
    ${group('About you', d.releasable.statements, 'Things about you that you confirmed.')}
    ${group('Your world', d.releasable.things, '')}
    ${group('Documents', d.releasable.documents, 'The whole text goes out.')}
    </section>
    <p class="acts" style="margin-top:18px"><button id="psave">${old ? 'Save' : 'Create'}</button>${old ? '<button class="quiet" id="pcheck">Check what would go out</button>' : ''}${old && old.published ? '<button class="quiet" id="pwithdraw">Withdraw</button>' : ''}<button class="quiet" data-go="/settings/portraits">Back</button><span class="err" id="pmsg"></span></p>
    <div id="pchecked"></div>
    ${old ? `<h3 class="seth">Messages left on this profile page</h3>${msgs.map(m => `<div class="setrow line"><span class="dot ${m.seen ? '' : 'you'}"></span><b>${esc(m.from || 'Someone')}</b><span class="k fact">${esc(m.text)}</span><span class="k">${esc(ago(m.at))}</span></div>`).join('') || '<p class="k">None yet.</p>'}` : ''}
    </div>`;
  $('psave').onclick = portraitSave;
  box.querySelectorAll('[data-relfilter]').forEach(f => f.oninput = () => {
    const q = f.value.trim().toLowerCase();
    box.querySelectorAll(`[data-relrow="${f.dataset.relfilter}"]`).forEach((r, i) => { r.hidden = q ? !r.dataset.reltext.includes(q) : i >= 8 && !r.querySelector('input').checked; });
  });
  box.querySelectorAll('[data-relall]').forEach(b => b.onclick = () => box.querySelectorAll(`[data-relrow="${b.dataset.relall}"]`).forEach(r => r.hidden = false));
  if ($('pcheck')) $('pcheck').onclick = portraitCheck;
  if ($('pwithdraw')) $('pwithdraw').onclick = async () => {
    if (!confirm('Withdraw this profile? The relay deletes it, its messages and the requests waiting there. Copies others made cannot be called back.')) return;
    try { await post('/api/portraits/' + encodeURIComponent(old.id) + '/withdraw'); say('Withdrawn.'); } catch (err) { $('pmsg').textContent = err.message; }
    portraitsPage(old.id);
  };
}
function portraitForm() {
  const {p} = PORTRAIT, box = $('portraitbody');
  return {...p, name: $('pname').value.trim(), handle: $('phandle').value.trim().toLowerCase(), audience: (box.querySelector('[name=paud]:checked') || {}).value || 'public', intro: $('pintro').value.trim(), server: $('pserver').value.trim(), domain: ($('pdomain') || {}).value ? $('pdomain').value.trim() : '',
    released: [...box.querySelectorAll('[data-rel]:checked')].map(c => ({kind: c.dataset.rel, id: c.dataset.relid})), at: 0};
}
async function portraitSave() {
  const f = portraitForm();
  try {
    const r = await post(PORTRAIT.id ? '/api/portraits/' + encodeURIComponent(PORTRAIT.id) : '/api/portraits/new', f);
    say(PORTRAIT.id ? 'Saved. Published copies change only when you publish again.' : 'Created. Check it, then publish.');
    if (!PORTRAIT.id) return go('/settings/portraits/' + encodeURIComponent(r.id));
    portraitsPage(PORTRAIT.id);
  } catch (err) { $('pmsg').textContent = err.message; }
}
async function portraitCheck() {
  const out = $('pchecked');
  try { await post('/api/portraits/' + encodeURIComponent(PORTRAIT.id), portraitForm()); } catch (err) { $('pmsg').textContent = err.message; return; }
  out.innerHTML = '<p class="k">Checking what the profile would show, and what looks private in it…</p>';
  let c;
  try { c = await post('/api/portraits/' + encodeURIComponent(PORTRAIT.id) + '/check'); } catch (err) { out.innerHTML = '<p class="err">' + esc(err.message) + '</p>'; return; }
  const f = c.findings;
  out.innerHTML = `<div class="box" style="max-width:none">
    <b>The profile would show ${c.entries.length} piece(s)</b> <span class="k">· ${Math.ceil(c.bytes / 1024)} KB, besides your name and introduction</span>
    ${f.length ? `<div class="problem" style="margin:10px 0"><b>Looks private: ${f.length}</b>${f.map(x => `<div class="k">${esc(x.what)} in “${esc(x.entry)}”: …${esc(x.excerpt)}…</div>`).join('')}<div style="margin-top:6px">Untick what should not go, or publish knowing it is public.</div></div>` : '<p class="k">Nothing that looks private was found in code.</p>'}
    <details style="margin-top:10px"><summary class="k">Everything that would go out</summary>${c.entries.map(e => `<div style="margin:6px 0"><b>${esc(e.title)}</b> <span class="k">· ${esc(e.kind)}</span><div class="k">${esc(e.text.slice(0, 600))}${e.text.length > 600 ? '…' : ''}</div></div>`).join('')}</details>
    <p class="acts" style="margin-top:12px"><button id="ppublish">Publish the profile</button></p></div>`;
  $('ppublish').onclick = async () => {
    if (!confirm(`Publish the profile to ${portraitForm().server || 'the relay'}, with ${c.entries.length} piece(s)? It is public from now on${f.length ? `, including ${f.length} thing(s) that look private` : ''}, and your agent can be reached there.`)) return;
    try { const r = await post('/api/portraits/' + encodeURIComponent(PORTRAIT.id) + '/publish'); say(`Published: ${r.url || ''}${r.domain_proved === true ? ' · your domain proves it ✓' : r.domain_proved === false ? ' · your domain does not prove it yet (its file does not name your key)' : ''}`); } catch (err) { $('pmsg').textContent = err.message; return; }
    portraitsPage(PORTRAIT.id);
  };
}

/// Your agent (A2A): who it is, what it runs on, the rules it keeps, whom it talks to, what passed.
async function myAgent() {
  const box = $('agentbody');
  let d;
  try { d = await get('/api/agents'); } catch (e) { box.innerHTML = '<p class="err">' + esc(e.message) + '</p>'; return; }
  const me = d.me, L = d.limits, P = Object.fromEntries(d.purposes.map(p => [p.id, p.label]));
  const name = id => (d.contacts.find(c => c.id === id) || {}).name || 'An agent';
  const week = d.exchanges.filter(x => x.at > Date.now() / 1000 - 7 * 86400);
  const n = f => week.filter(f).length;
  const standing = d.contacts.filter(c => !c.revoked).flatMap(c => Object.entries(c.rules).filter(([, l]) => l === 'alone').map(([p]) => `${esc(P[p] || p)} for <a href="/settings/agents/${esc(c.id)}" data-go="/settings/agents/${esc(c.id)}">${esc(c.name)}</a>`));
  const ST = {asks_you: 'waits for your consent', waiting: 'no answer yet', answered: 'answered', declined: 'declined'};
  const row = x => `<a class="setrow line" href="/settings/agents/${esc(x.contact)}" data-go="/settings/agents/${esc(x.contact)}"><span class="k" style="min-width:58px">${x.direction === 'in' ? 'In' : 'Out'}</span><b>${esc(name(x.contact))}</b><span class="k fact">${esc(P[x.purpose] || x.purpose)} · ${esc(ST[x.state] || x.state)}${x.by === 'standing' ? ' alone (standing consent)' : x.by === 'rule' ? ' (not shared)' : ''}${x.answer && !(x.context && x.context.surprise && x.direction === 'in') ? ' · ' + esc(x.answer) : ''}</span><span class="k">${esc(ago(x.updated))}</span></a>`;
  const q = (k, v) => `<div><div class="k">${k}</div><div>${v}</div></div>`;
  // The page (2026-12-22, founder: improve it as the others): your agent large, the week in
  // figures, its identity and its rules side by side, the agents it knows as cards, the history.
  const live = d.contacts.filter(c => !(c.revoked && / \(demo\)$/.test(c.name)));
  const fig = (v, label) => `<div><b>${v}</b><span>${label}</span></div>`;
  const rule = (title, text) => `<div class="ag-rule"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 3l7 3v5c0 5-3 8-7 10-4-2-7-5-7-10V6z"/></svg><div><b>${title}</b><span>${text}</span></div></div>`;
  const LV2 = {no: 'not shared', ask: 'asks you', alone: 'answers alone'};
  box.innerHTML = `<div class="ab-head ag-head"><svg viewBox="0 0 512 512" aria-hidden="true">${frMark()}</svg><div><h2>${esc(me.name)} <button class="small quiet" id="agrename2">Rename</button></h2>
      <p><span class="dot ${me.paused ? 'you' : 'ok'}"></span> ${me.paused ? 'Paused: it answers no one' : 'On: it answers connected agents within your rules'}</p></div></div>
    ${me.name === 'Zetlyn' ? '<div class="box" style="max-width:none;margin:6px 0 10px">Other agents see yours as just “Zetlyn”. <b>Give it your name</b> (e.g. “Alex’s Zetlyn”), so the people you connect know whose agent asks. <button class="small" id="agnamenow">Name it</button></div>' : ''}
    <div class="ab-figs ag-week">${fig(n(x => x.direction === 'in'), 'requests in, this week')}${fig(n(x => x.direction === 'in' && x.state === 'answered'), 'answered')}${fig(n(x => x.by === 'rule' || (x.direction === 'in' && x.by === 'you' && x.state === 'declined')), 'not shared')}${fig(n(x => x.direction === 'out'), 'asked by you')}</div>
    <div class="ab-grid">
      <section class="ab-card"><h3>Its identity</h3>
        <div class="ag-kv"><span>Model for drafts</span><b>${me.model ? esc(me.model) : 'none set'}</b></div>
        <div class="ag-kv"><span>Reachable</span><b>${esc(me.reach)}</b></div>
        <div class="ag-kv"><span>Protocol</span><b>${esc(me.protocol)}</b></div>
        <div class="ag-kv"><span>Its card</span><b><a href="${esc(me.card_url)}" target="_blank" rel="noopener">agent-card.json ↗</a> <span class="k">signed</span></b></div>
        <div class="ag-kv"><span>Key fingerprint</span><b><code>${esc(me.fingerprint)}</code></b></div>
        <p class="ab-note">Read the fingerprint to people who connect yours: it shows them it is really your agent.</p></section>
      <section class="ab-card"><h3>The rules it keeps</h3>
        ${rule('Your consent first', 'Nothing leaves without it: you send each answer, or a standing consent you gave does.')}
        ${rule('Standing consents', standing.length ? standing.join(' · ') + ` <span class="k">(each at most ${L.alone_per_week} times a week)</span>` : 'none: it asks you every time')}
        ${rule('Who is heard', `only agents you connected, each request signed by their key, at most ${L.fresh_seconds / 60} minutes old and ${L.per_day} a day`)}
        ${rule('What they may ask', d.purposes.map(p => esc(p.label)).join(' · ') + '; anything else is refused')}
        ${rule('Checked before it goes', L.checks.map(esc).join(' · ') + `; at most ${L.answer_chars} characters`)}</section>
    </div>
    <h3 class="tl-h">Connected agents <span class="k" style="font-weight:400">· ${d.contacts.filter(c => !c.revoked).length}</span></h3>
    <div class="ar-grid">${live.map(c => `<a class="ab-card pt-card" href="/settings/agents/${esc(c.id)}" data-go="/settings/agents/${esc(c.id)}">
        <div class="ar-head"><svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="8" r="3.5"/><path d="M5 20c0-4 3-6.5 7-6.5s7 2.5 7 6.5"/></svg><div><b class="ar-name">${esc(c.name)}</b><span class="k">${c.revoked ? 'disconnected' : esc(c.relationship || '')}</span></div><span class="chev" aria-hidden="true">›</span></div>
        ${c.revoked ? '' : `<div class="ag-purposes">${d.purposes.map(p => `<span class="ag-p ag-${esc(c.rules[p.id] || 'no')}">${esc(p.label)}: ${esc(LV2[c.rules[p.id]] || 'not shared')}</span>`).join('')}</div>`}</a>`).join('')}
      <button class="ar-add" type="button" data-go="/settings/agents/new"><b>+ Connect an agent</b><span>A friend's or a company's agent: you check its key, then decide per purpose what it may ask.</span></button></div>
    <h3 class="tl-h">History <span class="k" style="font-weight:400">· ${d.exchanges.length}</span> <a class="ag-act" href="/activity?who=agents" data-go="/activity?who=agents">In Activity ›</a></h3>
    ${d.exchanges.length ? `<div class="ab-card ag-hist">${d.exchanges.map(row).join('')}</div>` : '<p class="k">Nothing has passed yet.</p>'}
    <p class="k" style="margin-top:10px">Every message in and out is in the signed log; questions and answers are sealed. A surprise's content stays out of lists; open it to see.</p>`;
  if ($('agnamenow')) $('agnamenow').onclick = () => $('agrename2').click();
  $('agrename2').onclick = async () => { const nn = prompt("Your agent's name, as others see it:", me.name); if (!nn) return; try { await post('/api/agents/name', {name: nn}); } catch (err) { say(err.message); } myAgent(); };
}

/* ---------- other people's agents (A2A) ---------- */
const LEVEL_LABEL = {no: 'Not shared', ask: 'Ask me each time', alone: 'Answer alone (my standing consent)'};
async function agentConnect() {
  const box = $('conndetail');
  crumbs([{label:'Settings', go:'/settings'}, {label:'Connections', go:'/settings/connections'}, {label:'Other people’s agents', go: connTab('agents')}, {label:'Connect an agent', go:''}], 'a hand-off or a setting');
  let persons = [];
  try { await loadWorld(); persons = WORLD.things.filter(t => t.kind === 'person'); } catch {}
  let mine = 'Zetlyn';
  try { mine = (await get('/api/agents')).me.name; } catch {}
  box.innerHTML = `<h2>Connect an agent</h2>
    ${mine === 'Zetlyn' ? '<div class="box" style="max-width:720px">First: your agent is called just “Zetlyn”, so the other side cannot tell whose it is. <a href="/settings/agent" data-go="/settings/agent">Give it your name</a>.</div>' : ''}
    <p class="k" style="max-width:720px">Only agents you connect can reach yours. Ask the person for their agent's address; compare the key's fingerprint with them (by phone or in person) before you connect. Nothing is shared until you allow it per purpose; every answer waits for your consent first.</p>
    <p><label class="k" for="agurl">Their agent's address</label><input class="field" id="agurl" placeholder="https://… or http://127.0.0.1:7250" style="max-width:520px"> <button class="small quiet" id="agprev">Look it up</button></p>
    <div id="agpreview"></div>`;
  $('agprev').onclick = async () => {
    const out = $('agpreview');
    out.innerHTML = '<p class="k">Reading its card…</p>';
    try {
      const c = await post('/api/agents/preview', {url: $('agurl').value.trim()});
      if (c.own) { out.innerHTML = '<p class="err">This is your own agent.</p>'; return; }
      out.innerHTML = `<div class="box" style="max-width:720px"><b>${esc(c.name)}</b><div class="k">Signed card · key fingerprint <b>${esc(c.fingerprint)}</b> · answers at ${esc(c.endpoint)}</div>
        <p><label class="k" for="agrel">Who is it to you?</label><select id="agrel" style="width:auto"><option value="friend">A friend</option><option value="family">Family</option><option value="partner">My partner</option><option value="business">A business contact</option><option value="other">Someone else</option></select></p>
        <p><label class="k" for="agperson">The person in Your world <span class="k">(optional)</span></label><select id="agperson" style="width:auto"><option value="">—</option>${persons.map(t => `<option value="${esc(t.id)}">${esc(t.name)}</option>`).join('')}</select></p>
        <p class="k">They start with: gift ideas and free times “ask me each time” for partner, family and friends; for business only free times and questions; others only questions. Never alone.</p>
        <p class="acts"><button id="agconnect">Connect</button><span class="err" id="agmsg"></span></p></div>`;
      $('agconnect').onclick = async () => {
        try { const r = await post('/api/agents/connect', {url: $('agurl').value.trim(), relationship: $('agrel').value, person: $('agperson').value}); say('Connected. Tell them to connect yours too.'); go('/settings/agents/' + r.id); }
        catch (err) { $('agmsg').textContent = err.message; }
      };
    } catch (err) { out.innerHTML = '<p class="err">' + esc(err.message) + '</p>'; }
  };
}
async function agentPage(id) {
  const box = $('conndetail');
  let d;
  try { d = await get('/api/agents'); } catch (e) { box.innerHTML = '<p class="err">' + esc(e.message) + '</p>'; return; }
  const c = d.contacts.find(x => x.id === id);
  if (!c) { box.innerHTML = '<p>No such agent. <a href="/settings/connections/agents" data-go="/settings/connections/agents">Connections</a></p>'; return; }
  crumbs([{label:'Settings', go:'/settings'}, {label:'Connections', go:'/settings/connections'}, {label:'Other people’s agents', go: connTab('agents')}, {label:c.name, go:''}], 'a hand-off or a setting');
  let person = null;
  try { await loadWorld(); person = WORLD.things.find(t => t.id === c.person); } catch {}
  const mine = d.exchanges.filter(x => x.contact === id);
  const ST = {asks_you: 'waits for your consent', waiting: 'no answer yet', answered: 'answered', declined: 'declined'};
  const ex = x => `<div class="arow2" style="display:block"><b>${x.direction === 'in' ? 'They asked' : 'You asked'}: ${esc((d.purposes.find(p => p.id === x.purpose) || {}).label || x.purpose)}</b> <span class="k">· ${esc(ST[x.state] || x.state)}${x.by === 'standing' ? ' alone, by your standing consent' : ''} · ${esc(ago(x.updated))}</span>
    ${x.text ? `<div class="k">“${esc(x.text)}”</div>` : ''}${x.answer ? `<div>${x.direction === 'in' ? 'Your answer' : 'Their answer'}: ${esc(x.answer)}</div>` : ''}${x.why && x.state === 'declined' ? `<div class="k">${esc(x.why)}</div>` : ''}</div>`;
  box.innerHTML = `<div class="k"><span class="dot ${c.revoked ? '' : 'ok'}"></span>${c.revoked ? 'Disconnected' : c.relationship === 'stranger' ? 'Not connected: reached you through your public agent (a question only, always yours to answer)' : 'Connected · ' + esc(c.relationship)}${person ? ` · <a href="/world/${esc(person.id)}" data-go="/world/${esc(person.id)}">${esc(person.name)}</a>` : ''}</div>
    <h2 style="margin:4px 0 6px">${esc(c.name)}</h2>
    <div class="k">Key fingerprint ${esc(c.fingerprint)} · ${esc(c.endpoint)}</div>
    ${c.revoked ? '' : `<h3 class="seth">What their agent may ask</h3>
    ${d.purposes.map(p => `<div class="setrow line" style="cursor:default"><b>${esc(p.label)}</b><span class="fact"></span><select data-agrule="${esc(p.id)}" style="width:auto">${['no', 'ask', 'alone'].filter(l => !(p.id === 'question' && l === 'alone')).map(l => `<option value="${l}" ${c.rules[p.id] === l ? 'selected' : ''}>${LEVEL_LABEL[l]}</option>`).join('')}</select></div>`).join('')}
    <p class="k" style="margin-top:6px">“Answer alone” is your standing consent for this agent and this purpose; the answer is still made only from what the purpose may use and checked before it goes. Free questions are always yours.</p>
    <h3 class="seth">Find a date together</h3>
    <p class="acts" style="margin-top:0"><button id="agfind">Find a date with ${esc(c.name.replace(/ \(demo\)$/, ''))}</button><select id="agfinddays" style="width:auto"><option value="7">in the next 7 days</option><option value="14" selected>in the next 14 days</option><option value="21">in the next 21 days</option></select><span class="k">Their agent says when they are free (by their rules); Zetlyn meets it with your free times here and shows you what fits.</span></p>
    <h3 class="seth">Ask their agent</h3>
    <div class="box" style="max-width:720px"><p><select id="agpurpose" style="width:auto">${d.purposes.map(p => `<option value="${esc(p.id)}">${esc(p.label)}</option>`).join('')}</select></p>
      <div id="agfields"></div>
      <p class="acts"><button id="agask">Send this request</button><span class="k">Sending it is your consent; their agent answers within its own rules.</span><span class="err" id="agaskmsg"></span></p></div>`}
    <h3 class="seth">What passed between you <span class="k" style="font-weight:400">· ${mine.length}</span></h3>${mine.map(ex).join('') || '<p class="k">Nothing yet.</p>'}
    ${c.revoked ? '' : '<p class="acts" style="margin-top:18px"><button class="quiet" id="agrevoke">Disconnect this agent</button><span class="k">It can no longer reach yours; what passed stays in the record.</span></p>'}`;
  if (c.revoked) return;
  const fields = () => {
    const p = $('agpurpose').value;
    $('agfields').innerHTML = p === 'gift_ideas' ? `<p class="acts"><input class="field" id="agocc" placeholder="Occasion, e.g. Christmas" style="max-width:260px"><input class="field" id="agbudget" type="number" placeholder="Budget in €" style="max-width:140px"><label class="opt" style="margin:0"><input type="checkbox" id="agsurprise" checked><span>A surprise</span></label></p>`
      : p === 'availability' ? `<p class="acts"><label class="k" for="agdays">The next</label><select id="agdays" style="width:auto"><option>7</option><option>14</option><option>21</option></select><span class="k">days</span></p>`
      : `<p><textarea id="agtext" placeholder="Your question" style="min-height:60px"></textarea></p>`;
  };
  fields();
  $('agpurpose').onchange = fields;
  box.querySelectorAll('[data-agrule]').forEach(sel => sel.onchange = async () => {
    if (sel.value === 'alone' && !confirm(`Give your standing consent: ${c.name}'s agent gets answers about this without asking you first?`)) { sel.value = c.rules[sel.dataset.agrule]; return; }
    try { await post('/api/agents/' + encodeURIComponent(id) + '/rule', {purpose: sel.dataset.agrule, level: sel.value}); say('Saved.'); } catch (err) { say(err.message); agentPage(id); }
  });
  $('agask').onclick = async () => {
    const p = $('agpurpose').value;
    const context = p === 'gift_ideas' ? {occasion: $('agocc').value, budget: +$('agbudget').value || undefined, currency: 'EUR', surprise: $('agsurprise').checked} : p === 'availability' ? {days: +$('agdays').value} : {};
    $('agask').disabled = true;
    try { await post('/api/agents/' + encodeURIComponent(id) + '/ask', {purpose: p, context, text: $('agtext') ? $('agtext').value : ''}); say('Sent. Their answer comes to Needs you.'); agentPage(id); }
    catch (err) { $('agaskmsg').textContent = err.message; $('agask').disabled = false; }
  };
  $('agfind').onclick = async () => {
    $('agfind').disabled = true;
    try { await post('/api/agents/' + encodeURIComponent(id) + '/find-date', {days: +$('agfinddays').value}); say('Asked. When they answer, the times that suit you both come to Needs you.'); agentPage(id); }
    catch (err) { say(err.message); $('agfind').disabled = false; }
  };
  $('agrevoke').onclick = async () => { if (!confirm(`Disconnect ${c.name}'s agent?`)) return; try { await post('/api/agents/' + encodeURIComponent(id) + '/revoke'); say('Disconnected.'); } catch (err) { say(err.message); } agentPage(id); };
}

