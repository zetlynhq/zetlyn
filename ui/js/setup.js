/* ---------- where you are, and where what you write goes ---------- */
const TABS = {description:'Description', overview:'Overview', conversations:'Talk', waiting:'Waiting for you', record:'Everything', documents:'Documents', runs:'Runs', results:'Results', knowledge:'Knowledge', flow:'Flow', settings:'Settings'};
/// Five tabs; the pages behind some are views you switch between under the tab.
/// Three tabs for people; "How it works" (the engine room) is a quiet link with its own views.
const TAB_GROUPS = [['overview', ['overview', 'waiting']], ['record', ['record', 'results', 'documents', 'knowledge']], ['conversations', ['conversations']], ['description', ['description', 'flow', 'runs', 'settings']]];
const groupOfTab = t => (TAB_GROUPS.find(([, views]) => views.includes(t)) || [t])[0];
function crumbs(parts, to) {
  const n = parts.length;
  // Also on the page itself: the dock is closed most of the time.
  const pc = $('pagecrumbs');
  // Every page shows where you are, Today too (founder, 2026-12-22).
  pc.hidden = n === 0;
  pc.innerHTML = parts.map((p, i) => i === n - 1 || !p.go
      ? `<span class="here" aria-current="page">${esc(p.label)}</span>`
      : `<a href="${esc(p.go)}" data-go="${esc(p.go)}">${esc(p.label)}</a><span aria-hidden="true">›</span>`).join('');
  $('crumbs').innerHTML = parts.map((p, i) => i === n - 1
      ? `<span class="here" aria-current="page">${esc(p.label)}</span>`
      : `<a href="${esc(p.go)}" data-go="${esc(p.go)}">${esc(p.label)}</a><span aria-hidden="true">›</span>`).join('') +
    (to ? `<span class="to" title="Where what you write below goes">goes to: ${esc(to)}</span>` : '');
}
function show(view) {
  for (const v of ['setup','home','mandates','mandate','settings','problems','you','attention','open','start','how','calm','skills','compose']) $(v).hidden = v !== view;
  const nav = {home: 'today', problems: 'world', attention: 'world', open: 'world', start: 'mandates', calm: 'world', mandates: 'mandates', mandate: 'mandates', you: 'world', skills: 'world', compose: 'mandates', settings: 'world'}[view];
  document.querySelectorAll('.mainnav a').forEach(a => a.classList.toggle('on', a.dataset.nav === nav));
  document.querySelector('.mainnav').hidden = view === 'setup';
  // The ? and the gear show where you are, like the main links (founder, 2026-12-22).
  $('helpbtn').classList.toggle('on', view === 'how'); $('gear').classList.toggle('on', view === 'settings');
  $('helpbtn').toggleAttribute('aria-current', view === 'how'); $('gear').toggleAttribute('aria-current', view === 'settings');
  if (current.view !== view) clearTimeout(timer);
  current.view = view;
  if (view !== 'setup') document.body.classList.remove('fr-arriving', 'fr-setup');
  const blocked = view === 'setup';
  if (blocked) $('pagecrumbs').hidden = true;
  $('tell').disabled = blocked; $('tellbtn').disabled = blocked;
  $('chatbtn').hidden = blocked;
  if (blocked) { $('dock').hidden = true; $('chatbtn').setAttribute('aria-pressed', 'false'); $('dockbtn').parentElement.hidden = true; }
  else dockFor(false);
}

/* ---------- setup: the model ---------- */
// What setup found out; whether the model works survives a reload (use cases 2026-12-25: after a
// reload or when the app opens a new tab, "Check everything" sent you back to the model step).
let setupState = (() => { try { return {works: JSON.parse(localStorage.getItem('zetlyn-setup-works') || 'null') || undefined}; } catch { return {}; } })();

/* ---------- first run (2026-12-22, founder: a logo animation while Zetlyn checks this computer, then
   little text and many pictures, for people who are not technical). Four moments on the built-in
   path: the arrival, the story while the model arrives, the first read, the first question (on
   Today). Prototype: the artifact "Zetlyn first-run prototype". ---------- */
// The logo, traced from mark.png. While it draws itself, a plain disc under it covers the path and
// is wiped away along it: the path's edges are always the logo's own (2026-12-22).
const FR_DARK = 'M2405 5074 c-164 -16 -245 -27 -347 -46 -65 -12 -118 -24 -118 -28 0 -3 33 -14 73 -24 112 -29 311 -102 432 -161 230 -111 412 -260 476 -391 31 -62 34 -77 34 -154 0 -69 -4 -94 -23 -132 -35 -70 -103 -141 -196 -202 -45 -30 -196 -111 -336 -179 -140 -69 -282 -143 -315 -164 -196 -129 -236 -263 -119 -402 15 -18 52 -49 83 -70 136 -93 317 -165 772 -310 542 -172 791 -263 1024 -376 486 -235 774 -516 865 -845 25 -93 35 -224 22 -310 -5 -36 -8 -66 -7 -68 6 -7 105 179 154 289 97 220 164 459 197 709 22 165 22 462 0 638 -70 577 -343 1120 -764 1524 -223 213 -474 381 -742 496 -219 94 -444 156 -675 187 -117 16 -410 27 -490 19z M1395 4797 c-509 -265 -909 -687 -1146 -1207 -71 -155 -117 -288 -157 -450 -56 -226 -67 -328 -66 -615 0 -223 3 -279 22 -390 68 -396 198 -724 413 -1040 104 -152 191 -259 313 -380 231 -229 464 -389 761 -520 124 -54 327 -124 427 -145 49 -11 65 -11 120 5 97 27 272 97 387 154 216 109 400 239 532 378 121 127 195 248 240 393 19 60 24 98 24 190 0 92 -5 130 -24 190 -53 171 -155 325 -319 481 -116 110 -258 217 -415 312 -61 38 -283 153 -492 256 -416 206 -568 298 -691 419 -38 38 -87 95 -109 127 -56 85 -88 184 -87 275 0 89 25 162 83 249 118 176 359 321 877 525 133 53 278 114 322 136 44 22 98 58 120 80 74 74 64 149 -34 245 -34 33 -97 80 -139 104 -107 61 -271 132 -412 180 -144 48 -374 111 -406 111 -13 0 -78 -29 -144 -63z';
const FR_SPINE = 'M205 -10 C300 60 280 120 200 160 C110 200 90 250 170 290 C260 330 380 350 520 450';
// The wide opening at the bottom, wiped last. Measured: with both, nothing of the disc is left.
const FR_SWEEP = 'M480 400 C420 470 330 520 200 520';
const frMark = () => `<path style="fill:var(--mark)" transform="translate(0,512) scale(0.1,-0.1)" d="${FR_DARK}"/>`;
const frStill = () => matchMedia('(prefers-reduced-motion: reduce)').matches;
let frTimers = [], frAuto = 0, frScene = 0, frRate = null;
function frClear() { frTimers.forEach(clearTimeout); frTimers = []; clearTimeout(frAuto); }
const frLater = (f, ms) => frTimers.push(setTimeout(() => { if (current.view === 'setup') f(); }, ms));
function frBare(on) { $('setup-title').hidden = on; $('setup-lead').hidden = on; $('setuplegal').hidden = on; if (on) $('pagecrumbs').hidden = true; }

/// A model's licence, linked to its text.
const LICENSE_URL = {'Apache 2.0': 'https://www.apache.org/licenses/LICENSE-2.0', 'Gemma': 'https://ai.google.dev/gemma/terms'};
const licenseLink = l => LICENSE_URL[l] ? `<a href="${LICENSE_URL[l]}" target="_blank" rel="noopener">${esc(l)} licence</a>` : esc(l || '');
/// What leaves this computer, all of it (2026-12-23; checked against the code: Hugging Face for
/// models, what you connect, Google only for a connected Google account, the relay only for a
/// public agent; no telemetry, no update check).
/// Each way out: an icon, what goes, and when.
const LEAVES = [
  ['down', 'Language models', 'From Hugging Face, checked when they arrive. Or Ollama’s copy, if it has one.', 'once', ''],
  ['plug', 'What you connect', 'Mail accounts, calendar links, pages a mandate reads. Zetlyn reads; it sends nothing on its own.', 'you choose', ''],
  ['key', 'A Google account', 'You sign in at Google in your browser; then Zetlyn asks Google for the calendars you picked or your new mail (Gmail), read only; if you allowed writing, also a reply draft or an appointment, each when you press the button for it. Removing the connection withdraws Zetlyn’s access at Google.', 'only if you connect one', ''],
  ['relay', 'Your public agent', 'Questions reach it through the relay on zetlyn.com, sealed to this computer.', 'only if you publish', ''],
  ['agents', 'Agents you connect', 'They get only what you approve, each time or by your rule.', 'with your OK', ''],
  ['none', 'Telemetry, update checks', 'None. Updates come only when you run the install command again.', 'never', 'no'],
];
const LEAVE_ICON = {
  down: '<path d="M12 3v12m-5-5 5 5 5-5M4 19h16"/>',
  plug: '<path d="M9 3v5m6-5v5M7 8h10v3a5 5 0 0 1-10 0zm5 8v5"/>',
  relay: '<circle cx="5" cy="12" r="2.5"/><circle cx="19" cy="12" r="2.5"/><rect x="9" y="8" width="6" height="8" rx="1"/><path d="M7.5 12H9m6 0h1.5"/>',
  agents: '<circle cx="8" cy="8" r="3"/><circle cx="16" cy="8" r="3"/><path d="M3 20c0-3 2-5 5-5s5 2 5 5m-2-5c1-.6 2-1 3-1 3 0 5 2 5 5"/>',
  key: '<circle cx="8" cy="15" r="4"/><path d="M11 12l9-9m-4 4 3 3m-6 0 2 2"/>',
  none: '<circle cx="12" cy="12" r="8"/><path d="M6.5 6.5l11 11"/>',
  cloud: '<path d="M7 18h10a4 4 0 0 0 0-8 6 6 0 0 0-11.6 1.5A3.3 3.3 0 0 0 7 18z"/>',
};
/// Cloud models (2026-12-22): provider ids and names; a model `<provider>/<id>` runs there.
const CLOUD = {openai: 'OpenAI', anthropic: 'Anthropic', mistral: 'Mistral'};
const cloudOf = id => { const p = String(id || '').split('/')[0]; return CLOUD[p] && String(id).includes('/') ? p : ''; };
/// The provider name of the cloud model in use (or chosen in the setup), '' if the model is local.
let CLOUD_NOW = '';
function cloudNow(d) {
  const sp = d && d.space, p = sp && sp.data_rule === 'leaves-this-computer' ? sp.provider : cloudOf(setupState.chosen);
  CLOUD_NOW = CLOUD[p] || '';
  return CLOUD_NOW;
}
function leavesBox(cloud = CLOUD_NOW) {
  const list = cloud ? [['cloud', 'Everything Zetlyn reads', `Goes to ${cloud} to be read: your language model is in the cloud. Choose a model on this computer in Settings → Models to stop it.`, 'while it is in use', 'warn'], ...LEAVES] : LEAVES;
  const leaves = list.map(([ic, t, d, when, cls]) => `<div class="lv${cls ? ' ' + cls : ''}"><svg viewBox="0 0 24 24" aria-hidden="true">${LEAVE_ICON[ic]}</svg><div><b>${esc(t)}</b><span class="when">${esc(when)}</span><p>${esc(d)}</p></div></div>`).join('');
  return `<div class="lvbox"><div class="lvhead"><b>Everything stays on this computer, except:</b><span>Checked against Zetlyn’s code. Nothing else goes out.</span></div><div class="lvgrid">${leaves}</div></div>`;
}
function legalLine() {
  return `Zetlyn is open source: MIT licence, no warranty · <a href="/licenses" target="_blank" rel="noopener">Open-source licences</a> · <a href="https://zetlyn.com/legal" target="_blank" rel="noopener">Legal notice</a> · <a href="https://zetlyn.com/privacy" target="_blank" rel="noopener">Privacy</a>
    <details class="leaves"><summary>What leaves this computer</summary>${leavesBox()}</details>`;
}

