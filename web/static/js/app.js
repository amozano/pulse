/* PULSE observatory client (doc 06 §4). Streams the run over SSE and dispatches each event to the
 * figure renderers (figures.js) + the agent-trace sidebar + the pipeline stage indicator. */

const sessionId = 'web_' + Math.random().toString(36).slice(2, 12);
const $ = (id) => document.getElementById(id);
const queryInput = $('query');
const sendBtn = $('send');
const traceLog = $('trace-log');

const AUTHOR_STAGE = {
    gdelt_retrieval_agent: 'retrieval', search_retrieval_agent: 'retrieval',
    tone_agent: 'analysis', narrative_agent: 'analysis',
    synthesis_agent: 'synthesis',
};
const STAGE_ORDER = ['retrieval', 'analysis', 'synthesis'];

function setStage(active) {
    const ai = STAGE_ORDER.indexOf(active);
    document.querySelectorAll('.stage').forEach(el => {
        const i = STAGE_ORDER.indexOf(el.dataset.stage);
        el.classList.toggle('active', i === ai);
        el.classList.toggle('done', i < ai);
    });
}
function finishStages() {
    document.querySelectorAll('.stage').forEach(el => { el.classList.remove('active'); el.classList.add('done'); });
}

function trace(who, msg) {
    if (traceLog.querySelector('.empty')) traceLog.innerHTML = '';
    const row = document.createElement('div');
    row.className = 'row';
    row.innerHTML = `<span class="who">${who}</span> ${msg}`;
    traceLog.appendChild(row);
    traceLog.scrollTop = traceLog.scrollHeight;
}

function handleEvent(ev) {
    if (ev.error) { trace('error', ev.error); return; }

    // Typed analytic events → figures
    switch (ev.type) {
        case 'tone': renderTone(ev.tone); return;
        case 'timeseries': renderTimeseries(ev.timeseries); return;
        case 'geo': renderGeo(ev.geo); return;
        case 'forecast': renderForecast(ev.forecast); return;
        case 'narrative': renderNarrative(ev.narrative); return;
        case 'languages': renderLanguages(ev.languages); return;
        case 'brief': renderBriefFigure(ev.brief); finishStages(); return;
    }

    // Otherwise it's an agent-trace event
    if (ev.author) {
        const stage = AUTHOR_STAGE[ev.author];
        if (stage) setStage(stage);
        const calls = (ev.function_calls || []).map(f => f.name).join(', ');
        if (calls) trace(ev.author, `→ calling ${calls}`);
        if (ev.search_queries) trace(ev.author, `🔎 ${ev.search_queries.join(' · ')}`);
        const txt = (ev.text || '').trim();
        if (txt && ev.author !== 'synthesis_agent' && ev.author !== 'tone_agent' && ev.author !== 'narrative_agent')
            trace(ev.author, esc(txt.slice(0, 180)) + (txt.length > 180 ? '…' : ''));
    }
}

async function runQuery() {
    const q = queryInput.value.trim();
    if (!q) return;
    sendBtn.disabled = true; queryInput.disabled = true;
    traceLog.innerHTML = ''; trace('system', `Analyzing “${esc(q)}”…`);
    setStage('retrieval');
    $('brief').innerHTML = '<p class="empty">Synthesizing…</p>';

    try {
        const resp = await fetch('/api/chat/stream', {
            method: 'POST', headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ message: q, sessionId }),
        });
        if (!resp.ok) throw new Error('HTTP ' + resp.status);
        const reader = resp.body.getReader();
        const decoder = new TextDecoder();
        let buffer = '';
        while (true) {
            const { value, done } = await reader.read();
            if (done) break;
            buffer += decoder.decode(value, { stream: true });
            const lines = buffer.split('\n');
            buffer = lines.pop();
            for (const line of lines) {
                if (!line.startsWith('data:')) continue;
                const payload = line.slice(5).trim();
                if (!payload) continue;
                try { handleEvent(JSON.parse(payload)); }
                catch (e) { console.error('parse error', e, payload); }
            }
        }
        finishStages();
    } catch (err) {
        trace('error', esc(err.message));
        $('brief').innerHTML = `<p class="empty">Run failed: ${esc(err.message)}</p>`;
    } finally {
        sendBtn.disabled = false; queryInput.disabled = false; queryInput.focus();
    }
}

sendBtn.addEventListener('click', runQuery);
queryInput.addEventListener('keydown', (e) => { if (e.key === 'Enter') runQuery(); });
