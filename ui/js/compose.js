/* ---------- a mandate in words (PRODUCT.md §7.6, phase 2, 2027-01-01) ---------- */
// One question, the builder asks what it cannot know, one plan card, a dry run, Start. The builder
// is Claude Code with your login; only your words and answers go to it, never your data.
let composeTimer = null;
async function composeWish(wish) {
  const c = await post('/api/compose', {wish});
  go('/mandates/new/' + encodeURIComponent(c.id));
}
function composeBox(id) {
  return `<form class="cm-ask" id="${id}"><label for="${id}-t"><b>What can I take off your hands?</b></label>
    <textarea id="${id}-t" placeholder="e.g. Take care of my insurances from now on. I don't want to miss a notice period or pay more than I need to."></textarea>
    <div class="acts"><button type="submit">Hand it over</button><span class="k">I set it up, check that it works and ask you before anything starts.</span><span class="err" id="${id}-e"></span></div></form>`;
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
/// Handing something over, as a conversation (the warm look, 2027-01-02, founder's concept): Zetlyn
/// says what goes to the builder, asks its questions, says how it will take care of it and what it
/// needs; "Allow" approves the new abilities with what they reach, Zetlyn checks it on your data by
/// itself (nothing kept, sent or changed) and, if that went through, starts it. The plan is one
/// click away for whoever wants to look.
function planWords(pc) {
  return (pc.processes || []).map(p => `<div class="cm-how"><b>${esc(p.start)}</b><ul>${p.steps.map(st => `<li>${esc(st.does || st.name)}</li>`).join('')}</ul></div>`).join('');
}
const zsays = (html, cls = '') => `<div class="cm-msg z ${cls}"><small>Zetlyn</small>${html}</div>`;
async function composePage(id) {
  show('compose');
  clearTimeout(composeTimer);
  document.querySelectorAll('.mainnav a').forEach(a => a.classList.toggle('on', a.dataset.nav === 'mandates'));
  crumbs([{label: 'My matters', go: '/mandates'}, {label: 'Hand something over'}]);
  const body = $('composebody');
  let c;
  try { c = await get('/api/compose/' + encodeURIComponent(id)); } catch (e) { body.innerHTML = '<p class="err">No such hand-over.</p>'; return; }
  const turns = (c.turns || []).map(t => t.from === 'you' ? `<div class="cm-msg you"><small>You</small>${esc(t.text)}</div>` : zsays(esc(t.text))).join('');
  const wish = `<div class="cm-msg you"><small>You</small>${esc(c.wish)}</div>`;
  const never = '<p class="cm-never">Before I send, pay, sign or delete anything, I ask you.</p>';
  let main = '';
  if (c.state === 'draft') {
    main = zsays(`<p><b>Gladly.</b> To set this up I ask Claude Code, on this computer and under your Claude login. It gets only your words and how my abilities work, never your mail, documents or results.</p>
      <details class="cm-out"><summary>Exactly what goes (${esc((c.files || []).length)} files)</summary><pre>${esc(c.outgoing)}</pre></details>
      ${c.builder_missing ? `<p class="err">${esc(c.builder_missing)}</p><p class="acts"><button class="quiet" data-cmlocal="1">Talk it over with Zetlyn instead</button><span class="k">Zetlyn on this computer proposes how from the abilities it has.</span></p>` : ''}
      <div class="acts"><button data-cmsend="${esc(c.id)}" ${c.builder_missing ? 'disabled' : ''}>Set it up</button><button class="quiet" data-cmcancel="${esc(c.id)}">Not now</button><span class="err" id="cmerr"></span></div>`);
  } else if (c.state === 'working') {
    main = zsays(`<p><b>I'm setting it up…</b> This takes a few minutes; you can leave this page.</p><ul class="cm-prog">${(c.progress || []).slice(-4).map(p => `<li>${esc(p)}</li>`).join('')}</ul>`, 'busy');
    composeTimer = setTimeout(() => { if (current.view === 'compose') composePage(id); }, 2500);
  } else if (c.state === 'asking') {
    main = zsays(`<p><b>A few questions first.</b></p>${c.questions.map((q, i) => `<div class="cm-q"><div>${esc(q.question)}</div><div class="acts" style="margin:6px 0 0">${(q.suggestions || []).map(s => `<button class="small quiet" data-cmsug="${i}" data-val="${esc(s)}">${esc(s)}</button>`).join('')}<button class="small quiet" data-cmsug="${i}" data-val="you decide">you decide</button></div><input class="field" id="cmq${i}" data-q="${esc(q.question)}" placeholder="Your answer"></div>`).join('')}
      <div class="acts"><button data-cmanswer="${esc(c.id)}">Answer</button><button class="quiet" data-cmcancel="${esc(c.id)}">Stop</button><span class="err" id="cmerr"></span></div>`);
  } else if (['planned', 'trying', 'started'].includes(c.state) && c.plan_card) {
    const pc = c.plan_card;
    const internet = (c.new_skills || []).filter(n => n.kind === 'code' && n.reaches.length);
    const ask = internet.map(n => `<div class="cm-eff"><span>“${esc(n.name)}” goes to ${esc(n.reaches.join(', '))}. What does it do there?</span><label class="opt" style="margin:0"><input type="radio" name="eff-${esc(n.app)}" value="reads" data-cmeff="${esc(n.app)}"><span>It only reads</span></label><label class="opt" style="margin:0"><input type="radio" name="eff-${esc(n.app)}" value="sends" data-cmeff="${esc(n.app)}"><span>It also sends or changes things (then I never run it alone)</span></label></div>`).join('');
    const needs = pc.reaches.length ? `<p><b>For this I need:</b> ${pc.reaches.map(esc).join(', ')}.</p>` : '<p>I need nothing outside Zetlyn for this.</p>';
    const built = (c.new_skills || []).length ? `<p class="k">I learned ${(c.new_skills || []).length === 1 ? 'one new ability' : (c.new_skills || []).length + ' new abilities'} for this and tested ${(c.new_skills || []).length === 1 ? 'it' : 'them'}.</p>` : '';
    const rootDry = (c.dry || []).filter(d => !d.parent);
    const failed = rootDry.filter(d => d.status === 'failed');
    const checking = c.state === 'trying' && (!rootDry.length || rootDry.some(d => ['running', 'new'].includes(d.status)));
    const details = `<details class="cm-out"><summary>How it works (the plan)</summary>${planCard(pc, {reliability: false})}${rootDry.length ? `<div class="k" style="margin-top:10px">The check on your data:</div>${rootDry.map(d => `<div class="cm-dry"><b>${esc(d.status === 'held back' ? 'Ran; held where it would act' : d.status === 'done' ? 'Ran through' : d.status)}</b><ol>${d.steps.map(st => `<li><span class="k">${esc(st.block)}</span> ${esc(st.note)}</li>`).join('')}</ol></div>`).join('')}` : ''}</details>`;
    if (c.state === 'started') {
      main = zsays(`<p class="cm-done"><b>I'm taking care of it from now on.</b></p>${planWords(pc)}${never}<div class="acts"><button data-go="/mandates/${esc(c.mandate)}/overview">Open the matter</button></div>${details}`, 'done');
    } else if (failed.length) {
      const why = failed.map(d => (d.held && d.held.why) || (d.steps.find(st => /fail|error/i.test(st.note)) || {}).note || '').filter(Boolean)[0] || 'a step did not work on your data.';
      main = zsays(`<p><b>It doesn't work reliably yet.</b> I checked it on your data: ${esc(why)}</p><p class="k">Nothing was kept, sent or changed.</p>
        <div class="acts"><button data-cmagain="1">Set it up again</button><button class="quiet" data-cmstart="${esc(c.id)}" data-anyway="1">Start anyway</button><button class="quiet" data-cmcancel="${esc(c.id)}">Not now</button><span class="err" id="cmerr"></span></div>${details}`);
    } else if (checking) {
      main = zsays(`<p><b>I'm checking that it works on your data…</b> Nothing is kept, sent or changed.</p>${details}`, 'busy');
      composeTimer = setTimeout(() => { if (current.view === 'compose') composePage(id); }, 2500);
    } else if (c.state === 'trying') {
      // The check went through after your "Allow": start it (the server waits for the check too).
      if (localStorage.getItem('zcmauto:' + c.id)) {
        localStorage.removeItem('zcmauto:' + c.id);
        try { await post(`/api/compose/${encodeURIComponent(c.id)}/start`); return composePage(id); } catch (x) { main = zsays(`<p class="err">${esc(x.message)}</p>`); }
      } else main = zsays(`<p><b>It works on your data.</b> Nothing was kept, sent or changed.</p><div class="acts"><button data-cmstart="${esc(c.id)}">Start it</button><button class="quiet" data-cmcancel="${esc(c.id)}">Not now</button><span class="err" id="cmerr"></span></div>${details}`);
    } else {
      main = zsays(`<p><b>Here's how I'll take care of it:</b></p>${planWords(pc)}${built}${needs}${ask}${never}
        <div class="acts"><button class="hi" data-cmtry="${esc(c.id)}" data-auto="1">Allow</button><button class="quiet" data-cmcancel="${esc(c.id)}">Not now</button><span class="err" id="cmerr"></span></div>
        <p class="k" style="margin:8px 0 0">After you allow it, I check it once on your data (nothing kept, sent or changed) and start it if it works.</p>${details}`);
    }
  } else if (c.state === 'failed') {
    main = zsays(`<p><b>That did not work out.</b></p><p class="err">${esc(c.error || '')}</p><div class="acts"><button data-cmagain="1">Try again with the same words</button><button class="quiet" data-cmcancel="${esc(c.id)}">Not now</button></div>`);
  } else if (c.state === 'cancelled') {
    main = '<p class="k">Stopped.</p>';
  }
  body.innerHTML = `<h1>Hand something over</h1><div class="cm-turns">${wish}${turns}${main}</div>`;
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
    if (tr.dataset.auto) localStorage.setItem('zcmauto:' + id, '1');
    return act(tr, () => post(`/api/compose/${encodeURIComponent(id)}/try`, {effects}));
  }
  if (st) return act(st, () => post(`/api/compose/${encodeURIComponent(id)}/start${st.dataset.anyway ? '?anyway=true' : ''}`));
  if (cn) { cn.disabled = true; try { await post(`/api/compose/${encodeURIComponent(id)}/cancel`); go('/mandates'); } catch (x) { err(x.message); cn.disabled = false; } return; }
  if (again) { try { await composeWish($('composebody').dataset.wish || ''); } catch (x) { err(x.message); } }
});
