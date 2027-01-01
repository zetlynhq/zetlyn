/* ---------- Skills (PRODUCT.md §7.6, 2026-12-31): what Zetlyn can do ---------- */
// A mandate is the matter, a process how it runs, a skill a reusable ability with a clear input
// and output. A skill is a SKILL.md (as Claude, OpenClaw and Hermes have them) plus what runs it.
let skillImport = false;
const SKILL_ORIGIN = o => o === 'imported' ? 'Imported, not built yet' : o === 'built-in' ? 'Built into Zetlyn' : o && o.startsWith('block:') ? 'Comes with the block app ' + o.slice(6) : 'Yours';
function skillRuns(s) {
  if (!s.runs) return 'Not built yet: a big model builds it';
  if (s.runs === 'model_sort') return 'The local model sorts, one entry at a time, tested';
  if (s.runs === 'model_write') return 'The local model writes, one entry at a time, checked and tested';
  return s.runs_as ? `Code: ${s.runs_as.name}${s.runs_as.origin === 'built-in' ? ' (built in)' : ''}` : 'Code: ' + s.runs + ' (not installed)';
}
function fieldsTable(fields) {
  if (!fields || !fields.length) return '<span class="k">not said</span>';
  return `<table class="atttab"><tbody>${fields.map(f => `<tr><td><code>${esc(f.name)}</code></td><td>${esc(f.what || '')}</td></tr>`).join('')}</tbody></table>`;
}
async function skillsPage(id) {
  show('skills');
  document.querySelectorAll('.mainnav a').forEach(a => a.classList.toggle('on', a.dataset.nav === 'skills'));
  const body = $('skillsbody');
  if (id) return skillPage(id, body);
  crumbs([{label: 'Skills', go: '/skills'}]);
  let d;
  try { d = await get('/api/skills'); d.costs = await get('/api/builder/costs').catch(() => null); } catch (e) { body.innerHTML = '<p class="err">' + esc(e.message) + '</p>'; return; }
  const card = s => `<a class="ab-card" href="/skills/${esc(s.id)}" data-go="/skills/${esc(s.id)}" style="display:block;margin:0 0 10px">
      <b>${esc(s.name)}</b> <span class="k">· version ${s.version} · ${esc(SKILL_ORIGIN(s.origin))}</span>
      <div style="margin-top:4px">${esc(s.description || '')}</div>
      <div class="k" style="margin-top:4px">${esc(skillRuns(s))}${s.used_by.length ? ` · used in ${s.used_by.length} step${s.used_by.length > 1 ? 's' : ''}` : ' · not used yet'}${s.built ? '' : ' · <b>cannot run yet</b>'}</div></a>`;
  const groups = {};
  for (const b of d.built_in) (groups[b.group || 'Other'] = groups[b.group || 'Other'] || []).push(b);
  body.innerHTML = `<h1>Skills</h1>
    <p class="lead" style="margin-top:0">What Zetlyn can do. A mandate is the matter you hand over, its processes how it runs, and each step uses a skill: a reusable ability with a clear input and output, tested. Several mandates can share a skill.</p>
    <div class="acts" style="margin:10px 0 16px"><button class="small" data-skillimport="1">Bring a skill (SKILL.md)</button></div>
    ${skillImport ? `<div class="card" style="margin:0 0 16px"><b>Bring a skill</b>
      <div class="k">Paste a SKILL.md from Claude, OpenClaw, Hermes or written yourself. One without Zetlyn's part is kept and waits to be built.</div>
      <textarea id="skilltext" style="min-height:180px;font-family:var(--mono, monospace)" placeholder="---&#10;name: my-skill&#10;description: What it does&#10;---&#10;&#10;Instructions …"></textarea>
      <div class="acts"><button class="small" data-skillimportgo="1">Keep it</button><button class="small quiet" data-skillimport="0">Cancel</button><span class="err" id="skillerr"></span></div></div>` : ''}
    <h2>Your skills</h2>
    ${d.skills.filter(s => s.origin !== 'built-in').length ? d.skills.filter(s => s.origin !== 'built-in').map(card).join('') : '<p class="k">None yet. Describe a new mandate and the builder makes the skills it needs, a model step on a flow can become one, a block app can bring its own, or bring a SKILL.md.</p>'}
    <h2 style="margin-top:26px">Skills built into Zetlyn</h2>
    ${d.skills.filter(s => s.origin === 'built-in').map(card).join('')}
    ${d.costs && d.costs.total && d.costs.total.turns ? `<p class="k" style="margin-top:18px">Building and repairing so far: ${d.costs.builds} mandate${d.costs.builds === 1 ? '' : 's'} built, ${d.costs.repairs} repair${d.costs.repairs === 1 ? '' : 's'}, ${d.costs.total.turns} builder turns${d.costs.total.usd ? `, about $${d.costs.total.usd.toFixed(2)} of your Claude plan` : ''}. Running them costs nothing in the cloud.</p>` : ''}
    <h2 style="margin-top:26px">Steps built into Zetlyn</h2>
    <p class="k" style="margin-top:0">Steps every process can use; they change with Zetlyn's updates.</p>
    ${Object.entries(groups).map(([g, list]) => `<div class="k" style="margin:10px 0 4px"><b>${esc(g)}</b></div>${list.map(b => `<div style="margin:0 0 6px"><b>${esc(b.name)}</b> <span class="k">· ${esc(b.does)}</span></div>`).join('')}`).join('')}`;
}
async function skillPage(id, body) {
  let s;
  try { s = await get('/api/skills/' + encodeURIComponent(id)); } catch (e) { body.innerHTML = '<p class="err">No such skill.</p>'; return; }
  crumbs([{label: 'Skills', go: '/skills'}, {label: s.name}]);
  const tests = s.tests && s.tests.examples != null ? `${s.tests.examples} test example${s.tests.examples === 1 ? '' : 's'}, run on the local model before it works` : s.runs ? 'Its block app’s tests' : '—';
  body.innerHTML = `<h1>${esc(s.name)}</h1>
    <p class="lead" style="margin-top:0">${esc(s.description || '')}</p>
    <table class="atttab" style="margin:10px 0"><tbody>
      <tr><td class="k">Runs as</td><td>${esc(skillRuns(s))}</td></tr>
      <tr><td class="k">Version</td><td>${s.version} · ${esc(SKILL_ORIGIN(s.origin))}</td></tr>
      <tr><td class="k">Tests</td><td>${esc(tests)}</td></tr>
      <tr><td class="k">Used in</td><td>${s.used_by.length ? s.used_by.map(u => `<a href="/mandates/${esc(u.mandate)}/flow" data-go="/mandates/${esc(u.mandate)}/flow">${esc(u.mandate)}</a> · step ${esc(u.step)}`).join('<br>') : 'no process yet'}</td></tr>
    </tbody></table>
    <div style="display:grid;grid-template-columns:1fr 1fr;gap:16px"><div><h3 style="font-size:14px">Input</h3>${fieldsTable(s.input)}</div><div><h3 style="font-size:14px">Output</h3>${fieldsTable(s.output)}</div></div>
    <h3 style="font-size:14px;margin-top:18px">SKILL.md</h3>
    <pre id="skillmd" style="white-space:pre-wrap;max-height:480px;overflow:auto">${esc(s.text)}</pre>
    ${!s.built ? `<div class="card" style="margin:14px 0"><b>It does not run yet</b><div class="k">A skill from another agent is a recipe; the builder turns it into a mandate with processes and the skills it needs, and shows you the plan first.</div><div class="acts"><button data-skillcompose="${esc(s.id)}">Make it a mandate</button></div></div>` : ''}
    <div class="acts" style="margin-top:8px"><a class="btn small quiet" href="/api/skills/${esc(s.id)}/SKILL.md" download>Download SKILL.md</a>
      ${s.versions.length > 1 ? `<select id="skillver" style="width:auto;min-height:0;padding:5px 8px">${s.versions.map(v => `<option value="${v}">Version ${v}${v === s.version ? ' (now)' : ''}</option>`).join('')}</select>` : ''}
      ${!s.origin.startsWith('block:') && !s.used_by.length ? `<button class="small quiet danger" data-skillremove="${esc(s.id)}">Remove</button>` : ''}<span class="err" id="skillerr"></span></div>`;
  const sel = $('skillver');
  if (sel) sel.onchange = async () => { try { const v = await get(`/api/skills/${encodeURIComponent(s.id)}/versions/${sel.value}`); $('skillmd').textContent = v.text; } catch (e) { $('skillerr').textContent = e.message; } };
}
document.addEventListener('click', async e => {
  const imp = e.target.closest('[data-skillimport]'), ig = e.target.closest('[data-skillimportgo]'), rm = e.target.closest('[data-skillremove]'), mk = e.target.closest('[data-skillcompose]');
  if (!(imp || ig || rm || mk)) return;
  if (mk) {
    e.preventDefault();
    try { const s = await get('/api/skills/' + encodeURIComponent(mk.dataset.skillcompose)); await composeWish('Make this skill a Zetlyn mandate: the matter, its processes and the skills it needs (reuse what the library has).\n\n' + s.text); }
    catch (x) { $('skillerr').textContent = x.message; }
    return;
  }
  e.preventDefault();
  if (imp) { skillImport = imp.dataset.skillimport === '1'; await skillsPage(); if (skillImport) $('skilltext').focus(); return; }
  if (ig) {
    ig.disabled = true;
    try { const s = await post('/api/skills/import', {text: $('skilltext').value}); skillImport = false; say(s.built ? `Kept: ${s.name}. It can run.` : `Kept: ${s.name}. It waits to be built.`); go('/skills/' + encodeURIComponent(s.id)); }
    catch (x) { $('skillerr').textContent = x.message; ig.disabled = false; }
    return;
  }
  if (rm) {
    try { await post('/api/skills/' + encodeURIComponent(rm.dataset.skillremove) + '/remove'); say('Removed.'); go('/skills'); } catch (x) { $('skillerr').textContent = x.message; }
  }
});
