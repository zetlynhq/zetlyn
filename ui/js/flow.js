/* ---------- the flow: see it, change it ---------- */
let flowEdit = null;
const SOURCES = {mail: 'mail_source', tick: 'schedule', folder: 'folder_source'};
let flowSel = null;   // the block whose panel is open: {si, bi}, {source: true}, or {insert: [si, at]}
// View mode by default; "Edit flow" switches into edit mode. Nothing takes effect until you save.
/// A schedule in words: "Mon–Fri at 07:30", "daily at 07:30", "every 6 hour(s)".
/// The mail start's card: from which connections.
function mailFrom(seg) {
  const chosen = seg.connections || [];
  const reads = chosen.length ? FLOWCONNS.list.filter(c => chosen.includes(c.id)) : FLOWCONNS.list.filter(c => c.area === FLOWCONNS.area);
  const extra = [seg.inbox_only ? 'only the inbox' : '', seg.sent ? 'with your sent mail' : '', !seg.all_mail && +(seg.look_back_months || 0) ? `${seg.look_back_months} months back` : ''].filter(Boolean).join(' · ');
  return (reads.length ? 'from ' + reads.map(c => c.name).join(', ') : 'no mail connection yet') + (extra ? ' · ' + extra : '');
}
/// A mail start: which mail connections it reads (none chosen: every one of the mandate's area).
function mailStart(seg, ed) {
  const list = FLOWCONNS.list, chosen = seg.connections || [];
  const inArea = list.filter(c => c.area === FLOWCONNS.area);
  const reads = chosen.length ? list.filter(c => chosen.includes(c.id)) : inArea;
  const what = seg.all_mail ? 'Each new mail' : 'Each new mail with PDFs';
  if (!list.length) return `<p>${what} starts a case of the flow. There is no mail connection yet: <a href="/settings/connections" data-go="/settings/connections">add one</a>.</p>`;
  const line = c => `${esc(c.name)} <span class="k">· ${esc(areaName(c.area))} · every ${c.every_minutes} min${c.on ? '' : ' · off'}</span>`;
  // Which mail and how far back: the task's, not the connection's (2026-12-27, founder).
  const months = +(seg.look_back_months || 0);
  const since = seg.since ? new Date(seg.since * 1000).toLocaleDateString(undefined, {day: 'numeric', month: 'short', year: 'numeric'}) : 'it is set up';
  const back = seg.all_mail ? `Mail from before: the last 3 days at most, so no reply is drafted to old mail.` : `Mail from before ${esc(since)}: ${months ? `the last ${months} months` : 'the last 3 days'}.`;
  const boxes = seg.inbox_only ? 'Only what is in the inbox.' : 'Every mailbox of incoming mail.';
  if (!ed) return `<p class="k" style="margin:0 0 8px">${back} ${boxes}</p>` + mailStartList(seg, what, reads, chosen, line);
  const backEd = seg.all_mail ? `<p class="k">${back}</p>` : `<p><label class="k" for="mailback">Mail from before ${esc(since)}</label>${connSel('mailback', [[0, 'the last 3 days'], [3, 'the last 3 months'], [12, 'the last 12 months']], months)}</p>`;
  const boxEd = `<p style="margin:8px 0 4px"><label class="opt" style="margin:0"><input type="checkbox" id="mailinbox" ${seg.inbox_only ? 'checked' : ''}><span>Only what is in the inbox</span></label></p>
    <p style="margin:4px 0"><label class="opt" style="margin:0"><input type="checkbox" id="mailsent" ${seg.sent ? 'checked' : ''}><span>Also my sent mail <span class="k">(to know what you answered and what you promised)</span></span></label></p>`;
  return backEd + boxEd + mailStartEdit(seg, what, list, chosen, line);
}
function mailStartList(seg, what, reads, chosen, line) {
  return `<p>${what} from these connections starts a case of the flow:</p>${reads.map(c => `<div class="prow"><a href="/settings/connections/${esc(c.id)}" data-go="/settings/connections/${esc(c.id)}">${line(c)}</a></div>`).join('') || '<p class="k">None: no mail connection in this mandate\'s area.</p>'}${chosen.length ? '' : `<p class="k">None chosen: every mail connection of the area ${esc(areaName(FLOWCONNS.area))}.</p>`}`;
}
function mailStartEdit(seg, what, list, chosen, line) {
  return `<p>${what} from the connections you tick starts a case of the flow. None ticked: every mail connection of the area ${esc(areaName(FLOWCONNS.area))}.</p>
    ${list.map(c => `<p style="margin:4px 0"><label class="opt" style="margin:0"><input type="checkbox" data-mailconn="${esc(c.id)}" ${chosen.includes(c.id) ? 'checked' : ''}><span>${line(c)}</span></label></p>`).join('')}`;
}
function schedText(seg) { return seg.at ? (seg.weekdays_only ? 'Mon–Fri at ' : 'daily at ') + seg.at : 'every ' + minutes(seg.every_minutes || 360); }
function minutes(m) { return m % 1440 === 0 ? (m / 1440) + ' day(s)' : m % 60 === 0 ? (m / 60) + ' hour(s)' : m + ' minutes'; }
const pretty = v => esc(typeof v === 'string' ? v : JSON.stringify(v, null, 2));
/// One model call: what it got (each message, the schema, the options) and what it gave back, raw.
/// Where a found thing lives in the UI.
function sourceLink(id) {
  const m = '/mandates/' + encodeURIComponent(current.mandate);
  if (id.startsWith('run:')) return m + '/runs/' + encodeURIComponent(id.slice(4));
  if (id.startsWith('result:')) return m + '/results';
  if (id.startsWith('doc:')) return m + '/documents';
  if (id.startsWith('msg:')) return m + '/conversations/' + encodeURIComponent(id.slice(4).replace(/:\d+$/, ''));
  return m + '/knowledge';
}
const SOURCE_KIND = {run: 'run', result: 'result', document: 'document', message: 'conversation', knowledge: 'knowledge'};
function renderSources(list) {
  if (!list || !list.length) return '';
  return `<div class="sources"><span class="k">Based on</span>${list.map(x => `<a href="${esc(sourceLink(x.id))}" data-go="${esc(sourceLink(x.id))}"><span class="ptag">${esc(SOURCE_KIND[x.kind] || x.kind)} · ${esc(x.status)}</span> ${esc(x.title)}</a>`).join('')}</div>`;
}
/// The search before an answer: the prepared question, the terms, every hit with how it ranked.
function renderSearch(sr) {
  if (!sr) return '';
  const p = sr.prepared || {}, f = sr.found || {};
  const hits = f.hits || [];
  return `<details class="dbg"><summary>Search · ${hits.length} hit${hits.length === 1 ? '' : 's'} · ${sr.ms} ms${f.meaning_used ? ' · words and meaning' : ' · words only'}</summary>
    ${sr.normalized ? `<div class="k" style="margin-top:6px">Text correction</div>${normView(sr.normalized)}` : ''}
    <div class="k" style="margin-top:6px">Intent</div><div class="k">${esc(p.intent || '')}</div>
    <div class="k" style="margin-top:6px">Search terms (struck through: found nowhere, left out)</div><div>${(sr.searched || sr.terms || []).map(t => (sr.terms || []).includes(t) ? '<code>' + esc(t) + '</code>' : '<code style="text-decoration:line-through;opacity:.55">' + esc(t) + '</code>').join(' ')}</div>
    ${(sr.spelling || []).length ? `<div class="k" style="margin-top:6px">Spelling fixed from the words in this mandate: ${sr.spelling.map(x => esc(x.term) + ' → ' + esc(x.spelled)).join(', ')}</div>` : ''}
    ${f.note ? `<div class="k" style="margin-top:6px">${esc(f.note)}</div>` : ''}${sr.error ? `<div class="err">${esc(sr.error)}</div>` : ''}
    <div class="k" style="margin-top:6px">Hits given to the model (${f.text_hits || 0} word matches in all)</div>
    <table><thead><tr><th>Ref</th><th>What</th><th>Status</th><th>Words</th><th>Meaning</th></tr></thead><tbody>${hits.map((h, n) => `<tr><td class="k">S${n + 1}</td><td><a href="${esc(sourceLink(h.id))}" data-go="${esc(sourceLink(h.id))}">${esc(h.title)}</a><div class="k">${esc(h.snippet)}</div></td><td class="k">${esc(h.kind)} · ${esc(h.status)}</td><td class="k">${h.text_rank ? '#' + h.text_rank : '–'}</td><td class="k">${h.meaning != null ? h.meaning.toFixed(3) : '–'}</td></tr>`).join('')}</tbody></table></details>`;
}
function renderCall(c, n) {
  const req = c.request || {};
  const msgs = (req.messages || []).map(m => `<div class="k" style="margin-top:8px">${esc(m.role)}</div><pre>${pretty(m.content)}</pre>`).join('');
  return `<details class="dbg"><summary>Model call${n != null ? ' ' + (n + 1) : ''} · ${esc(req.model || '')} · ${c.seconds} s · ${c.tokens_in} tokens in, ${c.tokens_out} out${c.error ? ' · <span class="err">' + esc(c.error) + '</span>' : ''}</summary>
    <div class="k" style="margin-top:6px">Sent to the model</div>${msgs}
    <details><summary class="k">JSON schema the answer must follow</summary><pre>${pretty(req.format)}</pre></details>
    <details><summary class="k">Options</summary><pre>${pretty({model: req.model, think: req.think, options: req.options})}</pre></details>
    <div class="k" style="margin-top:8px">The model answered (raw)</div><pre>${pretty(c.response || '')}</pre></details>`;
}
const clone = v => JSON.parse(JSON.stringify(v));
const ORIGIN = t => t ? (t.origin === 'app' ? 'Block app' : t.origin === 'mcp' ? 'MCP' : 'Built in') : 'Waits for approval';
/// What a block takes and gives, in words.
function io(t) {
  const w = x => ({any: 'anything', same: 'the same', '-': 'nothing (the end)'}[x] || x);
  return `takes ${w(t.input)} → gives ${w(t.output)}`;
}
/// What changes against the saved flow, in words.
function flowChanges() {
  if (!flowEdit) return [];
  const a = flowEdit.original, b = flowEdit.segments, out = [];
  const name = blk => blockName(blk.type);
  const ids = segs => segs.flatMap(s => s.blocks.map(x => x.id));
  const all = segs => Object.fromEntries(segs.flatMap(s => s.blocks.map(x => [x.id, x])));
  const A = all(a), B = all(b);
  for (const id of ids(b)) if (!A[id]) out.push(`add “${name(B[id])}”`);
  for (const id of ids(a)) if (!B[id]) out.push(`remove “${name(A[id])}”`);
  for (const id of ids(b)) if (A[id] && JSON.stringify(A[id].settings) !== JSON.stringify(B[id].settings)) out.push(`settings of “${name(B[id])}”`);
  const kept = ids(a).filter(id => B[id]), kept2 = ids(b).filter(id => A[id]);
  if (kept.join() !== kept2.join()) out.push('order of blocks');
  if (a[0] && b[0] && (a[0].every_minutes || 360) !== (b[0].every_minutes || 360) && b[0].input === 'tick') out.push(`schedule: every ${minutes(b[0].every_minutes || 360)}`);
  // The rest of the start: a time of day, a folder, which mail connections.
  const start = x => JSON.stringify([x.at || null, !!x.weekdays_only, x.folder || '', !!x.existing, !!x.all_mail, [...(x.connections || [])].sort(), +(x.look_back_months || 0), !!x.inbox_only, !!x.sent]);
  if (a[0] && b[0] && start(a[0]) !== start(b[0])) out.push(b[0].input === 'mail' ? 'which mail it reads' : 'the start');
  if (b.length > a.length) out.push('a new part');
  // Processes: a new one, a name, another start of a later one.
  b.forEach((s, k) => { const o = a.find(x => x.id === s.id); if (k > 0 && s.name && !o) return; if (o && (o.name || '') !== (s.name || '')) out.push(`process name “${s.name || 'Main'}”`); if (o && k > 0 && start(o) !== start(s)) out.push(`the start of “${s.name || s.id}”`); });
  return out;
}
/// The item type at a point of the flow: what the block before it gives, or what the part takes.
function typeAt(si, at) {
  const seg = flowEdit.segments[si];
  for (let k = at - 1; k >= 0; k--) { const t = CATALOGUE[seg.blocks[k].type]; if (t && !['-', 'same', 'any'].includes(t.output)) return t.output; }
  return seg.input === 'tick' ? 'tick' : seg.input === 'folder' ? 'file' : seg.input;
}
/* ---------- description: the flow in words; change a line in your words ---------- */
let descEdit = null;
// View mode by default; "Edit description" (top right, as "Edit flow") shows what can be changed.
let descEditing = null;
async function descriptionTab(body) {
  const id = current.mandate;
  const ed = descEditing === id;
  const d = await get('/api/mandates/' + encodeURIComponent(id) + '/description');
  descriptionTab.md = d.markdown;
  if (!d.lines.length) { body.innerHTML = `<p class="lead" style="margin-top:18px">This mandate has no flow yet, so nothing runs. Say what it should do in <a href="/mandates/${esc(id)}/conversations" data-go="/mandates/${esc(id)}/conversations">Talk</a>, or <button class="small" data-setup="1">Propose a flow</button></p>`; return; }
  let n = 0;
  const rows = d.lines.map(l => {
    const when = l.id.startsWith('when:');
    n = when ? 0 : n + 1;
    const editing = descEdit && descEdit.id === l.id;
    const head = when ? `<div class="dwhen">${esc(l.text)}</div>` : `<div class="dstep"><span class="dnum">${n}.</span><span>${esc(l.text)}</span></div>`;
    const edit = editing && descEdit.what === 'line' ? `<div class="dedit"><textarea id="dtext" rows="2">${esc(descEdit.text)}</textarea>
        <p class="acts"><button class="small" data-dpropose="${esc(l.id)}">Propose this change</button>${when ? '' : `<button class="small quiet" data-dremove="${esc(l.id)}">Remove this step</button>`}<button class="small quiet" data-dcancel="1">Cancel</button><span class="k">Zetlyn turns your words into a change you apply.</span></p></div>`
      : editing && descEdit.what === 'add' ? `<div class="dedit"><textarea id="dtext" rows="2" placeholder="What should happen next, in your words"></textarea>
        <p class="acts"><button class="small" data-dadd="${esc(l.id)}">Propose this step</button><button class="small quiet" data-dcancel="1">Cancel</button></p></div>`
      : editing && descEdit.what === 'how' ? `<div class="dedit"><label class="k">How this step should be done, in your words (Markdown; up to 2000 characters). Only this step's model reads it; it never lifts Zetlyn's rules.</label><textarea id="dhow" rows="5">${esc(l.instructions || '')}</textarea>
        <p class="acts"><button class="small" data-dhowsave="${esc(l.id.slice(5))}">Save</button><button class="small quiet" data-dcancel="1">Cancel</button><span class="k">Saved as it is: your own words need no translation.</span></p></div>` : '';
    const outside = l.outside ? '<div class="dhow"><span class="k">May use the verified outside model, where its area allows it (Settings → Model).</span></div>' : '';
    const how = outside + (l.guided && !(editing && descEdit.what === 'how') ? (l.instructions ? `<div class="dhow"><span class="k">How:</span> ${esc(l.instructions).replace(/\n/g, '<br>')}</div>` : '') : '');
    const acts = editing || !ed ? '' : `<span class="dacts"><a href="#" data-dline="${esc(l.id)}">change</a>${l.guided ? ` · <a href="#" data-dhow="${esc(l.id)}">${l.instructions ? 'change how' : 'say how'}</a> · <a href="#" data-doutside="${esc(l.id.slice(5))}" data-on="${l.outside ? '0' : '1'}" title="In an area where you switched on the verified outside model (Settings → Model), this step goes there first">${l.outside ? 'keep it on this computer' : 'may use the verified outside model'}</a>` : ''}${when ? '' : ` · <a href="#" data-dafter="${esc(l.id)}">add a step after</a>`}</span>`;
    return `<div class="dline ${when ? 'iswhen' : ''}">${head}${acts}${how}${edit}</div>`;
  }).join('');
  body.innerHTML = `<div class="acts" style="margin-top:14px;justify-content:space-between;align-items:flex-start;max-width:880px"><p class="k" style="margin:6px 0 0">${ed
      ? '<b style="color:var(--signal)">Editing.</b> Change a line in your words: each change becomes a proposal you apply. A step\'s “how” is saved at once.'
      : 'What this mandate does, in words. It is made from the flow, so it is always what runs.'}</p>
      ${ed ? '<button class="small" data-descdone="1">Done</button>' : '<button class="small quiet" data-descedit="1">Edit description</button>'}</div>
    <div class="desc" style="margin-top:10px">${rows}</div>
    <p class="acts" style="margin-top:12px"><button class="small quiet" id="dcopy">Copy as Markdown</button><a class="k" href="/mandates/${esc(id)}/flow" data-go="/mandates/${esc(id)}/flow">See it as blocks</a></p>`;
  const ta = $('dtext') || $('dhow'); if (ta) { ta.focus(); ta.setSelectionRange(ta.value.length, ta.value.length); }
}
/// A changed line goes to the session in the drawer; you stay on the description.
async function descAsk(text) {
  descEdit = null;
  tab('description');
  await askMandate(text);
}
$('tabbody').addEventListener('click', async e => {
  if (current.tab !== 'description') return;
  const t = e.target;
  const line = t.closest('[data-dline]'), how = t.closest('[data-dhow]'), after = t.closest('[data-dafter]');
  const lines = (await get('/api/mandates/' + encodeURIComponent(current.mandate) + '/description')).lines;
  const find = id => lines.find(l => l.id === id) || {};
  if (line || how || after) {
    e.preventDefault();
    const id = (line || how || after).dataset.dline || (how || {dataset: {}}).dataset.dhow || (after || {dataset: {}}).dataset.dafter;
    descEdit = {id, what: line ? 'line' : how ? 'how' : 'add', text: find(id).text};
    return tab('description');
  }
  if (t.closest('[data-dcancel]')) { descEdit = null; return tab('description'); }
  if (t.closest('[data-descedit]')) { descEditing = current.mandate; return tab('description'); }
  if (t.closest('[data-descdone]')) { descEditing = null; descEdit = null; return tab('description'); }
  const pr = t.closest('[data-dpropose]'), rm = t.closest('[data-dremove]'), ad = t.closest('[data-dadd]'), hs = t.closest('[data-dhowsave]');
  try {
    if (pr) {
      const l = find(pr.dataset.dpropose), now = $('dtext').value.trim();
      if (!now || now === l.text) { say('Nothing changed.'); return; }
      const what = l.id.startsWith('when:') ? 'Change when it runs' : `Change this step (block id ${l.id.slice(5)})`;
      await descAsk(`${what}, please, to: "${now}" (it was: "${l.text}")`);
    } else if (rm) {
      const l = find(rm.dataset.dremove);
      if (confirm('Propose to remove this step?')) await descAsk(`Remove this step, please (block id ${l.id.slice(5)}) (it was: "${l.text}")`);
    } else if (ad) {
      const l = find(ad.dataset.dadd), now = $('dtext').value.trim();
      if (!now) return;
      await descAsk(`Add a step after block id ${l.id.slice(5)}, please: "${now}" (it was: after "${l.text}")`);
    } else if (hs) {
      await post('/api/mandates/' + encodeURIComponent(current.mandate) + '/instructions', {block: hs.dataset.dhowsave, text: $('dhow').value});
      descEdit = null; say('Saved: the flow runs with it as a new version.'); tab('description');
    } else if (t.id === 'dcopy') {
      try { await navigator.clipboard.writeText(descriptionTab.md); say('Copied as Markdown.'); } catch { say('Could not copy.'); }
    }
  } catch (err) { say(err.message); }
});
/// The mail connections, for a mail start's choice (loaded with the flow).
let FLOWCONNS = {area: 'default', list: []};
async function flowTab(body) {
  const f = await get('/api/mandates/' + encodeURIComponent(current.mandate) + '/flow');
  const cat = Object.fromEntries(f.catalogue.map(b => [b.kind, b]));
  CATALOGUE = cat;
  const saved = f.segments.map(s => ({id: s.id, input: s.input, every_minutes: s.every_minutes, at: s.at, weekdays_only: s.weekdays_only, all_mail: s.all_mail, folder: s.folder, existing: s.existing, since: s.since, look_back_months: s.look_back_months || 0, inbox_only: !!s.inbox_only, sent: !!s.sent, blocks: s.blocks.map(b => ({id: b.id, type: b.type, settings: b.settings || {}}))}));
  const m = ((await get('/api/overview')).mandates || {})[current.mandate] || {};
  (m.flow ? m.flow.segments : []).forEach((s, k) => { if (saved[k]) Object.assign(saved[k], {name: s.name || null, days: s.days || null, every_minutes: s.every_minutes, at: s.at, weekdays_only: !!s.weekdays_only, all_mail: !!s.all_mail, folder: s.folder, existing: !!s.existing, since: s.since, connections: s.connections || [], look_back_months: s.look_back_months || 0, inbox_only: !!s.inbox_only, sent: !!s.sent}); });
  if (saved[0] && saved[0].input === 'mail') { try { FLOWCONNS = {area: m.space || 'default', list: ((await get('/api/connections')).connections || []).filter(c => c.kind === 'mail')}; } catch { FLOWCONNS = {area: m.space || 'default', list: []}; } }
  if (!flowEdit || flowEdit.mandate !== current.mandate) { flowEdit = {mandate: current.mandate, editing: false, original: clone(saved), segments: clone(saved)}; flowSel = null; }
  if (!flowEdit.editing) { flowEdit.original = clone(saved); flowEdit.segments = clone(saved); }
  const ed = flowEdit.editing;
  const counts = Object.fromEntries(f.segments.flatMap(s => s.blocks.map(b => [b.id, b.counts])));
  const procs = Object.fromEntries(f.segments.map(s => [s.id, s.process]));
  const countLine = c => c ? `<div style="font-size:13px">${Object.entries(c).map(([k, n]) => `<span class="${k === 'asks you' ? 'you' : ''}">${n} ${esc(k)}</span>`).join(' · ')}</div>` : '';
  const segs = flowEdit.segments;
  if (!segs.length) {
    body.innerHTML = `<p>This mandate has no flow yet. How should it start?</p><p class="acts"><button class="small" data-newflow="tick">On a schedule</button><button class="small quiet" data-newflow="mail">From incoming mail</button><button class="small quiet" data-newflow="folder">From a folder</button></p><p class="k">Or say it below and Zetlyn proposes one.</p>`;
    return;
  }
  const down = '<div class="fdown" aria-hidden="true">↓</div>';
  const plus = (si, at) => ed ? `<div class="finsert"><button class="fplus ${flowSel && flowSel.insert && flowSel.insert[0] === si && flowSel.insert[1] === at ? 'on' : ''}" data-insert="${si}:${at}" title="Add a block here" aria-label="Add a block here">+</button></div>` : down;
  const FORK = {record: 'each thing found goes on alone', file: 'each PDF goes on alone', each: 'then for each value of the list', all: 'when all of them are done, once'};
  const sel = (si, bi) => flowSel && flowSel.si === si && flowSel.bi === bi;
  const src = cat[SOURCES[segs[0].input]];
  let col = `<button class="fblock ${flowSel && flowSel.source ? 'on' : ''}" data-pick="source"><span class="ptag">Start</span><b>${esc(segs[0].input === 'mail' ? 'New mail' : src ? src.name : segs[0].input)}</b><span class="k">${segs[0].input === 'tick' ? esc(schedText(segs[0])) : segs[0].input === 'folder' ? esc(segs[0].folder || 'no folder yet') : segs[0].input === 'mail' ? esc(mailFrom(segs[0])) : ''}</span></button>`;
  segs.forEach((seg, si) => {
    // A named part starts a process of its own (several per mandate, 2027-01-01).
    if (si > 0 && seg.name) col += `<div class="fproc"><div class="overline">Process</div><b>${esc(seg.name)}</b></div><button class="fblock ${flowSel && flowSel.source && flowSel.si === si ? 'on' : ''}" data-pick="source:${si}"><span class="ptag">Start</span><b>${esc(seg.input === 'mail' ? 'New mail' : seg.input === 'folder' ? 'Folder' : 'Schedule')}</b><span class="k">${seg.input === 'tick' ? esc(schedText(seg)) : ''}</span></button>`;
    else if (si > 0) col += `${down}<div class="ffork"><span>⇉</span> ${esc(FORK[seg.input] || 'each item goes on alone')}</div>`;
    seg.blocks.forEach((b, bi) => {
      const t = cat[b.type];
      col += plus(si, bi) + `<div class="frow"><button class="fblock ${sel(si, bi) ? 'on' : ''}" data-pick="${si}:${bi}"><span class="ptag">${esc(ORIGIN(t))}${t && t.group === 'Model' ? ' · model' : ''}</span><b>${esc(t ? t.name : b.type)}</b>${b.settings && b.settings.question ? `<span class="k">“${esc(b.settings.question)}”</span>` : ''}${ed ? '' : countLine(counts[b.id])}</button>
        ${ed ? `<div class="ftools"><button class="ftool" data-move="${si}:${bi}:-1" title="Move up" ${bi === 0 ? 'disabled' : ''}>↑</button><button class="ftool" data-move="${si}:${bi}:1" title="Move down" ${bi === seg.blocks.length - 1 ? 'disabled' : ''}>↓</button><button class="ftool del" data-del="${si}:${bi}" title="Remove">×</button></div>` : ''}</div>`;
    });
    if (ed) col += plus(si, seg.blocks.length);
  });
  col += `${ed ? '' : down}<div class="k" style="text-align:center">done</div>`;
  const panel = flowSel ? panelFor(flowSel, segs, cat) : `<div class="k">${ed ? 'Click a block to change its settings, or a + to add a block there.' : 'Click a block to see what it does and how it is set.'}</div>`;
  const changes = flowChanges();
  // Editing: what changed, Save and Done/Discard sit where "Edit flow" was (no bar over the page).
  const editHead = `<div style="text-align:right"><div class="acts" style="margin:0;justify-content:flex-end"><span class="err" id="flowmsg"></span>
      <span class="k"><b style="color:var(--ink)">${changes.length ? changes.length + ' change' + (changes.length > 1 ? 's' : '') : 'No changes yet'}</b></span>
      <button class="small" id="saveflow" ${changes.length ? '' : 'disabled'}>Save as new version</button><button class="small quiet" id="resetflow">${changes.length ? 'Discard' : 'Done'}</button></div>
    ${changes.length ? '<div class="k" style="margin-top:4px">' + changes.map(esc).join(' · ') + '</div>' : ''}</div>`;
  body.innerHTML = `<div class="acts" style="margin-top:14px;justify-content:space-between;align-items:flex-start"><p class="k" style="margin:6px 0 0">${ed ? '<b style="color:var(--signal)">Editing.</b> Nothing takes effect until you save it as a new version.' : 'How this mandate works, from top to bottom.'}</p>
      ${ed ? editHead : '<button class="small quiet" data-editflow="1">Edit flow</button>'}</div>
    <div class="fwrap"><div><div class="fcol">${col}</div>
      ${ed ? `<p class="acts" style="margin-top:10px"><button class="small quiet" data-newprocess="tick">+ Add a process</button></p>` : ''}
      ${ed ? `<p class="acts" style="margin-top:10px"><select id="addpart" style="width:auto"><option value="">+ continue for each…</option><option value="record">thing a block found (record)</option><option value="file">PDF (file)</option><option value="each">value of a "For each" list</option><option value="all">when all values are done (once)</option></select></p>` : `<p class="k" style="margin-top:14px">Runs as one kernable process${procs[segs[0].id] ? ', <code>' + esc(procs[segs[0].id]) + '</code>' : ''}: each ${segs[0].input === 'mail' ? 'mail' : 'run'}${segs.length > 1 ? ' and each thing it split off' : ''} is a case of it (kernel UI). Runs and results: <a href="/mandates/${esc(current.mandate)}/runs" data-go="/mandates/${esc(current.mandate)}/runs">Runs</a>.</p>`}</div>
      <aside class="fpanel">${panel}</aside></div>`;
}
/// A setting as a form field: text, number, on/off; anything else as JSON.
function settingField(si, bi, k, v, ed) {
  const id = `set-${si}-${bi}-${k}`;
  const label = `<label class="k" for="${id}">${esc(k.replace(/_/g, ' '))}</label>`;
  if (!ed) return `<div class="prow"><span class="k">${esc(k.replace(/_/g, ' '))}</span><div style="font-size:14.5px;word-break:break-word">${esc(typeof v === 'object' ? JSON.stringify(v) : String(v))}</div></div>`;
  if (typeof v === 'boolean') return `<label class="opt" style="margin:6px 0"><input type="checkbox" id="${id}" data-set="${si}:${bi}:${esc(k)}" data-kind="bool" ${v ? 'checked' : ''}><span>${esc(k.replace(/_/g, ' '))}</span></label>`;
  if (typeof v === 'number') return `<p>${label}<input class="field" type="number" id="${id}" data-set="${si}:${bi}:${esc(k)}" data-kind="num" value="${esc(v)}"></p>`;
  if (typeof v === 'string') return `<p>${label}${v.length > 60 || k === 'question' ? `<textarea id="${id}" data-set="${si}:${bi}:${esc(k)}" data-kind="str">${esc(v)}</textarea>` : `<input class="field" id="${id}" data-set="${si}:${bi}:${esc(k)}" data-kind="str" value="${esc(v)}">`}</p>`;
  return `<p>${label}<textarea id="${id}" data-set="${si}:${bi}:${esc(k)}" data-kind="json" style="font-family:var(--mono);font-size:12px">${esc(JSON.stringify(v, null, 2))}</textarea></p>`;
}
function panelFor(sel, segs, cat) {
  const ed = flowEdit.editing;
  if (sel.insert) {
    const [si, at] = sel.insert;
    const have = typeAt(si, at);
    const fits = t => t.input === have || t.input === 'any';
    const list = Object.values(cat).filter(t => t.input !== '-' && t.group !== 'Start');
    const card = t => `<button class="pick" data-place="${si}:${at}:${esc(t.kind)}"><b>${esc(t.name)}</b> <span class="ptag">${esc(ORIGIN(t))}</span><div class="k">${esc(t.does)}</div><div class="k">${esc(io(t))}</div></button>`;
    const good = list.filter(fits), rest = list.filter(t => !fits(t));
    const order = ['Get', 'Check', 'Model', 'Rules', 'You', 'Keep', 'Tools', 'Block apps', ''];
    const grouped = order.map(g => [g, good.filter(t => (t.group || '') === g)]).filter(([, l]) => l.length)
      .map(([g, l]) => `${g ? `<div class="overline" style="margin-top:12px">${esc(g)}</div>` : ''}${l.map(card).join('')}`).join('');
    return `<div class="overline">Add a block here</div><p class="k">Here the item is a <b>${esc(have)}</b>. Blocks that take it:</p>${grouped || '<p class="k">None fits directly.</p>'}
      ${rest.length ? `<details style="margin-top:10px"><summary class="k">Other blocks (${rest.length})</summary>${rest.map(card).join('')}</details>` : ''}
      <p class="k" style="margin-top:12px">Missing one? Build it with Claude Code in ⚙ Settings → Building blocks.</p>`;
  }
  if (sel.source) {
    const si = sel.si || 0, seg = segs[si];
    const pname = si > 0 || seg.name ? (ed ? `<p><label class="k" for="pname">process name</label><input class="field" id="pname" data-pname="${si}" value="${esc(seg.name || '')}"></p>` : `<div class="prow"><span class="k">process</span><div>${esc(seg.name || 'Main')}</div></div>`) : '';
    if (seg.input === 'folder') return `<div class="overline">Start</div><h2 style="margin:4px 0 8px">Folder</h2>${pname}
      <p>Each new file in this folder (PDFs, scans, text; subfolders too) starts a case of the flow, looked for every 5 minutes. Zetlyn only reads: it never changes, moves, renames or deletes a file.</p>
      ${ed ? `<p><label class="k" for="pfolder">folder (a full path)</label><input class="field" id="pfolder" data-folder="${si}" value="${esc(seg.folder || '')}"></p>
        <p><label class="opt" style="margin:0"><input type="checkbox" data-existing="${si}" ${seg.existing ? 'checked' : ''}><span>Also the files that are there already</span></label></p>`
        : `<div class="prow"><span class="k">folder</span><div>${esc(seg.folder || '')}</div></div><div class="prow"><span class="k">files</span><div>${seg.existing ? 'those there already and new ones' : 'new ones only'}</div></div><p><button class="small quiet" data-editflow="1">Edit flow</button></p>`}`;
    return `<div class="overline">Start</div><h2 style="margin:4px 0 8px">${esc(seg.input === 'tick' ? 'Schedule' : 'New mail')}</h2>${pname}
      ${seg.input === 'tick' ? (ed ? `<p><label class="k" for="pat">once a day at <span class="k">(empty: every N minutes)</span></label><input class="field" type="time" id="pat" data-at="${si}" value="${esc(seg.at || '')}" style="max-width:140px"></p>
        <p ${seg.at ? '' : 'hidden'}><label class="opt" style="margin:0"><input type="checkbox" data-weekdays="${si}" ${seg.weekdays_only ? 'checked' : ''}><span>Monday to Friday only</span></label></p>
        <p ${seg.at ? '' : 'hidden'}><label class="k" for="pdays">only on these days <span class="k">(e.g. fri, or mon, wed, fri; empty: as above)</span></label><input class="field" id="pdays" data-days="${si}" value="${esc(seg.days || '')}" style="max-width:220px"></p>
        <p ${seg.at ? 'hidden' : ''}><label class="k" for="pevery">every (minutes)</label><input class="field" type="number" min="5" id="pevery" data-every="${si}" value="${seg.every_minutes || 360}" style="max-width:160px"></p>
        <p><label class="k" for="peach">for each <span class="k">(e.g. person: alex, mia; empty: once)</span></label><input class="field" id="peach" data-each="0" value="${esc(eachText(segs))}"></p>` : `<div class="prow"><span class="k">runs</span><div>${esc(schedText(seg))}</div></div>${eachText(segs) ? `<div class="prow"><span class="k">for each</span><div>${esc(eachText(segs))}</div></div>` : ''}`) + '<p class="k">Each run starts a case of the flow. If the computer was off at the time, it runs when Zetlyn is back that day.</p>'
        : mailStart(seg, ed)}
      ${ed ? '' : '<p><button class="small quiet" data-editflow="1">Edit flow</button></p>'}`;
  }
  const b = segs[sel.si] && segs[sel.si].blocks[sel.bi];
  if (!b) return '';
  const t = cat[b.type];
  const keys = Object.entries(b.settings || {});
  return `<div class="overline">${esc(ORIGIN(t))}</div>
    <h2 style="margin:4px 0 6px">${esc(t ? t.name : b.type)}</h2>
    <p style="margin:0 0 6px">${esc(t ? t.does : 'A block app that waits for your approval in Settings → Building blocks.')}</p>
    <div class="k">${t ? esc(io(t)) + ' · the flow waits up to ' + esc(t.timeout) : 'takes ? → gives ?'}</div>
    <h3 style="margin:16px 0 4px;font-size:14px">Settings</h3>
    ${keys.length ? keys.map(([k, v]) => settingField(sel.si, sel.bi, k, v, ed)).join('') : '<p class="k">This block has no settings.</p>'}
    ${ed ? `<details style="margin-top:8px"><summary class="k">Advanced: all settings as JSON</summary><textarea data-settings="${sel.si}:${sel.bi}" style="min-height:110px;font-family:var(--mono);font-size:12px">${esc(JSON.stringify(b.settings || {}, null, 2))}</textarea></details>` : ''}
    <div class="acts" style="margin-top:14px">${ed ? '' : '<button class="small quiet" data-editflow="1">Edit flow</button>'}<button class="small quiet" data-runsof="${esc(b.id)}">See its runs</button></div>`;
}
function flowChanged() { tab('flow'); }
/// "For each" is a setting of the schedule: the start's only step, the rest runs for each value.
function eachText(segs) {
  const b = segs[0] && segs[0].blocks.length === 1 && segs[0].blocks[0].type === 'for_each' ? segs[0].blocks[0] : null;
  return b ? `${(b.settings || {}).name || 'value'}: ${(b.settings || {}).values || ''}` : '';
}
function setEach(segs, text) {
  const t = text.trim();
  const has = eachText(segs) !== '';
  if (!t) {
    // Once again: the steps that ran for each value run once.
    if (has && segs[1] && segs[1].input === 'each' && !segs.some(s => s.input === 'all')) { segs[0].blocks = segs[1].blocks; segs.splice(1, 1); }
    return '';
  }
  const [name, values] = t.includes(':') ? [t.split(':')[0].trim(), t.split(':').slice(1).join(':').trim()] : ['value', t];
  if (!/^[A-Za-z0-9_]+$/.test(name)) return 'The name before ":" is one plain word, e.g. person.';
  if (has) { Object.assign(segs[0].blocks[0].settings, {name, values}); return ''; }
  if (segs.length !== 1) return 'For each can be set on a flow with one part.';
  segs.push({id: 'each', input: 'each', blocks: segs[0].blocks});
  segs[0].blocks = [{id: 'for_each', type: 'for_each', settings: {name, values}}];
  return '';
}
$('tabbody').addEventListener('change', e => {
  if (!flowEdit || current.tab !== 'flow') return;
  const ev = e.target.closest('[data-every]'), st = e.target.closest('[data-settings]'), one = e.target.closest('[data-set]'), part = e.target.id === 'addpart' ? e.target : null;
  if (ev) { flowEdit.segments[+ev.dataset.every].every_minutes = Math.max(5, +ev.value || 360); flowChanged(); }
  const mc = e.target.closest('[data-mailconn]');
  if (mc) { const cur = new Set(flowEdit.segments[0].connections || []); if (mc.checked) cur.add(mc.dataset.mailconn); else cur.delete(mc.dataset.mailconn); flowEdit.segments[0].connections = [...cur]; flowChanged(); }
  if (e.target.id === 'mailback') { flowEdit.segments[0].look_back_months = +e.target.value; flowChanged(); }
  if (e.target.id === 'mailinbox') { flowEdit.segments[0].inbox_only = e.target.checked; flowChanged(); }
  if (e.target.id === 'mailsent') { flowEdit.segments[0].sent = e.target.checked; flowChanged(); }
  const fo = e.target.closest('[data-folder]'), ex = e.target.closest('[data-existing]');
  if (fo) { flowEdit.segments[0].folder = fo.value.trim(); flowChanged(); }
  if (ex) { flowEdit.segments[0].existing = ex.checked; flowChanged(); }
  const ea = e.target.closest('[data-each]');
  if (ea) { const why = setEach(flowEdit.segments, ea.value); if (why) { $('flowmsg') && ($('flowmsg').textContent = why); } else flowChanged(); }
  const dd = e.target.closest('[data-days]');
  if (dd) { flowEdit.segments[+dd.dataset.days].days = dd.value.trim() || null; flowChanged(); }
  const pn = e.target.closest('[data-pname]');
  if (pn) { flowEdit.segments[+pn.dataset.pname].name = pn.value.trim() || null; flowChanged(); }
  const at = e.target.closest('[data-at]'), wd = e.target.closest('[data-weekdays]');
  if (at) { flowEdit.segments[+at.dataset.at].at = at.value || null; if (!at.value) flowEdit.segments[+at.dataset.at].weekdays_only = false; flowChanged(); }
  if (wd) { flowEdit.segments[+wd.dataset.weekdays].weekdays_only = wd.checked; flowChanged(); }
  if (one) {
    const [si, bi, k] = one.dataset.set.split(':');
    const b = flowEdit.segments[+si].blocks[+bi];
    const kind = one.dataset.kind;
    try { b.settings[k] = kind === 'bool' ? one.checked : kind === 'num' ? Number(one.value) : kind === 'json' ? JSON.parse(one.value) : one.value; flowChanged(); }
    catch { $('flowmsg') && ($('flowmsg').textContent = 'Not valid JSON.'); }
  }
  if (st) {
    const [si, bi] = st.dataset.settings.split(':').map(Number);
    try { flowEdit.segments[si].blocks[bi].settings = JSON.parse(st.value || '{}'); flowChanged(); }
    catch { $('flowmsg') && ($('flowmsg').textContent = 'The settings are not valid JSON.'); }
  }
  if (part && part.value) { flowEdit.segments.push({id: 'part' + (flowEdit.segments.length + 1), input: part.value, blocks: []}); flowSel = {insert: [flowEdit.segments.length - 1, 0]}; flowChanged(); }
});
$('tabbody').addEventListener('click', async e => {
  if (!flowEdit || current.tab !== 'flow') return;
  const t = e.target;
  const pick = t.closest('[data-pick]'), ins = t.closest('[data-insert]'), place = t.closest('[data-place]'), mv = t.closest('[data-move]'), d = t.closest('[data-del]');
  const nf = t.closest('[data-newflow]'), edit = t.closest('[data-editflow]'), runs = t.closest('[data-runsof]');
  if (pick) { const v = pick.dataset.pick; flowSel = v === 'source' ? {source: true, si: 0} : v.startsWith('source:') ? {source: true, si: +v.split(':')[1]} : {si: +v.split(':')[0], bi: +v.split(':')[1]}; tab('flow'); return; }
  if (edit) { flowEdit.editing = true; tab('flow'); return; }
  const np = t.closest('[data-newprocess]');
  if (np) {
    // A process of its own: its own start; its first step is added with the +.
    let n = flowEdit.segments.filter(s => s.name).length + 2, id = 'p' + n;
    while (flowEdit.segments.some(s => s.id === id)) id = 'p' + (++n);
    if (!flowEdit.segments[0].name) flowEdit.segments[0].name = 'Main';
    flowEdit.segments.push({id, input: np.dataset.newprocess, name: 'Process ' + n, every_minutes: 1440, at: '08:00', weekdays_only: false, blocks: []});
    flowSel = {source: true, si: flowEdit.segments.length - 1}; flowChanged(); return;
  }
  if (runs) { runBlock = runs.dataset.runsof; runSel = null; runFilter = 'all'; go('/mandates/' + encodeURIComponent(current.mandate) + '/runs'); return; }
  if (ins) { const [si, at] = ins.dataset.insert.split(':').map(Number); flowSel = {insert: [si, at]}; tab('flow'); return; }
  if (place) {
    const [si, at, kind] = place.dataset.place.split(':');
    let n = 1, id = kind;
    while (flowEdit.segments.some(s => s.blocks.some(b => b.id === id))) id = kind + '_' + (n++);
    const tt = CATALOGUE[kind];
    flowEdit.segments[+si].blocks.splice(+at, 0, {id, type: kind, settings: tt ? clone(tt.settings || {}) : {}});
    flowSel = {si: +si, bi: +at};
    flowChanged(); return;
  }
  if (mv) {
    const [si, bi, dir] = mv.dataset.move.split(':').map(Number);
    const bl = flowEdit.segments[si].blocks, to = bi + dir;
    if (to >= 0 && to < bl.length) { [bl[bi], bl[to]] = [bl[to], bl[bi]]; flowSel = {si, bi: to}; flowChanged(); }
    return;
  }
  if (d) { const [si, bi] = d.dataset.del.split(':').map(Number); flowEdit.segments[si].blocks.splice(bi, 1); flowSel = null; flowChanged(); return; }
  if (nf) { flowEdit.editing = true; flowEdit.segments = [{id: nf.dataset.newflow, input: nf.dataset.newflow, every_minutes: nf.dataset.newflow === 'tick' ? 360 : undefined, blocks: []}]; flowSel = {insert: [0, 0]}; flowChanged(); return; }
  if (t.id === 'resetflow') { flowEdit = null; flowSel = null; tab('flow'); return; }
  if (t.id === 'saveflow') {
    // Every setting of the start goes along (time of day, Monday to Friday, all mail, folder).
    const segments = flowEdit.segments.filter(s => s.blocks.length).map(s => ({id: s.id, input: s.input, blocks: s.blocks, ...(s.name ? {name: s.name} : {}),
      ...(s.input === 'tick' ? {every_minutes: s.every_minutes || 360, at: s.at || null, weekdays_only: !!(s.at && s.weekdays_only), ...(s.at && s.days ? {days: s.days} : {})} : {}),
      ...(s.input === 'mail' ? {all_mail: !!s.all_mail, connections: s.connections || [], look_back_months: s.all_mail ? 0 : +(s.look_back_months || 0), inbox_only: !!s.inbox_only, sent: !!s.sent, since: s.since || null} : {}),
      ...(s.input === 'folder' ? {folder: s.folder || '', existing: !!s.existing, since: s.since || null} : {})}));
    try { await post('/api/mandates/' + encodeURIComponent(current.mandate) + '/flow/set', {segments}); flowEdit = null; say('Saved: the flow runs as a new version.'); tab('flow'); }
    catch (err) { $('flowmsg').textContent = err.message; }
  }
});

