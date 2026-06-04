/* PULSE observatory figures (doc 06 §3). ECharts renderers driven directly by the SSE model events
 * the runner emits (tone / timeseries / geo / forecast / narrative / brief). */

const _css = getComputedStyle(document.documentElement);
const C = {
    primary: (_css.getPropertyValue('--primary') || '#7c3aed').trim(),
    secondary: (_css.getPropertyValue('--secondary') || '#06b6d4').trim(),
    green: (_css.getPropertyValue('--accent-green') || '#10b981').trim(),
    red: (_css.getPropertyValue('--accent-red') || '#ef4444').trim(),
    yellow: (_css.getPropertyValue('--accent-yellow') || '#f59e0b').trim(),
    text: (_css.getPropertyValue('--text-primary') || '#f3f4f6').trim(),
    muted: (_css.getPropertyValue('--text-muted') || '#6b7280').trim(),
};
const AXIS = { axisLine: { lineStyle: { color: C.muted } }, axisLabel: { color: C.muted, fontSize: 10 }, splitLine: { lineStyle: { color: 'rgba(255,255,255,0.05)' } } };
const BASE = { backgroundColor: 'transparent', textStyle: { color: C.text, fontFamily: 'Inter, sans-serif' }, grid: { left: 44, right: 44, top: 24, bottom: 28 } };

const _charts = {};
function chart(id) {
    if (!_charts[id]) _charts[id] = echarts.init(document.getElementById(id), null, { renderer: 'canvas' });
    return _charts[id];
}
window.addEventListener('resize', () => Object.values(_charts).forEach(c => c.resize()));

function stanceColor(s) {
    return ({ supportive: C.green, critical: C.red, neutral: C.muted, ambivalent: C.yellow })[s] || C.secondary;
}
const _fmtDate = (iso) => { try { return iso.slice(0, 10); } catch { return iso; } };

/* ── Emotion radar (cognitive tone) ─────────────────────────────────────────── */
function renderTone(tone) {
    const e = tone.aggregate_emotion || {};
    const dims = ['anger', 'fear', 'sadness', 'joy', 'hope', 'trust'];
    chart('fig-radar').setOption({
        ...BASE,
        tooltip: {},
        radar: {
            indicator: dims.map(d => ({ name: d, max: 1 })),
            radius: '62%', axisName: { color: C.muted, fontSize: 10 },
            splitLine: { lineStyle: { color: 'rgba(255,255,255,0.08)' } },
            splitArea: { areaStyle: { color: ['rgba(124,58,237,0.04)', 'rgba(6,182,212,0.04)'] } },
        },
        series: [{
            type: 'radar', areaStyle: { opacity: 0.25, color: C.primary },
            lineStyle: { color: C.secondary }, itemStyle: { color: C.secondary },
            data: [{ value: dims.map(d => e[d] ?? 0), name: 'Emotion' }],
        }],
    });
    const meta = document.getElementById('tone-meta');
    const cog = tone.cognitive || {};
    let html = `<span class="meta-pill">valence ${(e.valence ?? 0).toFixed(2)}</span>`
        + `<span class="meta-pill">intensity ${(e.intensity ?? 0).toFixed(2)}</span>`;
    if (cog.frame) html += `<span class="meta-pill">frame: ${cog.frame}</span>`;
    if (cog.stance) html += `<span class="meta-pill">stance: ${cog.stance}</span>`;
    if (typeof tone.baseline_mean === 'number')
        html += `<span class="meta-pill">GDELT baseline ${tone.baseline_mean.toFixed(2)}</span>`;
    (tone.notable_divergences || []).forEach(n => { html += `<div class="divergence-note">${n}</div>`; });
    meta.innerHTML = html;
}

/* ── Tone + volume over time, with anomaly markers ──────────────────────────── */
function renderTimeseries(ts) {
    const pts = ts.points || [];
    const x = pts.map(p => _fmtDate(p.t));
    const tone = pts.map(p => (p.tone_baseline == null ? null : p.tone_baseline));
    const vol = pts.map(p => p.volume || 0);
    const marks = (ts.anomalies || []).map(a => ({
        name: a.kind, xAxis: _fmtDate(a.t),
        yAxis: (pts.find(p => _fmtDate(p.t) === _fmtDate(a.t)) || {}).tone_baseline ?? 0,
        itemStyle: { color: a.kind === 'drop' ? C.red : a.kind === 'spike' ? C.green : C.yellow },
        label: { formatter: a.kind, color: C.text, fontSize: 9 },
    }));
    chart('fig-timeline').setOption({
        ...BASE,
        tooltip: { trigger: 'axis' },
        legend: { data: ['Avg tone', 'Volume'], textStyle: { color: C.muted }, top: 0, right: 0 },
        xAxis: { type: 'category', data: x, ...AXIS },
        yAxis: [
            { type: 'value', name: 'tone', ...AXIS },
            { type: 'value', name: 'vol', ...AXIS, splitLine: { show: false } },
        ],
        series: [
            { name: 'Avg tone', type: 'line', smooth: true, data: tone, yAxisIndex: 0, connectNulls: true,
              lineStyle: { color: C.secondary, width: 2 }, itemStyle: { color: C.secondary },
              markPoint: { symbolSize: 42, data: marks } },
            { name: 'Volume', type: 'bar', data: vol, yAxisIndex: 1, itemStyle: { color: 'rgba(124,58,237,0.45)' } },
        ],
    });
}