/// 1. Arrival: the logo draws itself while Zetlyn checks this computer, then says hello.
function frArrival(d, m) {
  const b = $('setup-body'), s = d.status;
  const gbNeed = (m.size || 0) / 1e9, roomy = m.ready || m.from_ollama || !m.builtin || s.free_disk_gb >= gbNeed + 2;
  const checks = [
    ['This computer', s.chip || 'a computer', 'ok'],
    ['Memory', `${s.memory_gb} GB, enough for ${m.name}`, 'ok'],
    ['Space', roomy ? `${s.free_disk_gb} GB free` : `${s.free_disk_gb} GB free: tight for ${gbNeed.toFixed(1)} GB`, roomy ? 'ok' : 'bad'],
    ['Language model', m.ready ? `${m.name} is here` : m.pulling ? `${m.name} is on its way` : m.from_ollama ? 'in Ollama: I use that copy' : 'not here yet, I fetch it next', m.ready ? 'ok' : 'todo'],
  ];
  const small = m.ready || m.pulling || !m.builtin ? '' : m.from_ollama ? 'Uses Ollama’s copy: nothing to download.' : `About ${gbNeed.toFixed(1)} GB to download, once. It starts now and runs while you look around.`;
  document.body.classList.add('fr-arriving');
  b.innerHTML = `<div class="fr">
    <svg id="frlogo" viewBox="-8 -8 528 528" role="img" aria-label="The Zetlyn logo">
      <defs><mask id="frmask" maskUnits="userSpaceOnUse" x="-8" y="-8" width="528" height="528"><rect x="-8" y="-8" width="528" height="528" fill="#fff"/><path class="fr-rev" pathLength="100" d="${FR_SPINE}"/><path class="fr-rev2" pathLength="100" d="${FR_SWEEP}"/></mask></defs>
      <g class="fr-pulse"><circle class="fr-ring" cx="255.5" cy="255.5" r="253.5"/>
      <g class="fr-fill"><circle cx="255.5" cy="255.5" r="252" style="fill:var(--mark)" mask="url(#frmask)"/>${frMark()}</g></g>
    </svg>
    <ul class="fr-checks">${checks.map(c => `<li class="${c[2]}"><i>${c[2] === 'ok' ? '✓' : c[2] === 'bad' ? '!' : '↓'}</i><b>${esc(c[0])}</b><em>${esc(c[1])}</em></li>`).join('')}</ul>
    <div class="fr-hello" id="frhello"><h1>What should I take care of for you?</h1><p class="sub">Tell me what keeps you busy day to day.</p>
      <form class="fr-ask" id="frask"><label for="frwish" class="sr">What should I take care of for you?</label><input class="field" id="frwish" autocomplete="off" placeholder="I no longer want to keep track of …"><button class="big" id="frgo" type="submit">Go</button></form>
      <div class="fr-eg"><span class="k">For example</span>${FIRST_WISHES.map(w => `<button class="small quiet" type="button" data-frwish="${esc(w)}">${esc(w)}</button>`).join('')}</div>
      ${small ? `<p class="small">${small}</p>` : ''}<p class="small"><a href="/setup/how-it-works" data-go="/setup/how-it-works">Show me how it works first</a> · <a href="/restore" data-go="/restore">Restore Zetlyn from a backup</a></p></div></div>`;
  const lis = [...b.querySelectorAll('.fr-checks li')];
  lis.forEach((li, i) => frLater(() => li.classList.add('on'), frStill() ? 0 : 3000 + i * 650));
  frLater(() => $('frhello').classList.add('on'), frStill() ? 0 : 3000 + lis.length * 650 + 500);
  // The one question first (the warm look, 2027-01-02, founder's concept): no tutorial, no model
  // choice up front. What you say is handed over once the model is here.
  const begin = wish => {
    if (wish) localStorage.setItem('zfirstwish', wish);
    setupState.chosen = m.id;
    if (!m.ready && !m.pulling) frPull(m.id);
    frGlide(() => go('/setup/model'));
  };
  $('frask').onsubmit = e => { e.preventDefault(); begin($('frwish').value.trim()); };
  b.querySelectorAll('[data-frwish]').forEach(x => x.onclick = () => { $('frwish').value = x.dataset.frwish; begin(x.dataset.frwish); });
}
/// The big logo flies to the header's, then the next moment opens.
function frGlide(next) {
  const big = $('frlogo'), slot = document.querySelector('header .brand img');
  document.body.classList.remove('fr-arriving');
  if (!big || !slot || frStill()) { next(); return; }
  const a = big.getBoundingClientRect(), t = slot.getBoundingClientRect();
  big.style.transform = `translate(${t.left - a.left - (a.width - t.width) / 2}px, ${t.top - a.top - (a.height - t.height) / 2}px) scale(${t.width / a.width})`;
  document.querySelectorAll('.fr-checks,.fr-hello').forEach(e => { e.style.transition = 'opacity .4s'; e.style.opacity = 0; });
  frLater(next, 900);
}