/// Items waiting for you, whatever they are: a mail, a feed entry, a document.
function table(items, last) {
  return `<table><thead><tr><th>Arrived</th><th>What</th><th>Details</th><th></th></tr></thead><tbody>${items.map(i => { const m = i.data;
    const title = m.subject || m.title || m.name || i.id;
    const from = m.sender ? `${esc(m.sender_name || m.sender)}<div class="k">${esc(m.sender)}${m.account ? ' · ' + esc(m.account) : ''}</div>` : '';
    const detail = m.pdfs ? m.pdfs.map(esc).join('<br>') : m.url ? `<a href="${esc(m.url)}" target="_blank" rel="noopener">${esc(m.url.replace(/^https?:\/\//, '').slice(0, 60))}</a>` : esc(m.brief || m.summary || '').slice(0, 200);
    const asked = (i.history || []).slice().reverse().find(st => st.output && st.output.question);
    return `<tr><td>${esc(day(m.received || i.at))}</td><td><b>${esc(title)}</b>${from ? '<div>' + from + '</div>' : ''}${asked ? `<div class="k">${esc(asked.output.question)}</div>` : ''}</td><td class="k">${detail}</td><td>${last(i)}</td></tr>`; }).join('')}</tbody></table>`;
}
$('tabbody').addEventListener('click', e => { const g = e.target.closest('[data-tabgo]'); if (g) go('/mandates/' + encodeURIComponent(current.mandate) + '/' + g.dataset.tabgo); });
$('tabbody').addEventListener('click', async e => {
  const b = e.target.closest('[data-d]'); if (!b) return;
  const row = b.closest('tr'); row.querySelectorAll('button').forEach(x => x.disabled = true);
  try {
    await post('/api/items/' + encodeURIComponent(b.dataset.d) + '/answer', {take: b.dataset.take === '1', always: !!b.dataset.always});
    tab(current.tab);
  } catch (err) {
    row.querySelectorAll('button').forEach(x => x.disabled = false);
    $('e-' + b.dataset.d).textContent = err.message;
  }
});

