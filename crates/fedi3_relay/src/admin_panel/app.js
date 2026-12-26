// SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
// SPDX-License-Identifier: AGPL-3.0-only

import { chart } from './charts.js';
import {
  bytes, clock, compact, dateTime, duration, has, lang, number, switchLanguage, t, when,
} from './texts.js';

// ---- Building blocks ----

/** Text always goes through text nodes: names and posts come from strangers. */
function h(tag, props = {}, ...children) {
  const node = document.createElement(tag);
  for (const [key, value] of Object.entries(props)) {
    if (value === undefined || value === null || value === false) continue;
    if (key === 'class') node.className = value;
    else if (key.startsWith('on')) node.addEventListener(key.slice(2), value);
    else if (key in node && key !== 'list') node[key] = value;
    else node.setAttribute(key, value === true ? '' : value);
  }
  node.append(...children.flat(Infinity).filter((c) => c !== null && c !== undefined && c !== false));
  return node;
}

const ICONS = {
  overview: 'M4 13h6V4H4zM14 20h6V4h-6zM4 20h6v-3H4z',
  analytics: 'M4 20V10M10 20V4M16 20v-7M21 20H3',
  reports: 'M5 21V4h13l-3 4.5L18 13H5',
  users: 'M9 11a3.5 3.5 0 1 0 0-7 3.5 3.5 0 0 0 0 7zM2.5 20c0-3.5 3-6 6.5-6s6.5 2.5 6.5 6M16 4.5a3.5 3.5 0 0 1 0 6M18 14.5c2 .8 3.5 2.8 3.5 5.5',
  notes: 'M5 4h14v16H5zM8.5 9h7M8.5 13h7M8.5 17h4',
  media: 'M4 5h16v14H4zM4 16l5-5 4 4 3-3 4 4M15.5 9.5h.01',
  blocks: 'M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM5.6 5.6l12.8 12.8',
  changes: 'M12 7v5l3 2M4 12a8 8 0 1 0 2.5-5.8M4 4v4h4',
  federation: 'M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM3 12h18M12 3c3 3 3 15 0 18M12 3c-3 3-3 15 0 18',
  queues: 'M4 13l3-8h10l3 8v6H4zM4 13h5l1 2h4l1-2h5',
  diagnostics: 'M3 12h4l3-8 4 16 3-8h4',
  logs: 'M4 5h16v14H4zM7.5 9.5l3 2.5-3 2.5M12.5 15h4',
  settings: 'M4 7h10M18 7h2M4 17h2M10 17h10M16 4.5v5M8 14.5v5',
  menu: 'M4 7h16M4 12h16M4 17h16',
  theme: 'M20 14A8.5 8.5 0 0 1 10 4a8.5 8.5 0 1 0 10 10z',
  logout: 'M14 4h5v16h-5M10 8l-4 4 4 4M6 12h9',
};

function icon(name) {
  const image = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  image.setAttribute('viewBox', '0 0 24 24');
  image.setAttribute('class', 'icon');
  image.setAttribute('aria-hidden', 'true');
  const path = document.createElementNS('http://www.w3.org/2000/svg', 'path');
  path.setAttribute('d', ICONS[name]);
  image.append(path);
  return image;
}

const button = (text, onclick, kind = '') => h('button', { type: 'button', class: kind, onclick }, text);
const badge = (text, kind = '') => h('span', { class: `badge ${kind}` }, text);
const empty = (text) => h('p', { class: 'empty' }, text);
const timeOf = (ms) => (ms ? h('time', { title: dateTime(ms) }, when(ms)) : t('never'));
const link = (url, text = url) =>
  (/^https?:\/\//.test(url)
    ? h('a', { href: url, target: '_blank', rel: 'noopener noreferrer' }, text)
    : text);

function toast(text, kind = 'ok') {
  const box = h('div', { class: `toast ${kind}` }, text);
  document.getElementById('toasts').append(box);
  setTimeout(() => box.remove(), kind === 'fail' ? 8000 : 4000);
}

/** `columns`: [label, class?]; `rows`: arrays of cells. */
function table(columns, rows, none) {
  if (rows.length === 0) return empty(none);
  return h('div', { class: 'table-wrap' }, h('table', {},
    h('thead', {}, h('tr', {}, columns.map(([label, kind]) => h('th', { class: kind }, label)))),
    h('tbody', {}, rows.map((cells) => h('tr', {}, cells.map((cell, i) =>
      h('td', { class: columns[i][1], 'data-label': columns[i][0] }, cell)))))));
}

function card(title, ...children) {
  return h('section', { class: 'card' }, title && h('h3', {}, title), children);
}

function field(label, input, help) {
  return h('label', { class: 'field' }, h('span', {}, label), input, help && h('small', {}, help));
}

function select(options, value, onchange) {
  const node = h('select', { onchange: () => onchange?.(node.value) },
    options.map(([id, label]) => h('option', { value: id, selected: id === value }, label)));
  return node;
}

