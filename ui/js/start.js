/* ---------- getting started: the trust ladder ---------- */
const START = ['demo', 'promises', 'week', 'calendar', 'envelopes', 'texts', 'mandates', 'pause'];
/* ---------- Start: one guided page per tile on Today (founder, 2026-12-22) ---------- */
/// My day, My mail, My bills: what each needs, set up on its own page in three steps; each ends
/// with handing the mandate over. They replace the old “Getting started” ladder.
const GUIDES = {
  day: {title: 'My day', lead: 'Every morning a short briefing: what is coming, and what needs you today.'},
  mail: {title: 'My mail', lead: 'Zetlyn sorts your mail, sums each one up, and drafts the replies you check. Nothing is ever sent.'},
  bills: {title: 'My bills', lead: 'Zetlyn finds your bills, reads them out, checks them against their own text, and keeps each due date in view. It never pays.'},
  cases: {title: 'Write to a company', lead: 'A cancellation, a complaint, an enquiry: Zetlyn writes the letter from your words, you check it, and it goes out only when you press Send (or you print it). Then Zetlyn waits for the answer; if none comes, a reminder is ready for your OK.'},
  websites: {title: 'Websites', lead: 'Your portals (insurance, utilities, tax office, bank): say in words what Zetlyn should fetch, and it does it in its own browser window, where you log in yourself. It never sees a password, never pays, signs, deletes, cancels or sends a form, and only goes to the sites you add here.'},
  shared: {title: 'Shared matters', lead: 'A matter of several people: moving house, a birthday, the school year. Dates, tasks with who does them, and notes; everyone in it can change everything, and each change shows who made it. Members join with their own Zetlyn or simply open the link. Everything is encrypted with the key in the link: the relay on zetlyn.com sees nothing readable, and nothing else of yours goes in.'},
  meet: {title: 'Find a time', lead: 'With people who have no Zetlyn: you pick times from your free ones, send a link yourself, and each person ticks what suits them. Their answers are encrypted in their browser for this Zetlyn; the relay on zetlyn.com sees neither the times nor the answers.'},
  bank: {title: 'My bank statements', lead: 'Zetlyn reads the bank statements you save, PDF or CSV, here on this computer: month by month what came in and went out. No bank login, nothing is paid or moved.'},
  contracts: {title: 'My contracts', lead: 'Zetlyn keeps your contracts, insurances and subscriptions with their notice dates, and reminds you in time to decide: keep it, or end it. To end one, it drafts the notice letter; you send it.'},
  open: {title: 'Open matters', lead: 'Zetlyn keeps track of what is asked of you, what you wait for and what you promised, until it is done: closed only with a mail as evidence or on your word. It prepares follow-ups; it never sends.'},
};
/// The old ladder's addresses lead to where their part lives now.
const GUIDE_OLD = {calendar: '/start/day', envelopes: '/start/mail', texts: '/start/mail', mandates: '/mandates', demo: '/demo', week: '/world'};
/// Which mandate a guide made, told by its flow (the briefing block; the reply draft; the invoice read).
function guideMandate(o, k) {
  const blocks = m => ((m.flow || {}).segments || []).flatMap(s => s.blocks || []);
  const is = {
    day: b => b.type === 'briefing',
    mail: b => b.type === 'model_write' && (b.settings || {}).write === 'reply',
    bills: b => b.type === 'model_read' && /\bdue:date\b/.test((b.settings || {}).fields || ''),
    open: b => b.type === 'matters',
    contracts: b => b.type === 'contracts',
    bank: b => b.type === 'bank_statement',
  }[k];
  return Object.entries(o.mandates || {}).find(([, m]) => blocks(m).some(is)) || null;
}
const GUIDE_STATE = {bill: null, billFile: '', source: 'mail'};
async function guidePage(k) {
  if (!GUIDES[k]) { const to = GUIDE_OLD[k] || '/'; history.replaceState({}, '', to); return route(); }
  show('start');
  crumbs([{label: 'Today', go: '/'}, {label: GUIDES[k].title, go: ''}], null);
  const box = $('startbody');
  if (box.dataset.guide !== k) { box.innerHTML = '<p class="k">Loading…</p>'; GUIDE_STATE.bill = null; }
  box.dataset.guide = k;
  let o, c;
  try { [o, c] = await Promise.all([get('/api/overview'), get('/api/connections')]); } catch (e) { box.innerHTML = '<p class="err">' + esc(e.message) + '</p>'; return; }
  if (current.view !== 'start' || box.dataset.guide !== k) return;
  AREAS = o.spaces || AREAS;
  if (k === 'meet') return meetPage(box);
  if (k === 'shared') return sharedPage(box);
  if (k === 'websites') return websitesPage(box);
  if (k === 'cases') return casesPage(box);
  const made = guideMandate(o, k);
  // Bills handed over from a folder: the page shows that folder, not the mail form.
  const seg0 = made ? (((made[1].flow || {}).segments || [])[0] || {}) : {};
  if (k === 'bills' && made && !GUIDE_STATE.picked) { GUIDE_STATE.source = seg0.input === 'folder' ? 'folder' : 'mail'; if (seg0.folder) GUIDE_STATE.folder = seg0.folder; }
  const need = k === 'day' ? 'calendar' : 'mail';
  const kinds = k === 'day' ? null : ((await get('/api/onboarding').catch(() => ({}))).text_kinds ?? null);
  // A kind of mail this mandate needs, while you allowed others but not it.
  const shut = id => kinds !== null && !kinds.includes(id);
  const kindNote = (id, what, verb) => `<p class="gd-doubt" style="margin-top:0">${what} ${verb} not allowed to be read in full yet, so this cannot work. <button class="small" type="button" data-gdkind="${id}" data-on="1">Allow ${what.toLowerCase()}</button></p>`;
  const conns = c.connections.filter(x => x.kind === need);
  const on = conns.filter(x => x.on);
  // Bills may come from a folder instead of mail: then no mail connection is needed.
  const folderWay = k === 'bills' && GUIDE_STATE.source === 'folder';
  const have = folderWay || on.length > 0;
  const step = (n, title, sub, state, body) => `<section class="ab-card gd-step ${state}"><div class="gd-head"><span class="gd-n" aria-hidden="true">${state === 'done' ? '✓' : n}</span><div><h3>${title}</h3>${sub ? `<p>${sub}</p>` : ''}</div>${state === 'done' ? '<span class="gd-ok">done</span>' : ''}</div>${state === 'later' ? '' : `<div class="gd-body">${body}</div>`}</section>`;
  const connRows = list => list.map(x => `<div class="gd-conn"><span class="dot ${!x.on ? '' : x.ok === false ? 'you' : 'ok'}"></span><div><b>${esc(x.name)}</b><span class="k">${esc(connFact(x))}</span></div>${x.on ? `<a class="small" href="/settings/connections/${esc(x.id)}" data-go="/settings/connections/${esc(x.id)}">Settings</a>` : `<button class="small" type="button" data-gdon="${esc(x.id)}">Switch on</button>`}</div>`).join('');
  const connStep = (title, sub) => step(1, title, sub, have && !folderWay ? 'done' : 'now',
    (conns.length ? connRows(conns) : '') + (on.length
      ? `<p class="acts" style="margin:10px 0 0"><button class="small quiet" type="button" data-gdadd="1">+ Add another</button></p><div id="gdform"></div>`
      : `${conns.length ? '<p class="k" style="margin:12px 0 4px">Or add a new one:</p>' : ''}<div id="gdform" class="gd-form"></div>`));
  let html = `<p class="overline">Set up · ${k === 'open' ? 'two' : 'three'} steps</p><h1 style="margin:4px 0 8px">${esc(GUIDES[k].title)}</h1><p class="lead" style="margin-top:0;max-width:720px">${esc(GUIDES[k].lead)}</p>`;
  if (made) html += `<div class="ab-card gd-made"><span class="dot ok"></span><div><b>It is handed over: “${esc(made[1].name)}”.</b><span class="k">${made[1].paused ? 'Paused.' : k === 'day' ? `Every day at ${esc(((made[1].flow.segments || [])[0] || {}).at || '07:30')}.` : 'It runs as new mail and files arrive.'} You can still change everything below.</span></div><button class="small" type="button" data-go="/mandates/${esc(made[0])}">Open it</button></div>`;
  html += '<div class="gd-steps">';
  if (k === 'day') {
    html += connStep('Your calendar', 'Read only: the appointments and their times. Nothing in your calendar is ever changed.');
    let prev = '';
    if (have) {
      let b = null;
      try { b = await get('/api/briefing?refresh=1'); } catch {}
      const t = x => x.all_day ? 'all day' : new Date(x.start * 1000).toLocaleTimeString(undefined, {hour: '2-digit', minute: '2-digit'});
      prev = b ? `<div class="gd-brief"><p class="overline">Your briefing, as it would look today</p>${b.summary ? `<p class="gd-sum">${esc(b.summary)}</p>` : ''}
        ${b.today.length ? `<ul class="gd-list">${b.today.map(x => `<li><b>${esc(t(x))}</b> ${esc(x.title)}<span class="k"> · ${esc(x.calendar_title || '')}</span></li>`).join('')}</ul>` : '<p class="k">No appointments today.</p>'}
        ${b.reminders.length ? `<p class="k">${b.reminders.length} reminder(s) too.</p>` : ''}</div>` : '<p class="k">The preview could not be made just now; the briefing still comes every morning.</p>';
    }
    html += step(2, 'What it would tell you', 'Made on this computer from your calendar and what waits for you.', have ? (made ? 'done' : 'now') : 'later', prev);
    const seg = made ? ((made[1].flow.segments || [])[0] || {}) : {};
    const notify = made ? (((seg.blocks || [])[0] || {}).settings || {}).notify !== false : true;
    html += step(3, 'When', 'The time it comes, and whether it tells you with a notification.', have ? (made ? 'done' : 'now') : 'later',
      `<div class="gd-when"><label class="k" for="gdtime">Every day at</label><input class="field" type="time" id="gdtime" value="${esc(seg.at || '07:30')}">
        <label class="opt" style="margin:0"><input type="checkbox" id="gdnotify" ${notify ? 'checked' : ''}><span>Tell me with a notification</span></label></div>
       <p class="acts" style="margin:14px 0 0"><button type="button" id="gdgo">${made ? 'Save' : 'Hand it over'}</button><span class="k">${made ? '' : 'Nothing runs before you hand it over.'}</span><span class="err" id="gdmsg"></span></p>`);
  }
  if (k === 'mail') {
    html += connStep('Your mail', 'The Mail app on this Mac, your Google account (Gmail), or an account through IMAP with an app password. Read only: nothing is sent, moved or deleted.');
    let what = '';
    if (have) {
      const s = await get('/api/onboarding').catch(() => null);
      const why = {invoice: 'To read amount, due date and IBAN.', person: 'To sum them up and draft replies. Needed for this.', automated: 'Rarely needed.'};
      const allowed = s ? s.text_kinds : null;
      what = `<p class="k" style="margin-top:0">Zetlyn tells mail apart by sender, subject and attachment names. Which kinds may it read in full?${allowed === null ? ' Not decided yet: it reads what its mandates need.' : ''}</p>` +
        (s ? s.kinds.map(x => { const yes = allowed !== null && allowed.includes(x.id);
          return `<div class="gd-kind"><div><b>${esc(x.label)}</b><span class="k">${esc(why[x.id] || '')}</span></div><span class="state" style="${yes ? 'color:var(--good);border-color:var(--good)' : ''}">${allowed === null ? 'not decided' : yes ? 'allowed' : 'not allowed'}</span><button class="small ${yes ? 'quiet' : ''}" type="button" data-gdkind="${esc(x.id)}" data-on="${yes ? '0' : '1'}">${yes ? 'Take back' : 'Allow'}</button></div>`; }).join('') : '');
      const app = on.find(x => x.type === 'macos-mail' && (x.accounts || []).length);
      if (app) {
        const m = await get('/api/onboarding/mail?' + new URLSearchParams({account: app.accounts[0].id, days: 14})).catch(() => null);
        if (m && m.ok) {
          const never = new Set(m.never);
          what += `<p class="overline" style="margin:18px 0 6px;color:var(--muted)">Never look at these</p><p class="k" style="margin:0 0 6px">Your bank, your doctor, a person: left out before anything else sees it. The most frequent senders of the last two weeks:</p>
            <div class="acts" style="margin:0">${m.top.map(t => `<button class="chip ${never.has(t.address) ? '' : 'quiet'}" type="button" data-gdnever="${esc(t.address)}" data-on="${never.has(t.address) ? '0' : '1'}" title="${esc(t.address)} · ${t.count} mail(s)">${never.has(t.address) ? '✕ ' : '+ '}${esc(t.name || t.address)}</button>`).join('')}
            ${m.never.filter(a => !m.top.some(t => t.address === a)).map(a => `<button class="chip" type="button" data-gdnever="${esc(a)}" data-on="0">✕ ${esc(a)}</button>`).join('')}</div>
            <p class="acts"><input class="field" id="gdnevernew" placeholder="an address, or @domain.com" style="max-width:280px"><button class="small quiet" type="button" id="gdneveradd">Never look at it</button></p>`;
        }
      }
    }
    html += step(2, 'What it may read', 'You decide by kind; every mail it opens is listed, with Forget.', have ? 'now' : 'later', what);
    html += step(3, 'Hand it over', 'It sorts each new mail, sums it up in one sentence, and drafts a reply where one is needed.', have ? (made ? 'done' : 'now') : 'later',
      made ? '<p class="k" style="margin:0">Handed over. Drafts appear on the mandate’s page and under Needs you; you copy what you want to send.</p>'
        : `${shut('person') ? kindNote('person', 'Mail from people', 'is') : ''}<p class="k" style="margin-top:0">Drafts stay inside Zetlyn: it never sends, and never writes into Mail (for a Google account you allowed to write, you can put a draft into Gmail yourself, with one press).</p><p class="acts" style="margin:12px 0 0"><button type="button" id="gdgo">Hand it over</button><span class="err" id="gdmsg"></span></p>`);
  }
  if (k === 'open') {
    html += connStep('Your mail', 'Your Google account (Gmail) or an account through IMAP. It reads new mail and your sent mail; nothing is sent, moved or deleted.');
    html += step(2, 'Hand it over', 'In each new mail it finds what is asked of you and what you wait for; in your sent mail, what you promised and what you answered. A mail that proves a matter done closes it, with the mail kept as evidence.', have ? (made ? 'done' : 'now') : 'later',
      made ? '<p class="k" style="margin:0">Handed over. Open matters are in Your world; follow-ups and what a mail closed appear under Needs you.</p>'
        : `<p class="k" style="margin-top:0">Follow-ups are prepared for you to send; Zetlyn never sends. You can always say a matter is done, or open it again.</p><p class="acts" style="margin:12px 0 0"><button type="button" id="gdgo">Hand it over</button><span class="err" id="gdmsg"></span></p>`);
  }
  if (k === 'bank') {
    const t = GUIDE_STATE.bank;
    const eur = a => new Intl.NumberFormat(undefined, {style: 'currency', currency: 'EUR'}).format(a);
    const money = (a, c) => `${a < 0 ? '−' : '+'}${new Intl.NumberFormat(undefined, {style: 'currency', currency: /^[A-Z]{3}$/.test(c || '') ? c : 'EUR'}).format(Math.abs(a))}`;
    const acct = a => a ? a.slice(0, 4) + ' … ' + a.slice(-4) : '';
    const tried = t ? (t.ok ? `<div class="gd-read"><p class="overline">What Zetlyn read from ${esc(GUIDE_STATE.bankFile)}</p>
        <p style="margin:0 0 8px"><b>${t.count} booking(s)</b>, ${esc(arDay(t.from))} to ${esc(arDay(t.to))}${t.account ? ` · account ${esc(acct(t.account))}` : ''} · ${t.format === 'csv' ? 'a CSV export, read by rule' : 'read by the local model, each booking checked against the text'}</p>
        <table class="gd-tab"><tbody>${t.bookings.map(b => `<tr><td>${esc(arDay(b.day))}</td><td>${esc(b.payee || b.purpose)}${b.sure === 'unsure' ? ` <span class="state" title="${esc(b.why)}">unsure</span>` : ''}</td><td style="text-align:right;white-space:nowrap">${esc(money(b.amount, b.currency))}</td></tr>`).join('')}</tbody></table>
        ${t.count > t.bookings.length ? `<p class="k">and ${t.count - t.bookings.length} more.</p>` : ''}${t.unsure ? `<p class="gd-doubt">${t.unsure} booking(s) are not in the text as written: they would be marked unsure.</p>` : ''}
        <p class="k">Nothing was kept.</p></div>` : `<p class="gd-doubt">${esc(t.note)}</p>`) : '';
    html += step(1, 'Try it with one statement', 'Choose a statement from this computer: a CSV export from your online banking, or a PDF. Zetlyn reads it the way it will read every statement, and keeps nothing.', made ? 'done' : 'now',
      `<p class="acts" style="margin:0"><label class="btn small" for="gdbank">Choose a statement…</label><input type="file" id="gdbank" accept=".csv,.txt,application/pdf,text/csv,image/*" hidden><span class="k" id="gdbankmsg"></span></p>${tried}`);
    const seg = made ? (((made[1].flow || {}).segments || [])[0] || {}) : {};
    html += step(2, 'Where your statements come in', 'A folder where you save them, or added on this page; or both.', made ? 'done' : 'now',
      made ? `<p class="k" style="margin:0">${seg.folder ? `New statements in <b>${esc(seg.folder)}</b> are read, those there before too.` : 'The statements you add on this page.'}</p>`
        : `<p style="margin:0"><label class="k" for="gdfolder">A folder (optional): its full path</label><input class="field" id="gdfolder" placeholder="/Users/you/Documents/Bank" style="max-width:520px" value="${esc(GUIDE_STATE.folder || '')}"></p><p class="k">Each statement in it is read once; Zetlyn never changes or moves a file. Without a folder, you add statements on this page.</p>`);
    html += step(3, 'Hand it over', 'Its bookings stay on this computer, in Personal, until you delete them.', made ? 'done' : 'now',
      made ? '<p class="k" style="margin:0">Handed over. Add statements below; month by month shows what came in and went out.</p>'
        : `<p class="k" style="margin-top:0">Read only: Zetlyn never logs into your bank, never pays and never moves money.</p><p class="acts" style="margin:12px 0 0"><button type="button" id="gdgo">Hand it over</button><span class="err" id="gdmsg"></span></p>`);
    if (made) {
      const [d, f] = await Promise.all([get('/api/bank').catch(() => ({statements: [], months: []})), get('/api/bank/findings').catch(() => ({bills: [], recurring: [], unusual: []}))]);
      html += `</div><h2 style="margin-top:28px">Your statements</h2>
        <div class="ar-drop" id="bkdrop"><div class="grow"><b>Add statements: CSV exports or PDFs</b><div class="k">Dropped here or chosen. Read on this computer; nothing leaves it.</div><div class="k" id="bkmsg"></div></div><label class="btn small" for="bkfiles">Choose files…</label><input type="file" id="bkfiles" multiple accept=".csv,.txt,application/pdf,text/csv,image/*" hidden></div>
        ${d.statements.length ? `<div class="ar-rows" style="margin-top:12px">${d.statements.map(x => `<div class="ar-row"><div class="what"><b>${esc(x.name)}</b><div class="k">${esc(arDay(x.from))} to ${esc(arDay(x.to))} · ${x.bookings} booking(s)${x.unsure ? ` · <span class="you">${x.unsure} unsure</span>` : ''}${x.account ? ' · account ' + esc(acct(x.account)) : ''} · ${x.format === 'csv' ? 'CSV' : 'PDF'}</div></div><div class="acts" style="margin:0"><button class="small quiet" data-bkdel="${esc(x.id)}">Delete</button></div></div>`).join('')}</div>
          <p class="acts"><button class="small quiet danger" id="bkdelall">Delete all statements</button></p>` : '<p class="k">No statement read yet.</p>'}
        ${f.unusual.length ? `<h2 style="margin-top:24px">Worth a look</h2><div class="ar-rows">${f.unusual.map(u => `<div class="ar-row"><div class="what"><b>${esc(u.title)}</b><div class="k">${esc(u.detail)}</div></div><div class="acts" style="margin:0"><button class="small" data-bkdecide="${esc(u.key)}" data-what="fine">That’s right</button></div></div>`).join('')}</div>` : ''}
        ${f.recurring.length ? `<h2 style="margin-top:24px">Recurring payments not in Your world</h2><p class="k" style="margin:0 0 8px">Subscriptions, insurances, contracts? Watched, they go to Your world, and My contracts reminds you before each can be ended.</p><div class="ar-rows">${f.recurring.map(r => `<div class="ar-row"><div class="what"><b>${esc(r.payee)}</b><div class="k">${eur(r.amount)} ${{monthly: 'every month', quarterly: 'every quarter', yearly: 'every year'}[r.period]}${r.before ? ` (before: ${eur(r.before)})` : ''} · ${r.count} times, last on ${esc(arDay(r.last))}</div></div><div class="acts" style="margin:0"><button class="small" data-bkwatch="${esc(r.key)}">Watch it</button><button class="small quiet" data-bkdecide="${esc(r.key)}" data-what="not_contract">Not a contract</button></div></div>`).join('')}</div>` : ''}
        ${f.bills.length ? `<h2 style="margin-top:24px">Your bills</h2><table class="gd-tab"><tbody>${f.bills.map(b => `<tr><td>${esc(b.sender || b.name)}</td><td style="text-align:right;white-space:nowrap">${eur(b.amount)}</td><td class="k">${b.due ? 'due ' + esc(arDay(b.due)) : ''}</td><td>${b.state === 'paid' ? `<span style="color:var(--good)">paid ${esc(arDay(b.paid.day))}</span> <span class="k">(by ${esc(b.paid.how)})</span>` : b.state === 'open' ? `<span class="you">not paid yet</span> <button class="small quiet" data-bkdecide="${esc(b.key)}" data-what="paid">Paid already</button>` : '<span class="k">not in your statements yet</span>'}</td></tr>`).join('')}</tbody></table><p class="k">Up to ${esc(arDay(f.covered_until))}, as far as your statements reach.</p>` : ''}
        ${d.months.length ? `<h2 style="margin-top:24px">Month by month</h2><table class="gd-tab bk-months"><thead><tr><th>Month</th><th style="text-align:right">In</th><th style="text-align:right">Out</th><th>Most money went to</th></tr></thead><tbody>${d.months.map(m => `<tr><td>${esc(new Date(m.month + '-15T12:00').toLocaleDateString(undefined, {month: 'long', year: 'numeric'}))}</td><td style="text-align:right;white-space:nowrap">${eur(m.in)}</td><td style="text-align:right;white-space:nowrap">${eur(m.out)}</td><td class="k">${m.payees.slice(0, 4).map(p => `${esc(p.payee)} ${eur(p.out)}`).join(' · ')}</td></tr>`).join('')}</tbody></table><p class="k">A booking in two statements that overlap counts once. No budgeting: just the numbers.</p>` : ''}<div>`;
    }
  }
  if (k === 'contracts') {
    html += connStep('Your mail', 'Your Google account (Gmail), Outlook, the Mail app or an account through IMAP. It reads new mail for renewals, price changes and confirmations; nothing is sent, moved or deleted.');
    let know = '';
    if (have) {
      const [w, st, sug] = await Promise.all([loadWorld().then(() => WORLD).catch(() => null), get('/api/archive').catch(() => ({})), get('/api/archive/suggestions').catch(() => ({dates: []}))]);
      const mine = w ? w.things.filter(t => t.kind === 'agreement' && !FINISHED.includes(t.state)) : [];
      const loops = new Map(((w || {}).loops || []).map(l => [l.id, l]));
      know = mine.length ? `<p class="k" style="margin-top:0">In Your world already (${mine.length}):</p><ul class="gd-list">${mine.slice(0, 8).map(t => { const l = loops.get(t.id); return `<li><a href="/world/${esc(t.id)}" data-go="/world/${esc(t.id)}"><b>${esc(t.name)}</b></a><span class="k"> · ${l && l.by ? 'last day to give notice ' + esc(arDay(l.by)) : t.due ? 'ends ' + esc(arDay(t.due)) : 'no end date yet'}${t.new ? ' · waits for your OK' : ''}</span></li>`; }).join('')}</ul>${mine.length > 8 ? `<p class="k"><a href="/world" data-go="/world">${mine.length - 8} more in Your world ›</a></p>` : ''}` : '<p class="k" style="margin-top:0">No contract in Your world yet.</p>';
      const dates = (sug.dates || []).slice(0, 5);
      know += st.agreed
        ? (dates.length ? `<p class="k" style="margin:14px 0 4px">Found in your mail archive, not watched yet:</p>${dates.map(d => `<div class="gd-kind"><div><b>${esc(d.title)}</b><span class="k">${d.deadline ? 'Last day for notice: ' + esc(arDay(d.deadline)) : d.next ? 'Next: ' + esc(arDay(d.next)) : 'No date found'}${d.notice ? ' · ' + esc(d.notice) + ' notice' : ''}</span></div><button class="small" type="button" data-ardo="${esc(d.key)}" data-arwhat="watch">Watch this</button></div>`).join('')}${(sug.dates || []).length > 5 ? `<p class="k"><a href="/archive" data-go="/archive">${sug.dates.length - 5} more found ›</a></p>` : ''}` : '')
        : `<p class="k" style="margin:14px 0 0"><a href="/archive" data-go="/archive">Let Zetlyn read your mail archive once</a>: the contracts you have had for years, with their notice dates. Only reading, on this computer.</p>`;
      const folder = made ? ((((made[1].flow || {}).segments || []).find(x => x.input === 'folder')) || {}).folder : '';
      know += made ? `<p class="k" style="margin:14px 0 0">${folder ? `Contract documents from <b>${esc(folder)}</b> are read too.` : 'No folder of contract documents.'}</p>`
        : `<p style="margin:14px 0 0"><label class="k" for="gdfolder">A folder with contract documents (optional): its full path</label><input class="field" id="gdfolder" placeholder="/Users/you/Documents/Contracts" style="max-width:520px" value="${esc(GUIDE_STATE.folder || '')}"></p><p class="k">Each document in it is read once, those there already too; Zetlyn never changes or moves a file.</p>`;
    }
    html += step(2, 'Your contracts', 'What Zetlyn knows already, what your archive found, and where your contract documents are.', have ? 'now' : 'later', know);
    html += step(3, 'Hand it over', 'Four weeks before the last day to give notice, it is on Today; one week before, a notification. Each time you decide: keep it, or end it.', have ? (made ? 'done' : 'now') : 'later',
      made ? '<p class="k" style="margin:0">Handed over. A contract found in a mail waits for your OK in Your world; reminders come to Today.</p>'
        : `${shut('automated') && shut('invoice') ? kindNote('automated', 'Newsletters and notifications', 'are') : ''}<p class="k" style="margin-top:0">To end a contract, Zetlyn drafts the notice letter for you to check and send yourself (or puts it into your Gmail drafts, where you allowed it). It never sends, cancels or signs anything.</p><p class="acts" style="margin:12px 0 0"><button type="button" id="gdgo">Hand it over</button><span class="err" id="gdmsg"></span></p>`);
  }
  if (k === 'bills') {
    const pick = `<div class="gd-src"><label class="opt"><input type="radio" name="gdsrc" value="mail" ${folderWay ? '' : 'checked'}><span><b>By mail</b><span class="k"> · PDFs attached to your mail</span></span></label>
      <label class="opt"><input type="radio" name="gdsrc" value="folder" ${folderWay ? 'checked' : ''}><span><b>In a folder</b><span class="k"> · e.g. where your scanner saves</span></span></label></div>`;
    html += folderWay
      ? step(1, 'Where your bills arrive', '', made && seg0.input === 'folder' ? 'done' : 'now', pick + `<p><label class="k" for="gdfolder">The folder’s full path</label><input class="field" id="gdfolder" placeholder="/Users/you/Documents/Scans" style="max-width:520px" value="${esc(GUIDE_STATE.folder || '')}"></p><p class="k">Each new file in it is read; Zetlyn never changes or moves it.</p>`)
      : connStep('Where your bills arrive', 'By mail: the mail connection (the same as for My mail).').replace('<div class="gd-body">', '<div class="gd-body">' + pick);
    const r = GUIDE_STATE.bill;
    const F = {sender: 'From', amount: 'Amount', due: 'Due', iban: 'IBAN', number: 'Number', date: 'Date', what: 'For'};
    const tried = r ? (r.ok ? `<div class="gd-read"><p class="overline">What Zetlyn read from ${esc(GUIDE_STATE.billFile)}${r.scanned ? ' (a scan)' : ''}</p>
        <dl>${Object.keys(F).filter(f => r.fields[f] != null && r.fields[f] !== '').map(f => `<dt>${F[f]}</dt><dd>${esc(f === 'amount' && typeof r.fields[f] === 'number' ? r.fields[f].toFixed(2) + (r.fields.currency ? ' ' + r.fields.currency : '') : String(r.fields[f]))}${sureMark((r.sources || {})[f])}${(r.sources || {})[f] && r.sources[f].passage ? `<div class="srcline"><q>${esc(r.sources[f].passage)}</q></div>` : ''}</dd>`).join('')}</dl>
        ${r.doubts.length ? `<p class="gd-doubt"><b>It would ask you:</b> ${r.doubts.map(esc).join(' · ')}</p>` : '<p class="k">Every value checked against the bill’s own text: no doubts.</p>'}
        <p class="k">Read in ${r.seconds.toFixed(1)} seconds on this computer. Nothing was kept.</p></div>` : `<p class="gd-doubt">${esc(r.note)}</p>`) : '';
    html += step(2, 'Try it with one bill', 'Choose a bill from this computer, a PDF or a photo. Zetlyn reads it out the way it will read every bill, and keeps nothing.', have ? 'now' : 'later',
      `<p class="acts" style="margin:0"><label class="btn small" for="gdbill">Choose a bill…</label><input type="file" id="gdbill" accept="application/pdf,image/*" hidden><span class="k" id="gdbillmsg"></span></p>${tried}`);
    html += step(3, 'Hand it over', 'Each new bill is read, checked and kept with its due date; due dates show in Your world and in your morning briefing.', have ? (made ? 'done' : 'now') : 'later',
      made ? '<p class="k" style="margin:0">Handed over. When a value is doubtful, it waits for you under Needs you.</p>'
        : `${!folderWay && shut('invoice') ? kindNote('invoice', 'Invoices', 'are') : ''}<p class="k" style="margin-top:0">${folderWay ? '' : 'The first time a sender sends a PDF, Zetlyn asks you whether to take it. '}It never pays.</p><p class="acts" style="margin:12px 0 0"><button type="button" id="gdgo">Hand it over</button><span class="err" id="gdmsg"></span></p>`);
  }
  html += '</div>';
  box.innerHTML = html;
  // A missing connection is made right here, with the same form as under Settings → Connections.
  if ($('gdform') && !on.length && !folderWay) { $('conndetail').innerHTML = ''; connPage(null, need, {box: $('gdform'), done: () => guidePage(k)}); }
  box.querySelectorAll('[name=gdsrc]').forEach(x => x.onchange = () => { GUIDE_STATE.source = x.value; GUIDE_STATE.picked = true; guidePage(k); });
  if ($('gdfolder')) $('gdfolder').oninput = () => { GUIDE_STATE.folder = $('gdfolder').value; };
  if ($('gdbill')) $('gdbill').onchange = async () => {
    const f = $('gdbill').files[0]; if (!f) return;
    $('gdbillmsg').textContent = `Reading ${f.name}…`;
    try {
      const r = await fetch('/api/bills/try', {method: 'POST', headers: {'Content-Type': f.type || 'application/octet-stream', 'X-Zetlyn': '1'}, body: f});
      if (!r.ok) throw new Error(await r.text());
      GUIDE_STATE.bill = await r.json(); GUIDE_STATE.billFile = f.name;
    } catch (e) { $('gdbillmsg').textContent = e.message; return; }
    guidePage(k);
  };
  if ($('gdbank')) $('gdbank').onchange = async () => {
    const f = $('gdbank').files[0]; if (!f) return;
    $('gdbankmsg').textContent = `Reading ${f.name}…`;
    try {
      const r = await fetch('/api/bank/try', {method: 'POST', headers: {'Content-Type': 'application/octet-stream', 'X-Zetlyn': '1', 'X-Name': encodeURIComponent(f.name)}, body: f});
      if (!r.ok) throw new Error(await r.text());
      GUIDE_STATE.bank = await r.json(); GUIDE_STATE.bankFile = f.name;
    } catch (e) { $('gdbankmsg').textContent = e.message; return; }
    guidePage(k);
  };
  if ($('bkdrop')) {
    const send = async files => {
      let n = 0;
      for (const f of files) {
        $('bkmsg').textContent = `Adding ${f.name}…`;
        try { const r = await fetch('/api/bank/drop', {method: 'POST', headers: {'Content-Type': 'application/octet-stream', 'X-Zetlyn': '1', 'X-Name': encodeURIComponent(f.name)}, body: f}); if (!r.ok) throw new Error(await r.text()); n++; }
        catch (e) { $('bkmsg').textContent = `${f.name}: ${e.message}`; return; }
      }
      $('bkmsg').textContent = `${n} added: reading…`;
      for (let i = 0; i < 40; i++) { await new Promise(r => setTimeout(r, 1500)); if (current.view !== 'start') return; const d = await get('/api/bank').catch(() => null); if (d && d.statements.length >= n) break; }
      guidePage(k);
    };
    $('bkfiles').onchange = () => send([...$('bkfiles').files]);
    const z = $('bkdrop');
    z.ondragover = e => { e.preventDefault(); z.classList.add('over'); };
    z.ondragleave = () => z.classList.remove('over');
    z.ondrop = e => { e.preventDefault(); z.classList.remove('over'); send([...e.dataTransfer.files]); };
  }
  box.querySelectorAll('[data-bkdel]').forEach(b => b.onclick = async () => { if (!confirm('Delete this statement’s bookings from Zetlyn? Your own file stays where it is.')) return; try { await post('/api/bank/' + b.dataset.bkdel + '/delete'); say('Deleted.'); } catch (e) { say(e.message); } guidePage(k); });
  if ($('bkdelall')) $('bkdelall').onclick = async () => { if (!confirm('Delete every statement’s bookings from Zetlyn? Your own files stay where they are.')) return; try { const r = await post('/api/bank/delete-all', {confirm: true}); say(`Deleted ${r.deleted} statement(s).`); } catch (e) { say(e.message); } guidePage(k); };
  if ($('gdgo')) $('gdgo').onclick = () => guideGo(k, made, o, on);
}
/// Dealing with companies (MILESTONE M4 4.2): prepare, check, send after your OK or print; followed.
const CASE = {open: null, odd: []};
async function casesPage(box) {
  let d;
  try { [d] = await Promise.all([get('/api/cases'), loadWorld()]); } catch (e) { box.innerHTML = '<p class="err">' + esc(e.message) + '</p>'; return; }
  if (current.view !== 'start' || box.dataset.guide !== 'cases') return;
  const asked = new URLSearchParams(location.search).get('c');
  if (asked) { CASE.open = asked; history.replaceState({}, '', '/start/cases'); }
  const contracts = WORLD.things.filter(t => t.kind === 'agreement' && !FINISHED.includes(t.state));
  const kindName = {cancel: 'Cancellation', claim: 'Complaint', enquiry: 'Enquiry'};
  const stateName = {prepared: 'prepared, not sent', sent: 'sent, waiting for the answer', posted: 'posted, waiting for the answer', done: 'done'};
  const c = d.cases.find(x => x.id === CASE.open);
  let html = `<p class="overline">Write to a company</p><h1 style="margin:4px 0 8px">${esc(GUIDES.cases.title)}</h1><p class="lead" style="margin-top:0;max-width:760px">${esc(GUIDES.cases.lead)}</p>`;
  if (c) {
    const open = c.state === 'prepared';
    html += `<p class="acts"><button class="small quiet" id="csback">← All letters</button></p><section class="ab-card"><p class="overline">${esc(kindName[c.kind] || c.kind)} · ${esc(c.company)} · ${esc(stateName[c.state] || c.state)}</p>
      ${CASE.odd.length && open ? `<p class="gd-doubt">The letter names ${CASE.odd.map(esc).join(', ')}, which is not in what you said: check it before it goes out.</p>` : ''}
      <p><label class="k" for="csto">To (their mail address)</label><input class="field" id="csto" value="${esc(c.to)}" ${open ? '' : 'readonly'} placeholder="kundenservice@example.com"></p>
      <p><label class="k" for="cssubj">Subject</label><input class="field" id="cssubj" value="${esc(c.subject)}" ${open ? '' : 'readonly'}></p>
      <p><label class="k" for="cstext">Letter</label><textarea class="field" id="cstext" rows="14" style="width:100%;font:inherit" ${open ? '' : 'readonly'}>${esc(c.text)}</textarea></p>
      ${open ? `<p style="display:flex;gap:8px;align-items:center;flex-wrap:wrap"><span class="k">Wait for the answer</span><select id="cswait" style="width:auto"><option value="7">7 days</option><option value="14" selected>14 days</option><option value="30">30 days</option></select><span class="k">then a reminder is ready for your OK</span></p>
        <p class="acts">${d.can_send ? '<button id="cssend">Send it now</button>' : '<span class="k">To send from here, allow writing for a Google connection (Settings → Connections).</span>'}<a class="btn small quiet" href="/api/cases/${esc(c.id)}/letter.pdf" download id="cspdf">Letter to print (PDF)</a><button class="small quiet" id="csposted">I posted it</button><button class="small quiet" id="csyourself">I sent it myself</button>${d.can_send ? '<button class="small quiet" id="csdraft">Gmail draft</button>' : ''}<button class="small quiet" id="cscopy">Copy</button><span class="err" id="csmsg"></span></p>
        <p class="k">Nothing goes out until you press Send. Zetlyn never signs: a printed letter you sign by hand.</p>`
        : `<p class="k">${c.thing ? `Your world waits for the answer: <a href="/world/${esc(c.thing)}" data-go="/world/${esc(c.thing)}">see it</a>.` : ''} ${c.state !== 'done' ? '<button class="small quiet" id="csdone">It is settled</button>' : ''}</p>`}</section>`;
    box.innerHTML = html;
    $('csback').onclick = () => { CASE.open = null; CASE.odd = []; casesPage(box); };
    const body = () => ({to: $('csto').value, subject: $('cssubj').value, text: $('cstext').value, wait_days: +($('cswait') || {value: 14}).value});
    const act = async (a, msg) => { try { await post('/api/cases/' + c.id + '/' + a, body()); say(msg); CASE.odd = []; casesPage(box); } catch (e) { $('csmsg').textContent = e.message; } };
    if ($('cssend')) $('cssend').onclick = () => { const b = body(); if (!confirm(`Send this mail now to ${b.to}?\n\n${b.subject}`)) return; act('send', 'Sent. Zetlyn waits for the answer.'); };
    if ($('csposted')) $('csposted').onclick = () => act('posted', 'Noted as posted. Zetlyn waits for the answer.');
    if ($('csyourself')) $('csyourself').onclick = () => act('yourself', 'Noted as sent. Zetlyn waits for the answer.');
    if ($('csdraft')) $('csdraft').onclick = () => act('gmail-draft', 'In your Gmail drafts, not sent.');
    if ($('cspdf')) $('cspdf').onclick = () => { post('/api/cases/' + c.id + '/save', body()).catch(() => {}); };
    if ($('cscopy')) $('cscopy').onclick = async () => { try { await navigator.clipboard.writeText($('cssubj').value + '\n\n' + $('cstext').value); say('Copied.'); } catch {} };
    if ($('csdone')) $('csdone').onclick = () => act('done', 'Settled.');
    return;
  }
  html += `<section class="ab-card"><h3 style="margin-top:0">A new letter</h3>
    <p><label class="k" for="cskind">What</label><select id="cskind"><option value="cancel">Cancel a contract</option><option value="claim">A complaint or claim (a refund, a wrong bill, a defect)</option><option value="enquiry">An enquiry (a question)</option></select></p>
    <p id="cscontractp"><label class="k" for="cscontract">Which contract</label><select id="cscontract">${contracts.map(t => `<option value="${esc(t.id)}">${esc(t.name)}</option>`).join('') || '<option value="">(none in Your world yet)</option>'}</select></p>
    <p id="cscompanyp" hidden><label class="k" for="cscompany">The company</label><input class="field" id="cscompany" placeholder="Made-up Shop GmbH"></p>
    <p><label class="k" for="csto2">Their mail address (optional)</label><input class="field" id="csto2" placeholder="kundenservice@example.com"></p>
    <p id="cswordsp" hidden><label class="k" for="cswords">In your words: what happened, what you want</label><textarea class="field" id="cswords" rows="4" style="width:100%;font:inherit" placeholder="I returned order 1234 on 2 December; the refund of 49,90 € has not come."></textarea></p>
    <p class="acts"><button id="csprep">Prepare the letter</button><span class="err" id="csprepmsg"></span></p></section>
    ${d.cases.length ? `<h2 style="margin-top:24px">Your letters</h2><div class="ar-rows">${d.cases.map(x => `<div class="ar-row" data-csopen="${esc(x.id)}" style="cursor:pointer"><div class="what"><b>${esc(kindName[x.kind] || x.kind)}: ${esc(x.company)}</b><div class="k">${esc(x.subject)} · ${esc(stateName[x.state] || x.state)}</div></div><span class="chev">›</span></div>`).join('')}</div>` : ''}`;
  box.innerHTML = html;
  const kindSel = () => { const k = $('cskind').value; $('cscontractp').hidden = k !== 'cancel'; $('cscompanyp').hidden = $('cswordsp').hidden = k === 'cancel'; };
  $('cskind').onchange = kindSel; kindSel();
  $('csprep').onclick = async () => {
    $('csprep').disabled = true; $('csprepmsg').textContent = '';
    try { const r = await post('/api/cases', {kind: $('cskind').value, contract: $('cscontract').value, company: $('cscompany').value, to: $('csto2').value, words: $('cswords').value}); CASE.open = r.case.id; CASE.odd = r.not_in_your_words || []; casesPage(box); }
    catch (e) { $('csprepmsg').textContent = e.message; $('csprep').disabled = false; }
  };
  box.onclick = e => { const o = e.target.closest('[data-csopen]'); if (o) { CASE.open = o.dataset.csopen; casesPage(box); } };
}
/// Websites under control (MILESTONE M4 4.1): your sites, logging in in Zetlyn's window, a try in
/// words with what happened step by step, and handing it over.
const WEBT = {report: {}, fill: {}, busy: null};
async function websitesPage(box) {
  let d;
  try { d = await get('/api/websites'); } catch (e) { box.innerHTML = '<p class="err">' + esc(e.message) + '</p>'; return; }
  if (current.view !== 'start' || box.dataset.guide !== 'websites') return;
  const outcome = {done: 'Done', stuck: 'It stopped', login: 'You need to log in', left: 'It left your site', limit: 'It stopped at its limit'};
  const report = id => {
    const r = WEBT.report[id]; if (!r) return '';
    return `<div class="gd-read"><p class="overline" style="${r.outcome === 'done' ? 'color:var(--good)' : ''}">${esc(outcome[r.outcome] || r.outcome)}</p><p style="margin:0 0 8px">${esc(r.note || '')}</p>
      ${r.files.length ? `<p class="k" style="margin:0">Downloaded (a try keeps nothing): ${r.files.map(f => esc(f.name)).join(', ')}</p>` : ''}
      ${r.values.length ? `<table class="gd-tab"><tbody>${r.values.map(v => `<tr><td>${esc(v.name)}</td><td><b>${esc(v.value)}</b>${v.sure === 'unsure' ? ' <span class="state">unsure</span>' : ''}</td></tr>`).join('')}</tbody></table>` : ''}
      <details style="margin-top:8px"><summary class="k">Step by step (${r.steps.length})</summary><ol class="k">${r.steps.map(s => `<li>${esc(s.action)} ${esc(s.what || '')} <span class="k">· ${esc((s.url || '').replace(/^https?:\/\//, ''))}</span>${s.refused ? ` <span class="you">not allowed: ${esc(s.refused)}</span>` : ''}${s.result ? ` → ${esc(s.result)}` : ''}</li>`).join('')}</ol></details></div>`;
  };
  const site = x => `<section class="ab-card" style="margin:12px 0"><div style="display:flex;gap:10px;align-items:baseline;flex-wrap:wrap"><h3 style="margin:0">${esc(x.name)}</h3><span class="k">${esc(x.host)}${x.login_opened ? ' · login window opened ' + esc(at(x.login_opened)) : ''}</span></div>
      <p class="acts" style="margin:8px 0"><button class="small" data-wslogin="${esc(x.id)}">Log in in Zetlyn's window</button><button class="small quiet" data-wsrm="${esc(x.id)}">Remove</button></p>
      <p style="margin:8px 0 0"><label class="k" for="wsgoal-${esc(x.id)}">What should Zetlyn do there?</label><input class="field" id="wsgoal-${esc(x.id)}" placeholder="Download the newest statement from the postbox" value="${esc((WEBT.report[x.id] || {}).goal || '')}"></p>
      <p class="acts" style="margin:8px 0 0"><button class="small" data-wstry="${esc(x.id)}" ${WEBT.busy ? 'disabled' : ''}>${WEBT.busy === x.id ? 'Trying…' : 'Try it now'}</button><select id="wsdays-${esc(x.id)}" style="width:auto"><option value="7">every week</option><option value="30" selected>every month</option></select><button class="small quiet" data-wsgo="${esc(x.id)}">Hand it over</button><span class="k">A try keeps nothing; handed over, what it downloads is read and kept like your bills.</span></p>
      ${report(x.id)}
      <p style="margin:14px 0 0"><label class="k" for="wsfill-${esc(x.id)}">Fill in a form there, with your words (you then press the site's Send yourself)</label><input class="field" id="wsfill-${esc(x.id)}" placeholder="Open Change my address and fill in: street Musterstraße 5, postcode 12345, city Berlin"></p>
      <p class="acts" style="margin:8px 0 0"><button class="small quiet" data-wsfill="${esc(x.id)}" ${WEBT.busy ? 'disabled' : ''}>${WEBT.busy === 'fill-' + x.id ? 'Filling…' : 'Fill it in Zetlyn\'s window'}</button><span class="k">Only your own words go in; never a password, payment, signature or a box to tick; Zetlyn never presses Send.</span></p>
      ${WEBT.fill[x.id] ? `<div class="gd-read"><p class="overline" style="${WEBT.fill[x.id].outcome === 'filled' ? 'color:var(--good)' : ''}">${esc(WEBT.fill[x.id].outcome === 'filled' ? 'Filled: it waits for you in Zetlyn\'s window' : outcome[WEBT.fill[x.id].outcome] || WEBT.fill[x.id].outcome)}</p><p style="margin:0 0 6px">${esc(WEBT.fill[x.id].note || '')}</p>${(WEBT.fill[x.id].filled || []).length ? `<table class="gd-tab"><tbody>${WEBT.fill[x.id].filled.map(f => `<tr><td>${esc(f.name)}</td><td><b>${esc(f.value)}</b></td></tr>`).join('')}</tbody></table>` : ''}</div>` : ''}</section>`;
  box.innerHTML = `<p class="overline">Websites</p><h1 style="margin:4px 0 8px">${esc(GUIDES.websites.title)}</h1><p class="lead" style="margin-top:0;max-width:760px">${esc(GUIDES.websites.lead)}</p>
    ${d.browser ? `<p class="k">Zetlyn uses its own window of ${esc(d.browser)} on this computer; your everyday browser is not touched.</p>` : '<p class="gd-doubt">No Chrome or Edge on this computer: install one, and Zetlyn uses its own window of it.</p>'}
    <section class="ab-card"><h3 style="margin-top:0">Add a site</h3><p class="acts" style="margin:0"><input class="field" id="wsname" placeholder="Name (e.g. My insurance)" style="max-width:220px"><input class="field" id="wsurl" placeholder="https://… (where you log in)" style="flex:1;min-width:260px"><button class="small" id="wsadd">Add</button><span class="err" id="wsmsg"></span></p>
      <p class="k" style="margin:8px 0 0">Zetlyn goes only to the sites in this list (and their own subdomains). Then log in once in Zetlyn's window: Zetlyn keeps the session the site gives, sealed on this computer, never your password.</p></section>
    ${d.sites.map(site).join('')}`;
  $('wsadd').onclick = async () => { try { await post('/api/websites', {name: $('wsname').value, url: $('wsurl').value}); say('Added. Now log in once in Zetlyn\'s window.'); websitesPage(box); } catch (e) { $('wsmsg').textContent = e.message; } };
  box.onclick = async e => {
    const t = e.target;
    try {
      if (t.dataset.wslogin) { await post('/api/websites/' + t.dataset.wslogin + '/login'); say('Zetlyn\'s window is open: log in there, then close it.'); return websitesPage(box); }
      if (t.dataset.wsrm) { if (!confirm('Remove this site? Zetlyn forgets its session and goes there no more.')) return; await post('/api/websites/' + t.dataset.wsrm + '/remove'); return websitesPage(box); }
      if (t.dataset.wstry) {
        const id = t.dataset.wstry, goal = $('wsgoal-' + id).value.trim();
        if (!goal) { say('Say in words what Zetlyn should do there.'); return; }
        WEBT.busy = id; websitesPage(box);
        try { const r = await post('/api/websites/' + id + '/try', {goal}); WEBT.report[id] = {...r, goal}; } catch (err) { say(err.message); }
        WEBT.busy = null; return websitesPage(box);
      }
      if (t.dataset.wsfill) {
        const id = t.dataset.wsfill, goal = $('wsfill-' + id).value.trim();
        if (!goal) { say('Say which form and what to fill in.'); return; }
        WEBT.busy = 'fill-' + id; websitesPage(box);
        try { WEBT.fill[id] = await post('/api/websites/' + id + '/fill', {goal}); } catch (err) { say(err.message); }
        WEBT.busy = null; return websitesPage(box);
      }
      if (t.dataset.wsgo) {
        const id = t.dataset.wsgo, goal = $('wsgoal-' + id).value.trim();
        if (!goal) { say('Say in words what Zetlyn should do there.'); return; }
        const r = await post('/api/websites/' + id + '/hand-over', {goal, days: +$('wsdays-' + id).value});
        say('Handed over.'); go('/mandates/' + encodeURIComponent(r.id));
      }
    } catch (err) { say(err.message); }
  };
}
/// Shared matters (MILESTONE M3 3.2): yours and those you joined; one opened at a time.
const SHARED = {open: null, editing: null};
async function sharedPage(box) {
  let l;
  try { l = await get('/api/shared'); } catch (e) { box.innerHTML = '<p class="err">' + esc(e.message) + '</p>'; return; }
  if (current.view !== 'start' || box.dataset.guide !== 'shared') return;
  const asked = new URLSearchParams(location.search).get('m');
  if (asked && !SHARED.open && l.matters.some(x => x.id === asked)) { SHARED.open = asked; history.replaceState({}, '', '/start/shared'); }
  const name = localStorage.getItem('zmeetfrom') || '';
  const areaSel = id => Object.keys(AREAS).length > 1 ? `<select id="${id}">${Object.entries(AREAS).map(([aid, a]) => `<option value="${esc(aid)}">${esc(a.name)}</option>`).join('')}</select>` : '';
  let html = `<p class="overline">Shared matters</p><h1 style="margin:4px 0 8px">${esc(GUIDES.shared.title)}</h1><p class="lead" style="margin-top:0;max-width:760px">${esc(GUIDES.shared.lead)}</p>`;
  if (SHARED.open) {
    let m;
    try { m = await get('/api/shared/' + SHARED.open); } catch (e) { SHARED.open = null; return sharedPage(box); }
    const ed = t => SHARED.editing === t.id;
    const f = t => t.fields || {};
    const soon = d => d && d <= new Date(Date.now() + 3 * 86400e3).toISOString().slice(0, 10);
    const acts = t => `<button class="small quiet" data-shedit="${esc(t.id)}">change</button><button class="small quiet" data-shdel="${esc(t.id)}" data-kind="${esc(t.kind)}">remove</button>`;
    const form = (t, kind) => {
      const v = t ? f(t) : {};
      const id = t ? t.id : '';
      if (kind === 'date') return `<div class="add-row" data-shform="${esc(id)}" data-kind="date"><input class="field" name="title" placeholder="What (e.g. Removal van)" value="${esc(v.title || '')}"><input class="field" type="date" name="day" value="${esc(v.day || '')}" style="max-width:170px"><input class="field" type="time" name="time" value="${esc(v.time || '')}" style="max-width:120px"><button class="small" data-shsave="1">${t ? 'Save' : 'Add'}</button>${t ? '<button class="small quiet" data-shcancel="1">Cancel</button>' : ''}</div>`;
      if (kind === 'task') return `<div class="add-row" data-shform="${esc(id)}" data-kind="task" data-done="${v.done ? 1 : 0}"><input class="field" name="title" placeholder="What needs doing" value="${esc(v.title || '')}"><input class="field" name="who" placeholder="who" value="${esc(t ? v.who || '' : m.name)}" style="max-width:140px"><input class="field" type="date" name="due" value="${esc(v.due || '')}" style="max-width:170px"><button class="small" data-shsave="1">${t ? 'Save' : 'Add'}</button>${t ? '<button class="small quiet" data-shcancel="1">Cancel</button>' : ''}</div>`;
      return `<div class="add-row" data-shform="${esc(id)}" data-kind="note"><textarea class="field" name="text" rows="2" placeholder="A note for everyone" style="flex:1">${esc(v.text || '')}</textarea><button class="small" data-shsave="1">${t ? 'Save' : 'Add'}</button>${t ? '<button class="small quiet" data-shcancel="1">Cancel</button>' : ''}</div>`;
    };
    const dates = m.things.filter(t => t.kind === 'date').sort((a, b) => (f(a).day + (f(a).time || '')).localeCompare(f(b).day + (f(b).time || '')));
    const tasks = m.things.filter(t => t.kind === 'task').sort((a, b) => (f(a).done - f(b).done) || (f(a).due || '9').localeCompare(f(b).due || '9'));
    const notes = m.things.filter(t => t.kind === 'note').sort((a, b) => b.at - a.at);
    const docs = m.things.filter(t => t.kind === 'doc').sort((a, b) => b.at - a.at);
    const size = n => n > 1048576 ? (n / 1048576).toFixed(1) + ' MB' : Math.max(1, Math.round(n / 1024)) + ' KB';
    const row = (t, body) => ed(t) ? form(t, t.kind) : `<div class="ar-row" style="${!f(t).done && soon(f(t).day || f(t).due) ? 'border-left:3px solid var(--signal)' : ''}">${body}<div class="acts" style="margin:0">${acts(t)}</div></div>`;
    const what = e => { let b = {}; try { b = JSON.parse(e.body); } catch {} return e.kind === 'title' ? `named it “${b.text}”` : `${e.del ? 'removed' : e.kind === 'doc' ? 'added' : 'set'} ${e.kind === 'task' ? 'the task' : e.kind === 'date' ? 'the date' : e.kind === 'doc' ? 'a document' : 'a note'}${b.title || b.text || b.name ? ' “' + String(b.title || b.text || b.name).slice(0, 60) + '”' : ''}${e.kind === 'task' && b.done ? ' (done)' : ''}`; };
    html += `<p class="acts"><button class="small quiet" id="shback">← All shared matters</button></p>
      <div class="ab-card"><div style="display:flex;gap:10px;align-items:baseline;flex-wrap:wrap"><h2 style="margin:0">${esc(m.title || 'Untitled')}</h2><span class="k">you are ${esc(m.name)} · ${esc(areaName(m.area))}${m.maker ? ' · you made it' : ''}</span></div>
      <p class="k" style="margin:8px 0 4px">The link: everyone who has it can read and change everything. Share it only with the people it is for.</p>
      <p class="acts" style="margin:0"><input class="field" readonly value="${esc(m.link)}" style="flex:1;min-width:280px" id="shlink"><button class="small" id="shcopy">Copy the link</button><a class="btn small quiet" href="mailto:?subject=${encodeURIComponent(m.title)}&body=${encodeURIComponent('Our shared list for ' + m.title + ': ' + m.link)}">Open in my mail app</a></p>
      ${m.refused ? `<p class="gd-doubt">${m.refused} change(s) not taken: their signature does not hold.</p>` : ''}
      <h3 style="margin:18px 0 6px">Dates</h3>${dates.map(t => row(t, `<div class="what"><b>${esc(f(t).title)}</b><div class="k">${esc(arDay(f(t).day))}${f(t).time ? ' ' + esc(f(t).time) : ''} · ${esc(t.by)}</div></div>`)).join('') || '<p class="k">None yet.</p>'}${form(null, 'date')}
      <h3 style="margin:18px 0 6px">Tasks</h3>${tasks.map(t => row(t, `<label class="what" style="display:flex;gap:10px;align-items:center"><input type="checkbox" data-shdone="${esc(t.id)}" ${f(t).done ? 'checked' : ''}><span><span style="${f(t).done ? 'text-decoration:line-through;color:var(--muted)' : ''}">${esc(f(t).title)}</span><div class="k">${f(t).who ? esc(f(t).who) : 'anyone'}${f(t).due ? ' · by ' + esc(arDay(f(t).due)) : ''}</div></span></label>`)).join('') || '<p class="k">None yet.</p>'}${form(null, 'task')}
      <h3 style="margin:18px 0 6px">Notes</h3>${notes.map(t => row(t, `<div class="what"><span>${esc(f(t).text)}</span><div class="k">${esc(t.by)}</div></div>`)).join('') || '<p class="k">None yet.</p>'}${form(null, 'note')}
      <h3 style="margin:18px 0 6px">Documents</h3>${docs.map(t => `<div class="ar-row"><div class="what"><b>${esc(f(t).name)}</b><div class="k">${esc(size(f(t).size || 0))} · ${esc(t.by)}</div></div><div class="acts" style="margin:0"><a class="btn small quiet" href="/api/shared/${esc(m.id)}/doc/${esc(t.id)}" download>Download</a><button class="small quiet" data-shdocdel="${esc(t.id)}">remove</button></div></div>`).join('') || '<p class="k">None yet.</p>'}
      <p class="acts" style="margin:6px 0"><label class="btn small quiet" for="shdoc">Add a document…</label><input type="file" id="shdoc" hidden><span class="k" id="shdocmsg">Encrypted here before it leaves this computer; at most 10 MB.</span></p>
      <h3 style="margin:18px 0 6px">Changes</h3><div class="k">${(m.log || []).map(e => `<div>${esc(new Date(e.at).toLocaleString())} · <b>${esc(e.mine ? 'you' : e.by)}</b> ${esc(what(e))}</div>`).join('')}</div>
      <div id="shinvite"></div>
      <p class="acts" style="margin-top:16px"><button class="small quiet danger" id="shremove">${m.maker ? 'Delete it for everyone' : 'Leave it'}</button></p></div>`;
    box.innerHTML = html;
    $('shback').onclick = () => { SHARED.open = null; SHARED.editing = null; sharedPage(box); };
    get('/api/agents').then(a => {
      const cs = (a.contacts || []).filter(c => !c.revoked && c.relationship !== 'stranger');
      if (!cs.length || !$('shinvite')) return;
      $('shinvite').innerHTML = `<h3 style="margin:18px 0 6px">Invite someone whose agent you are connected to</h3><p class="acts" style="margin:0"><select id="shic">${cs.map(c => `<option value="${esc(c.id)}">${esc(c.name)}</option>`).join('')}</select><button class="small quiet" id="shigo">Invite through their agent</button><span class="k">They join with their own click; nothing else of yours goes with it.</span></p>`;
      $('shigo').onclick = async () => { try { await post('/api/shared/' + m.id + '/invite', {contact: $('shic').value}); say('Invited: their agent shows it to them.'); } catch (err) { say(err.message); } };
    }).catch(() => {});
    $('shcopy').onclick = async () => { try { await navigator.clipboard.writeText(m.link); say('Copied.'); } catch { $('shlink').select(); } };
    $('shremove').onclick = async () => { if (!confirm(m.maker ? 'Delete this matter for everyone? The link then shows nothing.' : 'Leave this matter? Your copy here is removed; the others keep theirs.')) return; try { await post('/api/shared/' + m.id + '/remove'); say(m.maker ? 'Deleted for everyone.' : 'Left.'); } catch (e) { say(e.message); } SHARED.open = null; sharedPage(box); };
    box.onclick = async e => {
      const t = e.target;
      try {
        if (t.dataset.shedit) { SHARED.editing = t.dataset.shedit; return sharedPage(box); }
        if (t.dataset.shdocdel) { if (!confirm('Remove this document for everyone?')) return; await post('/api/shared/' + m.id + '/doc/' + t.dataset.shdocdel + '/remove'); return sharedPage(box); }
        if (t.dataset.shcancel) { SHARED.editing = null; return sharedPage(box); }
        if (t.dataset.shdel) { if (!confirm('Remove it for everyone?')) return; await post('/api/shared/' + m.id + '/change', {item: t.dataset.shdel, kind: t.dataset.kind, del: true}); return sharedPage(box); }
        if (t.dataset.shsave) {
          const fm = t.closest('[data-shform]'), v = n => (fm.querySelector(`[name=${n}]`) || {}).value || '';
          const kind = fm.dataset.kind;
          const set = kind === 'date' ? {title: v('title'), day: v('day'), time: v('time')} : kind === 'task' ? {title: v('title'), who: v('who'), due: v('due'), done: fm.dataset.done === '1'} : {text: v('text')};
          await post('/api/shared/' + m.id + '/change', {item: fm.dataset.shform, kind, set});
          SHARED.editing = null; return sharedPage(box);
        }
      } catch (err) { say(err.message); }
    };
    box.onchange = async e => {
      if (e.target.id === 'shdoc') {
        const file = e.target.files[0]; if (!file) return;
        $('shdocmsg').textContent = 'Encrypting and adding ' + file.name + '…';
        try {
          const r = await fetch('/api/shared/' + m.id + '/doc', {method: 'POST', headers: {'Content-Type': file.type || 'application/octet-stream', 'X-Zetlyn': '1', 'X-Name': encodeURIComponent(file.name)}, body: file});
          if (!r.ok) throw new Error(await r.text());
          say('Added for everyone in it.');
        } catch (err) { $('shdocmsg').textContent = err.message; return; }
        return sharedPage(box);
      }
      const d = e.target.dataset.shdone; if (!d) return;
      const t = m.things.find(x => x.id === d);
      try { await post('/api/shared/' + m.id + '/change', {item: d, kind: 'task', set: {...t.fields, done: e.target.checked}}); } catch (err) { say(err.message); }
      sharedPage(box);
    };
    return;
  }
  html += `<div class="ladder3" style="grid-template-columns:repeat(2,minmax(0,1fr));gap:14px">
      <section class="ab-card"><h3 style="margin-top:0">A new shared matter</h3><p><label class="k" for="shtitle">What it is</label><input class="field" id="shtitle" maxlength="120" placeholder="Moving house"></p>
        <p><label class="k" for="shname">Your name in it</label><input class="field" id="shname" maxlength="40" value="${esc(name)}"></p>${areaSel('sharea') ? `<p><label class="k" for="sharea">Area of life</label>${areaSel('sharea')}</p>` : ''}
        <p class="acts"><button id="shnew">Make it</button><span class="err" id="shnewmsg"></span></p></section>
      <section class="ab-card"><h3 style="margin-top:0">Join one</h3><p class="k" style="margin-top:0">Someone sent you a link to a shared matter: your Zetlyn keeps a copy and shows you what changes.</p><p><label class="k" for="shjoin">The link</label><input class="field" id="shjoin" placeholder="https://zetlyn.com/s/#…"></p>
        <p><label class="k" for="shjname">Your name in it</label><input class="field" id="shjname" maxlength="40" value="${esc(name)}"></p>${areaSel('shjarea') ? `<p><label class="k" for="shjarea">Area of life</label>${areaSel('shjarea')}</p>` : ''}
        <p class="acts"><button class="quiet" id="shjoingo">Join</button><span class="err" id="shjoinmsg"></span></p></section></div>
    ${l.matters.length ? `<h2 style="margin-top:26px">Yours</h2><div class="ar-rows">${l.matters.map(m => `<div class="ar-row" data-shopen="${esc(m.id)}" style="cursor:pointer"><div class="what"><b>${esc(m.title || 'Untitled')}</b><div class="k">${m.things.filter(t => t.kind === 'task' && !t.fields.done).length} open task(s) · ${m.things.filter(t => t.kind === 'date').length} date(s) · ${esc(areaName(m.area))}${m.new ? ` · <span class="you">${m.new} new change(s)</span>` : ''}</div></div><span class="chev">›</span></div>`).join('')}</div>` : ''}`;
  box.innerHTML = html;
  box.onclick = e => { const o = e.target.closest('[data-shopen]'); if (o) { SHARED.open = o.dataset.shopen; sharedPage(box); } };
  box.onchange = null;
  $('shnew').onclick = async () => { try { localStorage.setItem('zmeetfrom', $('shname').value.trim()); const m = await post('/api/shared', {title: $('shtitle').value, name: $('shname').value, area: $('sharea') ? $('sharea').value : ''}); SHARED.open = m.id; say('Made: share the link with the people it is for.'); sharedPage(box); } catch (e) { $('shnewmsg').textContent = e.message; } };
  $('shjoingo').onclick = async () => { try { const m = await post('/api/shared/join', {link: $('shjoin').value, name: $('shjname').value, area: $('shjarea') ? $('shjarea').value : ''}); SHARED.open = m.id; say('Joined.'); sharedPage(box); } catch (e) { $('shjoinmsg').textContent = e.message; } };
}
/// Finding a time (MILESTONE M3 3.1): a new invitation from your free times, the link and the text to
/// send yourself, and each invitation with its answers; you fix the time.
const MEET = {made: null, extra: []};
async function meetPage(box) {
  let l, sug;
  try { [l, sug] = await Promise.all([get('/api/meet'), get('/api/meet/suggest?days=14')]); } catch (e) { box.innerHTML = '<p class="err">' + esc(e.message) + '</p>'; return; }
  if (current.view !== 'start' || box.dataset.guide !== 'meet') return;
  await googleWriters().then(g => { GW = g; }).catch(() => {});
  const from = localStorage.getItem('zmeetfrom') || '';
  const slotRow = (s, i, on) => `<label class="opt" style="display:flex;margin:4px 0"><input type="checkbox" data-mslot="${s.start}-${s.end}" ${on ? 'checked' : ''}><span>${esc(s.when)}</span></label>`;
  const extra = MEET.extra.map(s => slotRow(s, 0, true)).join('');
  const made = MEET.made ? `<div class="ab-card gd-made" style="display:block"><p class="overline" style="color:var(--good)">The link is ready</p>
      <p class="k" style="margin:4px 0 8px">Send it yourself: Zetlyn never sends it. Everyone who opens it can answer; the times and answers are encrypted, the relay sees neither.</p>
      <textarea class="field" id="mtext" rows="4" style="width:100%;font:inherit">${esc(MEET.made.text)}</textarea>
      <p class="acts" style="margin:8px 0 0"><button class="small" id="mcopy">Copy the text</button><a class="btn small quiet" href="mailto:?subject=${encodeURIComponent('When suits you?')}&body=${encodeURIComponent(MEET.made.text)}">Open in my mail app</a>${GW.mail.length ? `<input class="field" id="mgto" placeholder="their address, for a Gmail draft" style="max-width:260px"><button class="small quiet" id="mgmail" data-id="${esc(MEET.made.id)}">Put into Gmail drafts</button>` : ''}<span class="k" id="mmsg"></span></p></div>` : '';
  const form = `<section class="ab-card gd-step now"><div class="gd-head"><span class="gd-n">+</span><div><h3>A new invitation</h3><p>Only the times you pick, the title and your first name are in it; never your calendar.</p></div></div><div class="gd-body">
      <p style="margin:0"><label class="k" for="mtitle">What for</label><input class="field" id="mtitle" maxlength="120" placeholder="Dinner at ours"></p>
      <p style="display:flex;gap:10px;flex-wrap:wrap"><span style="flex:1;min-width:200px"><label class="k" for="mfrom">Your first name</label><input class="field" id="mfrom" maxlength="40" value="${esc(from)}"></span><span style="width:200px"><label class="k" for="mexpect">How many you invite (optional)</label><input class="field" id="mexpect" type="number" min="0" max="50" placeholder="e.g. 3"></span></p>
      <p style="margin:0"><label class="k" for="mnote">A note for them (optional)</label><input class="field" id="mnote" maxlength="400"></p>
      <p class="k" style="margin:14px 0 4px">${sug.calendar ? 'Free in your calendars in the next two weeks (busy times only). Tick the ones to offer:' : 'Zetlyn cannot see a calendar: add the times yourself.'}</p>
      <div id="mslots">${sug.slots.map((s, i) => slotRow(s, i, i < 4)).join('')}${extra}</div>
      <p style="display:flex;gap:8px;flex-wrap:wrap;align-items:end;margin:8px 0 0"><span><label class="k" for="mday">Another time: day</label><input class="field" type="date" id="mday" style="max-width:170px"></span><span><label class="k" for="mh1">from</label><input class="field" type="time" id="mh1" value="18:00" style="max-width:120px"></span><span><label class="k" for="mh2">to</label><input class="field" type="time" id="mh2" value="20:00" style="max-width:120px"></span><button class="small quiet" id="madd" type="button">Add</button></p>
      <p class="acts" style="margin:14px 0 0"><button id="mgo" type="button">Make the link</button><span class="err" id="merr"></span></p></div></section>`;
  const state = {open: 'open', agreed: 'agreed', cancelled: 'does not take place', withdrawn: 'withdrawn'};
  const card = i => {
    const names = idx => i.answers.filter(a => a.yes.includes(idx)).map(a => a.name);
    const rows = i.slots.map((s, idx) => `<tr${i.chosen === idx ? ' style="background:var(--wash)"' : ''}><td>${esc(s.when)}${i.best === idx && i.state === 'open' ? ' <span class="state">best so far</span>' : ''}${i.chosen === idx ? ' <span class="state" style="color:var(--good);border-color:var(--good)">agreed</span>' : ''}</td><td style="white-space:nowrap">${s.yes} of ${i.answers.length}</td><td class="k">${esc(names(idx).join(', '))}</td><td>${i.state === 'open' && i.answers.length ? `<button class="small ${i.best === idx ? '' : 'quiet'}" data-mfix="${esc(i.id)}" data-slot="${idx}">Fix this time</button>` : ''}</td></tr>`).join('');
    const notes = i.answers.filter(a => a.note || !a.yes.length).map(a => `<li><b>${esc(a.name)}</b>${a.yes.length ? '' : ' · none of the times suits'}${a.note ? ': ' + esc(a.note) : ''}</li>`).join('');
    return `<section class="ab-card" style="margin:12px 0"><div style="display:flex;gap:12px;align-items:baseline;flex-wrap:wrap"><h3 style="margin:0">${esc(i.title)}</h3><span class="state">${esc(state[i.state] || i.state)}</span><span class="k">${i.answers.length} answer(s)${i.expect ? ' of ' + i.expect : ''} · made ${esc(at(i.created))}</span></div>
      <table class="gd-tab" style="margin-top:8px"><tbody>${rows}</tbody></table>${notes ? `<ul class="gd-list">${notes}</ul>` : ''}
      ${i.state === 'agreed' ? `<p class="k" style="margin:10px 0 4px">The page shows the agreed time to everyone who opens the link. Your text to send:</p><textarea class="field" rows="3" style="width:100%;font:inherit" data-mtext="${esc(i.id)}">${esc(i.confirmation)}</textarea>` : ''}
      <p class="acts" style="margin:10px 0 0">${i.state === 'open' ? `<button class="small quiet" data-mtake="${esc(i.id)}">Look for answers now</button><button class="small quiet" data-mcopyl="${esc(i.text)}">Copy the invitation text</button><button class="small quiet" data-mcancel="${esc(i.id)}">It does not take place</button><button class="small quiet" data-mwd="${esc(i.id)}">Withdraw</button>` : ''}${i.state === 'agreed' ? `<button class="small quiet" data-mcopyl="${esc(i.confirmation)}">Copy the text</button>${GW.cal.length ? `<button class="small quiet" data-addcal="1" data-title="${esc(i.title)}" data-day="${esc(new Date(i.slots[i.chosen].start * 1000).toISOString().slice(0, 10))}">Add to Google Calendar</button>` : ''}` : ''}</p></section>`;
  };
  box.innerHTML = `<p class="overline">Find a time</p><h1 style="margin:4px 0 8px">${esc(GUIDES.meet.title)}</h1><p class="lead" style="margin-top:0;max-width:720px">${esc(GUIDES.meet.lead)}</p>${made}${form}
    ${l.invitations.length ? `<h2 style="margin-top:28px">Your invitations</h2>${l.invitations.map(card).join('')}` : ''}`;
  for (const i of l.invitations.filter(x => x.new > 0)) post('/api/meet/' + i.id + '/seen').catch(() => {});
  $('madd').onclick = () => {
    const d = $('mday').value, h1 = $('mh1').value, h2 = $('mh2').value;
    if (!d || !h1 || !h2) { $('merr').textContent = 'A day and both times, please.'; return; }
    const st = Math.floor(new Date(d + 'T' + h1).getTime() / 1000), en = Math.floor(new Date(d + 'T' + h2).getTime() / 1000);
    if (en <= st) { $('merr').textContent = 'The end comes after the start.'; return; }
    const keep = {title: $('mtitle').value, from: $('mfrom').value, note: $('mnote').value, expect: $('mexpect').value, ticked: [...box.querySelectorAll('[data-mslot]')].map(x => [x.dataset.mslot, x.checked])};
    MEET.extra.push({start: st, end: en, when: new Date(st * 1000).toLocaleString(undefined, {weekday: 'long', day: 'numeric', month: 'long', hour: '2-digit', minute: '2-digit'}) + '–' + h2});
    meetPage(box).then(() => { $('mtitle').value = keep.title; $('mfrom').value = keep.from; $('mnote').value = keep.note; $('mexpect').value = keep.expect; keep.ticked.forEach(([k, on]) => { const x = box.querySelector(`[data-mslot="${k}"]`); if (x) x.checked = on; }); });
  };
  $('mgo').onclick = async () => {
    const slots = [...box.querySelectorAll('[data-mslot]:checked')].map(x => { const [start, end] = x.dataset.mslot.split('-').map(Number); return {start, end}; });
    $('mgo').disabled = true; $('merr').textContent = '';
    try {
      localStorage.setItem('zmeetfrom', $('mfrom').value.trim());
      const r = await post('/api/meet', {title: $('mtitle').value, from: $('mfrom').value, note: $('mnote').value, slots, expect: +$('mexpect').value || 0, days: 14});
      MEET.made = r; MEET.extra = [];
      say('The link is ready: send it yourself.');
      meetPage(box);
    } catch (e) { $('merr').textContent = e.message; $('mgo').disabled = false; }
  };
  if ($('mcopy')) $('mcopy').onclick = async () => { try { await navigator.clipboard.writeText($('mtext').value); $('mmsg').textContent = 'Copied.'; } catch { $('mtext').select(); } };
  if ($('mgmail')) $('mgmail').onclick = async () => { try { const r = await post('/api/meet/' + $('mgmail').dataset.id + '/gmail', {to: $('mgto').value, what: 'invite'}); $('mmsg').innerHTML = `In your Gmail drafts, not sent. <a href="${esc(r.link)}" target="_blank" rel="noopener noreferrer">Open Gmail ↗</a>`; } catch (e) { $('mmsg').textContent = e.message; } };
  box.onclick = async e => {
    const t = e.target.closest('[data-mfix],[data-mtake],[data-mcancel],[data-mwd],[data-mcopyl]'); if (!t) return;
    try {
      if (t.dataset.mcopyl) { await navigator.clipboard.writeText(t.dataset.mcopyl).catch(() => {}); say('Copied.'); return; }
      if (t.dataset.mfix) { const r = await post('/api/meet/' + t.dataset.mfix + '/confirm', {slot: +t.dataset.slot}); say('Fixed: the page shows it now. Send your text, below.'); void r; }
      if (t.dataset.mtake) { const r = await post('/api/meet/' + t.dataset.mtake + '/take'); say(r.new ? `${r.new} new answer(s).` : 'No new answers yet.'); }
      if (t.dataset.mcancel) { if (!confirm('It does not take place? The page says so to everyone who opens it.')) return; await post('/api/meet/' + t.dataset.mcancel + '/cancel', {note: ''}); say('The page says it does not take place.'); }
      if (t.dataset.mwd) { if (!confirm('Withdraw it? The link then shows nothing any more.')) return; await post('/api/meet/' + t.dataset.mwd + '/withdraw'); say('Withdrawn.'); }
    } catch (err) { say(err.message); }
    meetPage(box);
  };
}
/// Hands the guide's mandate over (or saves the briefing's time), in the area of its connection.
async function guideGo(k, made, o, on) {
  const b = $('gdgo'); b.disabled = true; $('gdmsg').textContent = '';
  const area = (on[0] || {}).area || 'default';
  try {
    let id = made && made[0];
    if (k === 'day') {
      const at = $('gdtime').value || '07:30';
      if (!/^\d\d:\d\d$/.test(at)) throw new Error('Give a time like 07:30.');
      if (!id) id = (await post('/api/mandates', {name: 'Morning briefing', kind: 'ongoing', goal: EXAMPLES.find(x => x.template === 'briefing').goal, needs: [], template: 'briefing', area})).id;
      const m = (await get('/api/overview')).mandates[id];
      const f = m.flow; f.segments[0].at = at; f.segments[0].blocks[0].settings = {...f.segments[0].blocks[0].settings, notify: $('gdnotify').checked};
      await post(`/api/mandates/${encodeURIComponent(id)}/flow/set`, f);
      say(made ? `Saved: every day at ${at}.` : `Handed over: your briefing comes every day at ${at}.`);
    }
    if (k === 'mail') {
      id = (await post('/api/mandates', {name: 'My mail', kind: 'ongoing', goal: 'My mail is sorted and each one summed up; replies are drafted for me to check. Nothing is sent.', needs: ['mail'], template: 'inbox', area})).id;
      say('Handed over: Zetlyn sorts your new mail and drafts replies.');
    }
    if (k === 'open') {
      id = (await post('/api/mandates', {name: 'Open matters', kind: 'ongoing', goal: 'What is open is followed until it is done: requests to me, what I wait for, what I promised. Closed only with a mail as evidence or on my word; nothing is sent.', needs: ['mail'], template: 'open', area})).id;
      say('Handed over: Zetlyn keeps track of what is open, in new mail and your sent mail.');
    }
    if (k === 'bank') {
      const folder = (($('gdfolder') || {}).value || '').trim();
      if (folder && !folder.startsWith('/') && !/^[A-Za-z]:\\/.test(folder)) throw new Error('Give the folder’s full path, starting with /.');
      id = (await post('/api/mandates', {name: 'My bank statements', kind: 'ongoing', goal: 'My bank statements are read on this computer: what came in and went out, month by month. Nothing is paid or moved.', needs: [], template: 'bank', folder, area: 'default'})).id;
      say('Handed over: add your statements on this page.');
    }
    if (k === 'contracts') {
      const folder = (($('gdfolder') || {}).value || '').trim();
      if (folder && !folder.startsWith('/') && !/^[A-Za-z]:\\/.test(folder)) throw new Error('Give the folder’s full path, starting with /.');
      id = (await post('/api/mandates', {name: 'My contracts', kind: 'ongoing', goal: 'No notice period of my contracts passes without me deciding in time: keep it or end it. Nothing is cancelled, sent or signed without me.', needs: ['mail'], template: 'contracts', folder, area})).id;
      say('Handed over: Zetlyn keeps your contracts’ notice dates in view.');
    }
    if (k === 'bills') {
      const goal = 'Every bill that arrives is found, read, checked against its own text and kept with its due date. Nothing is paid; anything unusual comes to me.';
      if (GUIDE_STATE.source === 'folder') {
        const folder = ($('gdfolder').value || '').trim();
        if (!folder.startsWith('/')) throw new Error('Give the folder’s full path, starting with /.');
        id = (await post('/api/mandates', {name: 'My bills', kind: 'ongoing', goal, needs: [], area: 'default'})).id;
        const blk = (bid, type, settings) => ({id: bid, type, settings});
        try {
          await post(`/api/mandates/${encodeURIComponent(id)}/flow/set`, {segments: [{id: 'folder', input: 'folder', folder, existing: false, blocks: [
            blk('sort', 'model_sort', {labels: 'invoice, reminder, receipt, credit-note, other'}),
            blk('read', 'model_read', {fields: 'sender, number, amount:money, currency, date:date, due:date, iban:iban, direct_debit:yesno, what:note', required: 'amount', only_labels: 'invoice, reminder, receipt, credit-note'}),
            blk('keep', 'keep', {})]}]});
        } catch (e) { await post(`/api/mandates/${encodeURIComponent(id)}/delete`, {confirm: 'My bills'}).catch(() => {}); throw e; }
      } else id = (await post('/api/mandates', {name: 'My bills', kind: 'ongoing', goal, needs: ['mail'], template: 'invoices', area})).id;
      say('Handed over: Zetlyn reads your new bills.');
    }
    return guidePage(k);
  } catch (e) { $('gdmsg').textContent = e.message; b.disabled = false; }
}
document.addEventListener('click', async e => {
  if (current.view !== 'start') return;
  const b = e.target.closest('[data-gdon],[data-gdadd],[data-gdkind],[data-gdnever],#gdneveradd');
  if (!b) return;
  const k = $('startbody').dataset.guide;
  try {
    if (b.dataset.gdadd) { b.hidden = true; $('conndetail').innerHTML = ''; return connPage(null, k === 'day' ? 'calendar' : 'mail', {box: $('gdform'), done: () => guidePage(k)}); }
    b.disabled = true;
    if (b.dataset.gdon) {
      const c = (await get('/api/connections')).connections.find(x => x.id === b.dataset.gdon);
      await post('/api/connections/' + encodeURIComponent(c.id), connBody({...c, on: true}));
    }
    if (b.dataset.gdkind) {
      const s = await get('/api/onboarding'), cur = new Set(s.text_kinds || []);
      if (b.dataset.on === '1') cur.add(b.dataset.gdkind); else cur.delete(b.dataset.gdkind);
      await post('/api/onboarding/mail/kinds', {kinds: [...cur]});
    }
    if (b.dataset.gdnever) await post('/api/onboarding/mail/never', {address: b.dataset.gdnever, on: b.dataset.on === '1'});
    if (b.id === 'gdneveradd') { const a = $('gdnevernew').value.trim(); if (a) await post('/api/onboarding/mail/never', {address: a, on: true}); }
  } catch (err) { say(err.message); b.disabled = false; return; }
  guidePage(k);
});
/// The one switch: every access off, no mandate runs.
function pauseBox(paused, compact) {
  return `<div class="box" style="max-width:${compact ? 'none' : '700px'};margin-top:${compact ? '0' : '18px'};${paused ? 'border-color:var(--signal)' : ''};display:flex;gap:16px;align-items:center;flex-wrap:wrap">
    <div style="flex:1;min-width:220px"><b>${paused ? 'Everything is paused' : 'Zetlyn is working'}</b><div class="k">${paused ? 'No access, no mandate runs. Nothing is lost.' : 'One switch takes every access away and stops every mandate.'}</div></div>
    <button data-pauseall="${paused ? '0' : '1'}">${paused ? 'Resume everything' : 'Pause everything'}</button></div>`;
}
document.addEventListener('click', async e => {
  const b = e.target.closest('[data-briefdraft],[data-pauseall]');
  if (!b) return;
  try {
    if (b.dataset.pauseall) {
      const paused = b.dataset.pauseall === '1';
      if (paused && !confirm(b.id === 'pausehd' && b.title ? `Pause everything? ${b.title.replace(/^Stops/, 'This stops')}, until you resume.` : 'Pause everything? Every access goes off and no mandate runs until you resume.')) return;
      b.disabled = true;
      await post('/api/pause', {paused});
      say(paused ? 'Everything is paused.' : 'Everything runs again.');
      return route();
    }
    if (b.dataset.briefdraft) {
      history.pushState({}, '', '/mandates');
      await mandatesPage();
      draftExample(EXAMPLES[+b.dataset.briefdraft]);
    }
  } catch (err) { say(err.message); b.disabled = false; }
});
/// On Today: everything paused, the pause switch in week 1, the look back after 7 days (once).
async function startCards() {
  let s;
  try { s = await get('/api/onboarding'); } catch { $('onb').innerHTML = ''; return; }
  if (current.view !== 'home') return;
  // The switch lives in the header; Today shows the big box only while everything is paused.
  let html = s.paused ? pauseBox(true, false).replace('max-width:700px', 'max-width:none') : '';
  if (s.look_back_due) {
    try {
      const [l] = await Promise.all([get('/api/onboarding/lookback'), loadWorld()]);
      const t = l.attention || {};
      const loops = (WORLD.loops || []).filter(x => x.ball === 'you');
      html += `<div class="box" style="max-width:none"><div class="overline">Your first week with Zetlyn · once</div>
        <div class="ladder3">
          <div><div class="overline" style="color:var(--muted)">What it did</div><p style="margin:6px 0 0">${l.runs.length ? l.runs.map(r => `${esc(r.name)}: ${r.count} thing(s) handled`).join('<br>') : 'No mandate ran yet.'}</p></div>
          <div><div class="overline" style="color:var(--muted)">What it read</div><p style="margin:6px 0 0">${l.read.length ? l.read.map(r => `${esc(r.name)}: ${r.things} thing(s) in ${r.accesses} look(s)`).join('<br>') : 'Nothing.'}<br><a href="/settings/tools" data-go="/settings/tools">See each one, forget it</a></p></div>
          <div><div class="overline" style="color:var(--muted)">What it cost you</div><p style="margin:6px 0 0">About ${mins(t.seconds || 0)}: ${t.decisions || 0} decision(s), ${t.interruptions || 0} interruption(s), ${t.reading || 0} thing(s) to read.${(t.confirmed || 0) + (t.changed || 0) ? ` ${t.confirmed} of ${t.confirmed + t.changed} as suggested.` : ''} <a href="/attention" data-go="/attention">What for</a></p></div>
          <div style="border-color:var(--signal)"><div class="overline">What it could take on next</div><p style="margin:6px 0 8px">${loops.length ? `${loops.length} thing(s) are open with you. <a href="/open" data-go="/open">What is open</a>` : 'Nothing is open with you.'}</p><button class="small" data-handover="1">Hand something over</button></div>
        </div><p class="acts"><button class="small quiet" id="lookbackdone">Put it away</button></p></div>`;
    } catch {}
  }
  $('onb').innerHTML = html;
  const d = $('lookbackdone');
  if (d) d.onclick = async () => { try { await post('/api/onboarding/lookback/dismiss'); } catch (e) { say(e.message); } startCards(); };
}

