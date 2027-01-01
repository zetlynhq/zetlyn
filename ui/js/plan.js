/* ---------- the plan card (PRODUCT.md §7.6, the workflow page, 2027-01-01) ---------- */
// One card says what a mandate does: its processes, each as steps in plain words with the skill it
// uses, how it runs, what it reads and writes, what it reaches, where it asks; gaps between steps;
// how its runs went. The same card on the mandate page, in the builder and for the dry run.
function reliabilityLine(r) {
  if (!r || !r.runs) return 'No runs in the last 30 days yet.';
  const parts = [`${r.alone} of ${r.runs} run${r.runs === 1 ? '' : 's'} in the last 30 days without you`];
  if (r.asked) parts.push(`${r.asked} asked you`);
  if (r.stopped) parts.push(`${r.stopped} stopped`);
  if (r.caught) parts.push(`${r.caught} caught by a test`);
  return parts.join(' · ');
}
function planStep(s) {
  const tags = [];
  if (s.skill) tags.push(`<a class="tag" href="/skills/${esc(s.skill.id)}" data-go="/skills/${esc(s.skill.id)}">skill v${s.skill.version}</a>`);
  tags.push(`<span class="tag">${esc(s.runs_as)}${s.tests ? ` · ${s.tests} test${s.tests === 1 ? '' : 's'}` : ''}</span>`);
  for (const r of s.reaches) tags.push(`<span class="tag">${esc(r)}</span>`);
  if (s.holds.length) tags.push(`<span class="tag hi">only after your OK: ${esc(s.holds.join(', '))}</span>`);
  else if (s.asks) tags.push('<span class="tag hi">asks you</span>');
  const reads = s.reads.map(r => r.from ? esc(r.field) : r.unchecked ? `${esc(r.field)} <span class="k">(not checked)</span>` : `<b class="gap">${esc(r.field)} missing</b>`);
  const io = [reads.length ? 'reads ' + reads.join(', ') : '', s.writes.length ? 'writes ' + s.writes.map(esc).join(', ') : ''].filter(Boolean).join(' · ');
  const gap = s.reads.some(r => !r.from && !r.unchecked);
  return `<li class="${gap ? 'gap' : ''}"><div class="pc-name"><b>${esc(s.name)}</b>${tags.join('')}</div>${s.does ? `<div class="k">${esc(s.does)}</div>` : ''}${io ? `<div class="pc-io">${io}</div>` : ''}</li>`;
}
function planCard(plan, opts = {}) {
  const many = plan.processes.length > 1;
  const procs = plan.processes.map(p => `<section class="pc-proc">
      <div class="pc-start"><span class="pc-when">${esc(p.start)}</span>${many ? ` <span class="k">· ${esc(p.name)}</span>` : ''}${opts.run ? `<span style="flex:1"></span>${p.start.startsWith('Each') ? '' : `<button class="small quiet" data-dryrun="${esc(p.id)}" title="On your data, on this computer: nothing is kept, written or sent">Try it on my data</button>`}<button class="small quiet" data-runnow="1" data-process="${esc(p.id)}" ${opts.runOff ? 'disabled' : ''}>Run now</button>` : ''}</div>
      <ol class="pc-steps">${p.steps.map(planStep).join('')}</ol>
      ${p.gaps.length ? `<div class="pc-gaps"><b>Before it can run:</b><ul>${p.gaps.map(g => `<li>${esc(g)}</li>`).join('')}</ul></div>` : ''}
    </section>`).join('');
  const facts = [
    ['Reaches', plan.reaches.length ? plan.reaches.map(esc).join(', ') : 'nothing outside Zetlyn'],
    ['Waits for your OK', plan.holds.length ? plan.holds.map(esc).join(', ') : 'nothing it does goes out'],
    ['Each run', esc(plan.cost.runs)],
  ];
  if (plan.cost.build && plan.cost.build.turns) facts.push(['Building it', `${plan.cost.build.turns} builder turns${plan.cost.build.usd ? ` · about $${plan.cost.build.usd.toFixed(2)} of your Claude plan` : ''}`]);
  return `<div class="plancard">
    ${opts.head === false ? '' : `<div class="pc-head"><h2>${esc(plan.mandate.name || '')}</h2>${plan.mandate.goal ? `<div class="k">${esc(plan.mandate.goal)}</div>` : ''}</div>`}
    ${procs || '<p class="k">No process yet.</p>'}
    <div class="pc-facts">${facts.map(([k, v]) => `<div><span class="k">${k}</span>${v}</div>`).join('')}</div>
    ${opts.reliability === false ? '' : `<div class="pc-reli">${esc(reliabilityLine(plan.reliability))}</div>`}
  </div>`;
}
document.addEventListener('click', async e => {
  const d = e.target.closest('[data-dryrun]');
  if (!d) return;
  d.disabled = true;
  try {
    const r = await post(`/api/mandates/${encodeURIComponent(current.mandate)}/dry?process=${encodeURIComponent(d.dataset.dryrun)}`);
    say('Trying it on your data: nothing is kept, written or sent. The run is under Runs.');
    runSel = r.run; runFilter = 'all';
    setTimeout(() => go('/mandates/' + encodeURIComponent(current.mandate) + '/runs'), 500);
  } catch (x) { say(x.message); d.disabled = false; }
});
