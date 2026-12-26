// SPDX-FileCopyrightText: 2026 RedHunt07 - FEDI3 Project
// SPDX-License-Identifier: AGPL-3.0-only

import { clock, compact, day, t } from './texts.js';

const NS = 'http://www.w3.org/2000/svg';
const HEIGHT = 190;
const PAD = { top: 12, right: 10, bottom: 24, left: 54 };

function svg(name, attributes = {}, parent) {
  const node = document.createElementNS(NS, name);
  for (const [key, value] of Object.entries(attributes)) node.setAttribute(key, value);
  if (parent) parent.append(node);
  return node;
}

function html(name, className, text) {
  const node = document.createElement(name);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
}

/** Round steps: 1, 2 or 5 times a power of `base` units. */
function ticks(max, binary) {
  const unit = binary ? 1024 ** Math.floor(Math.log(Math.max(max, 1)) / Math.log(1024)) : 1;
  const top = Math.max(max / unit, binary ? 0.001 : 1);
  const rough = top / 3;
  const power = 10 ** Math.floor(Math.log10(rough));
  let step = [1, 2, 5, 10].map((m) => m * power).find((s) => s >= rough);
  if (!binary) step = Math.max(1, step);
  const out = [];
  for (let value = 0; value < top + step; value += step) out.push(value * unit);
  return out;
}

/**
 * One chart with its own axis, a readout that follows the pointer or the arrow keys, and
 * the same data as a table.
 *
 * `series`: [{ name, values, slot }], `kind`: 'columns' or 'line'.
 */
