/* ---------- paths: every view has its own URL ---------- */
function go(path, replace) {
  if (path !== location.pathname + location.search) history[replace ? 'replaceState' : 'pushState']({}, '', path);
  return route();
}
let modelSet = false;
/// First-time tips: where you first meet a concept, one short explanation with "Got it" and a link
/// to its part of "How Zetlyn works". Kept per browser; How Zetlyn works can show them again.
const FIRST = {
  draft: ['A matter', 'A matter is something you hand over. This is only a draft: nothing runs until you hand it over. I set it up, check that it works, and ask you before anything starts.', 'hw-flow'],
  flow: ['The steps', 'This is how Zetlyn would do it: a start, then steps. Every step is recorded with what it read, did and why. Reading and keeping it does alone; it never sends; paying, signing or deleting never without you.', 'hw-limits'],
  needs: ['Needs you', 'Here Zetlyn waits for you, most pressing first. It asks only what only you can answer, and counts what that costs you. Answers it gets the same way again and again teach it to ask less.', 'hw-attention'],
  learned: ['What Zetlyn learned', 'Zetlyn tells you each thing it learned about you. Right keeps it, Correct changes it, Forget erases it for good. Knowing is not permission: nothing here becomes work unless you hand it over.', 'hw-learning'],
  mandate: ['Inside a matter', 'What I take care of and what came of it, and what needs you. “How it works ›” shows the steps and each run, for whoever wants to look.', 'hw-words'],
};
const seenFirst = k => { try { return localStorage.getItem('zetlyn.first.' + k) === '1'; } catch { return true; } };
function firstTip(k) {
  if (!FIRST[k] || seenFirst(k)) return '';
  const [title, text, part] = FIRST[k];
  return `<div class="first" data-first="${k}"><div><div class="overline">New here · ${esc(title)}</div><p>${esc(text)}</p></div><span class="acts"><button class="small" data-firstok="${k}">Got it</button><a class="k" href="/how#${part}" data-go="/how#${part}">More</a></span></div>`;
}
document.addEventListener('click', e => {
  const b = e.target.closest('[data-firstok]');
  if (!b) return;
  try { localStorage.setItem('zetlyn.first.' + b.dataset.firstok, '1'); } catch {}
  document.querySelectorAll(`[data-first="${b.dataset.firstok}"]`).forEach(x => x.remove());
});
/// How Zetlyn works: an overview and one page per topic, /how/<topic> (founder, 2026-12-22: the one
/// long page was too much at once). Static, from PRODUCT.md; only "what leaves" is live.
const HOW_TOPICS = [['what', 'What Zetlyn does'], ['control', 'What stays with you'], ['learns', 'How it learns'], ['attention', 'What it costs you'], ['agents', 'Your agent and other people’s'], ['data', 'Your data and the models'], ['words', 'The words']];
/// The old one-page anchors still lead to their topic.
const HOW_OLD = {'hw-idea': 'what', 'hw-layers': 'what', 'hw-flow': 'what', 'hw-attention': 'attention', 'hw-loop': 'control', 'hw-limits': 'control', 'hw-never': 'control', 'hw-learning': 'learns', 'hw-agents': 'agents', 'hw-data': 'data', 'hw-words': 'words', 'hw-ask': ''};
async function howPage(topic = '') {
  const old = location.hash.slice(1);
  if (!topic && old in HOW_OLD) { history.replaceState({}, '', HOW_OLD[old] ? '/how/' + HOW_OLD[old] : '/how'); topic = HOW_OLD[old]; }
  const n = HOW_TOPICS.findIndex(([k]) => k === topic);
  if (topic && n < 0) return go('/how');
  show('how');
  crumbs(topic ? [{label:'Today', go:'/'}, {label:'How Zetlyn works', go:'/how'}, {label: HOW_TOPICS[n][1], go:''}] : [{label:'Today', go:'/'}, {label:'How Zetlyn works', go:''}], null);
  document.querySelectorAll('#how .hwt').forEach(a => a.hidden = a.dataset.topic !== topic);
  const link = (i, cls) => `<a class="${cls}" href="/how/${HOW_TOPICS[i][0]}" data-go="/how/${HOW_TOPICS[i][0]}"><span>${cls === 'next' ? 'Next' : 'Back'}</span>${esc(HOW_TOPICS[i][1])}</a>`;
  $('hwpager').hidden = !topic;
  $('hwpager').innerHTML = topic ? (n > 0 ? link(n - 1, 'prev') : '<a class="prev" href="/how" data-go="/how"><span>Back</span>All topics</a>') + (n < HOW_TOPICS.length - 1 ? link(n + 1, 'next') : '<a class="next" href="/how" data-go="/how"><span>Done</span>All topics</a>') : '';
  window.scrollTo(0, 0);
  if (topic === 'data') {
    $('hwleaves').innerHTML = leavesBox();
    try { cloudNow(await get('/api/model')); $('hwleaves').innerHTML = leavesBox(); } catch {}
  }
}
document.addEventListener('click', e => {
  if (e.target.closest('#hwtips')) { try { Object.keys(FIRST).forEach(k => localStorage.removeItem('zetlyn.first.' + k)); } catch {} $('hwtipsmsg').textContent = 'They show again where they belong.'; }
});
/// The pause switch in the header, on every page.
async function headPause() {
  const b = $('pausehd');
  try {
    const o = await get('/api/onboarding');
    // Only when there is something to stop, with how much (founder, 2026-12-22); while paused,
    // always, so it can be resumed.
    const r = o.running || {}, n = (r.mandates || 0) + (r.connections || 0);
    const what = [r.mandates ? `${r.mandates} mandate${r.mandates === 1 ? '' : 's'}` : '', r.connections ? `${r.connections} connection${r.connections === 1 ? '' : 's'}` : ''].filter(Boolean).join(' and ');
    b.hidden = !o.paused && n === 0;
    b.dataset.pauseall = o.paused ? '0' : '1';
    b.textContent = o.paused ? 'Paused · resume' : `Pause everything · ${n}`;
    b.title = o.paused ? 'Everything is paused: no access, no mandate runs. Resume turns it back on.' : `Stops ${what}: every access off, no mandate runs`;
    b.classList.toggle('on', !!o.paused);
    b.disabled = false;
  }
  catch { b.hidden = true; }
}
async function route() {
  const here = location.pathname;
  const p = here.split('/').filter(Boolean).map(decodeURIComponent);
  // A dialog to add a tool belongs to its address only.
  if (ADD && !location.pathname.startsWith('/settings/tools/available/')) addClose(null, true);
  headPause();
  await loadAreas();
  if (!modelSet) {
    try { modelSet = !!(await get('/api/model')).space; } catch { modelSet = false; }
  }
  if (p[0] === 'setup' && p.length <= 2) return setupFlow(p[1] || '');
  if (p[0] === 'how' && p.length <= 2) return howPage(p[1] || '');
  // The demo needs no model: it is what you can see before the download.
  if (p[0] === 'demo' && p.length === 1) return demoPage();
  // Restoring needs no model either: a new Zetlyn takes your backup before anything else.
  if (p[0] === 'restore' && p.length === 1) return restorePage();
  if (!modelSet) { history.replaceState({}, '', '/setup'); return setupFlow(''); }
  if (p.length === 0) return home();
  const same = current.view === 'mandate' && current.mandate === p[1];
  if (p[0] === 'mandates' && p[1] && p[2] === 'runs' && p.length === 4) {
    runSel = p[3];
    return same ? tab('runs') : openMandate(p[1], 'runs');
  }
  if (p[0] === 'mandates' && p[1] && p[2] === 'runs') runSel = null;
  if (p[0] === 'mandates' && p[1] && p[2] === 'conversations' && p.length <= 4) {
    if (current.mandate !== p[1]) { current.conversation = null; current.session = null; }
    // A conversation opens on the page, with its own field (2027-01-02); the panel stays closed.
    if (p[3]) { current.conversation = p[3]; current.session = p[3]; current.sessionMandate = p[1]; }
    return same ? tab('conversations') : openMandate(p[1], 'conversations');
  }
  if (p[0] === 'mandates' && p[1] && p.length <= 3) {
    const t = p[2] || 'overview';
    if (current.mandate !== p[1]) { current.conversation = null; current.session = null; }
    const known = ['overview', 'conversations', 'waiting', 'record', 'runs', 'documents', 'results', 'knowledge', 'description', 'flow', 'settings'];
    if (known.includes(t)) return same ? tab(t) : openMandate(p[1], t);
  }
  if (p[0] === 'how' && p.length <= 2) return howPage(p[1] || '');
  if (p[0] === 'problems' && p.length === 1) return problemsPage();
  if (p[0] === 'mandates' && p[1] === 'new' && p[2] && p.length === 3) return composePage(decodeURIComponent(p[2]));
  if (p[0] === 'mandates' && p.length === 1) return mandatesPage();
  if (p[0] === 'skills' && p.length <= 2) return skillsPage(p[1] ? decodeURIComponent(p[1]) : '');
  if ((p[0] === 'world' || p[0] === 'you') && p.length === 1) { if (p[0] === 'you') history.replaceState({}, '', '/world'); return youPage(); }
  if (p[0] === 'world' && p.length === 2) return youPage(p[1]);
  if (p[0] === 'attention' && p.length === 1) return attentionPage();
  if (p[0] === 'open' && p.length === 1) return openPage();
  if (p[0] === 'start' && p.length <= 2) return guidePage(p[1] || '');
  if (p[0] === 'review' && p.length === 1) { history.replaceState({}, '', '/relief'); return calmPage('relief'); }
  if (['ahead', 'care', 'coverage', 'relief', 'did', 'activity'].includes(p[0]) && p.length === 1) return calmPage(p[0]);
  if (p[0] === 'source' && p.length === 1) return sourcePage(new URLSearchParams(location.search));
  if (p[0] === 'archive' && p.length <= 2) return archivePage(p[1] === 'decisions' ? 'decisions' : undefined);
  if (p[0] === 'demo' && p.length === 1) return demoPage();
  if (p[0] === 'settings' && p[1] === 'agents' && p[2] === 'new' && p.length === 3) { await settings('conn'); return agentConnect(); }
  if (p[0] === 'settings' && p[1] === 'agents' && p.length === 3) { await settings('conn'); return agentPage(p[2]); }
  if (p[0] === 'settings' && p.length === 1) return settings('connections');
  // Tabs were ?tab=… until 2026-12-30: such a link still leads to its tab.
  const oldTab = new URLSearchParams(location.search).get('tab');
  if (p[0] === 'settings' && p.length === 2 && (p[1] === 'tools' || p[1] === 'connections') && oldTab) {
    history.replaceState(history.state, '', p[1] === 'tools' ? '/settings/tools/' + encodeURIComponent(oldTab) : connTab(oldTab));
    return route();
  }
  // Tools: a tab (/settings/tools/waiting), or a dialog to add one (/settings/tools/available/mcp).
  if (p[0] === 'settings' && p[1] === 'tools' && ['active', 'waiting', 'available'].includes(p[2]) && (p.length === 3 || (p.length === 4 && p[2] === 'available' && ADD_KINDS[p[3]]))) {
    // A dialog opened while this waited (its own address now): it stays.
    if (location.pathname !== here) return;
    TL_TAB = p[2];
    if (p.length === 3 && ADD) addClose(null, true);
    if (settings.sec !== 'tools' || current.view !== 'settings') await settings('tools'); else toolsCard();
    if (p.length === 4) addOpen(p[3], false);
    return;
  }
  if (p[0] === 'settings' && p[1] === 'connections' && p.length === 3 && CONN_TABS.includes(p[2])) {
    if (p[2] === 'mail') { history.replaceState(history.state, '', '/settings/connections'); }
    return settings('connections');
  }
  if (p[0] === 'settings' && p[1] === 'portraits' && p.length === 3) return settings('portraits');
  if (p[0] === 'settings' && p.length === 2 && (SETTINGS.some(([k]) => k === p[1]) || SETTINGS_ALIAS[p[1]])) return settings(p[1]);
  if (p[0] === 'settings' && p[1] === 'model' && p.length === 2) return modelSettings();
  if (p[0] === 'settings' && p[1] === 'connections' && p[2] === 'macos-mail' && p.length === 3) { await settings('connections'); return wizard(1); }
  if (p[0] === 'settings' && p[1] === 'connections' && p[2] === 'new' && p.length === 4) { await settings('conn'); return connPage(null, p[3]); }
  if (p[0] === 'settings' && p[1] === 'connections' && p.length === 3) { await settings('conn'); return connPage(p[2]); }
    if (p[0] === 'settings' && p[1] === 'tools' && (p.length === 3 || p.length === 4)) {
      // The older form (mcp%3Ascalable) becomes the new one in the address bar.
      const tid = toolOfPath(location.pathname);
      if (p.length === 3 && tid.includes(':')) history.replaceState(history.state, '', toolPath(tid) + location.search);
      await settings('tool'); return toolDetail(tid);
    }
  history.replaceState({}, '', '/');
  home();
}
window.addEventListener('popstate', route);
// Zetlyn restarted (a new version)? Then this page's code is old: offer to reload.
const BUILD = document.querySelector('meta[name=zetlyn-build]').content;
async function checkBuild() {
  try {
    const b = (await get('/api/build')).build;
    if (b !== BUILD && !document.getElementById('reload')) {
      document.body.insertAdjacentHTML('afterbegin', `<div id="reload" class="problem" style="position:fixed;top:72px;left:50%;transform:translateX(-50%);z-index:9;max-width:620px;background:var(--white)"><b>Zetlyn was updated.</b> This page still runs the old version. <button class="small" onclick="location.reload()">Reload</button></div>`);
    }
  } catch {}
}
setInterval(checkBuild, 15000);
document.addEventListener('visibilitychange', () => { if (!document.hidden) checkBuild(); });
route();
}