/// 2. The story, while the model arrives: five pictures, one sentence each; the download fills a
/// winding road under them.
const FR_ICON = {
  mail: `<g><rect class="card" x="-26" y="-18" width="52" height="36"/><path class="st-ink" d="M-26 -18 L0 4 L26 -18"/></g>`,
  bill: `<g><rect class="card" x="-20" y="-26" width="40" height="52"/><path class="st-ink" d="M-12 -14h24M-12 -6h16M-12 2h20"/><text x="0" y="20" text-anchor="middle" style="font:700 13px var(--sans);fill:var(--signal)">€</text></g>`,
  cal: `<g><rect class="card" x="-22" y="-22" width="44" height="44"/><rect class="ink" x="-22" y="-22" width="44" height="12"/><text x="0" y="16" text-anchor="middle" style="font:700 18px var(--sans);fill:var(--ink)">14</text></g>`,
  chat: `<g><path class="card" d="M-24 -16h48v28h-30l-10 10v-10h-8z"/><path class="st-ink" d="M-14 -4h28M-14 4h18"/></g>`,
  pkg: `<g><rect class="card" x="-22" y="-18" width="44" height="36"/><path class="st-ink" d="M-22 -6h44M0 -18v12"/></g>`,
  bank: `<g><rect class="card" x="-24" y="-24" width="48" height="48"/><path class="st-ink" d="M-16 -12h32M-16 -4h22M-16 4h28M-16 12h18"/></g>`,
  contract: `<g><rect class="card" x="-20" y="-26" width="40" height="52"/><path class="st-ink" d="M-12 -16h24M-12 -9h24M-12 -2h16"/><path class="st-ink" d="M-12 14c4 -6 7 4 11 -2s6 3 10 -1"/></g>`,
};
const FR_KINDS = Object.keys(FR_ICON);
const frPerson = (x, y, s = 1) => `<g transform="translate(${x} ${y}) scale(${s})"><circle class="ink" cx="0" cy="-58" r="16"/><path class="ink" d="M-26 0 C-26 -30 -16 -38 0 -38 C16 -38 26 -30 26 0 Z"/></g>`;
const FR_SCENES = [
  { line: 'A lot lands on you.', line2: 'Mails, bills, dates, letters, every day.', svg: () =>
    `<path class="lin" d="M60 372H740"/>${Array.from({ length: 11 }, (_, i) => `<g transform="translate(${120 + (i * 61) % 560} ${250 + (i * 37) % 70})"><g class="fr-fall" style="animation-delay:${(i * 0.33).toFixed(2)}s">${FR_ICON[FR_KINDS[i % FR_KINDS.length]]}</g></g>`).join('')}<g class="fr-sway">${frPerson(400, 372, 1.25)}</g>` },
  { line: 'Zetlyn takes it off your hands.', line2: 'Most of it is done. Only two questions come to you.', svg: () => {
    const inPath = 'M-20 90 C120 60 160 180 260 170 C320 165 330 205 400 210', done = 'M400 210 C470 200 520 120 640 80', ask = 'M400 210 C470 230 540 300 650 300';
    const flow = (path, what, n, dur, d0) => Array.from({ length: n }, (_, i) => { const at = (d0 + i * dur / n).toFixed(2); return `<g opacity="0">${what(i)}<animateMotion dur="${dur}s" begin="${at}s" repeatCount="indefinite" path="${path}"/><animate attributeName="opacity" dur="${dur}s" begin="${at}s" repeatCount="indefinite" values="0;1;1;0" keyTimes="0;.1;.85;1"/></g>`; }).join('');
    return `<path d="${inPath}" style="fill:none;stroke:var(--line);stroke-width:34;stroke-linecap:round"/>
      <path d="${done}" style="fill:none;stroke:var(--line);stroke-width:4;stroke-dasharray:2 10;stroke-linecap:round"/>
      <path d="${ask}" style="fill:none;stroke:var(--signal);stroke-width:4;stroke-dasharray:2 10;stroke-linecap:round;opacity:.6"/>
      <!-- the logo behind: what flows in floats over it -->
      <svg x="322" y="132" width="156" height="156" viewBox="0 0 512 512">${frMark()}</svg>
      ${flow(inPath, i => `<g transform="scale(.7)">${FR_ICON[FR_KINDS[i % FR_KINDS.length]]}</g>`, 7, 4.2, 0)}
      ${flow(done, () => `<circle class="good" r="13"/><path d="M-6 0l4 4 8-8" style="fill:none;stroke:#fff;stroke-width:3;stroke-linecap:round"/>`, 5, 3, 1.2)}
      ${flow(ask, () => `<circle class="sig" r="15"/><text y="6" text-anchor="middle" style="font:800 17px var(--sans);fill:#fff">?</text>`, 2, 4.2, 2)}
      <g transform="translate(660 64)"><rect class="card" x="-46" y="-30" width="92" height="60"/><text class="lbl" x="0" y="-4" text-anchor="middle">Done</text><text class="lbl2" x="0" y="16" text-anchor="middle">recorded</text></g>
      ${frPerson(700, 360, 1)}`;
  }},
  { line: 'You decide how much.', line2: 'Five times the same answer, then it offers to do it alone. You say yes or no.', svg: () =>
    `<g transform="translate(0 -45)"><rect x="70" y="300" width="300" height="20" class="ink"/><rect x="380" y="190" width="330" height="20" class="ink"/>
      <text class="lbl" x="220" y="345" text-anchor="middle">Asks you first</text><text class="lbl" x="545" y="235" text-anchor="middle">Does it, then tells you</text>
      <g class="fr-climb"><g transform="translate(220 250)"><rect class="card" x="-92" y="-34" width="184" height="68"/><text class="lbl" x="0" y="-4" text-anchor="middle">File my invoices</text><text class="lbl2" x="0" y="17" text-anchor="middle">into the right folder</text></g></g>
      ${[0, 1, 2, 3, 4].map(i => `<g class="fr-tk fr-tk${i + 1}" transform="translate(${130 + i * 34} 392)"><circle class="good" r="12"/><path d="M-5 0l3 4 7-7" style="fill:none;stroke:#fff;stroke-width:3;stroke-linecap:round"/></g>`).join('')}<text class="lbl2" x="300" y="397">you said yes</text>
      <g transform="translate(440 300)"><g class="fr-offer"><rect x="0" y="-30" width="290" height="58" style="fill:var(--wash);stroke:var(--signal);stroke-width:2"/><text class="lbl" x="145" y="-6" text-anchor="middle">“Do this alone from now on,</text><text class="lbl" x="145" y="15" text-anchor="middle">then tell you?”</text></g></g></g>` },
  { leaves: true, line: 'Everything stays on this computer.', line2: 'Your data and the language model live here. Nothing goes to a cloud.', svg: () =>
    `<rect x="130" y="70" width="330" height="240" rx="10" style="fill:var(--card);stroke:var(--ink);stroke-width:4"/><path d="M90 320h410l-22 26H112z" class="ink"/>
      ${[['mail', 200, 150], ['cal', 290, 150], ['bill', 380, 150], ['chat', 245, 235], ['pkg', 335, 235]].map(([k, x, y]) => `<g transform="translate(${x} ${y}) scale(.9)">${FR_ICON[k]}</g>`).join('')}
      <svg x="393" y="248" width="44" height="44" viewBox="0 0 512 512">${frMark()}</svg><text class="lbl2" x="295" y="296" text-anchor="middle">your language model, here</text>
      <g class="fr-bounce"><circle class="sig" cx="250" cy="190" r="9"/></g>
      <g transform="translate(476 190)"><g class="fr-shield"><path d="M0 -34 L28 -22 V2 C28 20 14 32 0 38 C-14 32 -28 20 -28 2 V-22 Z" class="good"/><path d="M-9 2l6 6 12-12" style="fill:none;stroke:#fff;stroke-width:4;stroke-linecap:round"/></g></g>
      <g transform="translate(650 160)" opacity=".55"><path d="M-70 30 C-100 30 -100 -10 -70 -10 C-66 -44 -14 -50 0 -24 C14 -46 60 -36 56 -4 C86 -4 86 30 56 30 Z" style="fill:none;stroke:var(--ink-2);stroke-width:3"/><text class="lbl2" x="-8" y="62" text-anchor="middle">a cloud</text></g>
      <path d="M590 110 L710 210 M710 110 L590 210" style="stroke:var(--signal);stroke-width:7;stroke-linecap:round"/>` },
  { line: 'Never alone: send, pay, delete.', line2: 'Zetlyn prepares. Only you let it go.', svg: () => {
    const plane = `<path class="ink" d="M-30 6 L30 -22 L10 26 L0 10 Z"/><path d="M0 10 L30 -22" style="stroke:var(--card);stroke-width:3"/>`;
    const coin = `<circle class="ink" r="28"/><text y="10" text-anchor="middle" style="font:800 28px var(--sans);fill:var(--card)">€</text>`;
    const bin = `<path class="ink" d="M-22 -18h44l-5 48h-34z"/><rect class="ink" x="-28" y="-28" width="56" height="7"/><path d="M-8 -8v28M8 -8v28" style="stroke:var(--card);stroke-width:3"/>`;
    const lock = cls => `<g class="${cls}"><path d="M-10 -6 v-8 a10 10 0 0 1 20 0 v8" style="fill:none;stroke:var(--signal);stroke-width:4"/></g><rect class="sig" x="-15" y="-6" width="30" height="24" rx="3"/>`;
    const spot = (x, what, label, lk) => `<g transform="translate(${x} 170)"><circle r="64" style="fill:var(--card);stroke:var(--ink);stroke-width:2.5"/>${what}<g transform="translate(44 44)">${lock(lk)}</g></g><text class="lbl" x="${x}" y="270" text-anchor="middle">${label}</text>`;
    return `${spot(190, `<g class="fr-fly">${plane}</g>`, 'Send', 'fr-unlock')}${spot(400, coin, 'Pay', 'fr-lock2')}${spot(610, bin, 'Delete', 'fr-lock3')}
      <g transform="translate(190 330)"><g class="fr-allow"><rect x="-70" y="-22" width="140" height="44" class="ink"/><text x="0" y="6" text-anchor="middle" style="font:700 16px var(--sans);fill:var(--paper)">You: “Send it”</text></g></g>`;
  }},
];
const FR_ROAD = 'M10 30 C120 6 180 54 290 30 S470 6 580 30 S760 54 850 30';
/// A new picture: the old one and its sentence fade out, then the new ones fade in.
let frSwap = 0;
function frPick(i) {
  if (!$('frscene')) return;
  const next = (i + FR_SCENES.length) % FR_SCENES.length;
  const parts = ['frscene', 'frline', 'frline2', 'frmore'].map(id => $(id)).filter(Boolean);
  clearTimeout(frSwap);
  if (!$('frscene').firstElementChild || frStill()) return frShow(next);
  parts.forEach(e => e.classList.add('fr-out'));
  frSwap = setTimeout(() => { frShow(next); parts.forEach(e => e.classList.remove('fr-out')); }, 260);
}
function frShow(i) {
  if (!$('frscene')) return;
  frScene = i;
  const s = FR_SCENES[frScene];
  $('frscene').innerHTML = `<svg class="fr-svg fr-fade" viewBox="0 0 800 420" role="img" aria-label="${esc(s.line + ' ' + s.line2)}">${s.svg()}</svg>`;
  $('frline').textContent = s.line;
  $('frline2').textContent = s.leaves && CLOUD_NOW ? `Your data stays here. Only what your cloud model reads goes to ${CLOUD_NOW}.` : s.line2;
  // "Everything stays on this computer": what exactly leaves, right where the question comes up.
  $('frleavesbox').innerHTML = '';
  $('frmore').innerHTML = s.leaves ? '<button class="fr-linkish" id="frleavesbtn" type="button">What exactly leaves?</button>' : '';
  if ($('frleavesbtn')) $('frleavesbtn').onclick = () => { clearTimeout(frAuto); $('frmore').innerHTML = ''; $('frleavesbox').innerHTML = leavesBox(); };
  [...$('frdots').children].forEach((x, k) => x.classList.toggle('on', k === frScene));
  // The pictures turn only when you click (founder, 2026-12-22); on the last one, the way on lights up.
  const last = frScene === FR_SCENES.length - 1, on = document.querySelector('#frstory .acts [data-go="/setup/model"]');
  if (on) on.classList.toggle('fr-hint', last);
}

