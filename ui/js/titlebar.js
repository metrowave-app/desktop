/* MetroWave Desktop - the app's top bar doubles as the window's title bar. GPL-3.0 */
import { h, icon, t } from './core.js';

const call = (name) => window.__TAURI_INTERNALS__?.invoke(`plugin:window|${name}`, { label: 'main' }).catch(() => {});
const BARS = '.top-bar, .player-top, .queue-top, nav, .brand';
const CONTROLS = 'button, a, input, form, [role=button], [role=switch]';

export function mountTitlebar() {
  if (!window.__TAURI_INTERNALS__) return;
  const make = (name, label, cls, run) => h('button.window-btn', { type: 'button', tabindex: '-1', 'aria-label': t(label), title: t(label), class: cls, onclick: run }, h('span', {}, icon(name, 18)));
  const size = make('Desktop.Maximize', 'x_win_maximize', '', () => call('toggle_maximize'));
  document.body.append(h('div.window-controls', {}, make('Desktop.Minimize', 'x_win_minimize', '', () => call('minimize')), size, make('Desktop.Close', 'x_win_close', 'close', () => call('close'))));
  document.body.classList.add('own-titlebar');
  document.body.append(h('img.brand', { src: 'icons/icon-192.png', alt: '', width: '36', height: '36', draggable: 'false' }));

  let shown = null;
  const sync = async () => {
    const full = (await call('is_maximized')) === true;
    if (full === shown) return;
    shown = full;
    const label = t(full ? 'x_win_restore' : 'x_win_maximize');
    size.firstChild.replaceChildren(icon(full ? 'Desktop.Restore' : 'Desktop.Maximize', 18));
    size.title = label;
    size.setAttribute('aria-label', label);
  };
  let timer = null;
  addEventListener('resize', () => (clearTimeout(timer), (timer = setTimeout(sync, 80))));
  sync();

  // Dragging starts with the first movement, so a double click still reaches the page.
  const onBar = (e) => e.button === 0 && e.target.closest(BARS) && !e.target.closest(CONTROLS);
  let from = null;
  addEventListener('mousedown', (e) => {
    from = onBar(e) ? [e.screenX, e.screenY] : null;
    if (from) (e.preventDefault(), document.activeElement?.blur?.());
  });
  addEventListener('mousemove', (e) => {
    if (!from) return;
    if (!(e.buttons & 1)) return (from = null);
    if (Math.hypot(e.screenX - from[0], e.screenY - from[1]) < 4) return;
    from = null;
    call('start_dragging');
  });
  addEventListener('mouseup', () => (from = null));
  addEventListener('dblclick', (e) => onBar(e) && call('internal_toggle_maximize'));
}