export function chart({ title, times, step, series, kind, format = compact, binary = false }) {
  const daily = step >= 86400000;
  const moment = (ms) => (daily ? day(ms, true) : `${day(ms)}, ${clock(ms)}`);
  const card = html('section', 'card chart');
  const head = html('header', 'chart-head');
  head.append(html('h3', '', title));
  const toggle = html('button', 'link', t('asTable'));
  toggle.type = 'button';
  head.append(toggle);
  card.append(head);

  if (series.length > 1) {
    const legend = html('ul', 'legend');
    for (const s of series) {
      const item = html('li', '', s.name);
      item.prepend(html('span', `key slot-${s.slot}`));
      legend.append(item);
    }
    card.append(legend);
  }

  const known = series.flatMap((s) => s.values).filter((v) => v !== null);
  if (known.length === 0) {
    toggle.remove();
    card.append(html('p', 'empty', t('noData')));
    return card;
  }

  const plot = html('div', 'plot');
  plot.tabIndex = 0;
  plot.setAttribute('role', 'img');
  plot.setAttribute('aria-label', title);
  const readout = html('div', 'readout');
  readout.hidden = true;
  const live = html('span', 'hidden-text');
  live.setAttribute('aria-live', 'polite');
  card.append(plot, live);

  const levels = ticks(Math.max(...known), binary);
  const top = levels[levels.length - 1];
  let width = 0;
  let x = () => 0;
  let marker = null;

  function draw() {
    width = plot.clientWidth;
    if (width === 0) return;
    const image = svg('svg', { width, height: HEIGHT, 'aria-hidden': 'true' });
    const inner = { w: width - PAD.left - PAD.right, h: HEIGHT - PAD.top - PAD.bottom };
    const band = inner.w / times.length;
    x = (i) => PAD.left + band * (i + 0.5);
    const y = (v) => PAD.top + inner.h * (1 - v / top);
    for (const level of levels) {
      svg('line', { x1: PAD.left, x2: width - PAD.right, y1: y(level), y2: y(level), class: 'grid' }, image);
      svg('text', { x: PAD.left - 8, y: y(level) + 4, class: 'tick', 'text-anchor': 'end' }, image).textContent = format(level);
    }
    const labels = Math.max(2, Math.min(times.length, Math.floor(inner.w / 80)));
    const every = Math.ceil(times.length / labels);
    // Counted from the end, so that the last moment has its label.
    for (let i = times.length - 1; i >= 0; i -= every) {
      const short = daily || step * times.length > 2 * 86400000 ? day(times[i], daily) : clock(times[i]);
      const half = 20;
      const at = Math.min(Math.max(x(i), PAD.left + half), width - PAD.right - half);
      svg('text', { x: at, y: HEIGHT - 6, class: 'tick', 'text-anchor': 'middle' }, image).textContent = short;
    }
    marker = svg('line', { y1: PAD.top, y2: PAD.top + inner.h, class: 'marker', visibility: 'hidden' }, image);

    if (kind === 'columns') {
      const gap = band > 4 ? 2 : 0;
      const each = Math.min(24, (band - gap) / series.length);
      series.forEach((s, n) => {
        s.values.forEach((value, i) => {
          if (!value) return;
          const left = x(i) + (n - series.length / 2) * each;
          const height = Math.max(1, inner.h * (value / top));
          const w = Math.max(1, each - (series.length > 1 && each > 5 ? 2 : 0));
          const r = Math.min(4, w / 2, height);
          const base = PAD.top + inner.h;
          svg('path', {
            d: `M${left},${base}v${-(height - r)}q0,${-r} ${r},${-r}h${w - 2 * r}q${r},0 ${r},${r}v${height - r}z`,
            class: `fill slot-${s.slot}`,
          }, image);
        });
      });
    } else {
      for (const s of series) {
        let path = '';
        let previous = null;
        s.values.forEach((value, i) => {
          if (value === null) {
            previous = null;
            return;
          }
          const alone = previous === null && (s.values[i + 1] ?? null) === null;
          if (alone) svg('circle', { cx: x(i), cy: y(value), r: 4, class: `fill slot-${s.slot}` }, image);
          path += `${previous === null ? 'M' : 'L'}${x(i)},${y(value)}`;
          previous = value;
        });
        svg('path', { d: path, class: `stroke slot-${s.slot}` }, image);
      }
    }
    plot.replaceChildren(image, readout);
  }

  let current = null;
  function show(i, speak = false) {
    current = Math.min(times.length - 1, Math.max(0, i));
    readout.replaceChildren(html('div', 'readout-time', moment(times[current])));
    for (const s of series) {
      const value = s.values[current];
      const row = html('div', 'readout-row');
      row.append(html('span', `key line slot-${s.slot}`), html('strong', '', value === null ? '–' : format(value)));
      if (series.length > 1) row.append(html('span', '', s.name));
      readout.append(row);
    }
    readout.hidden = false;
    marker?.setAttribute('x1', x(current));
    marker?.setAttribute('x2', x(current));
    marker?.setAttribute('visibility', 'visible');
    const left = x(current) + 12;
    readout.style.left = `${left + readout.offsetWidth > width ? x(current) - 12 - readout.offsetWidth : left}px`;
    if (speak) live.textContent = readout.innerText;
  }
  function hide() {
    current = null;
    readout.hidden = true;
    marker?.setAttribute('visibility', 'hidden');
  }
  plot.addEventListener('pointermove', (e) => {
    const at = e.clientX - plot.getBoundingClientRect().left - PAD.left;
    show(Math.floor((at / (width - PAD.left - PAD.right)) * times.length));
  });
  plot.addEventListener('pointerleave', hide);
  plot.addEventListener('blur', hide);
  plot.addEventListener('keydown', (e) => {
    const move = { ArrowLeft: -1, ArrowRight: 1 }[e.key];
    if (!move) return;
    e.preventDefault();
    show((current ?? times.length) + move, true);
  });

  const table = html('div', 'table-wrap chart-table');
  table.hidden = true;
  toggle.addEventListener('click', () => {
    table.hidden = !table.hidden;
    plot.hidden = !table.hidden;
    toggle.textContent = t(table.hidden ? 'asTable' : 'asChart');
    if (table.childElementCount === 0) {
      const grid = html('table');
      const header = grid.createTHead().insertRow();
      header.append(html('th', '', t('time')), ...series.map((s) => html('th', 'num', s.name)));
      const body = grid.createTBody();
      for (let i = times.length - 1; i >= 0; i -= 1) {
        const row = body.insertRow();
        row.append(html('td', '', moment(times[i])));
        for (const s of series) row.append(html('td', 'num', s.values[i] === null ? '–' : format(s.values[i])));
      }
      table.append(grid);
    }
  });
  card.append(table);
  new ResizeObserver(() => {
    if (plot.clientWidth !== width) draw();
  }).observe(plot);
  return card;
}