/** A dialog with a form. `send` runs on confirmation; its failure keeps the dialog open. */
function dialog({ title, text, body = [], confirm, danger, send, ready = () => true }) {
  const failure = h('p', { class: 'failure', role: 'alert' });
  const ok = h('button', { type: 'submit', class: danger ? 'danger' : 'primary' }, confirm ?? '');
  const form = h('form', { method: 'dialog' }, h('h2', {}, title), text && h('p', {}, text), body, failure,
    h('div', { class: 'row end' }, button(t(send ? 'cancel' : 'close'), () => box.close()), send && ok));
  const box = h('dialog', { onclose: () => box.remove() }, form);
  const check = () => { ok.disabled = !ready(); };
  form.addEventListener('input', check);
  form.addEventListener('submit', async (e) => {
    e.preventDefault();
    if (!send || ok.disabled) return;
    ok.disabled = true;
    failure.textContent = '';
    try {
      await send();
      box.close();
    } catch (error) {
      if (error.status === 401) box.close();
      failure.textContent = error.message;
      check();
    }
  });
  document.body.append(box);
  box.showModal();
  check();
  return box;
}

function showToken(user, token) {
  const input = h('input', { readOnly: true, value: token, class: 'mono', onfocus: () => input.select() });
  dialog({
    title: t('tokenFor', { user }),
    text: t('tokenOnce'),
    body: [input, button(t('copy'), async () => {
      input.select();
      try {
        await navigator.clipboard.writeText(token);
        toast(t('copied'));
      } catch { /* The token stays selected, ready to be copied by hand. */ }
    })],
  });
}

// ---- Requests ----

async function api(method, path, body) {
  let resp;
  try {
    resp = await fetch(`/admin/${path}`, {
      method,
      headers: { 'X-Fedi3-Admin': '1', ...(body && { 'Content-Type': 'application/json' }) },
      body: body && JSON.stringify(body),
    });
  } catch {
    throw new Error(t('offline'));
  }
  if (resp.ok) {
    const json = resp.headers.get('content-type')?.includes('json');
    const data = json ? await resp.json() : await resp.text();
    return { data, total: Number(resp.headers.get('x-total-count') ?? 0) };
  }
  const error = new Error(resp.status === 429 ? t('limited') : `${resp.status} ${(await resp.text()).slice(0, 300)}`);
  error.status = resp.status;
  if (resp.status === 401) loginPage();
  throw error;
}

const get = async (path) => (await api('GET', path)).data;
const query = (values) => new URLSearchParams(
  Object.entries(values).filter(([, v]) => v !== '' && v !== undefined && v !== null)).toString();
const at = encodeURIComponent;

/** Asks for confirmation, makes the change and refreshes the page. */
function change({ title, text, confirm, danger, method, path, body, done, after }) {
  dialog({
    title, text, confirm, danger,
    send: async () => {
      const { data } = await api(method, path, body);
      toast(done ?? t('done'));
      after?.(data);
      refresh();
    },
  });
}

// ---- Pages ----

/** A list with filters above and pages below. `load(state)` returns [node, total]. */
function listPage(state, filters, load) {
  const body = h('div', { class: 'list' });
  const pager = h('div', { class: 'row end pager' });
  state.offset ??= 0;
  const size = state.limit;
  let last = 0;
  async function update() {
    last += 1;
    const mine = last;
    body.classList.add('stale');
    const [node, total] = await load(state);
    if (mine !== last) return;
    body.classList.remove('stale');
    body.replaceChildren(node);
    pager.replaceChildren();
    if (total > size) {
      const move = (by) => { state.offset += by; report(update()); };
      const before = button(t('previous'), () => move(-size));
      const after = button(t('next'), () => move(size));
      before.disabled = state.offset === 0;
      after.disabled = state.offset + size >= total;
      pager.append(h('span', { class: 'muted' }, t('range', {
        from: number(state.offset + 1), to: number(Math.min(total, state.offset + size)), total: number(total),
      })), before, after);
    }
  }
  const restart = (key) => (value) => {
    state[key] = value;
    state.offset = 0;
    report(update());
  };
  const bar = h('div', { class: 'row filters' }, filters(restart, state));
  return update().then(() => [bar, body, pager]);
}

function searchBox(value, onsearch) {
  let timer;
  const input = h('input', { type: 'search', placeholder: t('search'), 'aria-label': t('search'), value: value ?? '' });
  input.addEventListener('input', () => {
    clearTimeout(timer);
    timer = setTimeout(() => onsearch(input.value.trim()), 400);
  });
  return input;
}

const report = (promise) => promise.catch((e) => e.status !== 401 && toast(e.message, 'fail'));

function tile(label, value, note, target, kind = '') {
  return h(target ? 'a' : 'div', { class: `card tile ${kind}`, href: target && `#${target}` },
    h('span', { class: 'tile-label' }, label), h('strong', {}, value), note && h('span', { class: 'muted' }, note));
}

let lastRequests = null;

