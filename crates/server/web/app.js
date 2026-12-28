'use strict';
// 화면은 모두 textContent 로만 값을 넣는다(HTML 삽입 없음)
const $ = (s) => document.querySelector(s);
function h(tag, attrs, ...kids) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs || {})) {
    if (v == null || v === false) continue;
    if (k.startsWith('on')) e.addEventListener(k.slice(2), v);
    else if (k === 'cls') e.className = v;
    else if (k === 'style') Object.assign(e.style, v);
    else e.setAttribute(k, v === true ? '' : v);
  }
  e.append(...kids.flat(Infinity).filter((x) => x != null));
  return e;
}
function s(tag, attrs, ...kids) {
  const e = document.createElementNS('http://www.w3.org/2000/svg', tag);
  for (const [k, v] of Object.entries(attrs || {})) if (v != null) e.setAttribute(k, v);
  e.append(...kids);
  return e;
}

const PROPS = { ICN: '인천', SEL: '서울', PUS: '부산', CJU: '제주' };
const state = { me: null, mod: null, tab: {}, prop: '', range: '30' };

async function api(path, body) {
  const opt = body === undefined ? {} : { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(body) };
  const r = await fetch('/api/' + path, opt);
  const text = await r.text();
  let data = {};
  try { data = JSON.parse(text); } catch { data = { error: '입력값을 확인하세요' }; }
  if (r.status === 401 && state.me) { state.me = null; renderLogin(); }
  if (!r.ok) throw Object.assign(new Error(data.error || '요청을 처리하지 못했습니다'), { code: data.code });
  return data;
}

// ── 표시 형식 ──
const nf = new Intl.NumberFormat('ko-KR');
const F = {
  n: (v) => (v == null ? '' : nf.format(v)),
  eok: (v) => (v == null ? '' : nf.format(Math.round(v / 1e6) / 100) + '억'),
  pct: (v) => (v == null ? '' : Number(v).toFixed(1) + '%'),
  pct2: (v) => (v == null ? '' : Number(v).toFixed(2) + '%'),
  dt: (v) => (v ? v.slice(5, 16).replace('T', ' ') : ''),
  d: (v) => (v ? v.slice(0, 10) : ''),
  m: (v) => (v ? v.slice(0, 7) : ''),
  prop: (v) => PROPS[v] || v || '',
  yn: (v) => (v ? '예' : '아니요'),
};
const NUM = new Set([F.n, F.eok, F.pct, F.pct2]);
const tag = (text, kind) => h('span', { cls: 'tag ' + (kind || '') }, text);

function range() {
  const to = new Date(state.me.biz_date + 'T00:00:00Z');
  to.setUTCDate(to.getUTCDate() - 1);
  const from = new Date(to);
  if (state.range === 'year') from.setUTCMonth(0, 1);
  else from.setUTCDate(from.getUTCDate() - (Number(state.range) - 1));
  return [from.toISOString().slice(0, 10), to.toISOString().slice(0, 10)];
}
function view(name, q) {
  const [from, to] = range();
  return api('view/' + name + '?' + new URLSearchParams({ prop: state.prop, from, to, q: q || '' }));
}

// ── 공통 구성요소 ──
/** cols: [키, 제목, 형식함수 또는 (값, 행) => 노드] */
function table(cols, rows, empty) {
  if (!rows.length) return h('p', { cls: 'empty' }, empty || '해당하는 자료가 없습니다');
  return h('div', { cls: 'scroll', tabindex: 0 }, h('table', {},
    h('thead', {}, h('tr', {}, cols.map((c) => h('th', { cls: NUM.has(c[2]) ? 'n' : '', scope: 'col' }, c[1])))),
    h('tbody', {}, rows.map((r) => h('tr', {}, cols.map((c) => {
      const v = c[2] ? c[2](r[c[0]], r) : r[c[0]] ?? '';
      return h('td', { cls: NUM.has(c[2]) ? 'n' : c[3] || '' }, v ?? '');
    }))))));
}
const panel = (w, title, note, ...kids) => h('section', { cls: 'panel ' + (w || '') }, h('h2', {}, title), h('p', { cls: 'note' }, note || ''), kids);
const kpis = (list) => h('div', { cls: 'kpis' }, list.map(([k, v]) => h('div', { cls: 'kpi' }, h('span', {}, k), h('strong', {}, v))));