/* ── Coverage by source country (bar) ───────────────────────────────────────── */
function renderGeo(geo) {
    const cells = (geo && geo.cells ? geo.cells : []).slice(0, 10).reverse();
    chart('fig-geo').setOption({
        ...BASE, grid: { left: 90, right: 30, top: 12, bottom: 24 },
        tooltip: { trigger: 'axis', axisPointer: { type: 'shadow' } },
        xAxis: { type: 'value', ...AXIS },
        yAxis: { type: 'category', data: cells.map(c => c.country_code), ...AXIS },
        series: [{
            type: 'bar', data: cells.map(c => ({
                value: c.volume,
                itemStyle: { color: c.tone_baseline == null ? C.secondary : (c.tone_baseline < 0 ? C.red : C.green) },
            })),
            label: { show: true, position: 'right', color: C.muted, fontSize: 10 },
        }],
    });
}

/* ── Competing narratives (force graph: topic hub → narratives) ─────────────── */
function renderNarrative(nm) {
    const narrs = nm.narratives || [];
    const nodes = [{ id: 'topic', name: 'Topic', symbolSize: 26, itemStyle: { color: C.primary }, fixed: true, x: 150, y: 120 }];
    const links = [];
    narrs.forEach((n, i) => {
        nodes.push({
            id: 'n' + i, name: n.label,
            symbolSize: 16 + (n.share_of_voice || 0) * 44,
            itemStyle: { color: stanceColor(n.stance) },
            tooltip: { formatter: `<b>${n.label}</b> (${Math.round((n.share_of_voice || 0) * 100)}%)<br/>${n.frame} · ${n.stance}<br/>${n.summary || ''}` },
        });
        links.push({ source: 'topic', target: 'n' + i });
    });
    chart('fig-narrative').setOption({
        ...BASE, tooltip: {},
        series: [{
            type: 'graph', layout: 'force', roam: true,
            force: { repulsion: 220, edgeLength: 90 },
            label: { show: true, color: C.text, fontSize: 10, position: 'right' },
            lineStyle: { color: 'rgba(255,255,255,0.18)' },
            data: nodes, links: links,
        }],
    });
    const meta = document.getElementById('narrative-meta');
    if (meta) {
        meta.innerHTML = nm.cross_lingual_divergence
            ? `<div class="divergence-note">🌐 Cross-lingual framing: ${esc(nm.cross_lingual_divergence)}</div>`
            : '';
    }
}

/* ── Cross-lingual coverage (P7): share of coverage by language ─────────────── */
function renderLanguages(shares) {
    const meta = document.getElementById('narrative-meta');
    if (!meta || !shares || !shares.length) return;
    const pills = shares.slice(0, 6)
        .map(s => `<span class="meta-pill">${esc(s.language)} ${Math.round((s.share || 0) * 100)}%</span>`)
        .join('');
    meta.insertAdjacentHTML('afterbegin', `<div>Languages: ${pills}</div>`);
}

/* ── Instability forecast gauge ─────────────────────────────────────────────── */
function renderForecast(fc) {
    const risk = Math.round((fc.instability_risk || 0) * 100);
    const col = fc.direction === 'escalating' ? C.red : fc.direction === 'de-escalating' ? C.green : C.yellow;
    chart('fig-forecast').setOption({
        ...BASE,
        series: [{
            type: 'gauge', min: 0, max: 100, radius: '92%', center: ['50%', '62%'],
            progress: { show: true, width: 14, itemStyle: { color: col } },
            axisLine: { lineStyle: { width: 14, color: [[1, 'rgba(255,255,255,0.08)']] } },
            axisTick: { show: false }, splitLine: { show: false },
            axisLabel: { color: C.muted, fontSize: 9, distance: 14 },
            pointer: { itemStyle: { color: col } },
            detail: { valueAnimation: true, formatter: '{value}%', color: col, fontSize: 22, offsetCenter: [0, '40%'] },
            title: { show: false },
            data: [{ value: risk }],
        }],
    });
    const m = document.getElementById('forecast-meta');
    const dcls = 'risk-' + (fc.direction || 'uncertain');
    let html = `<div class="forecast-line"><span class="${dcls}">${(fc.direction || 'uncertain').toUpperCase()}</span> `
        + `· risk ${risk}% · confidence ${Math.round((fc.confidence || 0) * 100)}% · horizon ${fc.horizon || '—'}</div>`;
    if ((fc.drivers || []).length) html += `<div class="muted">Drivers: ${fc.drivers.join('; ')}</div>`;
    if ((fc.caveats || []).length) html += `<ul class="caveats">` + fc.caveats.map(c => `<li>${c}</li>`).join('') + `</ul>`;
    m.innerHTML = html;
}

/* ── Culturomics Brief (4 sections + extras) ───────────────────────── */
function renderBriefFigure(brief) {
    const li = (arr) => '<ul>' + (arr || []).map(x => `<li>${esc(x)}</li>`).join('') + '</ul>';
    let html = '';
    html += `<h4>Key Insights</h4>${li(brief.key_insights)}`;
    html += `<h4>Historical Context</h4><p>${esc(brief.historical_context || '')}</p>`;
    html += `<h4>Major Risks</h4>${li(brief.major_risks)}`;
    html += `<h4>Mitigations &amp; Recommendations</h4>${li(brief.mitigations)}`;
    if ((brief.top_narratives || []).length)
        html += `<h4>Top Narratives</h4>${li(brief.top_narratives.map(n => `${n.label} (${Math.round((n.share_of_voice || 0) * 100)}%)`))}`;
    if ((brief.citations || []).length)
        html += `<h4>Sources</h4>` + brief.citations.slice(0, 8).map(u => `<div class="cite">${esc(u)}</div>`).join('');
    document.getElementById('brief').innerHTML = html;
}

function esc(s) {
    return String(s == null ? '' : s).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
}