/// The first read, in the check: the model reads the sample bill (model::TEST_BILL), the fields
/// light up. `t` is the test's result, or null while it runs.
const FR_MONTHS = ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December'];
function frRead(m, t, box) {
  if (!box) return;
  if (!box.querySelector('.fr-test')) {
    box.innerHTML = `<div class="fr-test"><div><div class="fr-inv"><div class="fr-scan"></div>
        <h3><span class="fr-hit" data-h="sender">Example Energy Ltd</span></h3><div class="m">1 Main Street, Exampletown</div>
        <p style="margin:14px 0 8px"><b>Invoice 2026-1187</b>, electricity, December</p>
        <div class="r"><span>Consumption 212 kWh</span><span>€71.06</span></div><div class="r"><span>VAT</span><span>€13.14</span></div>
        <div class="r"><b>Total</b><b><span class="fr-hit" data-h="amount">€84.20</span></b></div>
        <p style="margin:12px 0 0">Please pay by <span class="fr-hit" data-h="due">15 January 2027</span> to</p>
        <p style="margin:2px 0 0" class="m">IBAN <span class="fr-hit" data-h="iban">IE29 AIBK 9311 5212 3456 78</span></p></div>
        <p class="k" style="margin-top:8px">A made-up bill for this test. Read by ${esc(m.name)}${m.license ? ` (${licenseLink(m.license)})` : ''}.</p></div>
      <div>${[['sender', 'Sender'], ['amount', 'Amount'], ['due', 'Due'], ['iban', 'IBAN']].map(([k, l]) => `<div class="fr-fld" data-f="${k}"><span>${l}</span><b>…</b></div>`).join('')}
        <div class="fr-verdict"><small>${esc(m.name)} is reading it. The first time takes a few seconds longer while the model loads.</small></div></div></div>`;
  }
  if (!t || box.dataset.shown) return;
  box.dataset.shown = '1';
  box.querySelector('.fr-scan').classList.add('done');
  const verdict = box.querySelector('.fr-verdict');
  if (!t.ok) {
    verdict.innerHTML = `<div class="problem" style="font-size:16px;font-weight:400;letter-spacing:0"><b>The test did not pass.</b><div>${esc(t.error || '')}</div></div>
      <p class="acts"><button type="button" id="fragain">Test again</button><button class="quiet" type="button" data-go="/setup/model">Choose another model</button></p>`;
    $('fragain').onclick = () => { setupState.check = {}; setupFlow('check'); };
    return;
  }
  let a = {};
  try { a = JSON.parse(t.answer); } catch {}
  const due = /^(\d{4})-(\d{2})-(\d{2})$/.exec(a.due || '');
  const shown = {
    sender: a.sender || '',
    amount: typeof a.amount === 'number' ? (/^(EUR|€)$/i.test(a.currency || '') ? '€' + a.amount.toFixed(2) : a.amount.toFixed(2) + ' ' + (a.currency || '')) : '',
    due: due ? `${+due[3]} ${FR_MONTHS[+due[2] - 1]} ${due[1]}` : (a.due || ''),
    iban: a.iban || '',
  };
  const keys = ['sender', 'amount', 'due', 'iban'];
  keys.forEach((k, i) => frLater(() => { const f = box.querySelector(`[data-f="${k}"]`); f.querySelector('b').textContent = shown[k]; f.classList.add('on'); box.querySelector(`[data-h="${k}"]`).classList.add('on'); }, frStill() ? 0 : 300 + i * 600));
  frLater(() => { verdict.innerHTML = `Read in ${t.seconds.toFixed(1)} seconds. On your computer, without the internet.<small>That is how Zetlyn reads your mail and documents, every time.${t.seconds > 5 ? ' The first time includes loading the model; after that it is faster.' : ''}</small>`; }, frStill() ? 0 : 300 + keys.length * 600 + 200);
}

/// 4. The first question, on Today while nothing is handed over: six ways in, as pictures.
const FR_TILES = [
  ['mail', 'My mail', 'It sorts your mail and drafts answers; you only see what needs you.',
   `<g transform="translate(110 58)"><g transform="translate(-22 10) rotate(-8)">${FR_ICON.mail}</g><g transform="translate(18 -4) rotate(6) scale(1.2)">${FR_ICON.mail}</g><circle class="sig" cx="48" cy="-30" r="13"/><text x="48" y="-25" text-anchor="middle" style="font:800 14px var(--sans);fill:#fff">2</text></g>`],
  ['day', 'My day', 'Every morning: what is coming and what needs you today.',
   `<g transform="translate(110 58)"><circle cx="-30" cy="-12" r="22" style="fill:var(--signal)"/><g transform="translate(20 6) scale(1.2)">${FR_ICON.cal}</g></g>`],
  ['open', 'Open matters', 'What is asked of you, what you wait for, what you promised: followed until it is done.',
   `<g transform="translate(110 58)"><g transform="translate(-20 4) rotate(-6)">${FR_ICON.mail}</g><circle cx="30" cy="-6" r="20" style="fill:none;stroke:var(--signal);stroke-width:4"/><path d="M21 -6 l7 7 l12 -14" style="fill:none;stroke:var(--signal);stroke-width:4"/></g>`],
  ['bills', 'My bills', 'It finds them, checks them and reminds you before they are due.',
   `<g transform="translate(110 58)"><g transform="translate(-24 4) rotate(-6)">${FR_ICON.bill}</g><g transform="translate(16 -2) rotate(5) scale(1.15)">${FR_ICON.bill}</g></g>`],
  ['bank', 'My bank statements', 'It reads the statements you save: what was paid, what recurs, what is unusual. No bank login.',
   `<g transform="translate(110 58)"><g transform="translate(-20 2) rotate(-4) scale(1.05)">${FR_ICON.bank}</g><text x="30" y="-6" text-anchor="middle" style="font:800 22px var(--sans);fill:var(--signal)">€</text></g>`],
  ['contracts', 'My contracts', 'It keeps your contracts’ notice dates and reminds you in time to keep or end them.',
   `<g transform="translate(110 58)"><g transform="translate(-18 2) rotate(-5) scale(1.1)">${FR_ICON.contract}</g><circle cx="30" cy="-14" r="16" style="fill:var(--signal)"/><path d="M30 -22v8l6 4" style="fill:none;stroke:#fff;stroke-width:3"/></g>`],
];
function frTiles() {
  const box = $('frtiles'); if (!box || box.childElementCount) return;
  box.innerHTML = FR_TILES.map(t => `<button class="fr-tile" type="button" data-frtile="${t[0]}"><svg class="fr-svg" viewBox="0 0 220 116" aria-hidden="true">${t[3]}</svg><b>${esc(t[1])}</b><span>${esc(t[2])}</span></button>`).join('');
  box.onclick = e => {
    const t = e.target.closest('[data-frtile]'); if (!t) return;
    const k = t.dataset.frtile;
    go('/start/' + k);
  };
  // The chat bar: what you write goes straight to Zetlyn, which answers with a draft; the grey
  // example changes until you start writing.
  const ex = ['“Remind me before my contracts run out”', '“Sort my bills every Monday”', '“Tell me each morning what is due”', '“Collect the school letters in one place”', '“Answer the dentist about a new appointment”'];
  let k = 0;
  const turn = () => { const i = $('frchatin'); if (!i || i.value || document.activeElement === i || $('empty').hidden) return; k = (k + 1) % ex.length; i.placeholder = ex[k]; };
  if (!frStill()) setInterval(turn, 3500);
  $('frchat').onsubmit = async e => {
    e.preventDefault();
    const t = $('frchatin').value.trim();
    if (!t) { $('frchatin').focus(); return; }
    $('frchatin').value = '';
    // The panel opens beside Today; the page stays (founder, 2026-12-29). It takes more than
    // matters (an area, a question), so it stays Zetlyn's chat; new mandates in words start on
    // the Mandates page.
    openDock(false);
    keepDraftEdits(); CUR_THREAD = null;
    $('tell').value = t; growTell(); $('f').requestSubmit();
  };
}
frTiles();

/// Whether the space's model can answer: a built-in model whose file is here, or Ollama running
/// with the model. With why not, in words.
function modelReady(m) {
  const sp = m.space;
  if (!sp) return {ok:false, why:'no model yet'};
  if (CLOUD[sp.provider]) return (m.cloud || []).some(c => c.id === sp.provider && c.has_key) ? {ok:true} : {ok:false, why:`Its API key for ${CLOUD[sp.provider]} is gone.`};
  if (sp.provider === 'builtin') {
    const x = (m.status.builtin?.models || []).find(b => b.id === sp.model);
    return x?.present ? {ok:true} : {ok:false, why:'Its model file is no longer on this computer.'};
  }
  if (!m.status.running) return {ok:false, why:'Ollama, which runs its model, is not running.'};
  return m.status.models.some(x => x.name === sp.model) ? {ok:true} : {ok:false, why:'Its model is no longer on this computer.'};
}
/// The name people see for a model: "Qwen3 8B (built in)", or Ollama's name.
function modelName(m, id) {
  const x = [...(m.status.builtin?.models || []), ...(m.status.builtin?.helpers || [])].find(b => b.id === id);
  return x ? x.name + ' (built in)' : id;
}

/* ---------- the setup, one step after the other (2026-12-22, founder: "a clearly defined linear
   flow"): Hello, How it works, Model, Abilities, Check, Done, each at its own address. The page
   decides from what Zetlyn knows (is the model here, is it tested), so reload, back and forward work.
   Settings → Model uses the same model list. ---------- */
