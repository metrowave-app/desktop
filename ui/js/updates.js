/* MetroWave Desktop - background updates. The work is done in src-tauri/src/update.rs. GPL-3.0 */
import { h, icon, t } from './core.js';
import { API } from './config.js';
import { button, toast } from './ui.js';

const ask = (route = 'status', method = 'GET') => fetch(`${API}/api/update/${route}`, { method }).then((r) => r.json());
const restart = () => ask('restart', 'POST').catch(() => toast(t('error_occurred')));

const watchers = new Set();
let told = null;
/** Called by the program whenever the state of an update changes. */
export async function updateNews() {
  const state = await ask().catch(() => null);
  if (!state) return;
  watchers.forEach((paint) => paint(state));
  if (told === state.version || !['ready', 'available'].includes(state.step)) return;
  told = state.version;
  if (state.step === 'ready') toast(t('x_up_ready', state.version), { label: t('x_up_restart'), run: restart });
  else toast(t('x_up_available', state.version), { label: t('x_up_get'), run: () => window.open(state.page) });
}

export function updateCard() {
  const text = h('span.body-s.dim'), action = h('span'), busy = h('i.up-busy');
  const toggle = h('button.set-row', { type: 'button', role: 'switch', onclick: () => ask(toggle.getAttribute('aria-checked') === 'true' ? 'off' : 'on', 'POST').then(paint) },
    h('span.set-text', {}, h('span.body-l', {}, t('x_up_auto')), h('span.body-s.dim', {}, t('x_up_auto_note'))), h('span.switch', {}, h('i', {}, icon('Filled.Check', 14))));
  const row = h('div.set-row.update', {}, h('span.set-ic', {}, icon('Desktop.Update', 24)), h('span.set-text', {}, h('span.body-l', {}, t('x_up_title')), text), action, busy);
  let seen = false;
  function paint(s) {
    if (row.isConnected) seen = true;
    else if (seen) return watchers.delete(paint);
    toggle.setAttribute('aria-checked', String(s.auto));
    toggle.hidden = s.manual;
    text.textContent = t('x_up_' + s.step, s.version);
    row.classList.toggle('working', /checking|downloading/.test(s.step));
    action.replaceChildren(s.step === 'ready' ? button(t('x_up_restart'), restart, 'filled') : s.step === 'available' ? button(t('x_up_get'), () => window.open(s.page), 'filled') : button(t('x_up_check'), () => ask('check', 'POST').then(paint), 'tonal'));
  }
  watchers.add(paint);
  ask().then(paint).catch(() => {});
  return h('section.set-group', {}, h('div.group', {}, row, toggle));
}