function tip(ev, lines) {
  const t = $('#tip');
  if (!lines) { t.hidden = true; return; }
  t.replaceChildren(...lines.map(([a, b]) => h('div', {}, b == null ? a : [h('b', {}, b), ' ' + a])));
  t.hidden = false;
  const x = Math.min(ev.clientX + 14, innerWidth - t.offsetWidth - 8);
  t.style.left = x + 'px';
  t.style.top = Math.max(8, ev.clientY - t.offsetHeight - 12) + 'px';
}
function niceMax(v) {
  const p = 10 ** Math.floor(Math.log10(v || 1));
  return [1, 1.5, 2, 3, 4, 5, 6, 8, 10].map((k) => k * p).find((k) => k >= v);
}
/** 누적 막대. series: [[키, 이름, 색변수]] */
function stacked(rows, series, label, fmt) {
  const W = 760, H = 260, L = 62, B = 26, T = 8, iw = W - L - 6, ih = H - B - T;
  const max = niceMax(Math.max(...rows.map((r) => series.reduce((a, x) => a + Math.max(0, r[x[0]] || 0), 0))));
  const g = s('svg', { viewBox: `0 0 ${W} ${H}`, role: 'img', 'aria-label': series.map((x) => x[1]).join(', ') + ' 월별 누적 막대그래프' });
  for (let i = 0; i <= 4; i++) {
    const y = T + ih - (ih * i) / 4;
    g.append(s('line', { x1: L, x2: W - 6, y1: y, y2: y, class: i ? 'gridl' : 'axis' }), s('text', { x: L - 8, y: y + 4, 'text-anchor': 'end' }, fmt((max * i) / 4)));
  }
  const step = iw / rows.length, bw = Math.min(34, step * 0.6);
  rows.forEach((r, i) => {
    let y = T + ih;
    const x = L + step * i + (step - bw) / 2;
    const shown = series.filter((q) => r[q[0]] > 0);
    shown.forEach((q, k) => {
      const hh = (ih * r[q[0]]) / max;
      y -= hh;
      const top = k === shown.length - 1, hv = Math.max(1, hh - 2), rr = top ? Math.min(4, hv) : 0;
      g.append(s('path', { d: `M${x},${y + hv} v${-(hv - rr)} q0,${-rr} ${rr},${-rr} h${bw - 2 * rr} q${rr},0 ${rr},${rr} v${hv - rr} z`, fill: `var(${q[2]})` }));
    });
    g.append(s('text', { x: x + bw / 2, y: H - 8, 'text-anchor': 'middle' }, label(r)));
    const hit = s('rect', { x: L + step * i, y: T, width: step, height: ih, fill: 'transparent' });
    hit.addEventListener('pointermove', (e) => tip(e, [[label(r)], ...series.map((q) => [q[1], fmt(r[q[0]] || 0)]), ['합계', fmt(series.reduce((a, q) => a + (r[q[0]] || 0), 0))]]));
    hit.addEventListener('pointerleave', () => tip());
    g.append(hit);
  });
  return h('div', {}, h('div', { cls: 'legend' }, series.map((q) => h('span', {}, h('i', { style: { background: `var(${q[2]})` } }), q[1]))), g);
}
function line(rows, key, name, fmt, label) {
  if (!rows.length) return h('p', { cls: 'empty' }, '해당 기간의 자료가 없습니다');
  const W = 760, H = 220, L = 62, B = 26, T = 10, iw = W - L - 12, ih = H - B - T;
  const lo = Math.min(0, ...rows.map((r) => r[key])), max = niceMax(Math.max(...rows.map((r) => r[key])));
  const min = lo < 0 ? -niceMax(-lo) : 0;
  const X = (i) => L + (rows.length < 2 ? iw / 2 : (iw * i) / (rows.length - 1)), Y = (v) => T + ih - (ih * (v - min)) / (max - min);
  const g = s('svg', { viewBox: `0 0 ${W} ${H}`, role: 'img', 'aria-label': name + ' 추이' });
  for (let i = 0; i <= 4; i++) {
    const v = min + ((max - min) * i) / 4;
    g.append(s('line', { x1: L, x2: W - 12, y1: Y(v), y2: Y(v), class: v === 0 ? 'axis' : 'gridl' }), s('text', { x: L - 8, y: Y(v) + 4, 'text-anchor': 'end' }, fmt(v)));
  }
  g.append(s('polyline', { points: rows.map((r, i) => X(i) + ',' + Y(r[key])).join(' '), fill: 'none', stroke: 'var(--s1)', 'stroke-width': 2, 'stroke-linejoin': 'round' }));
  const every = Math.ceil(rows.length / 8);
  rows.forEach((r, i) => { if (i % every === 0) g.append(s('text', { x: X(i), y: H - 8, 'text-anchor': 'middle' }, label(r))); });
  const cross = s('line', { y1: T, y2: T + ih, class: 'axis', visibility: 'hidden' }), dot = s('circle', { r: 4.5, fill: 'var(--s1)', stroke: 'var(--panel)', 'stroke-width': 2, visibility: 'hidden' });
  g.append(cross, dot);
  const show = (on) => [cross, dot].forEach((e) => e.setAttribute('visibility', on ? 'visible' : 'hidden'));
  g.addEventListener('pointermove', (e) => {
    const b = g.getBoundingClientRect(), px = ((e.clientX - b.left) / b.width) * W;
    const i = Math.max(0, Math.min(rows.length - 1, Math.round(((px - L) / iw) * (rows.length - 1))));
    cross.setAttribute('x1', X(i)); cross.setAttribute('x2', X(i));
    dot.setAttribute('cx', X(i)); dot.setAttribute('cy', Y(rows[i][key]));
    show(true);
    tip(e, [[label(rows[i])], [name, fmt(rows[i][key])]]);
  });
  g.addEventListener('pointerleave', () => { show(false); tip(); });
  return g;
}
function hbars(rows, key, val, fmt) {
  if (!rows.length) return h('p', { cls: 'empty' }, '해당하는 자료가 없습니다');
  const max = Math.max(...rows.map((r) => r[val]), 1);
  return h('div', { cls: 'hbar' }, rows.flatMap((r) => [h('span', {}, r[key]), h('div', { style: { width: Math.max(0, (100 * r[val]) / max) + '%' } }), h('span', {}, fmt(r[val]))]));
}
const asTable = (t) => h('details', {}, h('summary', {}, '표로 보기'), t);

/** fields: [이름, 제목, 종류/선택지, 기본값, 속성] */
function form(fields, submit, url, build, after) {
  const msg = h('p', { cls: 'msg', role: 'status', hidden: true });
  const btn = h('button', { cls: 'btn', type: 'submit' }, submit);
  const f = h('form', { cls: 'f' }, fields.map(([name, label, kind, val, extra]) => {
    if (kind === 'check') return h('label', { cls: 'fld chk' }, h('input', { type: 'checkbox', name }), label);
    const c = Array.isArray(kind)
      ? h('select', { name, ...extra }, kind.map(([v, t]) => h('option', { value: v, selected: v === val }, t)))
      : h('input', { name, type: kind || 'text', value: val, autocomplete: 'off', ...extra });
    return h('label', { cls: 'fld' }, label, c);
  }), btn);
  f.addEventListener('submit', async (e) => {
    e.preventDefault();
    btn.disabled = true;
    try {
      const o = Object.fromEntries(new FormData(f));
      const r = await api(url, build(o));
      show(msg, r.message, r.allowed === false);
      if (after) await after(r, o);
    } catch (err) { show(msg, err.message, true); }
    btn.disabled = false;
  });
  return h('div', {}, f, msg);
}
function show(msg, text, bad) { msg.textContent = text; msg.className = 'msg' + (bad ? ' bad' : ''); msg.hidden = false; }
/** 표 안의 처리 버튼. 처리 후 결과를 위쪽에 남기고 화면을 다시 불러온다 */
function act(label, url, body, sub, ask) {
  return h('button', { cls: 'btn sm' + (sub ? ' sub' : ''), type: 'button', onclick: async (e) => {
    const b = typeof body === 'function' ? body(ask ? prompt(ask) : null) : body;
    if (!b) return;
    e.target.disabled = true;
    try { state.flash = [(await api(url, b)).message, false]; } catch (err) { state.flash = [err.message, true]; }
    render();
  } }, label);
}
const can = (...roles) => roles.includes(state.me.role);
const int = (v) => (v === '' || v == null ? null : Number(String(v).replace(/,/g, '')));
const casinoOpts = Object.entries(PROPS);