/// The steps a first start goes through (2027-01-02: only what is needed); "How it works" and
/// "Abilities" stay reachable, outside the sequence.
const SETUP_STEPS = [['', 'Hello'], ['model', 'Model'], ['check', 'Check'], ['done', 'Done']];
const SETUP_ALL = [...SETUP_STEPS, ['how-it-works', 'How it works'], ['abilities', 'Abilities']];
const FIRST_WISHES = ['Keep an eye on my mail', 'Never miss an important deadline', 'Bring order to my documents', 'Keep track of my running costs'];
const setupPath = id => '/setup' + (id ? '/' + id : '');
/// "Back" to the step before the current one (none on Hello).
function frBack() {
  const i = SETUP_STEPS.findIndex(x => setupPath(x[0]) === location.pathname);
  return i > 0 ? `<button class="big quiet" type="button" data-go="${setupPath(SETUP_STEPS[i - 1][0])}">Back</button>` : '';
}
function stepBar(i) {
  return `<nav class="fr-steps" aria-label="Setup steps">${SETUP_STEPS.map(([id, name], k) =>
    k < i ? `<a href="${setupPath(id)}" data-go="${setupPath(id)}">✓ ${esc(name)}</a>` : `<span class="${k === i ? 'on' : ''}"${k === i ? ' aria-current="step"' : ''}>${esc(name)}</span>`).join('<i aria-hidden="true">·</i>')}</nav>`;
}
/// The main model the setup is about: chosen here, being downloaded, in use, or recommended.
function frChosen(d) {
  const s = d.status, bi = s.builtin, pull = d.pull || {};
  const id = setupState.chosen || (pull.running && pull.model) || d.space?.model || bi.recommended;
  const pulling = !!pull.running && pull.model === id;
  const failed = !pull.running && pull.model === id && pull.error && pull.error !== 'stopped' ? pull.error : '';
  const works = (setupState.works || {})[id] || null;
  const cp = cloudOf(id);
  if (cp) {
    const has = (d.cloud || []).some(c => c.id === cp && c.has_key);
    return {id, builtin: false, cloud: cp, provider: CLOUD[cp], name: id.slice(cp.length + 1), ready: has, pulling: false, failed: '', pull, works};
  }
  const b = bi.models.find(x => x.id === id);
  if (b) return {works, id, builtin: true, name: b.name, size: b.size, license: b.license, present: b.present, from_ollama: b.from_ollama, recommended: id === bi.recommended, ready: b.present && !pulling, pulling, failed, pull};
  const inOllama = s.running && s.models.some(x => x.name === id);
  return {id, builtin: false, name: id, ready: inOllama && !pulling, pulling, failed, pull, inOllama, works};
}

async function setupFlow(step) {
  show('setup'); frClear(); frBare(true);
  document.body.classList.add('fr-setup');
  if (!SETUP_ALL.some(s => s[0] === step)) return go('/setup', true);
  const i = Math.max(0, SETUP_STEPS.findIndex(s => s[0] === step));
  let d;
  try { d = await get('/api/model'); } catch (e) { $('setup-body').innerHTML = '<p class="err">' + esc(e.message) + '</p>'; return; }
  const m = frChosen(d);
  // A step needs what came before it.
  if (step === 'check' && !(m.ready && m.works?.ok)) return go('/setup/model', true);
  cloudNow(d);
  if (step === 'done' && !d.space) return go('/setup/check', true);
  if (location.pathname !== setupPath(step)) return;
  ({'': frArrival, 'how-it-works': frHow, model: frModel, abilities: frAbilities, check: frCheck, done: frDone})[step](d, m, i ? stepBar(i) : '');
}
async function frPull(id) {
  try { await post('/api/model/pull', {model: id}); } catch (e) { say(e.message); }
}
/// Stops a running download of another model and waits until it has stopped.
async function frStopOther(id) {
  let d = await get('/api/model');
  if (!d.pull.running || d.pull.model === id) return;
  await post('/api/model/pull/stop');
  for (let k = 0; k < 40 && d.pull.running; k++) { await new Promise(r => setTimeout(r, 250)); d = await get('/api/model'); }
}

/// 2. How it works: the five pictures; the language model arrives underneath.
function frHow(d, m, bar) {
  $('setup-body').innerHTML = `<div class="fr" id="frstory">${bar}<div class="fr-stage"><div class="fr-scene" id="frscene"></div>
    <p class="fr-line" id="frline"></p><p class="fr-line2" id="frline2"></p><div id="frmore"></div><div id="frleavesbox"></div>
    <div class="fr-nav"><button class="a" id="frprev" type="button" aria-label="Previous picture">‹</button><div class="fr-dots" id="frdots">${FR_SCENES.map((_, i) => `<button type="button" data-frs="${i}" aria-label="Picture ${i + 1}"></button>`).join('')}</div><button class="a" id="frnext" type="button" aria-label="Next picture">›</button></div></div>
    <p class="fr-mini" id="frmini"></p>
    <p class="acts" style="justify-content:center;margin-top:14px">${frBack()}<button class="big" type="button" data-go="/setup/model">Next: your language model</button></p></div>`;
  // Once you have turned a picture, the arrow no longer asks for it.
  const used = () => { setupState.turned = true; $('frnext').classList.remove('fr-hint'); };
  $('frprev').onclick = () => { used(); frPick(frScene - 1); };
  $('frnext').onclick = () => { used(); frPick(frScene + 1); };
  $('frdots').onclick = e => { const x = e.target.closest('[data-frs]'); if (x) { used(); frPick(+x.dataset.frs); } };
  frPick(frScene);
  if (frScene < FR_SCENES.length - 1) frLater(() => { if (!setupState.turned) $('frnext')?.classList.add('fr-hint'); }, 1800);
  const tick = async () => {
    if (!$('frmini')) return;
    let d2; try { d2 = await get('/api/model'); } catch { return; }
    const c = frChosen(d2), p = c.pull, pct = p.total ? Math.round(p.completed / p.total * 100) : 0;
    $('frmini').innerHTML = c.ready ? `<b>${esc(c.name)}</b> is ready, on this computer.`
      : c.pulling ? `${(p.status || '').startsWith('checking') ? 'Checking Ollama’s copy of' : 'Getting'} <b>${esc(c.name)}</b> in the background · ${pct}%<span class="fr-thin"><i style="width:${pct}%"></i></span>`
      : c.failed ? `The download of ${esc(c.name)} stopped. You can try again in the next step.` : '';
    if (c.pulling) frLater(tick, 1500);
  };
  tick();
}