async function overviewPage() {
  const o = await get('overview');
  // The history changes slowly: it is read once a minute, the rest at each refresh.
  if (!pageState.history || Date.now() - pageState.historyAt > 60000) {
    pageState.history = await get('analytics?hours=24');
    pageState.historyAt = Date.now();
    pageState.charts = [
      historyChart(pageState.history, 'online', [['online_users']], 'line'),
      historyChart(pageState.history, 'requests', [['requests']], 'columns'),
    ];
  }
  const requests = o.since_start.requests;
  const elapsed = (o.time_ms - (lastRequests?.time ?? 0)) / 1000;
  const rate = lastRequests && requests >= lastRequests.requests && elapsed < 300
    ? (requests - lastRequests.requests) / Math.max(1, elapsed)
    : requests / Math.max(1, o.uptime_secs);
  lastRequests = { requests, time: o.time_ms };
  document.title = `${new URL(o.url).host} · ${t('title')}`;
  const s = o.system;
  const facts = [
    [t('version'), o.version],
    [t('uptime'), duration(o.uptime_secs)],
    [t('memory'), s.memory_bytes ? bytes(s.memory_bytes) : '–'],
    [t('database'), `${o.db_driver}, ${bytes(s.db_bytes)}`],
    [t('mediaBackend'), o.media_backend],
    [t('disk'), s.disk_total_bytes ? t('diskOf', { free: bytes(s.disk_free_bytes), total: bytes(s.disk_total_bytes) }) : '–'],
    [t('registrations'), t(o.registrations_open ? 'open' : 'closed')],
  ];
  return [
    h('p', { class: 'muted' }, link(o.url)),
    h('div', { class: 'tiles' },
      tile(t('onlineUsers'), number(o.online_users), `${t('ofTotal', { n: number(o.totals.users) })} · ${t('newWeek', { n: number(o.new_users_7d) })}`, 'users'),
      tile(t('openReports'), number(o.open_reports), null, 'reports', o.open_reports ? 'warn' : ''),
      tile(t('waiting'), compact(o.totals.queue_pending), null, 'queues'),
      tile(t('requestsPerSecond'), number(rate), t('sinceStart', { n: compact(requests) }), 'analytics'),
      tile(t('serverErrors'), compact(o.since_start.errors), t('fromStart'), 'logs'),
      tile(t('relaysOnline'), number(o.relays.online), t('ofTotal', { n: number(o.relays.total) }), 'federation'),
      tile(t('mediaUsed'), bytes(o.totals.media_bytes), t('files', { n: number(o.totals.media_items) }), 'media'),
      tile(t('indexedPosts'), compact(o.totals.notes), null, 'notes')),
    h('h2', {}, t('last24')),
    h('div', { class: 'charts' }, pageState.charts),
    card(t('server'), h('dl', { class: 'facts' }, facts.map(([k, v]) => [h('dt', {}, k), h('dd', {}, v)]))),
  ];
}

/** `lines`: [metric, legend key?]. */
function historyChart(history, name, lines, kind, options = {}) {
  return chart({
    title: t(`c_${name}`),
    times: history.times_ms,
    step: history.step_ms,
    kind,
    series: lines.map(([metric, label], i) => ({
      name: t(label ? `c_${label}` : `c_${name}`),
      values: Array.isArray(metric) ? metric : history.series[metric],
      slot: i + 1,
    })),
    ...options,
  });
}

const RANGES = [['24', 'h24'], ['168', 'd7'], ['720', 'd30'], ['2160', 'd90'], ['8760', 'd365']];

async function analyticsPage() {
  const hours = pageState.hours ?? '24';
  const history = await get(`analytics?hours=${hours}`);
  const { requests, latency_ms: latency } = history.series;
  const average = latency.map((ms, i) => (requests[i] ? Math.round((ms ?? 0) / requests[i]) : null));
  const size = { format: bytes, binary: true };
  const draw = (...args) => historyChart(history, ...args);
  return [
    h('div', { class: 'row filters' }, field(t('period'),
      select(RANGES.map(([id, key]) => [id, t(key)]), hours, (value) => {
        pageState.hours = value;
        refresh();
      }))),
    h('p', { class: 'muted' }, t(history.step_ms < 86400000 ? 'hourly' : 'daily'), ' ', t('historyNote')),
    h('div', { class: 'charts' },
      draw('requests', [['requests']], 'columns'),
      draw('online', [['online_users']], 'line'),
      draw('inbox', [['inbox']], 'columns'),
      draw('spool', [['spool_queued', 'queued'], ['spool_delivered', 'delivered']], 'columns'),
      draw('problems', [['errors', 'errors'], ['limited', 'limited']], 'columns'),
      draw('refused', [['spool_refused', 'spoolRefused'], ['uploads_refused', 'uploadsRefused']], 'columns'),
      draw('backend', [['db_busy', 'dbBusy'], ['redis_failures', 'redisFailures']], 'columns'),
      draw('latency', [[average]], 'line', { format: (ms) => `${compact(ms)} ms` }),
      draw('traffic', [['to_devices_bytes', 'to'], ['from_devices_bytes', 'from']], 'columns', size),
      draw('queue', [['queue_pending']], 'line'),
      draw('users', [['users']], 'line'),
      draw('notes', [['notes']], 'line'),
      draw('media', [['media_bytes']], 'line', size),
      draw('memory', [['memory_bytes']], 'line', size)),
  ];
}

const DURATIONS = [['', 'forever'], ['24', 'h24'], ['168', 'd7'], ['720', 'd30'], ['8760', 'd365']];