// ── 화면 정의 ──
const NAT = '국적';
const PAGES = {
  ir: { code: 'IR', name: '복합리조트 통합', tabs: { '경영현황': async () => {
    const [[k], month, prop, alerts] = await Promise.all([view('ir.kpi'), view('ir.monthly'), view('ir.property'), view('ir.alerts')]);
    const series = [['table_win', '테이블', '--s1'], ['machine_win', '머신', '--s2'], ['room', '객실', '--s3'], ['facility', '부대시설', '--s4']];
    return [
      kpis([['총매출', F.eok(k.total)], ['카지노 매출', F.eok(k.gaming)], ['객실 매출', F.eok(k.room)], ['부대시설 매출', F.eok(k.facility)], ['카지노 입장', F.n(k.admissions) + '회'], ['객실점유율', k.occ == null ? '호텔 없음' : F.pct(k.occ)]]),
      panel('w8', '월별 매출', '올해 부문별 매출. 마지막 달은 마감한 날까지', stacked(month, series, (r) => Number(r.m.slice(5, 7)) + '월', F.eok), asTable(table([['m', '월', F.m], ...series.map((x) => [x[0], x[1], F.eok])], month))),
      panel('w4', '확인할 일', '법령 기한과 시스템 대사에서 나온 항목', h('ul', { cls: 'alerts' }, alerts.map((a) => h('li', {}, h('span', {}, a.k), h('strong', {}, F.n(a.c)), h('small', {}, a.note === '기한 7일 이내' ? `기한 7일 이내 ${F.n(a.urgent)}건` : a.note))))),
      panel('', '사업장별 실적', '선택한 기간 기준', table([['property_name', '사업장'], ['company_name', '법인'], ['table_win', '테이블', F.eok], ['machine_win', '머신', F.eok], ['room', '객실', F.eok], ['facility', '부대시설', F.eok], ['total', '합계', F.eok], ['admissions', '입장', F.n]], prop)),
    ];
  } } },
  cms: { code: 'CMS', name: '카지노관리', tabs: {
    '영업현황': async () => {
      const [day, game, nat, deny] = await Promise.all([view('cms.daily'), view('cms.game'), view('cms.nation'), view('cms.deny')]);
      const sum = (k) => day.reduce((a, r) => a + r[k], 0);
      return [
        kpis([['드롭액', F.eok(sum('drop_amount'))], ['테이블 매출', F.eok(sum('win'))], ['홀드율', F.pct((100 * sum('win')) / sum('drop_amount'))], ['입장 거절', F.n(deny.reduce((a, r) => a + r.cnt, 0)) + '건']]),
        panel('w7', '일별 테이블 매출', '드롭 + 마감칩스 + 콜렉션 - 개시칩스 - 필', line(day, 'win', '테이블 매출', F.eok, (r) => r.d.slice(5)), asTable(table([['d', '일자', F.d], ['drop_amount', '드롭', F.eok], ['win', '매출', F.eok]], day))),
        panel('w5', '게임별 실적', '', table([['game_name', '게임'], ['drop_amount', '드롭', F.eok], ['win', '매출', F.eok], ['hold', '홀드율', F.pct]], game)),
        panel('w7', '국적별 입장', '입장 허용 기준', hbars(nat, 'nationality', 'allow_cnt', F.n)),
        panel('w5', '입장 거절 사유', '관광진흥법 제28조·제29조', hbars(deny, 'reason', 'cnt', F.n)),
      ];
    },
    '입장·출납': async () => {
      const [ad, cage] = await Promise.all([view('cms.admissions'), view('cms.cage')]);
      const out = [];
      if (can('CASINO')) out.push(
        panel('w6', '입장 확인', '여권이나 영주권으로 외국인 여부와 나이를 판정합니다', form([
          ['casino_id', '카지노', casinoOpts, state.prop || 'ICN'], ['doc_type', '확인서류', [['PASSPORT', '여권'], ['PR_CARD', '영주권(해외이주자)'], ['NONE', '미제시']]],
          ['nationality', NAT, 'text', 'JPN', { maxlength: 3 }], ['doc_no', '서류번호', 'text', 'ZZ9000001'], ['birth_date', '생년월일', 'date', '1988-03-15'],
          ['name_en', '영문 성명(신규)', 'text', 'SATO HARUKEN'], ['gender', '성별(신규)', [['F', '여'], ['M', '남']]], ['casino_staff', '당사 카지노 종사원', 'check'],
        ], '입장 판정', 'cms/admission', (o) => ({ ...o, birth_date: o.birth_date || null, casino_staff: !!o.casino_staff }), async (r) => {
          state.lastCustomer = r.customer_id || state.lastCustomer;
          const f = document.querySelector('[data-cage] [name=customer_id]');
          if (f && r.allowed) f.value = r.customer_id;
        })),
        h('section', { cls: 'panel w6', 'data-cage': '' }, h('h2', {}, '출납 거래'), h('p', { cls: 'note' }, '300만원 이상 칩스 거래는 고객확인이 있어야 저장됩니다'), form([
          ['casino_id', '카지노', casinoOpts, state.prop || 'ICN'], ['customer_id', '고객번호', 'number', state.lastCustomer], ['txn_type', '거래', [['CHIP_BUY', '칩스 구매'], ['CHIP_CASH', '칩스 환전'], ['FX_BUY', '외화 매입'], ['FX_SELL', '재환전']]],
          ['pay_method', '결제', [['CASH', '현금'], ['WIRE', '계좌이체']]], ['currency', '통화(외화거래)', ['USD', 'JPY', 'CNY', 'HKD', 'TWD', 'EUR'].map((x) => [x, x])], ['amount', '금액', 'text', '2,900,000', { inputmode: 'numeric' }],
        ], '거래 처리', 'cms/cage', (o) => ({ ...o, customer_id: int(o.customer_id), amount: int(o.amount) }))),
        panel('', '고객확인 등록', '고위험 고객은 자금원천을 반드시 적습니다', kycForm()));
      out.push(
        panel('', '최근 입장기록', '최근 30건', table([['requested_at', '일시', F.dt], ['casino_id', '카지노', F.prop], ['result', '판정', (v) => (v === 'ALLOW' ? tag('허용', 'ok') : tag('거절', 'bad'))], ['reason', '거절사유'], ['customer_id', '고객번호'], ['name_en', '성명'], ['nationality', NAT], ['doc_type', '서류', (v) => ({ PASSPORT: '여권', PR_CARD: '영주권', NONE: '미제시' })[v]]], ad)),
        panel('', '최근 출납거래', '최근 30건', table([['txn_id', '거래번호'], ['txn_at', '일시', F.dt], ['casino_id', '카지노', F.prop], ['txn', '거래'], ['customer_id', '고객번호', (v) => v ?? '미확인'], ['name_en', '성명'], ['pay_method', '결제', (v) => (v === 'CASH' ? '현금' : '이체')], ['currency', '통화'], ['fcy_amount', '외화', F.n], ['krw_amount', '원화', F.n], ['kyc_verified', '고객확인', F.yn]], cage)));
      return out;
    },
    '테이블 마감': async () => {
      const [diff, t] = await Promise.all([view('cms.count_diff'), view('cms.tables')]);
      return [
        panel('', '카운트룸 차이', '드롭액과 계산금액이 다른 건. 두 계산원이 다시 확인해야 합니다', table([['biz_date', '영업일', F.d], ['casino_id', '카지노', F.prop], ['table_no', '테이블'], ['drop_amount', '드롭', F.n], ['counted_amount', '계산금액', F.n], ['diff', '차이', F.n]], diff, '차이가 없습니다')),
        panel('', '테이블별 마감', '기간의 마지막 영업일 기준', table([['casino_id', '카지노', F.prop], ['table_no', '테이블'], ['game_name', '게임'], ['pit_name', '구역'], ['opening_chips', '개시칩스', F.n], ['fill_amount', '필', F.n], ['collection_amount', '콜렉션', F.n], ['closing_chips', '마감칩스', F.n], ['drop_amount', '드롭', F.n], ['win_amount', '매출', F.n]], t)),
      ];
    },
    '머신 배당률': async () => [panel('', '이론·실제 배당률', '차이가 5%p 이상이면 카지노검사기관 통보 대상입니다(시행규칙 별표 9). 차이가 큰 순서로 40대', table([['casino_id', '카지노', F.prop], ['machine_no', '머신'], ['game_name', '게임'], ['maker', '제조사'], ['sessions', '이용', F.n], ['coin_in', '총베팅', F.n], ['win', '매출', F.n], ['theo', '이론', F.pct2], ['actual', '실제', F.pct2], ['x', '판정', (_, r) => (Math.abs(r.theo - r.actual) >= 5 ? tag('통보 대상', 'bad') : tag('정상', 'ok'))]], await view('cms.rtp')))],
    '고객·크레딧': async () => {
      const [p, c, a] = await Promise.all([view('cms.players'), view('cms.credit'), view('cms.agent')]);
      return [
        panel('', '고객 게임평가', '이론손실이 큰 순서로 40명', table([['customer_id', '고객번호'], ['name_en', '성명'], ['nationality', NAT], ['tier_name', '등급'], ['sessions', '게임', F.n], ['avg_bet', '평균베팅', F.n], ['theo', '이론손실', F.n], ['actual', '실제승패', F.n], ['comp_earned', '콤프 적립', F.n], ['comp_used', '콤프 사용', F.n]], p)),
        panel('', '미상환 크레딧', '', table([['casino_id', '카지노', F.prop], ['customer_id', '고객번호'], ['name_en', '성명'], ['amount', '금액', F.n], ['limit_amount', '한도', F.n], ['due_on', '기일', F.d], ['overdue', '상태', (v) => (v > 0 ? tag(v + '일 연체', 'bad') : tag('기한 내'))]], c)),
        panel('', '전문모집인 정산', '', table([['agent_name', '모집인'], ['nationality', NAT], ['casino_id', '카지노', F.prop], ['rolling', '롤링', F.eok], ['rate', '수수료율', F.pct2], ['commission', '수수료', F.n]], a)),
      ];
    },
  } },
  tito: { code: 'TITO', name: '티켓관리', tabs: {
    '현황·대사': async () => {
      const [[k], ch, re] = await Promise.all([view('tito.kpi'), view('tito.channel'), view('tito.recon')]);
      return [
        kpis([['발행', F.eok(k.issued)], ['발행 건수', F.n(k.issued_cnt)], ['회수', F.eok(k.redeemed)], ['미사용 잔액(전체)', F.eok(k.outstanding)], ['만료(전체)', F.eok(k.expired)]]),
        panel('w4', '회수 채널', '건수 기준', hbars(ch.map((r) => ({ ...r, channel: { MACHINE: '머신 재투입', KIOSK: '키오스크', CAGE: '창구' }[r.channel] })), 'channel', 'cnt', F.n)),
        panel('w8', '머신 미터 대사', '최근 7일. 티켓 원장과 머신 미터가 다르면 불일치로 표시합니다', table([['d', '영업일', F.d], ['casino_id', '카지노', F.prop], ['issued', '티켓 발행', F.n], ['meter_out', '미터 발행', F.n], ['machine_in', '티켓 투입', F.n], ['meter_in', '미터 투입', F.n], ['x', '결과', (_, r) => (r.issued === r.meter_out && r.machine_in === r.meter_in ? tag('일치', 'ok') : tag('불일치', 'bad'))]], re)),
      ];
    },
    '발행·회수': async () => {
      const open = await view('tito.open');
      const box = h('div', {});
      const find = async (no) => {
        const [t] = await view('tito.find', String(no).replace(/[\s-]/g, ''));
        box.replaceChildren(t ? h('div', {}, table([['validation_no', '검증번호'], ['casino_id', '카지노', F.prop], ['machine_no', '발행머신'], ['amount', '금액', F.n], ['status', '상태', (v) => tag(v, v === '미사용' ? 'ok' : '')], ['expires_on', '유효일', F.d]], [t]), table([['at', '일시', F.dt], ['kind', '이력', (v) => ({ ISSUE: '발행', REDEEM: '회수', EXPIRE: '만료', VOID: '무효', REJECT: '지급 거절' })[v]], ['detail', '내용']], t.events || [])) : h('p', { cls: 'empty' }, '발행 기록이 없는 번호입니다'));
      };
      const q = h('input', { name: 'q', placeholder: '검증번호 18자리', 'aria-label': '검증번호', value: open[0] ? open[0].validation_no : '' });
      const out = [panel(can('CASINO') ? 'w6' : '', '티켓 조회', '', h('form', { cls: 'f', onsubmit: (e) => { e.preventDefault(); find(q.value); } }, q, h('button', { cls: 'btn' }, '조회')), box)];
      if (can('CASINO')) out.push(
        panel('w6', '창구 지급', '한 번 지급한 티켓은 다시 지급되지 않습니다', form([['casino_id', '카지노', casinoOpts, open[0] ? open[0].casino_id : 'ICN'], ['validation_no', '검증번호', 'text', open[0] ? open[0].validation_no : '', { maxlength: 24 }]], '지급', 'tito/redeem', (o) => o, (_, o) => find(o.validation_no))),
        panel('w6', '티켓 발행', '머신 발행을 대신하는 데모 기능입니다', form([['machine_id', '머신 ID(1~340)', 'number', 1], ['amount', '금액', 'text', '150,000', { inputmode: 'numeric' }]], '발행', 'tito/issue', (o) => ({ machine_id: int(o.machine_id), amount: int(o.amount) }), (r) => find(r.validation_no))),
        panel('w6', '무효 처리', '미사용 티켓만 가능하며 사유가 남습니다', form([['casino_id', '카지노', casinoOpts, 'ICN'], ['validation_no', '검증번호', 'text', ''], ['reason', '사유', 'text', '']], '무효 처리', 'tito/void', (o) => o, (_, o) => find(o.validation_no))));
      out.push(panel('', '미사용 티켓', '최근 발행 25건', table([['validation_no', '검증번호'], ['casino_id', '카지노', F.prop], ['machine_no', '머신'], ['amount', '금액', F.n], ['issued_at', '발행', F.dt], ['expires_on', '유효일', F.d]], open)));
      return out;
    },
  } },
  pms: { code: 'PMS', name: '호텔관리', tabs: {
    '현황': async () => {
      const [[k], day, ch] = await Promise.all([view('pms.kpi'), view('pms.daily'), view('pms.channel')]);
      if (k.sold == null) return [panel('', '호텔 없음', '선택한 사업장은 카지노 단독 영업장입니다. 인천이나 부산을 선택하세요')];
      return [
        kpis([['객실점유율', F.pct(k.occ)], ['평균객실단가(ADR)', F.n(k.adr) + '원'], ['판매가능객실당 매출(RevPAR)', F.n(k.revpar) + '원'], ['객실 매출', F.eok(k.revenue)], ['콤프 객실', F.n(k.comp) + '박']]),
        panel('w7', '일별 점유율', '판매중지 객실을 포함한 전체 객실 기준', line(day, 'occ', '점유율', F.pct, (r) => r.d.slice(5)), asTable(table([['d', '일자', F.d], ['occ', '점유율', F.pct]], day))),
        panel('w5', '예약채널별 매출', '도착일 기준', hbars(ch, 'channel', 'amount', F.eok)),
      ];
    },
    '도착·출발': async () => {
      const [a, d] = await Promise.all([view('pms.arrivals'), view('pms.departures')]);
      return [
        panel('', `오늘 도착 예정 ${a.length}건`, '청소를 마친 객실을 자동으로 배정합니다', table([['reservation_id', '예약번호'], ['property_id', '호텔', F.prop], ['name_en', '고객'], ['nationality', NAT], ['type_name', '객실타입'], ['depart_on', '출발', F.d], ['guests', '인원', F.n], ['plan_code', '요금제'], ['room_amount', '객실료', F.n], ...(can('HOTEL') ? [['x', '처리', (_, r) => act('체크인', 'pms/checkin', { id: r.reservation_id })]] : [])], a)),
        panel('', '투숙 고객', '출발일이 빠른 순서', table([['room_no', '객실'], ['property_id', '호텔', F.prop], ['name_en', '고객'], ['arrive_on', '도착', F.d], ['depart_on', '출발', (v) => (v <= state.me.biz_date ? tag('오늘', 'warn') : F.d(v))], ['plan_code', '요금제', (v) => (v === 'CMP' ? tag('콤프') : v)], ['balance', '청구잔액', F.n], ...(can('HOTEL') ? [['x', '처리', (_, r) => act('체크아웃', 'pms/checkout', { id: r.stay_id })]] : [])], d)),
      ];
    },
    '객실': async () => {
      const rooms = await view('pms.rooms');
      const by = {};
      rooms.forEach((r) => (((by[r.property_id] ??= {})[r.floor_no] ??= []).push(r)));
      const cnt = (p, st) => Object.values(by[p]).flat().filter((r) => r.status === st).length;
      return Object.keys(by).map((p) => panel('', F.prop(p) + ' 객실 현황', `투숙 ${cnt(p, 'OC')}, 배정 가능 ${cnt(p, 'VC')}, 청소 대기 ${cnt(p, 'VD')}, 판매중지 ${cnt(p, 'OOO')}` + (can('HOTEL') ? '. 노란 객실을 누르면 청소 완료로 바뀝니다' : ''),
        Object.entries(by[p]).map(([f, list]) => h('div', { cls: 'floor' }, h('span', {}, f + '층'), h('div', { cls: 'rooms' }, list.map((r) => {
          const label = `${r.room_no}호 ${r.type_name}, ${{ VC: '배정 가능', VD: '청소 대기', OC: '투숙', OOO: '판매중지' }[r.status]}`;
          return r.status === 'VD' && can('HOTEL')
            ? h('button', { cls: 'room VD', title: label, 'aria-label': label + ', 청소 완료 처리', onclick: async () => { try { state.flash = [(await api('pms/clean', { id: r.room_id })).message, false]; } catch (e) { state.flash = [e.message, true]; } render(); } }, r.room_no)
            : h('span', { cls: 'room ' + r.status, title: label }, r.room_no);
        }))))));
    },
    '예약 등록': async () => {
      const t = await view('pms.types');
      return [
        ...(can('HOTEL') ? [panel('', '새 예약', '단가관리의 일별 객실단가와 요금제 할인율로 금액을 계산합니다', form([
          ['room_type_id', '객실타입', t.map((r) => [String(r.room_type_id), `${F.prop(r.property_id)} ${r.type_name}`])], ['customer_id', '고객번호', 'number', 10001], ['arrive_on', '도착일', 'date', state.me.biz_date], ['nights', '숙박(박)', 'number', 2, { min: 1, max: 30 }], ['guests', '인원', 'number', 2, { min: 1 }], ['plan_code', '요금제', [['BAR', '최적판매가'], ['MEM', '멤버십 10% 할인'], ['CRP', '기업·MICE 18% 할인']]],
        ], '예약', 'pms/reserve', (o) => ({ ...o, room_type_id: int(o.room_type_id), customer_id: int(o.customer_id), nights: int(o.nights), guests: int(o.guests) })))] : []),
        panel('', '객실타입과 오늘 단가', '부가세 별도', table([['hotel_name', '호텔'], ['type_name', '타입'], ['max_guests', '최대인원', F.n], ['rack_rate', '공시요금', F.n], ['bar_price', '오늘 판매가', F.n]], t)),
      ];
    },
  } },
  hr: { code: 'HR', name: '인사관리', tabs: {
    '인력·급여': async () => {
      const [d, p] = await Promise.all([view('hr.summary'), view('hr.payroll')]);
      return [
        panel('w7', '부서별 인원', '재직자 기준', table([['property_id', '사업장', F.prop], ['dept_name', '부서'], ['cnt', '인원', F.n], ['contract', '계약직', F.n], ['avg_base', '평균 기본급', F.n]], d)),
        panel('w5', '월별 급여', '연장 1.5배, 야간 가산 0.5배(근로기준법 제56조)', table([['m', '월', F.m], ['base', '기본급', F.eok], ['overtime', '연장', F.eok], ['night', '야간', F.eok], ['gross', '지급총액', F.eok]], p)),
      ];
    },
    '근로시간·임금': async () => {
      const [w, m] = await Promise.all([view('hr.week52'), view('hr.minwage')]);
      return [
        panel('', '주 52시간 초과', '근로기준법 제53조. 휴게시간을 뺀 실근로 기준', table([['week_from', '주 시작', F.d], ['property_id', '사업장', F.prop], ['dept_name', '부서'], ['emp_no', '사번'], ['emp_name', '성명'], ['days', '근무일', F.n], ['overtime', '연장(시간)', F.n], ['hours', '합계(시간)', F.n]], w)),
        panel('', `2027년 최저임금 미달 예정 ${m.length}명`, '2027.1.1.부터 시급 10,700원, 월 2,236,300원(209시간)', table([['emp_no', '사번'], ['emp_name', '성명'], ['property_id', '사업장', F.prop], ['dept_name', '부서'], ['job_title', '직무'], ['base_salary', '현재 기본급', F.n], ['hourly', '통상시급', F.n], ['shortage', '월 부족액', F.n]], m)),
      ];
    },
    '교육': async () => [panel('', '법정·직무교육 이수', '이수 후 1년간 유효한 것으로 관리합니다', table([['course', '과정'], ['total', '대상', F.n], ['expired', '유효기간 경과', F.n], ['x', '이수율', (_, r) => F.pct((100 * (r.total - r.expired)) / r.total)]], await view('hr.training')))],
  } },
  prc: { code: '단가', name: '단가관리', tabs: {
    '단가표': async () => {
      const box = h('div', {});
      const q = h('input', { placeholder: '품목 또는 공급사', 'aria-label': '검색어' });
      const load = async () => box.replaceChildren(table([['item_id', '품목ID'], ['item_name', '품목'], ['unit', '단위'], ['supplier_id', '공급사ID'], ['supplier_name', '공급사'], ['unit_price', '계약단가', F.n], ['prev_price', '직전단가', F.n], ['x', '변동', (_, r) => (r.prev_price ? F.pct((100 * (r.unit_price - r.prev_price)) / r.prev_price) : '')], ['from_on', '적용', (v) => (v > state.me.biz_date ? tag(F.d(v) + '부터', 'warn') : F.d(v))]], await view('prc.prices', q.value)));
      await load();
      return [panel('', '구매단가', '현재 적용 중이거나 적용 예정인 단가', h('form', { cls: 'f', onsubmit: (e) => { e.preventDefault(); load(); } }, q, h('button', { cls: 'btn' }, '검색')), box)];
    },
    '변경요청·승인': async () => {
      const rows = await view('prc.requests');
      const next = new Date(state.me.biz_date + 'T00:00:00Z'); next.setUTCDate(next.getUTCDate() + 7);
      const first = (await view('prc.prices'))[0];
      const ST = { REQUESTED: ['승인 대기', 'warn'], APPROVED: ['승인', 'ok'], REJECTED: ['반려', ''] };
      return [
        ...(can('PRCSTAFF') ? [panel('', '단가 변경요청', '요청한 사람은 승인할 수 없습니다. 10%를 넘는 인상은 경영진이 승인합니다', form([['item_id', '품목ID', 'number', first.item_id], ['supplier_id', '공급사ID', 'number', first.supplier_id], ['new_price', '새 단가', 'text', nf.format(Math.round(first.unit_price * 1.05)), { inputmode: 'numeric' }], ['apply_from', '적용시작일', 'date', next.toISOString().slice(0, 10)], ['reason', '사유', 'text', '원자재 시세 상승 반영']], '요청', 'prc/request', (o) => ({ ...o, item_id: int(o.item_id), supplier_id: int(o.supplier_id), new_price: int(o.new_price) }), () => setTimeout(render, 1500)))] : []),
        panel('', '요청 목록', '', table([['request_id', '번호'], ['item_name', '품목'], ['supplier_name', '공급사'], ['old_price', '기존', F.n], ['new_price', '요청', F.n], ['rate', '변동', F.pct], ['apply_from', '적용일', F.d], ['reason', '사유'], ['status', '상태', (v) => tag(...ST[v])], ['requested_by', '요청자'], ['decided_by', '처리자'], ...(can('PRCMGR', 'EXEC') ? [['x', '처리', (_, r) => (r.status === 'REQUESTED' ? h('span', {}, act('승인', 'prc/decide', { id: r.request_id, approve: true }), act('반려', 'prc/decide', { id: r.request_id, approve: false }, true)) : '')]] : [])], rows)),
      ];
    },
    '발주단가 점검': async () => {
      const r = await view('prc.deviation');
      return [panel('', '계약단가와 다른 발주', `선택한 기간 ${r.length}건, 초과 지급 합계 ${F.n(r.reduce((a, x) => a + x.overpaid, 0))}원`, table([['ordered_on', '발주일', F.d], ['po_id', '발주번호'], ['property_id', '사업장', F.prop], ['supplier_name', '공급사'], ['item_name', '품목'], ['quantity', '수량', F.n], ['contract', '계약단가', F.n], ['order_price', '발주단가', F.n], ['overpaid', '차액', F.n]], r))];
    },
    '메뉴 원가': async () => [panel('', '메뉴별 재료비율', '표준레시피 소요량에 현재 최저 계약단가를 적용', table([['property_id', '사업장', F.prop], ['facility_name', '업장'], ['menu_name', '메뉴'], ['sale_price', '판매가', F.n], ['cost', '재료비', F.n], ['cost_rate', '재료비율', F.pct], ['x', '', (_, r) => (r.cost_rate >= 35 ? tag('35% 이상', 'warn') : '')]], await view('prc.menu')))],
  } },
  cmp: { code: '준법', name: '준법·자금세탁방지', tabs: {
    '거래 보고': async () => {
      const [ctr, str] = await Promise.all([view('cmp.ctr'), view('cmp.str')]);
      return [
        panel('', '의심거래 검토', '금액과 관계없이 의심할 근거가 있으면 지체없이 보고합니다', can('AML') ? h('p', {}, act('탐지 다시 실행', 'cmp/scan', {}, true)) : null, table([['case_id', '번호'], ['rule', '탐지규칙'], ['customer_id', '고객번호'], ['name_en', '성명'], ['nationality', NAT], ['window_to', '최종거래', F.d], ['evidence', '근거', null, 'wrap'], ['status', '상태', (v) => tag(...{ OPEN: ['검토 대기', 'bad'], REPORTED: ['보고', 'ok'], CLOSED: ['종결', ''] }[v])], ['decision_note', '의견', null, 'wrap'], ...(can('AML') ? [['x', '처리', (_, r) => (r.status === 'OPEN' ? h('span', {}, act('보고', 'cmp/str-decide', (note) => note && { id: r.case_id, report: true, note }, false, '판단 의견(5자 이상)'), act('종결', 'cmp/str-decide', (note) => note && { id: r.case_id, report: false, note }, true, '의심 해소 근거(5자 이상)')) : '')]] : [])], str)),
        panel('', '고액현금거래', '동일인의 하루 현금 영수 또는 지급이 1천만원 이상. 30일 안에 보고합니다. 기한이 빠른 순서로 60건', table([['ctr_id', '번호'], ['biz_date', '거래일', F.d], ['company_name', '보고법인'], ['customer_id', '고객번호'], ['name_en', '성명'], ['cash_in', '현금 영수', F.n], ['cash_out', '현금 지급', F.n], ['due_on', '기한', F.d], ['left_days', '남은 일수', F.n], ['status', '상태', (v) => (v === 'PENDING' ? tag('보고 대기', 'warn') : tag('보고', 'ok'))], ...(can('AML') ? [['x', '처리', (_, r) => (r.status === 'PENDING' ? act('보고 완료', 'cmp/ctr-report', { id: r.ctr_id }) : '')]] : [])], ctr)),
      ];
    },
    '고객확인': async () => {
      const due = await view('cmp.kyc_due');
      return [
        ...(can('AML') ? [panel('w6', '고객확인 등록', '고위험 고객은 자금원천을 반드시 적습니다', kycForm()), panel('w6', '여권번호 열람', '암호화된 번호를 열람하면 사유와 함께 감사로그에 남습니다', form([['customer_id', '고객번호', 'number', 1], ['reason', '열람 사유', 'text', '']], '열람', 'cmp/id-doc', (o) => ({ customer_id: int(o.customer_id), reason: o.reason })))] : []),
        panel('', '재확인 기한 도래', '30일 안에 끝나거나 이미 지난 고객', table([['customer_id', '고객번호'], ['name_en', '성명'], ['nationality', NAT], ['kyc_level', '수준'], ['risk_grade', '위험등급'], ['next_due_on', '기한', F.d], ['left_days', '상태', (v) => (v < 0 ? tag(-v + '일 경과', 'bad') : tag(v + '일 남음', 'warn'))]], due)),
      ];
    },
    '기금·세금': async () => {
      const box = h('div', {});
      const T = h('input', { type: 'number', value: 1000, min: 101 }), R = h('input', { type: 'number', value: 15, min: 10, max: 15, step: 0.5 });
      const load = async () => {
        try {
          const r = await api('levy?' + new URLSearchParams({ threshold: T.value, rate: R.value }));
          const t = (k) => r.reduce((a, x) => a + x[k], 0);
          box.replaceChildren(table([['property_name', '영업장'], ['jurisdiction', '관할', (v) => (v === 'JEJU' ? '제주도' : '문체부')], ['revenue', '연간 총매출액', F.eok], ['fund', '관광기금(현행)', F.eok], ['excise', '개별소비세', F.eok], ['fund_new', '관광기금(가정)', F.eok], ['diff', '증가액', F.eok]], r), h('p', { cls: 'note' }, `합계: 현행 기금 ${F.eok(t('fund'))}, 가정 적용 시 ${F.eok(t('fund_new'))}, 증가 ${F.eok(t('diff'))}`));
        } catch (e) { box.replaceChildren(h('p', { cls: 'msg bad' }, e.message)); }
      };
      await load();
      return [panel('', '관광진흥개발기금과 개별소비세', '연초부터 마감일까지 누계를 연간 매출로 보고 영업장별로 계산합니다. 개정안의 구간은 확정되지 않았으므로 아래 값은 가정입니다. 제주는 도 조례 확인 전까지 같은 구간을 적용합니다',
        h('form', { cls: 'f', onsubmit: (e) => { e.preventDefault(); load(); } }, h('label', { cls: 'fld' }, '가정: 새 최고구간 시작(억원)', T), h('label', { cls: 'fld' }, '가정: 최고구간 부담률(%)', R), h('button', { cls: 'btn' }, '계산')), h('br'), box)];
    },
    '법령 규칙': async () => {
      const [r, c] = await Promise.all([view('cmp.rules'), view('cmp.casino')]);
      return [
        panel('', '전산시설 검사 유효기간', '합격일부터 3년(시행규칙 제30조)', table([['casino_name', '카지노'], ['jurisdiction', '관할', (v) => (v === 'JEJU' ? '제주도' : '문체부')], ['floor_area_m2', '면적(㎡)', F.n], ['it_inspected_on', '합격일', F.d], ['it_valid_until', '유효일', F.d], ['left_days', '상태', (v) => (v <= 90 ? tag(v + '일 남음', 'warn') : v + '일 남음')]], c)),
        panel('', '법령과 시스템 통제', '확인수준이 원문확인필요인 항목은 조문 원문 대조가 남아 있습니다', table([['rule_id', 'ID'], ['law_name', '법령'], ['article', '조항'], ['summary', '요지', null, 'wrap'], ['system_control', '시스템 통제', null, 'wrap'], ['law_status', '상태', (v) => tag(v, v === '현행' ? 'ok' : 'warn')], ['verify_level', '확인수준', (v) => tag(v, v === '확인' ? 'ok' : 'warn')]], r)),
      ];
    },
  } },
  dw: { code: 'DW', name: '데이터웨어하우스', tabs: {
    '경영분석': async () => {
      const [nat, tier, cost] = await Promise.all([view('dw.nation'), view('dw.tier'), view('dw.cost')]);
      return [
        panel('w6', '국적별 이론손실', '게임평가를 받은 고객 기준', hbars(nat, 'nationality', 'theo', F.eok)),
        panel('w6', '등급별 기여', '', table([['tier', '등급'], ['players', '고객', F.n], ['theo', '이론손실', F.eok], ['share', '비중', F.pct]], tier)),
        panel('', '월별 매출과 주요 비용', '인건비는 급여 마감 월까지만 표시합니다', table([['m', '월', F.m], ['revenue', '총매출', F.eok], ['labor', '인건비', F.eok], ['purchase', '구매', F.eok], ['comp', '콤프', F.eok], ['commission', '모집수수료', F.eok]], cost)),
      ];
    },
    '정합성·적재': async () => {
      const [dq, runs, t] = await Promise.all([view('dw.dq'), view('dw.runs'), view('dw.tables')]);
      return [
        panel('', '데이터 정합성 검증', '원천 시스템과 DW, 시스템 사이의 금액을 대사합니다', can('ADMIN') ? h('p', {}, act('다시 적재하고 검증', 'dw/etl', {})) : null, table([['check_code', '코드'], ['check_name', '검증 항목'], ['source_value', '원천', F.n], ['target_value', '비교', F.n], ['violation_cnt', '위반', F.n], ['passed_yn', '결과', (v) => (v ? tag('통과', 'ok') : tag('불일치', 'bad'))]], dq)),
        panel('w6', '적재 이력', '', table([['run_id', '회차'], ['started_at', '시작', F.dt], ['seconds', '소요(초)', F.n], ['fact_rows', '행', F.n], ['run_by', '실행자']], runs)),
        panel('w6', '테이블', '', table([['tbl', '테이블'], ['name', '이름'], ['est_rows', '행(추정)', (v) => (v < 0 ? '' : F.n(v))]], t)),
      ];
    },
  } },
  sec: { code: '감사', name: '감사로그', tabs: { '감사로그': async () => {
    const [[ver], log, users] = await Promise.all([view('sec.verify'), view('sec.audit'), view('sec.users')]);
    return [
      kpis([['기록 건수', F.n(ver.total)], ['위변조 검증', ver.broken ? `${ver.broken}건 이상` : '이상 없음']]),
      panel('', '최근 기록', '수정과 삭제가 막혀 있고, 각 기록은 앞 기록의 해시를 포함합니다', table([['audit_id', '번호'], ['logged_at', '일시', F.dt], ['login_id', '사용자'], ['client_ip', 'IP'], ['action', '업무'], ['target', '대상'], ['customer_id', '정보주체'], ['detail', '상세', (v) => JSON.stringify(v), 'wrap']], log)),
      panel('', '사용자', '', table([['login_id', '아이디'], ['user_name', '이름'], ['role_code', '역할'], ['fail_count', '로그인 실패', F.n], ['locked_until', '잠금', F.dt]], users)),
    ];
  } } },
};
function kycForm() {
  return form([['customer_id', '고객번호', 'number', state.lastCustomer], ['risk_grade', '위험등급', [['LOW', '저위험'], ['MID', '중위험'], ['HIGH', '고위험']]], ['fund_source', '자금원천', 'text', '']], '고객확인 등록', 'cmp/kyc', (o) => ({ ...o, customer_id: int(o.customer_id) }));
}