/// 3. The language model: what it is, how far it is, and the choice.
function frModel(d, m, bar) {
  $('setup-body').innerHTML = `<div class="fr" id="frmodel">${bar}<h1>Your language model</h1>
    <p class="sub" id="frmsub">${m.cloud ? `It reads, sorts and writes for you, <b style="color:var(--signal)">in the cloud, at ${esc(m.provider)}</b>.` : 'To take care of things I need my language model: it reads, sorts and writes for you, here on this computer, so your data stays here.'}</p>
    <div class="fr-mcard" id="frmcard"></div>
    <p class="acts" style="justify-content:center;margin-top:22px">${frBack()}<button class="big" type="button" id="frmnext">Next: a quick check</button></p></div>`;
  $('frmnext').onclick = () => go('/setup/check');
  frModelPanel($('frmcard'), d, m, () => setupFlow('model'));
}
/// The model list, shared with Settings → Model: the chosen model with its state, and "Change".
function frModelPanel(box, d, m, again) {
  const s = d.status, bi = s.builtin;
  const p = m.pull || {}, pct = p.total ? Math.min(100, Math.round(p.completed / p.total * 100)) : 0;
  const checking = (p.status || '').startsWith('checking');
  const kind = m.cloud ? `in the cloud, ${m.provider}` : m.builtin ? 'built into Zetlyn' : 'through Ollama';
  // The technical test: once the model is here, one tiny request; Next waits for "Works".
  const w = m.works;
  const state = m.ready && w?.ok ? `<span class="fr-ok">✓ Works${m.cloud ? ` · what Zetlyn reads goes to ${esc(m.provider)}` : ', on this computer'}</span>`
    : m.ready && w && !w.ok ? `<span class="err">It does not answer as it should: ${esc(w.error || '')}</span>`
    : m.ready ? `<span>Checking that it works…</span>`
    : m.pulling ? `<span>${checking ? 'Checking Ollama’s copy: nothing is downloaded' : `Downloading · ${gb(p.completed)} of ${gb(p.total)}`} · ${pct}%</span>`
    : m.failed ? `<span class="err">It stopped: ${esc(m.failed)}</span>`
    : m.builtin ? `<span>${m.from_ollama ? 'In Ollama: nothing to download' : `Not here yet · ${(m.size / 1e9).toFixed(1)} GB to download, once`}</span>`
    : `<span>${s.running ? 'Not in Ollama yet: Ollama downloads it' : 'Ollama is not running'}</span>`;
  const act = m.ready && w && !w.ok ? `<span><button class="small" type="button" id="frmping">Try again</button></span>` : m.ready || m.pulling ? '' : `<button class="small" type="button" id="frmget">${m.failed ? 'Try again' : m.builtin && m.from_ollama ? 'Use Ollama’s copy' : 'Get it'}</button>`;
  // Where models come from, as tabs (founder, 2026-12-22): built in, Ollama, the cloud. Nothing
  // weaker than Qwen3 8B is offered.
  const tab = setupState.mtab || (m.cloud ? 'cloud' : m.builtin ? 'builtin' : 'ollama');
  const use = (id, on) => on ? '<span class="k">chosen</span>' : `<button class="small quiet" type="button" data-frpick="${esc(id)}">Use this</button>`;
  const built = bi.models.map(x => {
    const what = x.present ? 'here' : x.from_ollama ? 'in Ollama: nothing to download' : `${(x.size / 1e9).toFixed(1)} GB to download, once`;
    return `<div class="fr-mrow${x.id === m.id ? ' on' : ''}"><div><b>${esc(x.name)}</b> <span class="k">· the standard, tested with Zetlyn</span><div class="k">${esc(what)} · ${licenseLink(x.license)}</div></div>${use(x.id, x.id === m.id)}</div>`;
  }).join('');
  const strong = s.models.filter(x => x.strong);
  const ollama = !s.installed ? `<div class="fr-mrow"><div><b>Ollama is not on this computer.</b><div class="k">Get it from <a href="https://ollama.com/download" target="_blank" rel="noopener">ollama.com</a>, then come back here.</div></div></div>`
    : !s.running ? `<div class="fr-mrow"><div><b>Ollama is installed but not running.</b></div><button class="small quiet" type="button" id="frostart">Start Ollama</button></div>`
    : strong.length ? strong.map(x => `<div class="fr-mrow${x.name === m.id ? ' on' : ''}"><div><b>${esc(x.name)}</b><div class="k">${gb(x.size)} · ${esc(x.details?.parameter_size || '')} · in Ollama</div></div>${use(x.name, x.name === m.id)}</div>`).join('')
    : `<div class="fr-mrow"><div><b>Ollama has no model as strong as Qwen3 8B yet.</b><div class="k">Ollama can get it: about 5 GB, once.</div></div>${use('qwen3:8b', false).replace('Use this', 'Get qwen3:8b')}</div>`;
  const cloudRows = Object.entries(CLOUD).map(([p, n]) => {
    const has = (d.cloud || []).some(c => c.id === p && c.has_key);
    return `<div class="fr-mrow fr-crow2" data-cloud="${p}"><div style="flex:1"><b>${esc(n)}</b> <span class="k">· with your API key${has ? ' · key kept, sealed' : ''}</span><div class="fr-cform" id="frcf-${p}" hidden></div></div>
      <span>${has ? `<button class="small quiet" type="button" data-cforget="${p}">Forget key</button> ` : ''}<button class="small quiet" type="button" data-copen="${p}">${has ? 'Choose a model' : 'Add a key'}</button></span></div>`;
  }).join('');
  const bodies = {
    builtin: `<p class="k fr-tabintro">Runs inside Zetlyn, on this computer. No other program, no account.</p>${built}`,
    ollama: `<p class="k fr-tabintro">Runs in Ollama, on this computer. Only models at least as strong as Qwen3 8B are offered.</p>${ollama}`,
    cloud: `<p class="fr-tabintro fr-cloudhead"><b>What Zetlyn reads leaves this computer.</b> It goes to the provider you choose, with your API key and your consent.</p>${cloudRows}`,
  };
  box.innerHTML = `<div class="fr-mhead"><div><b>${esc(m.name)}</b> <span class="k">· ${kind}${m.recommended ? ' · the standard' : ''}</span>
      ${m.builtin ? `<div class="k">${licenseLink(m.license)}</div>` : ''}</div></div>
    <svg class="fr-road" viewBox="0 0 860 60" preserveAspectRatio="none" aria-hidden="true"><path d="${FR_ROAD}" style="fill:none;stroke:var(--line);stroke-width:10;stroke-linecap:round"/><path id="frmroad" d="${FR_ROAD}" style="fill:none;stroke:var(--signal);stroke-width:10;stroke-linecap:round"/></svg>
    <div class="fr-mstate">${state}${act}</div>
    <div class="fr-tabs" role="tablist" aria-label="Where the model comes from">${[['builtin', 'Built in'], ['ollama', 'Ollama'], ['cloud', 'Cloud']].map(([k, n]) => `<button type="button" role="tab" aria-selected="${k === tab}" class="${k === tab ? 'on' : ''}${k === 'cloud' ? ' cl' : ''}" data-mtab="${k}">${n}</button>`).join('')}</div>
    <div class="fr-tabbody" role="tabpanel">${bodies[tab]}</div>`;
  box.querySelectorAll('[data-mtab]').forEach(x => x.onclick = () => { setupState.mtab = x.dataset.mtab; again(); });
  const road = $('frmroad'), len = road.getTotalLength();
  road.style.strokeDasharray = len; road.style.strokeDashoffset = len * (1 - (m.ready ? 1 : m.pulling ? pct / 100 : 0));
  if (m.cloud) box.querySelector('.fr-road').style.display = 'none';
  if ($('frmnext')) { $('frmnext').disabled = !(m.ready && w?.ok); $('frmnext').title = m.ready && w?.ok ? '' : 'When the model works'; }
  const ping = async () => {
    setupState.pinging = m.id;
    let t;
    try { t = await post('/api/model/ping', {model: m.id}); } catch (e) { t = {ok: false, error: e.message}; }
    setupState.works = {...(setupState.works || {}), [m.id]: t};
    try { localStorage.setItem('zetlyn-setup-works', JSON.stringify(setupState.works)); } catch {}
    setupState.pinging = null;
    if (box.isConnected) again();
  };
  if (m.ready && !w && setupState.pinging !== m.id) ping();
  if ($('frmping')) $('frmping').onclick = () => { delete (setupState.works || {})[m.id]; again(); };
  // In the cloud: a key (checked by the provider, then kept sealed), a model, the consent.
  box.querySelectorAll('[data-cforget]').forEach(x => x.onclick = async () => { try { await post('/api/model/cloud/forget', {provider: x.dataset.cforget}); } catch (e) { say(e.message); } again(); });
  box.querySelectorAll('[data-copen]').forEach(x => x.onclick = async () => {
    const p = x.dataset.copen, f = $('frcf-' + p);
    f.hidden = !f.hidden; if (f.hidden) return;
    const has = (d.cloud || []).some(c => c.id === p && c.has_key);
    const pick = r => {
      f.innerHTML = `<p style="margin:10px 0 6px"><label class="k" for="frcm-${p}">Model</label><br><select id="frcm-${p}" class="field">${r.models.map(o => `<option value="${esc(o.id)}" ${o.id === r.suggest ? 'selected' : ''}>${esc(o.name)}${o.id === r.suggest ? ' (fast, suggested)' : ''}</option>`).join('')}</select></p>
        <label class="fr-consent"><input type="checkbox" id="frcc-${p}"> <span>I understand: what Zetlyn reads (mails, documents, calendar) is sent to ${esc(CLOUD[p])} to be read, and is subject to ${esc(CLOUD[p])}’s terms there. “Everything stays on this computer” no longer holds while this model is in use.</span></label>
        <p class="acts" style="margin:10px 0 0"><button class="small" type="button" id="frcu-${p}" disabled>Use this model</button></p>`;
      $('frcc-' + p).onchange = () => { $('frcu-' + p).disabled = !$('frcc-' + p).checked; };
      $('frcu-' + p).onclick = async () => {
        const id = `${p}/${$('frcm-' + p).value}`;
        setupState.chosen = id; setupState.consent = {...(setupState.consent || {}), [p]: true};
        await frStopOther(id);
        again();
      };
    };
    if (has) {
      f.innerHTML = '<p class="k">Asking ' + esc(CLOUD[p]) + ' for your models…</p>';
      try { pick(await post('/api/model/cloud/models', {provider: p})); } catch (e) { f.innerHTML = '<p class="err">' + esc(e.message) + '</p>'; }
      return;
    }
    f.innerHTML = `<p style="margin:10px 0 6px"><label class="k" for="frck-${p}">Your ${esc(CLOUD[p])} API key</label><br><input class="field" type="password" id="frck-${p}" autocomplete="off" spellcheck="false" placeholder="paste it here"></p>
      <p class="acts" style="margin:0"><button class="small" type="button" id="frcs-${p}">Check the key</button><span class="k">It is kept sealed on this computer, never shown again, and sent only to ${esc(CLOUD[p])}.</span></p><div id="frce-${p}"></div>`;
    $('frcs-' + p).onclick = async () => {
      $('frcs-' + p).disabled = true; $('frce-' + p).innerHTML = '<p class="k">Checking with ' + esc(CLOUD[p]) + '…</p>';
      try { const r = await post('/api/model/cloud/key', {provider: p, key: $('frck-' + p).value}); pick(r); }
      catch (e) { $('frce-' + p).innerHTML = '<p class="err">' + esc(e.message) + '</p>'; $('frcs-' + p).disabled = false; }
    };
  });
  if ($('frmget')) $('frmget').onclick = async () => { $('frmget').disabled = true; await frPull(m.id); again(); };
  if ($('frostart')) $('frostart').onclick = async () => { $('frostart').disabled = true; try { await post('/api/model/start'); } catch (e) { say(e.message); } setTimeout(again, 2000); };
  box.querySelectorAll('[data-frpick]').forEach(x => x.onclick = async () => {
    x.disabled = true;
    const id = x.dataset.frpick;
    setupState.chosen = id;
    await frStopOther(id);
    const d2 = await get('/api/model'), c = frChosen(d2);
    if (!c.ready && !c.pulling && !(c.builtin === false && c.inOllama)) await frPull(id);
    again();
  });
  if (m.pulling) frLater(async () => { let d2; try { d2 = await get('/api/model'); } catch { return; } if (box.isConnected) frModelPanel(box, d2, frChosen(d2), again); }, 1000);
}

