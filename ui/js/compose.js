/* ---------- a mandate in words (PRODUCT.md §7.6, phase 2, 2027-01-01) ---------- */
// One question, the builder asks what it cannot know, one plan card, a dry run, Start. The builder
// is Claude Code with your login; only your words and answers go to it, never your data.
let composeTimer = null;
async function composeWish(wish) {
  const c = await post('/api/compose', {wish});
  go('/mandates/new/' + encodeURIComponent(c.id));
}
function composeBox(id) {
  return `<form class="cm-ask" id="${id}"><label for="${id}-t"><b>What should be taken care of?</b></label>
    <textarea id="${id}-t" placeholder="e.g. Every Monday, check which of my invoices are overdue and draft a friendly reminder. Never send anything without my OK."></textarea>
    <div class="acts"><button type="submit">Continue</button><span class="k">A builder turns it into a plan you approve; nothing runs before that.</span><span class="err" id="${id}-e"></span></div></form>`;
}
function bindComposeBox(id) {
  const f = document.getElementById(id);
  if (!f) return;
  f.onsubmit = async e => {
    e.preventDefault();
    const t = document.getElementById(id + '-t').value.trim();
    if (t.length < 10) { document.getElementById(id + '-e').textContent = 'Say in a sentence or two what should be taken care of.'; return; }
    try { await composeWish(t); } catch (x) { document.getElementById(id + '-e').textContent = x.message; }
  };
}
async function composePage(id) {
  show('compose');
  clearTimeout(composeTimer);
  document.querySelectorAll('.mainnav a').forEach(a => a.classList.toggle('on', a.dataset.nav === 'mandates'));
  crumbs([{label: 'Mandates', go: '/mandates'}, {label: 'New mandate'}]);
  const body = $('composebody');
  let c;
  try { c = await get('/api/compose/' + encodeURIComponent(id)); } catch (e) { body.innerHTML = '<p class="err">No such mandate in words.</p>'; return; }
  const turns = (c.turns || []).map(t => `<div class="cm-msg ${t.from === 'you' ? 'you' : ''}"><small>${t.from === 'you' ? 'You' : t.from === 'zetlyn' ? 'Zetlyn' : 'Builder'}</small>${esc(t.text)}</div>`).join('');
  const wish = `<div class="cm-msg you"><small>You</small>${esc(c.wish)}</div>`;
  let main = '';
  if (c.state === 'draft') {
    main = `<div class="card"><b>This goes to the builder, nothing else</b>
      <div class="k">Claude Code on this computer, under your Claude login: your words below, the texts of your skills and the steps built into Zetlyn (${esc((c.files || []).length)} files). None of your data: no mail, no documents, no results.</div>
      <pre style="max-height:260px;overflow:auto;white-space:pre-wrap">${esc(c.outgoing)}</pre>
      ${c.builder_missing ? `<p class="err">${esc(c.builder_missing)}</p><p class="acts"><button class="quiet" data-cmlocal="1">Talk it over with Zetlyn instead</button><span class="k">Zetlyn on this computer proposes a flow from the steps it has; no builder.</span></p>` : ''}
      <div class="acts"><button data-cmsend="${esc(c.id)}" ${c.builder_missing ? 'disabled' : ''}>Send to the builder</button><button class="quiet" data-cmcancel="${esc(c.id)}">Cancel</button><span class="err" id="cmerr"></span></div></div>`;
  } else if (c.state === 'working') {
    main = `<div class="card"><b>The builder works</b><ul class="k" style="margin:6px 0 0 18px">${(c.progress || []).slice(-6).map(p => `<li>${esc(p)}</li>`).join('')}</ul></div>`;
    composeTimer = setTimeout(() => { if (current.view === 'compose') composePage(id); }, 2500);
  } else if (c.state === 'asking') {
    main = `<div class="card"><b>The builder asks</b>${c.questions.map((q, i) => `<div class="cm-q"><div>${esc(q.question)}</div><div class="acts" style="margin:6px 0 0">${(q.suggestions || []).map(s => `<button class="small quiet" data-cmsug="${i}" data-val="${esc(s)}">${esc(s)}</button>`).join('')}<button class="small quiet" data-cmsug="${i}" data-val="you decide">you decide</button></div><input class="field" id="cmq${i}" data-q="${esc(q.question)}" placeholder="Your answer"></div>`).join('')}
      <div class="acts"><button data-cmanswer="${esc(c.id)}">Answer</button><button class="quiet" data-cmcancel="${esc(c.id)}">Stop</button><span class="err" id="cmerr"></span></div></div>`;
  } else if (['planned', 'trying', 'started'].includes(c.state) && c.plan_card) {
    const news = (c.new_skills || []).map(n => `<div class="cm-new"><b>${esc(n.name)}</b> <span class="tag hi">new skill</span> <span class="tag">${n.kind === 'code' ? 'code' : 'local model'}${n.tests ? ` · ${n.tests} tests` : ''}</span>${n.reaches.length ? ` <span class="k">reaches ${esc(n.reaches.join(', '))}</span>` : ''}
      ${n.kind === 'code' && n.reaches.length && c.state === 'planned' ? `<div class="acts" style="margin:6px 0 0"><span class="k">What does it do there? Approving it needs your answer.</span><label class="opt" style="margin:0"><input type="radio" name="eff-${esc(n.app)}" value="reads" data-cmeff="${esc(n.app)}"><span>It only reads</span></label><label class="opt" style="margin:0"><input type="radio" name="eff-${esc(n.app)}" value="sends" data-cmeff="${esc(n.app)}"><span>It also sends or changes things (then Zetlyn never runs it alone)</span></label></div>` : ''}</div>`).join('');
    const dry = (c.dry || []).filter(d => !d.parent).map(d => `<div class="cm-dry"><b>${esc(d.status === 'held back' ? 'Ran; held where it would act' : d.status === 'done' ? 'Ran through' : d.status)}</b>
        <ol>${d.steps.map(s => `<li><span class="k">${esc(s.block)}</span> ${esc(s.note)}</li>`).join('')}</ol>${d.held && d.held.why ? `<div class="gap" style="display:inline-block">${esc(d.held.why)}</div>` : ''}</div>`).join('');
    main = `${planCard(c.plan_card, {reliability: false})}
      ${news ? `<div class="card" style="margin-top:12px"><b>New skills the builder made</b><div class="k">They run as their own apps on this computer; “Try it” approves them, with what they reach.</div>${news}</div>` : ''}
      ${c.state === 'trying' || c.state === 'started' ? `<div class="card" style="margin-top:12px"><b>Dry run on your data</b><div class="k">On this computer; nothing was kept, sent or changed.</div>${dry || '<p class="k">Running…</p>'}</div>` : ''}
      <div class="acts" style="margin-top:14px">${c.state === 'started' ? `<button data-go="/mandates/${esc(c.mandate)}/overview">Open the mandate</button><span class="k">It runs.</span>`
        : (c.dry || []).some(d => !d.parent && d.status === 'failed')
          ? `<button class="quiet" data-cmstart="${esc(c.id)}" data-anyway="1">Start anyway</button><button class="quiet" data-cmcancel="${esc(c.id)}">Cancel</button><span class="k">The dry run failed: start it after a repair, or on purpose.</span>`
          : `${c.state === 'planned' ? `<button class="hi" data-cmtry="${esc(c.id)}">Try it on my data</button>` : ''}<button data-cmstart="${esc(c.id)}">${c.state === 'planned' ? 'Start without trying' : 'Looks right: start'}</button><button class="quiet" data-cmcancel="${esc(c.id)}">Cancel</button>`}<span class="err" id="cmerr"></span></div>`;
    if (c.state === 'trying' && (c.dry || []).some(d => !d.parent && ['running', 'new'].includes(d.status))) composeTimer = setTimeout(() => { if (current.view === 'compose') composePage(id); }, 2500);
  } else if (c.state === 'failed') {
    main = `<div class="card"><b>It did not work out</b><p class="err">${esc(c.error || '')}</p><div class="acts"><button data-cmagain="1">Start again with the same words</button><button class="quiet" data-cmcancel="${esc(c.id)}">Cancel</button></div></div>`;
  } else if (c.state === 'cancelled') {
    main = '<p class="k">Cancelled.</p>';
  }
  body.innerHTML = `<h1>New mandate</h1><div class="cm-turns">${wish}${turns}</div>${main}`;
  body.dataset.wish = c.wish;
}
document.addEventListener('click', async e => {
  const t = e.target;
  const eff = t.closest('[data-cmeffects]');
  if (eff) {
    e.preventDefault();
    try { await post(`/api/blocks/${encodeURIComponent(eff.dataset.cmeffects)}/effects`, {effects: [eff.dataset.val]}); say(eff.dataset.val === 'reads' ? 'Noted: it only reads. Try it again.' : 'Noted: it sends or changes things, so Zetlyn never runs it alone.'); }
    catch (x) { say(x.message); }
    return;
  }
  const local = t.closest('[data-cmlocal]');
  if (local) {
    e.preventDefault();
    const wish = $('composebody').dataset.wish || '';
    try { await post(`/api/compose/${encodeURIComponent(location.pathname.split('/')[3] || '')}/cancel`); } catch {}
    go('/mandates');
    setTimeout(() => { openDock(false); keepDraftEdits(); CUR_THREAD = null; $('tell').value = wish; growTell(); $('f').requestSubmit(); }, 300);
    return;
  }
  const send = t.closest('[data-cmsend]'), ans = t.closest('[data-cmanswer]'), sug = t.closest('[data-cmsug]'), tr = t.closest('[data-cmtry]'), st = t.closest('[data-cmstart]'), cn = t.closest('[data-cmcancel]'), again = t.closest('[data-cmagain]');
  if (!(send || ans || sug || tr || st || cn || again)) return;
  e.preventDefault();
  const id = (location.pathname.split('/')[3] || '');
  const err = m => { const el = $('cmerr'); if (el) el.textContent = m; else say(m); };
  const act = async (btn, fn) => { btn.disabled = true; try { await fn(); await composePage(id); } catch (x) { err(x.message); btn.disabled = false; } };
  if (sug) { const i = $('cmq' + sug.dataset.cmsug); if (i) i.value = sug.dataset.val; return; }
  if (send) return act(send, () => post(`/api/compose/${encodeURIComponent(id)}/send`));
  if (ans) {
    const text = [...document.querySelectorAll('[id^="cmq"]')].map(i => `${i.dataset.q}\n→ ${i.value.trim() || 'you decide'}`).join('\n\n');
    return act(ans, () => post(`/api/compose/${encodeURIComponent(id)}/answer`, {text}));
  }
  if (tr) {
    const effects = {};
    document.querySelectorAll('[data-cmeff]:checked').forEach(r => { effects[r.dataset.cmeff] = [r.value]; });
    return act(tr, () => post(`/api/compose/${encodeURIComponent(id)}/try`, {effects}));
  }
  if (st) return act(st, () => post(`/api/compose/${encodeURIComponent(id)}/start${st.dataset.anyway ? '?anyway=true' : ''}`));
  if (cn) { cn.disabled = true; try { await post(`/api/compose/${encodeURIComponent(id)}/cancel`); go('/mandates'); } catch (x) { err(x.message); cn.disabled = false; } return; }
  if (again) { try { await composeWish($('composebody').dataset.wish || ''); } catch (x) { err(x.message); } }
});