// ── 골격 ──
let seq = 0;
async function render() {
  const me = state.me, page = PAGES[state.mod], names = Object.keys(page.tabs);
  const cur = state.tab[state.mod] || names[0], my = ++seq;
  const pick = (v, opts, set, label) => h('select', { 'aria-label': label, onchange: (e) => { set(e.target.value); render(); } }, opts.map(([k, t]) => h('option', { value: k, selected: k === v }, t)));
  const [from, to] = range();
  const body = h('div', { cls: 'grid' }, h('p', { cls: 'empty' }, '불러오는 중'));
  const keep = scrollY, same = render.last === state.mod + cur;
  render.last = state.mod + cur;
  const shell = h('div', { cls: 'shell' },
    h('div', { cls: 'rail' }, h('div', { cls: 'brand' }, '클라우드브로리조트', h('br'), ' 통합시스템'),
      h('nav', { 'aria-label': '시스템' }, me.modules.map((m) => h('button', { 'aria-current': m === state.mod ? 'page' : null, onclick: () => { state.mod = m; render(); } }, h('b', {}, PAGES[m].code), PAGES[m].name))),
      h('div', { cls: 'who' }, me.name, h('br'), h('button', { onclick: async () => { await api('logout', {}); state.me = null; renderLogin(); } }, '로그아웃'))),
    h('main', {}, h('div', { cls: 'head' }, h('div', {}, h('h1', {}, page.name), h('p', {}, `영업일 ${me.biz_date}, 조회 기간 ${from} ~ ${to}`)),
      h('div', { cls: 'filters' }, pick(state.prop, [['', '전체 사업장'], ...casinoOpts], (v) => (state.prop = v), '사업장'), pick(state.range, [['7', '최근 7일'], ['30', '최근 30일'], ['90', '최근 90일'], ['year', '올해']], (v) => (state.range = v), '조회 기간'))),
      h('div', { cls: 'tabs', role: 'tablist' }, names.map((n) => h('button', { role: 'tab', 'aria-selected': n === cur ? 'true' : 'false', onclick: () => { state.tab[state.mod] = n; render(); } }, n))),
      state.flash ? h('p', { cls: 'msg' + (state.flash[1] ? ' bad' : ''), role: 'status' }, state.flash[0]) : null, state.flash ? h('br') : null, body));
  state.flash = null;
  if (!same) $('#root').replaceChildren(shell);
  try {
    const kids = await page.tabs[cur]();
    if (my !== seq || !state.me) return;
    body.replaceChildren(...kids);
  } catch (e) {
    if (my !== seq || !state.me) return;
    body.replaceChildren(h('p', { cls: 'msg bad' }, e.message));
  }
  if (same) { $('#root').replaceChildren(shell); scrollTo(0, keep); }
}
async function start() {
  state.me = await api('me');
  state.mod = state.me.modules[0];
  await render();
}
async function renderLogin() {
  tip();
  const { accounts } = await api('login').catch(() => ({ accounts: [] }));
  const id = h('input', { name: 'login', required: true, autocomplete: 'username' }), pw = h('input', { name: 'password', type: 'password', required: true, autocomplete: 'current-password' });
  const msg = h('p', { cls: 'msg bad', hidden: true, role: 'alert' });
  $('#root').replaceChildren(h('div', { cls: 'login' },
    h('div', { cls: 'side' }, h('h1', {}, '클라우드브로리조트 통합시스템'), h('p', {}, '카지노, 티켓, 호텔, 인사, 단가, 준법, 경영정보를 한 곳에서 운영합니다. 데모용 시스템이며 모든 자료는 가상입니다.')),
    h('div', { cls: 'box' }, h('h2', {}, '로그인'),
      h('form', { onsubmit: async (e) => { e.preventDefault(); try { await api('login', { login: id.value, password: pw.value }); await start(); } catch (err) { show(msg, err.message, true); } } },
        h('label', { cls: 'fld' }, '아이디', id), h('label', { cls: 'fld' }, '비밀번호', pw), h('button', { cls: 'btn' }, '로그인'), msg),
      accounts.length ? h('div', {}, h('br'), h('p', { cls: 'note' }, '데모 계정을 누르면 아이디가 입력됩니다'), h('div', { cls: 'accounts' }, accounts.map((a) => h('button', { cls: 'btn sub sm', type: 'button', onclick: () => { id.value = a.login; pw.focus(); } }, a.name)))) : null)));
}
start().catch(() => renderLogin());