/// 4. Abilities: three models that belong to Zetlyn (founder, 2026-12-22: not optional). They
/// download as soon as the step opens; each shows, with a small example, what it does and why.
const ABILITIES = [
  ['search', 'Search by meaning', 'about 490 MB',
   `<div class="fr-exq"><span class="k">You ask</span> <b>“remote maintenance”</b></div>
    <div class="fr-excols"><div class="no"><span class="k">By words only</span>nothing found</div>
    <div class="yes"><span class="k">By meaning</span>“The tool we use to fix Mum’s laptop from afar is called FarHand.”</div></div>`,
   'Without it, Zetlyn finds only the exact words you used.'],
  ['ocr', 'Text recognition', '13 MB',
   `<div class="fr-excols"><div><span class="k">A scanned bill</span><div class="fr-scanimg" role="img" aria-label="A made-up scanned bill"></div></div>
    <div class="yes"><span class="k">What Zetlyn reads</span>Example Energy Ltd · Total €84.20 · due 15 January 2027</div></div>`,
   'Without it, scanned letters and photos of bills stay unread.'],
  ['spell', 'Spelling helper', 'about 640 MB',
   `<div class="fr-excols"><div><span class="k">You write</span>“<s>Plese</s> call me back <s>tomorow</s> morning.”</div>
    <div class="yes"><span class="k">Zetlyn reads</span>“<u>Please</u> call me back <u>tomorrow</u> morning.”</div></div>`,
   'A typo shouldn’t make Zetlyn misunderstand you. It corrects only spelling, grammar and punctuation.'],
];
async function abilityStates() {
  const [se, oc, no, dm] = await Promise.all([get('/api/search/model'), get('/api/ocr'), get('/api/normalize'), get('/api/model')]);
  const p = dm.pull || {}, mine = p.model === no.model;
  return {
    search: {here: ['ready', 'downloaded'].includes(se.state), busy: ['downloading', 'loading'].includes(se.state), pct: se.bytes_total ? Math.min(99, Math.round((se.bytes || 0) / se.bytes_total * 100)) : 0, failed: (se.state || '').startsWith('failed') ? se.state : ''},
    ocr: {here: oc.state === 'downloaded', busy: oc.state === 'downloading', pct: 0, failed: ''},
    spell: {here: no.downloaded && no.on, downloaded: no.downloaded, on: no.on, busy: mine && p.running, pct: mine && p.total ? Math.round(p.completed / p.total * 100) : 0, failed: mine && p.error && p.error !== 'stopped' ? p.error : '', model: no.model, other: p.running && !mine},
  };
}
/// Starts what is not here yet (the spelling helper waits while another model downloads).
async function abilitiesGet(st) {
  try {
    if (!st.search.here && !st.search.busy) await post('/api/search/model/download');
    if (!st.ocr.here && !st.ocr.busy) await post('/api/ocr/download');
    if (!st.spell.downloaded && !st.spell.busy && !st.spell.other) await frPull(st.spell.model);
    if (st.spell.downloaded && !st.spell.on) await post('/api/normalize', {on: true});
  } catch (e) { say(e.message); }
}
async function frAbilities(d, m, bar) {
  const b = $('setup-body');
  let st;
  try { st = await abilityStates(); } catch (e) { b.innerHTML = '<p class="err">' + esc(e.message) + '</p>'; return; }
  b.innerHTML = `<div class="fr" id="frabil">${bar}<h1>Three abilities</h1><p class="sub">They belong to Zetlyn and run on this computer too. They download now, while you look.</p>
    <div class="fr-abil">${ABILITIES.map(([k, name, size, ex, why]) => `<div class="fr-acard"><div class="fr-ahead"><b>${esc(name)}</b><span class="k" id="frab-${k}"></span></div>
      <div class="fr-ex">${ex}</div><p class="fr-why">${esc(why)}</p></div>`).join('')}</div>
    <p class="acts" style="justify-content:center;margin-top:22px">${frBack()}<button class="big" type="button" data-go="/setup/check">Next: check everything</button></p>
    <p class="small">The check waits for what is still downloading.</p></div>`;
  const show = s => ABILITIES.forEach(([k, , size]) => {
    const x = s[k], el = $('frab-' + k); if (!el) return;
    el.className = x.here ? 'fr-ok' : x.failed ? 'err' : 'k';
    el.textContent = x.here ? 'here ✓' : x.failed ? 'stopped: ' + x.failed : x.busy ? `downloading${x.pct ? ` · ${x.pct}%` : '…'}` : k === 'spell' && x.other ? 'waits for the language model' : `${size}, once`;
  });
  show(st);
  await abilitiesGet(st);
  const tick = async () => {
    if (!$('frabil')) return;
    let s2; try { s2 = await abilityStates(); } catch { return frLater(tick, 2000); }
    show(s2);
    if (!(s2.search.here && s2.ocr.here && s2.spell.here)) { await abilitiesGet(s2); frLater(tick, 1500); }
  };
  frLater(tick, 800);
}

/// 5. Check: the language model reads the sample bill, then each ability shows it works.
const SPELL_TEST = ['Plese call me back tomorow morning.', 'Please call me back tomorrow morning.'];
async function frCheck(d, m, bar) {
  const a = {search: true, ocr: true, spell: true};
  setupState.check = setupState.check || {};
  const rows = [['search', 'Search by meaning'], ['ocr', 'Text recognition'], ['spell', 'Spelling helper']].filter(([k]) => a[k]);
  $('setup-body').innerHTML = `<div class="fr" id="frcheck">${bar}<h1>Let’s check everything.</h1><p class="sub">Here is a bill. Watch ${esc(m.name)} read it, on this computer.</p>
    <div id="frbill"></div>
    ${rows.length ? `<div class="fr-checklist">${rows.map(([k, n]) => `<div class="fr-crow" id="frc-${k}"><i>…</i><div><b>${esc(n)}</b><div class="k" id="frcd-${k}">waiting</div></div></div>`).join('')}</div>` : ''}
    <p class="acts" style="justify-content:center;margin-top:22px">${frBack()}<button class="big" type="button" id="frcnext" disabled>Next</button></p>
    <p class="small" id="frcnote"></p></div>`;
  frRead(m, null, $('frbill'));
  // The language model's test (it also makes it the model Zetlyn uses).
  if (!setupState.check.main || setupState.check.main.model !== m.id || !setupState.check.main.ok) {
    try { setupState.check.main = await post('/api/model/use', {model: m.id, consent: !!(m.cloud && (setupState.consent || {})[m.cloud])}); }
    catch (e) { setupState.check.main = {ok: false, model: m.id, error: e.message}; }
    if (setupState.check.main.ok) modelSet = true;
  }
  if (!$('frcheck')) return;
  frRead(m, setupState.check.main, $('frbill'));
  const mark = (k, state, text) => {
    const r = $('frc-' + k); if (!r) return;
    r.className = 'fr-crow ' + state;
    r.querySelector('i').textContent = state === 'ok' ? '✓' : state === 'bad' ? '!' : '…';
    $('frcd-' + k).innerHTML = text;
  };
  const done = {};
  const step = async () => {
    if (!$('frcheck')) return;
    let st, dm;
    try { [st, dm] = await Promise.all([abilityStates(), get('/api/model')]); } catch { return frLater(step, 2000); }
    for (const [k] of rows) {
      if (done[k]) continue;
      const s = st[k];
      if (k === 'spell') {
        const p = dm.pull || {};
        if (!s.downloaded) {
          const mine = p.model === s.model;
          if (mine && p.running) { mark(k, 'wait', `downloading · ${p.total ? Math.round(p.completed / p.total * 100) : 0}%`); continue; }
          if (mine && p.error && p.error !== 'stopped') { mark(k, 'bad', `the download stopped: ${esc(p.error)}`); done[k] = 'bad'; continue; }
          if (p.running) { mark(k, 'wait', 'waits until the language model is here'); continue; }
          await frPull(s.model); mark(k, 'wait', 'downloading'); continue;
        }
        if (!s.on) { try { await post('/api/normalize', {on: true}); } catch {} }
        try {
          const n = await post('/api/normalize/try', {text: SPELL_TEST[0]});
          const ok = n.text === SPELL_TEST[1];
          mark(k, ok ? 'ok' : 'bad', `“${esc(SPELL_TEST[0])}” → “${esc(n.text)}”`); done[k] = ok ? 'ok' : 'bad';
        } catch (e) { mark(k, 'bad', esc(e.message)); done[k] = 'bad'; }
        continue;
      }
      if (s.failed) { mark(k, 'bad', esc(s.failed)); done[k] = 'bad'; continue; }
      if (!s.here) { mark(k, 'wait', s.busy ? 'downloading' : 'not downloaded'); if (!s.busy) { try { await post(k === 'search' ? '/api/search/model/download' : '/api/ocr/download'); } catch {} } continue; }
      try {
        const r = await post(`/api/setup/check/${k}`);
        mark(k, r.ok ? 'ok' : 'bad', k === 'search' ? `“${esc(r.query)}” found: “${esc(r.found)}”` : `Read from a made-up scan: “${esc((r.text.split('\n').find(l => /total/i.test(l)) || r.text.split('\n')[0] || '').trim())}”`);
        done[k] = r.ok ? 'ok' : 'bad';
      } catch (e) { mark(k, 'bad', esc(e.message)); done[k] = 'bad'; }
    }
    const main = setupState.check.main;
    const all = rows.every(([k]) => done[k]);
    const bad = rows.filter(([k]) => done[k] === 'bad').length;
    $('frcnext').disabled = !main.ok || !all;
    $('frcnext').textContent = bad ? 'Go on without what failed' : 'Next';
    $('frcnote').textContent = !main.ok ? '' : !all ? 'The rest finishes by itself; you can wait here.' : bad ? 'You can try again any time in Settings → Models.' : '';
    if (!all) frLater(step, 1500);
  };
  $('frcnext').onclick = () => { setupState.check.rows = done; go('/setup/done'); };
  if (setupState.check.main.ok) step();
}

/// 6. Done: what is ready, where to change it, and Today.
async function frDone(d, m, bar) {
  $('setuplegal').innerHTML = legalLine(cloudNow(d)); $('setuplegal').hidden = false;
  let st = {};
  try { st = await abilityStates(); } catch {}
  const sp = d.space || {};
  const items = [
    ['Language model', `${esc((d.status.builtin.models.find(x => x.id === sp.model) || {name: sp.model.replace(/^[a-z]+\//, '')}).name)}, ${CLOUD[sp.provider] ? `in the cloud, ${esc(CLOUD[sp.provider])}: what Zetlyn reads goes there` : sp.provider === 'builtin' ? 'built in' : 'through Ollama'}${CLOUD[sp.provider] ? '' : ` · ${esc(String(sp.tokens_per_second || ''))} tokens per second`}`, true],
    ['Search by meaning', st.search?.here ? 'on' : 'off: searches by words', !!st.search?.here],
    ['Text recognition', st.ocr?.here ? 'on: reads scans and photos' : 'off: scans are not read', !!st.ocr?.here],
    ['Spelling helper', st.spell?.here ? 'on' : 'off', !!st.spell?.here],
  ];
  $('setup-body').innerHTML = `<div class="fr" id="frdone">${bar}
    <svg class="fr-donemark" viewBox="0 0 512 512" aria-hidden="true">${frMark()}</svg>
    <h1>All set.</h1><p class="sub">Zetlyn is ready, here on this computer.</p>
    ${localStorage.getItem('zfirstwish') ? `<div class="fr-wish"><div class="k">Now to what you asked</div><b>“${esc(localStorage.getItem('zfirstwish'))}”</b><p class="acts" style="justify-content:center;margin:10px 0 0"><button class="big" type="button" id="frhand">Hand it over</button></p></div>` : ''}
    <div class="fr-checklist">${items.map(([n, t, ok]) => `<div class="fr-crow ${ok ? 'ok' : 'off'}"><i>${ok ? '✓' : '–'}</i><div><b>${esc(n)}</b><div class="k">${t}</div></div></div>`).join('')}</div>
    <p class="small">Change any of it in Settings → Models.</p>
    <p class="acts" style="justify-content:center;margin-top:22px">${frBack()}<button class="big" type="button" data-go="/">Go to Today</button></p></div>`;
  if ($('frhand')) $('frhand').onclick = async () => { const w = localStorage.getItem('zfirstwish'); localStorage.removeItem('zfirstwish'); try { await composeWish(w); } catch (e) { say(e.message); } };
  say('Everything is set up. Next: what should I take care of?');
}

