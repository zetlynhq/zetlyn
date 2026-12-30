{
const $ = id => document.getElementById(id);
const esc = s => String(s ?? '').replace(/[&<>"']/g, c => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
const day = t => new Date(t * 1000).toLocaleDateString(undefined, {year:'numeric', month:'short', day:'numeric'});
const size = b => b < 1024 * 1024 ? Math.max(1, Math.round(b / 1024)) + ' KB' : (b / 1024 / 1024).toFixed(1) + ' MB';
const gb = b => (b / 1e9).toFixed(1) + ' GB';
/// What Zetlyn says: in the open dock, else for a moment in a bubble beside the button.
let bubbleTimer = null;
/// The dock's line about where you are: no bubble, it is not news.
const hint = t => { $('say').textContent = t; };
/// When you last clicked or typed: a bubble right after is an answer to you, not an interruption.
let lastInput = 0;
document.addEventListener('pointerdown', () => { lastInput = Date.now(); }, true);
document.addEventListener('keydown', () => { lastInput = Date.now(); }, true);
const say = t => {
  $('say').textContent = t;
  if (!$('dock').hidden || !t) return;
  $('bubble').textContent = t;
  $('bubble').hidden = false;
  if (Date.now() - lastInput > 3000) look('bubble', t);
  clearTimeout(bubbleTimer);
  bubbleTimer = setTimeout(() => { $('bubble').hidden = true; }, 6000);
};
async function get(url) { const r = await fetch(url); if (!r.ok) throw new Error(await r.text()); return r.json(); }
/// What only the page sees costs attention too (a bubble, the briefing, a draft, a run): counted
/// once per thing per page load. Never in the way of the work.
const looked = new Set();
function look(ask, what, task, key) {
  const k = ask + '|' + (key || what || '');
  if (key !== null && looked.has(k)) return;
  looked.add(k);
  post('/api/attention', {ask, what: String(what || '').slice(0, 200), task: task || ''}).catch(() => {});
}
/// After you went against Zetlyn's suggestion: why, if you like (optional, gone after 25 s).
let whyTimer = null;
function askWhy(att) {
  if (!att) return;
  let w = document.getElementById('why');
  if (!w) {
    document.body.insertAdjacentHTML('beforeend', `<div id="why" class="why"><span class="k">Why? (optional, helps Zetlyn learn)</span><input class="field" id="whytext" maxlength="500" placeholder="e.g. not relevant for me"><button class="small" id="whysave">Save</button><button class="dockx" id="whyx" aria-label="No reason">✕</button></div>`);
    w = document.getElementById('why');
    $('whyx').onclick = () => { w.hidden = true; };
    $('whytext').onkeydown = e => { if (e.key === 'Enter') $('whysave').click(); if (e.key === 'Escape') w.hidden = true; };
  }
  w.hidden = false; $('whytext').value = '';
  $('whysave').onclick = async () => { const t = $('whytext').value.trim(); w.hidden = true; if (t) { try { await post('/api/attention/' + encodeURIComponent(att) + '/reason', {reason: t}); say('Noted, thanks.'); } catch {} } };
  clearTimeout(whyTimer);
  whyTimer = setTimeout(() => { if (document.activeElement !== $('whytext')) w.hidden = true; }, 25000);
}
/// What a program, MCP server or block app does, named by you when you approve it.
const EFFECTS = [['reads', 'Reads', 'files, mail, pages'], ['keeps', 'Keeps in Zetlyn', 'results, documents'], ['writes_local', 'Writes on this computer', 'creates or changes files'], ['sends', 'Sends out', 'mail, messages, uploads: Zetlyn never runs it'], ['pays', 'Pays', 'every run waits for your approval'], ['signs', 'Signs', 'every run waits for your approval'], ['deletes', 'Deletes', 'every run waits for your approval']];
const effectWords = list => list && list.length ? list.map(e => (EFFECTS.find(x => x[0] === e) || [e, e])[1].toLowerCase()).join(', ') : 'nothing outside Zetlyn';
function nameEffects(question, preset) {
  return new Promise(done => {
    let d = document.getElementById('effdlg');
    if (!d) { document.body.insertAdjacentHTML('beforeend', '<dialog id="effdlg" class="effdlg"></dialog>'); d = document.getElementById('effdlg'); }
    d.innerHTML = `<form method="dialog"><h3 style="margin:0 0 6px">${esc(question)}</h3>
      <p class="k" style="margin:0 0 10px">Say what it does. Zetlyn checks this before every step: what sends is never run; what pays, signs or deletes runs only with your approval each time, for exactly that content.</p>
      ${EFFECTS.map(([k, l, h]) => `<label class="effrow"><input type="checkbox" value="${k}" ${(preset || []).includes(k) ? 'checked' : ''}> <b>${esc(l)}</b> <span class="k">· ${esc(h)}</span></label>`).join('')}
      <div class="acts" style="margin-top:12px"><button class="small" type="button" value="ok">Approve</button><button class="small quiet" type="button" value="cancel">Cancel</button></div></form>`;
    // The buttons answer themselves (the dialog's close event did not always arrive, 2026-12-29);
    // Esc counts as Cancel.
    let answered = false;
    const answer = v => { if (answered) return; answered = true; if (d.open) d.close(); done(v); };
    d.querySelectorAll('button[value]').forEach(b => { b.onclick = () => answer(b.value === 'ok' ? [...d.querySelectorAll('input:checked')].map(i => i.value) : null); });
    d.oncancel = () => answer(null);
    d.onclose = () => answer(null);
    d.returnValue = '';
    d.showModal();
  });
}
async function post(url, body) {
  const r = await fetch(url, {method:'POST', headers:{'Content-Type':'application/json','X-Zetlyn':'1'}, body: JSON.stringify(body || {})});
  if (!r.ok) throw new Error(await r.text()); return r.json();
}
let current = {view:null, mandate:null, tab:'waiting'};
let timer = null;
function later(fn, ms) { clearTimeout(timer); const view = current.view; timer = setTimeout(() => { if (current.view === view) fn(); }, ms); }