function blockDialog({ kind = 'domain', value = '', reason = '' } = {}) {
  const address = h('input', { value, required: true, placeholder: t(kind === 'domain' ? 'valueDomain' : 'valueActor') });
  const kinds = select([['domain', t('k_domain')], ['actor', t('k_actor')]], kind, (chosen) => {
    address.placeholder = t(chosen === 'domain' ? 'valueDomain' : 'valueActor');
  });
  const why = h('input', { value: reason, placeholder: t('optional') });
  const long = select(DURATIONS.map(([id, key]) => [id, t(key)]), '');
  dialog({
    title: t('addBlock'),
    text: t('blocksHelp'),
    body: [field(t('kind'), kinds), field(t('value'), address), field(t('reason'), why), field(t('duration'), long)],
    confirm: t('block'),
    danger: true,
    ready: () => address.value.trim() !== '',
    send: async () => {
      let target = address.value.trim();
      // People paste the address of a page: only its server is meant.
      if (kinds.value === 'domain') target = target.replace(/^https?:\/\//, '').replace(/[/:].*$/, '').toLowerCase();
      await api('POST', 'blocks', {
        kind: kinds.value,
        value: target,
        reason: why.value.trim() || null,
        expires_at_ms: long.value ? Date.now() + Number(long.value) * 3600000 : null,
      });
      toast(t('done'));
      refresh();
    },
  });
}

function removeNote(id) {
  change({
    title: t('removeNote'), text: t('removeNoteText'), confirm: t('remove'), danger: true,
    method: 'DELETE', path: `notes?${query({ id })}`, done: t('removed'),
  });
}

async function reportsPage() {
  const handled = pageState.handled ?? false;
  const { reports } = await get(`reports?resolved=${handled}`);
  const tabs = h('div', { class: 'row filters', role: 'group' }, [false, true].map((value) =>
    h('button', {
      type: 'button', class: 'tab', 'aria-pressed': String(value === handled),
      onclick: () => { pageState.handled = value; refresh(); },
    }, t(value ? 'handled' : 'toHandle'))));
  const cards = reports.map((r) => {
    let host = '';
    try { host = new URL(r.target).hostname; } catch { /* Not an address: no server to block. */ }
    return h('article', { class: 'card report' },
      h('h3', {}, link(r.target)),
      h('p', { class: 'muted' }, t('reportedBy', { who: r.reporter, when: when(r.created_at_ms) })),
      h('blockquote', {}, r.comment || t('noComment')),
      r.objects.length > 0 && [h('h4', {}, t('reportedPosts')), h('ul', { class: 'plain' }, r.objects.map((id) =>
        h('li', {}, link(id), ' ', button(t('remove'), () => removeNote(id), 'link danger'))))],
      h('div', { class: 'row' },
        !handled && button(t('resolve'), () => report(api('POST', `reports/${at(r.id)}/resolve`).then(() => {
          toast(t('done'));
          refresh();
        })), 'primary'),
        r.local_user
          ? button(t('openAccount'), () => userDialog(r.local_user))
          : [button(t('blockAccount'), () => blockDialog({ kind: 'actor', value: r.target, reason: r.comment.slice(0, 200) })),
            host && button(t('blockServer'), () => blockDialog({ value: host, reason: r.comment.slice(0, 200) }))]));
  });
  return [tabs, cards.length ? cards : empty(t('noReports'))];
}

function userState(user) {
  if (user.disabled) return badge(t('disabledOne'), 'fail');
  return user.online ? badge(t('online'), 'ok') : badge(t('offlineState'));
}

const userLink = (name) => button(`@${name}`, () => userDialog(name), 'link');

function usersPage() {
  pageState.limit = 50;
  return listPage(pageState, (set, state) => [
    searchBox(state.q, set('q')),
    field(t('status'), select([['', t('all')], ['online', t('online')], ['offline', t('offlineState')], ['disabled', t('disabledState')]], state.status, set('status'))),
    field(t('sort'), select([['', t('sortNew')], ['name', t('sortName')], ['queue', t('sortQueue')], ['media', t('sortMedia')]], state.sort, set('sort'))),
    button(t('newAccount'), newAccount, 'primary push'),
  ], async (state) => {
    const { data, total } = await api('GET', `users?${query(state)}`);
    return [table(
      [[t('account')], [t('status')], [t('waiting'), 'num'], [t('mediaUsed'), 'num'], [t('created')]],
      data.map((u) => [userLink(u.username), userState(u), number(u.queue_pending), bytes(u.media_bytes), timeOf(u.created_at_ms)]),
      t('noUsers')), total];
  });
}

function newAccount() {
  const name = h('input', { autocapitalize: 'none', autocomplete: 'off', spellcheck: false });
  dialog({
    title: t('newAccount'),
    body: [field(t('username'), name, t('usernameHelp'))],
    confirm: t('create'),
    ready: () => /^[a-z0-9_-]{1,64}$/.test(name.value),
    send: async () => {
      const { data } = await api('POST', 'users', { username: name.value });
      showToken(data.username, data.token);
      refresh();
    },
  });
}

async function userDialog(name) {
  let u;
  try {
    u = await get(`users/${at(name)}`);
  } catch (error) {
    if (error.status !== 401) toast(error.message, 'fail');
    return;
  }
  const path = `users/${at(name)}`;
  const c = u.connection;
  const facts = [
    [t('status'), userState(u)],
    [t('value'), link(u.actor_url)],
    [t('created'), dateTime(u.created_at_ms)],
    u.online && [t('device'), t('connections', { n: c.connections, version: c.core_version ?? '?' })],
    u.moved_to && [t('movedTo'), link(u.moved_to)],
    [t('waiting'), `${number(u.spool.count)} (${bytes(u.spool.bytes)})`],
    [t('mediaUsed'), `${bytes(u.media.bytes)}, ${t('files', { n: number(u.media.count) })}`],
  ].filter(Boolean);
  let box;
  const act = (options) => () => {
    box.close();
    change({ ...options, title: options.confirm });
  };
  const word = h('input', { autocomplete: 'off', 'aria-label': t('username') });
  const remove = () => {
    box.close();
    dialog({
      title: t('deleteUser'), text: t('deleteUserText', { user: name }), body: [word], confirm: t('deleteUser'), danger: true,
      ready: () => word.value === name,
      send: async () => {
        await api('DELETE', path);
        toast(t('done'));
        refresh();
      },
    });
  };
  box = dialog({
    title: `@${name}`,
    body: [
      h('dl', { class: 'facts' }, facts.map(([k, v]) => [h('dt', {}, k), h('dd', {}, v)])),
      u.spool.errors.length > 0 && [h('h4', {}, t('deliveryErrors')), errorsTable(u.spool.errors, false)],
      h('div', { class: 'row' },
        u.media.count > 0 && h('a', { class: 'button', href: `#media?user=${at(name)}`, onclick: () => box.close() }, t('media')),
        u.online && button(t('disconnect'), act({ confirm: t('disconnect'), text: t('disconnectText', { user: name }), method: 'POST', path: `${path}/disconnect` })),
        u.spool.count > 0 && button(t('retryQueue'), () => { box.close(); retryQueue(name); }),
        button(t('rotate'), act({
          confirm: t('rotate'), text: t('rotateText', { user: name }), danger: true, method: 'POST', path: `${path}/rotate_token`,
          after: (data) => showToken(name, data.token),
        })),
        u.disabled
          ? button(t('enable'), act({ confirm: t('enable'), method: 'POST', path: `${path}/enable` }), 'primary')
          : button(t('disable'), act({ confirm: t('disable'), text: t('disableText', { user: name }), danger: true, method: 'POST', path: `${path}/disable` }), 'danger'),
        button(t('deleteUser'), remove, 'danger')),
    ],
  });
}

function retryQueue(name) {
  report(api('POST', `users/${at(name)}/queue/retry`).then(({ data }) => {
    toast(t('retryDone', { n: number(data.rearmed) }));
    refresh();
  }));
}

function notesPage() {
  pageState.limit = 30;
  return listPage(pageState, (set, state) => [searchBox(state.q, set('q')), h('p', { class: 'muted' }, t('notesHelp'))],
    async (state) => {
      const { data, total } = await api('GET', `notes?${query(state)}`);
      return [table([[t('text'), 'wide'], [t('author')], [t('published')], ['']],
        data.map((n) => [h('div', { class: 'post' }, n.text || link(n.id)), n.actor ? link(n.actor, shortActor(n.actor)) : '–',
          link(n.id, when(n.published_ms)), button(t('remove'), () => removeNote(n.id), 'link danger')]),
        t('noNotes')), total];
    });
}

function shortActor(url) {
  try {
    const { hostname, pathname } = new URL(url);
    return `@${decodeURIComponent(pathname.split('/').filter(Boolean).pop() ?? '')}@${hostname}`;
  } catch {
    return url;
  }
}

function mediaPage(params) {
  pageState.limit = 50;
  pageState.user ??= params.get('user') ?? '';
  return listPage(pageState, (set, state) => [
    searchBox(state.user, set('user')),
    field(t('sort'), select([['', t('sortNew')], ['size', t('sortSize')]], state.sort, set('sort'))),
  ], async (state) => {
    const { data, total } = await api('GET', `media?${query(state)}`);
    return [table([[t('account')], [t('type')], [t('size'), 'num'], [t('uploaded')], ['']],
      data.map((m) => [userLink(m.username), m.media_type, bytes(m.size), timeOf(m.created_at_ms),
        h('span', { class: 'row' }, link(m.url, t('openFile')), button(t('remove'), () => change({
          title: t('removeMedia'), text: t('removeMediaText', { user: m.username }), confirm: t('removeMedia'), danger: true,
          method: 'DELETE', path: `media/${at(m.username)}/${at(m.id)}`,
        }), 'link danger'))]),
      t('noMedia')), total];
  });
}

async function blocksPage() {
  const { blocks } = await get('blocks');
  const ended = (b) => b.expires_at_ms && b.expires_at_ms < Date.now();
  return [
    h('div', { class: 'row filters' }, h('p', { class: 'muted' }, t('blocksHelp')), button(t('addBlock'), () => blockDialog(), 'primary push')),
    table([[t('value'), 'wide'], [t('kind')], [t('reason')], [t('added')], [t('expires')], ['']],
      blocks.map((b) => [b.value, t(`k_${b.kind}`), b.reason || '–', timeOf(b.created_at_ms),
        ended(b) ? badge(t('expired')) : b.expires_at_ms ? timeOf(b.expires_at_ms) : t('forever'),
        button(t('unblock'), () => change({
          title: t('unblock'), text: t('unblockText', { value: b.value }), confirm: t('unblock'),
          method: 'DELETE', path: `blocks?${query({ kind: b.kind, value: b.value })}`,
        }), 'link')]),
      t('noBlocks')),
  ];
}

function changesPage() {
  pageState.limit = 50;
  return listPage(pageState, () => [], async (state) => {
    const { data, total } = await api('GET', `audit?changes=true&${query(state)}`);
    return [table([[t('when')], [t('what')], [t('subject'), 'wide'], [t('from')], [t('outcome')]],
      data.map((c) => [timeOf(c.created_at_ms), has(`a_${c.action}`) ? t(`a_${c.action}`) : c.action,
        [c.username && `@${c.username}`, c.detail].filter(Boolean).join(' · ') || '–',
        h('span', { title: c.user_agent ?? '' }, c.ip ?? '–'),
        badge(t(c.ok ? 'succeeded' : 'failed'), c.ok ? 'ok' : 'fail')]),
      t('noChanges')), total];
  });
}

async function federationPage() {
  const f = await get('federation');
  const add = () => {
    const address = h('input', { type: 'url', placeholder: 'https://relay.example' });
    dialog({
      title: t('addRelay'),
      body: [field(t('relayAddress'), address)],
      confirm: t('add'),
      ready: () => /^https?:\/\/[^/\s]+\/?$/.test(address.value.trim()),
      send: async () => {
        await api('POST', 'peers', { url: address.value.trim() });
        toast(t('done'));
        refresh();
      },
    });
  };
  return [
    h('div', { class: 'row title-row' }, h('h2', {}, t('relays')), button(t('addRelay'), add, 'primary push')),
    table([[t('relayAddress'), 'wide'], [t('status')], [t('onlineUsers'), 'num'], [t('origin')], [t('lastSeen')], ['']],
      f.relays.map((r) => [link(r.url), r.online ? badge(t('online'), 'ok') : badge(t('offlineState')),
        r.total_users === null ? '–' : `${number(r.online_users)} / ${number(r.total_users)}`,
        t(r.added ? 'byYou' : r.seed ? 'seed' : 'discovered'), timeOf(r.last_seen_ms),
        r.added && button(t('remove'), () => change({
          title: t('removeRelay'), text: t('removeRelayText', { value: r.url }), confirm: t('removeRelay'), danger: true,
          method: 'DELETE', path: `peers?${query({ url: r.url })}`,
        }), 'link danger')]),
      t('noRelays')),
    h('h2', {}, t('instances')),
    h('p', { class: 'muted' }, t('instancesHelp', { time: duration(f.window_secs) })),
    table([[t('domain'), 'wide'], [t('activities'), 'num'], [t('lastActivity')], ['']],
      f.instances.map((i) => [i.domain, number(i.activities), timeOf(i.last_ms),
        i.blocked ? badge(t('blockedState'), 'fail') : button(t('block'), () => blockDialog({ value: i.domain }), 'link danger')]),
      t('noInstances')),
  ];
}

function errorsTable(errors, names = true) {
  return table([names && [t('account')], [t('answer')], [t('error'), 'wide'], [t('count'), 'num']].filter(Boolean),
    errors.map((e) => [names && userLink(e.username), e.status ?? '–', h('code', {}, e.error ?? '–'), number(e.count)]
      .filter((cell) => cell !== false)),
    t('noErrors'));
}

async function queuesPage() {
  const q = await get('queues');
  const part = (used, max) => (max ? used / max : 0);
  return [
    h('p', { class: 'muted' }, t('queuesHelp', { rows: q.max_rows ? number(q.max_rows) : '∞', bytes: q.max_bytes ? bytes(q.max_bytes) : '∞' })),
    table([[t('account')], [t('status')], [t('waiting'), 'num'], [t('size'), 'num'], [t('filled')], [t('oldest')], [t('lastAttempt')], ['']],
      q.queues.map((u) => {
        const filled = Math.min(1, Math.max(part(u.pending, q.max_rows), part(u.bytes, q.max_bytes)));
        const percent = `${Math.round(filled * 100)}%`;
        const meter = h('span', { class: `meter ${filled >= 1 ? 'fail' : filled >= 0.8 ? 'warn' : ''}` }, h('span'));
        meter.firstChild.style.width = percent;
        return [userLink(u.username), userState(u), number(u.pending), bytes(u.bytes),
          h('span', { class: 'row tight' }, meter, percent), timeOf(u.oldest_ms), timeOf(u.last_attempt_ms),
          button(t('retryQueue'), () => retryQueue(u.username), 'link')];
      }),
      t('noQueues')),
    h('h2', {}, t('errorsTitle')),
    errorsTable(q.errors),
  ];
}

async function diagnosticsPage() {
  const { checks } = await get(`diagnostics?lang=${lang}`);
  const order = ['fail', 'warn', 'ok', 'info'];
  const problems = checks.filter((c) => c.status === 'fail' || c.status === 'warn').length;
  checks.sort((a, b) => order.indexOf(a.status) - order.indexOf(b.status));
  return [
    h('div', { class: 'row filters' }, h('p', { class: 'lead' }, problems ? t('problems', { n: problems }) : t('allGood')),
      button(t('runAgain'), refresh, 'push')),
    h('ul', { class: 'checks' }, checks.map((c) => h('li', { class: 'card' },
      badge(t(`s_${c.status}`), c.status), h('div', {}, h('strong', {}, c.title), h('p', {}, c.detail))))),
  ];
}

async function logsPage(params, signal) {
  const state = pageState;
  state.level ??= 'info';
  state.follow ??= true;
  const lines = h('ol', { class: 'log', tabIndex: 0, 'aria-label': t('logs') });
  const detail = h('div', { class: 'row' });
  let last = 0;
  async function read(from) {
    const data = await get(`logs?${query({ after: from, level: state.level, q: state.q, limit: from ? 2000 : 500 })}`);
    if (signal.aborted) return;
    // A smaller number means that the relay started again.
    if (data.last < last || from === 0) lines.replaceChildren();
    if (data.last < last) {
      last = 0;
      await read(0);
      return;
    }
    last = data.last;
    const bottom = lines.scrollHeight - lines.scrollTop - lines.clientHeight < 40 || from === 0;
    lines.append(...data.lines.map((l) => h('li', { class: l.level.toLowerCase() },
      h('time', { title: dateTime(l.time_ms) }, clock(l.time_ms, true)), h('b', {}, l.level), h('span', {}, l.message))));
    while (lines.childElementCount > 2000) lines.firstChild.remove();
    if (bottom) lines.scrollTop = lines.scrollHeight;
    lines.dataset.empty = lines.childElementCount ? '' : t('noLogs');
    const set = (level) => () => report(api('PUT', 'logs/level', { level, minutes: 15 }).then(() => read(last)));
    detail.replaceChildren(...(data.raised
      ? [h('span', { class: 'muted' }, t('detailUntil', { level: data.raised.level, time: clock(data.raised.until_ms) })), button(t('lessDetail'), set('info'))]
      : [button(t('moreDetail'), set('debug'))]));
  }
  const again = (key) => (value) => { state[key] = value; report(read(0)); };
  await read(0);
  const timer = setInterval(() => {
    if (signal.aborted) clearInterval(timer);
    else if (state.follow && !document.hidden) read(last).catch(() => {});
  }, 4000);
  const follow = h('input', { type: 'checkbox', checked: state.follow, onchange: () => { state.follow = follow.checked; } });
  requestAnimationFrame(() => { lines.scrollTop = lines.scrollHeight; });
  return [
    h('div', { class: 'row filters' }, searchBox(state.q, again('q')),
      field(t('level'), select([['error', t('l_error')], ['warn', t('l_warn')], ['info', t('l_info')], ['trace', t('l_trace')]], state.level, again('level'))),
      h('label', { class: 'check' }, follow, t('follow')), h('span', { class: 'push' }), detail),
    lines,
    h('p', { class: 'muted' }, t('logsHelp')),
  ];
}

async function settingsPage() {
  const s = await get('settings');
  const r = s.allow_self_register;
  const put = (value) => report(api('PUT', 'settings', { allow_self_register: value }).then(() => {
    toast(t('done'));
    refresh();
  }));
  const toggle = h('input', { type: 'checkbox', role: 'switch', checked: r.value, onchange: () => put(toggle.checked) });
  const show = (value) => {
    if (value === true || value === false) return t(value ? 'yes' : 'no');
    if (value === null || value === '') return t('notSet');
    return Array.isArray(value) ? value.join(', ') || t('none') : String(value);
  };
  return [
    card(t('registrations'),
      h('label', { class: 'check' }, toggle, t('selfRegister')),
      h('p', { class: 'muted' }, t('selfRegisterHelp', { value: t(r.configured ? 'open' : 'closed') })),
      r.value !== r.configured && button(t('backToEnv'), () => put(null))),
    card(t('search'), h('p', { class: 'muted' }, t('reindexHelp')),
      button(t('reindex'), () => change({ title: t('reindex'), confirm: t('start'), method: 'POST', path: 'reindex' }))),
    h('h2', {}, t('environment')),
    h('p', { class: 'muted' }, t('environmentHelp')),
    Object.entries(s.environment).map(([group, values]) => card(t(`e_${group}`),
      h('dl', { class: 'facts env' }, Object.entries(values).map(([k, v]) => [h('dt', {}, h('code', {}, k)), h('dd', {}, show(v))])))),
  ];
}

// ---- Frame ----

const MENU = [
  ['groupStatus', { overview: overviewPage, analytics: analyticsPage }],
  ['groupModeration', { reports: reportsPage, users: usersPage, notes: notesPage, media: mediaPage, blocks: blocksPage, changes: changesPage }],
  ['groupNetwork', { federation: federationPage, queues: queuesPage }],
  ['groupSystem', { diagnostics: diagnosticsPage, logs: logsPage, settings: settingsPage }],
];
const PAGES = Object.assign({}, ...MENU.map(([, pages]) => pages));
const OVERVIEW_REFRESH_MS = 15000;

let pageState = {};
let current = '';
let leaving = new AbortController();
let main = null;

function setTheme(theme) {
  document.documentElement.dataset.theme = theme;
  localStorage.setItem('fedi3-admin-theme', theme);
}

function toggleTheme() {
  const dark = document.documentElement.dataset.theme
    ? document.documentElement.dataset.theme === 'dark'
    : matchMedia('(prefers-color-scheme: dark)').matches;
  setTheme(dark ? 'light' : 'dark');
}

/** Loads the page of the address. What is on screen stays until the new one is ready. */
async function show() {
  const [name, params] = location.hash.slice(1).split('?');
  const page = name in PAGES ? name : 'overview';
  const changed = page !== current || Boolean(params);
  if (changed) {
    pageState = {};
    main.replaceChildren(h('h1', {}, t(page)), h('p', { class: 'muted' }, t('loading')));
    window.scrollTo(0, 0);
  }
  current = page;
  leaving.abort();
  leaving = new AbortController();
  const { signal } = leaving;
  document.body.classList.remove('menu-open');
  for (const item of document.querySelectorAll('nav a')) {
    if (item.hash === `#${page}`) item.setAttribute('aria-current', 'page');
    else item.removeAttribute('aria-current');
  }
  try {
    const content = await PAGES[page](new URLSearchParams(params), signal);
    if (!signal.aborted) main.replaceChildren(h('h1', {}, t(page)), ...content.flat().filter(Boolean));
  } catch (error) {
    if (signal.aborted || error.status === 401) return;
    if (changed) main.replaceChildren(h('h1', {}, t(page)), h('p', { class: 'failure', role: 'alert' }, error.message), button(t('retry'), refresh));
    else toast(error.message, 'fail');
  }
}

const refresh = () => { if (main) show(); };

function frame() {
  main = h('main', { id: 'main' });
  const item = (name) => h('a', { href: `#${name}` }, icon(name), h('span', {}, t(name)));
  const tool = (name, label, onclick) => h('button', { type: 'button', class: 'tool', title: label, 'aria-label': label, onclick }, icon(name));
  document.getElementById('app').replaceChildren(
    h('header', { class: 'top' }, tool('menu', t('menu'), () => document.body.classList.toggle('menu-open')), h('strong', {}, 'Fedi3 relay')),
    h('nav', { 'aria-label': t('menu') },
      h('div', { class: 'brand' }, h('img', { src: '/admin/assets/icon.png', alt: '', width: 28, height: 28 }), h('div', {}, h('strong', {}, 'Fedi3 relay'), h('span', { class: 'muted' }, location.host))),
      MENU.map(([group, pages]) => [h('h2', {}, t(group)), Object.keys(pages).map(item)]),
      h('div', { class: 'row tools' },
        tool('theme', t('theme'), toggleTheme), button(t('language'), switchLanguage, 'link'),
        h('span', { class: 'push' }),
        tool('logout', t('logout'), () => report(api('DELETE', 'session').then(loginPage))))),
    h('div', { class: 'shade', onclick: () => document.body.classList.remove('menu-open') }),
    main);
  current = '';
  show();
}

function loginPage() {
  main = null;
  leaving.abort();
  document.title = t('title');
  const token = h('input', { type: 'password', name: 'password', autocomplete: 'current-password', required: true });
  const failure = h('p', { class: 'failure', role: 'alert' });
  const send = async (e) => {
    e.preventDefault();
    failure.textContent = '';
    try {
      const resp = await fetch('/admin/session', { method: 'POST', headers: { Authorization: `Bearer ${token.value.trim()}` } });
      if (resp.ok) frame();
      else failure.textContent = t(resp.status === 401 ? 'wrongToken' : resp.status === 429 ? 'limited' : 'offline');
    } catch {
      failure.textContent = t('offline');
    }
  };
  document.getElementById('app').replaceChildren(h('form', { class: 'card login', onsubmit: send },
    h('img', { src: '/admin/assets/icon.png', alt: '', width: 48, height: 48 }),
    h('h1', {}, t('title')), h('p', { class: 'muted' }, location.host),
    // Password managers keep one token for each relay.
    h('input', { name: 'username', autocomplete: 'username', value: 'relay-admin', hidden: true }),
    field(t('token'), token, t('tokenHelp')), failure,
    h('button', { class: 'primary' }, t('login')), button(t('language'), switchLanguage, 'link')));
  token.focus();
}

document.documentElement.lang = lang;
const savedTheme = localStorage.getItem('fedi3-admin-theme');
if (savedTheme) document.documentElement.dataset.theme = savedTheme;
window.addEventListener('hashchange', refresh);
setInterval(() => {
  if (main && current === 'overview' && !document.hidden) show();
}, OVERVIEW_REFRESH_MS);
// The session is a cookie that this page cannot read: ask the relay whether it is valid.
fetch('/admin/settings', { headers: { 'X-Fedi3-Admin': '1' } })
  .then((resp) => (resp.status === 401 ? loginPage() : frame()))
  .catch(frame);