/// Settings → Model: the same model list; a new model is tested before Zetlyn uses it.
async function modelSettings() {
  show('setup'); frClear();
  document.body.classList.remove('fr-setup');
  $('setup-title').hidden = false; $('setup-lead').hidden = false; $('setuplegal').hidden = true;
  $('setup-title').textContent = 'Change the model';
  $('setup-lead').textContent = 'Choose another language model. Zetlyn tests it on the sample bill before it uses it.';
  crumbs([{label:'Settings', go:'/settings'}, {label:'Model', go:'/settings/model'}], null);
  const b = $('setup-body');
  let d;
  try { d = await get('/api/model'); } catch (e) { b.innerHTML = '<p class="err">' + esc(e.message) + '</p>'; return; }
  const m = frChosen(d);
  const inUse = d.space && d.space.model === m.id;
  b.innerHTML = `<div class="fr-mcard" id="frmcard" style="margin:0"></div>
    <p class="acts" style="margin-top:18px">${inUse ? `<span class="k">${esc(m.name)} is the model in use.</span>` : `<button type="button" id="frmuse" ${m.ready ? '' : 'disabled'}>Test it and use it</button><span class="k" id="frmusemsg"></span>`}<button class="quiet" type="button" data-go="/settings/models">Back</button></p>`;
  frModelPanel($('frmcard'), d, m, () => modelSettings());
  b.insertAdjacentHTML('beforeend', '<div class="box" id="sovbox" style="max-width:none;margin-top:28px"></div>');
  sovereignBox();
  if ($('frmuse')) $('frmuse').onclick = async () => {
    $('frmuse').disabled = true; $('frmusemsg').textContent = 'Reading the sample bill…';
    let t;
    try { t = await post('/api/model/use', {model: m.id, consent: !!(m.cloud && (setupState.consent || {})[m.cloud])}); } catch (e) { t = {ok: false, error: e.message}; }
    $('frmusemsg').textContent = t.ok ? `It read the bill right in ${t.seconds.toFixed(1)} s. Zetlyn uses ${m.name} from now on.` : `The test did not pass: ${t.error}`;
    if (t.ok) { setupState.chosen = null; say(`Zetlyn uses ${m.name} from now on.`); } else $('frmuse').disabled = false;
  };
}

document.addEventListener('click', async e => {
  const o = e.target.closest('[data-doutside]'); if (!o) return;
  e.preventDefault();
  try { await post('/api/mandates/' + encodeURIComponent(current.mandate) + '/steps/' + encodeURIComponent(o.dataset.doutside) + '/outside', {on: o.dataset.on === '1'}); say(o.dataset.on === '1' ? 'Marked: where its area allows it, this step goes to the verified outside model first.' : 'This step stays on this computer.'); }
  catch (err) { say(err.message); }
  openMandate(current.mandate, 'description');
});
/// The verified outside model (sovereign inference, decided 2026-12-28): Tinfoil, checked by Zetlyn
/// on this computer before anything is sent; off unless switched on per area of life.
async function sovereignBox() {
  const box = $('sovbox'); if (!box) return;
  let d;
  try { d = await get('/api/sovereign'); } catch (e) { box.innerHTML = '<p class="err">' + esc(e.message) + '</p>'; return; }
  const c = d.check;
  const layer = {envelope: 'The report’s form', provenance: 'The published, signed code', quote: 'The hardware report (AMD or Intel, NVIDIA GPUs)', policy: 'Zetlyn’s rules for it'};
  const checkHtml = c ? (c.ok ? `<div class="gd-read"><p class="overline" style="color:var(--good)">Checked ${esc(at(c.at))}</p>
      <table class="gd-tab"><tbody>${c.steps.map(x => `<tr><td>${esc(layer[x.layer] || x.layer)}</td><td>${x.status === 'passed' ? '<span style="color:var(--good)">✓ passed</span>' : esc(x.status)}${x.message ? ` <span class="k">${esc(x.message)}</span>` : ''}</td></tr>`).join('')}</tbody></table>
      <p class="k" style="margin:8px 0 0">It runs <b>${esc(c.code_repo)}${c.code_tag ? ' ' + esc(c.code_tag) : ''}</b>, code ${esc((c.code_digest || '').slice(0, 16))}…, at ${esc(c.enclave)}; every connection is pinned to its key ${esc((c.tls_key || '').slice(0, 16))}….</p></div>`
      : `<p class="gd-doubt"><b>The check failed: nothing would be sent.</b> ${esc(c.error)}</p>`) : '';
  const areas = Object.entries(AREAS).map(([id, a]) => `<label class="opt" style="margin:0 14px 6px 0;display:inline-flex"><input type="checkbox" data-sovarea="${esc(id)}" ${d.areas.includes(id) ? 'checked' : ''} ${d.has_key ? '' : 'disabled'}><span>${esc(a.name)}</span></label>`).join('');
  const uses = d.uses.length ? `<table class="gd-tab" style="margin-top:6px"><tbody>${d.uses.slice(0, 10).map(u => `<tr><td class="k" style="white-space:nowrap">${esc(at(u.at))}</td><td>${esc(((AREAS[u.area] || {}).name) || u.area)} · step ${esc(u.step)}</td><td class="k">${u.why === 'marked' ? 'you marked it' : 'the model here failed'}</td><td>${u.ok ? 'sent' : `<span class="you">not sent</span> <span class="k">${esc(u.error)}</span>`}</td></tr>`).join('')}</tbody></table>` : '<p class="k">Nothing sent yet.</p>';
  box.innerHTML = `<h2 style="margin-top:0">Verified outside model <span class="k" style="font-weight:400">· optional, off unless you switch it on</span></h2>
    ${d.test ? '<p class="gd-doubt"><b>A test provider on this computer, not verified.</b> Only for Zetlyn’s own tests.</p>' : ''}
    <p class="k" style="max-width:760px">For what the model on this computer cannot do well enough. Before anything is sent, Zetlyn checks here, itself: the provider’s hardware report, that it runs exactly its published and signed code, and it pins the connection to that code’s key. A failed check sends nothing. Only in the areas you switch on, only for steps you mark or that the model here failed; health and feelings never leave. Each step sent is listed below and in Tools, never its content.</p>
    <p style="margin:12px 0 4px"><b>${esc(d.provider)}</b> <span class="k">· confidential computing; keeps no prompts or answers and trains on none</span></p>
    <p class="acts" style="margin:6px 0"><button class="small quiet" id="sovcheck">Check now</button><span class="k" id="sovmsg">Sends nothing of yours: it only reads the provider’s report.</span></p>${checkHtml}
    <h3 style="margin:18px 0 6px">Your API key</h3>
    ${d.has_key ? `<p class="acts" style="margin:0"><span class="k">Saved, sealed on this computer.</span><button class="small quiet" id="sovforget">Forget the key</button></p>`
      : `<p class="k" style="margin:0 0 6px">Create an account at tinfoil.sh and an API key there; you pay the provider for what you use.</p><p class="acts" style="margin:0"><input class="field" id="sovkey" type="password" autocomplete="off" placeholder="API key" style="max-width:360px"><button class="small" id="sovsave">Check and save</button></p>`}
    <h3 style="margin:18px 0 6px">Model</h3><select id="sovmodel" style="width:auto">${d.models.map(x => `<option ${x === d.model ? 'selected' : ''}>${esc(x)}</option>`).join('')}</select>
    <h3 style="margin:18px 0 6px">Switched on for</h3><div>${areas}</div>${d.has_key ? '' : '<p class="k">Enter your API key first.</p>'}
    <p class="k" style="margin:6px 0 0">Mark a step on a mandate’s Description: “may use the verified outside model”.</p>
    <h3 style="margin:18px 0 6px">Steps sent</h3>${uses}`;
  const save = async () => {
    try { await post('/api/sovereign/settings', {areas: [...box.querySelectorAll('[data-sovarea]:checked')].map(x => x.dataset.sovarea), model: $('sovmodel').value}); say('Saved.'); } catch (e) { say(e.message); }
    sovereignBox();
  };
  box.querySelectorAll('[data-sovarea]').forEach(x => x.onchange = save);
  $('sovmodel').onchange = save;
  $('sovcheck').onclick = async () => { $('sovcheck').disabled = true; $('sovmsg').textContent = 'Checking…'; try { await post('/api/sovereign/check'); } catch (e) { say(e.message); } sovereignBox(); };
  if ($('sovsave')) $('sovsave').onclick = async () => { $('sovsave').disabled = true; $('sovmsg').textContent = 'Checking the provider, then the key…'; try { await post('/api/sovereign/key', {key: $('sovkey').value}); say('Key saved. Switch it on for an area to use it.'); } catch (e) { say(e.message); } sovereignBox(); };
  if ($('sovforget')) $('sovforget').onclick = async () => { if (!confirm('Forget the key? The outside model is then switched off in every area.')) return; try { await post('/api/sovereign/forget'); say('Forgotten: only the model on this computer from now on.'); } catch (e) { say(e.message); } sovereignBox(); };
}
