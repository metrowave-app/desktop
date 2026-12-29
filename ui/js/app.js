/* MetroWave Desktop - start-up, navigation and service worker. GPL-3.0 */
import { h, icon, t, on, emit, settings, loadStrings, loadLibrary, applyTheme } from './core.js';

await Promise.all([loadStrings(), loadLibrary()]);
const [{ restore }, screens, { settingsScreen }, { mountPlayer, closePlayer, playerOpen }, ui] = await Promise.all([
  import('./player.js'), import('./screens.js'), import('./settings.js'), import('./nowplaying.js'), import('./ui.js'),
]);

import { mountDesktop } from './desktop.js';
import { signIn } from './accounts.js';
import { button, overlay } from './ui.js';
import { spAccount, ytAccount } from './api.js';

const TABS = [['home', 'home', 'Home', screens.home], ['search', 'search', 'Search', screens.search], ['library', 'library', 'LibraryMusic', screens.library]];
const ROUTES = { artist: screens.artist, collection: screens.collectionScreen, auto: screens.autoScreen, browse: screens.browse, tracks: screens.tracks, history: screens.history_, statistics: screens.statistics, settings: settingsScreen };
const main = document.querySelector('main');
const nav = document.querySelector('nav');
const tabs = {};
let stack = [];
let tab = { SEARCH: 'search', LIBRARY: 'library' }[settings.defaultOpenTab] || 'home';

const encode = ({ data, ...route }) => {
  const r = route.item ? { ...route, item: { ...route.item, description: undefined, items: undefined } } : route;
  return '#' + encodeURIComponent(JSON.stringify(r));
};
const decode = (hash) => {
  try {
    const r = JSON.parse(decodeURIComponent(hash.slice(1)));
    return ROUTES[r?.name] ? r : null;
  } catch {
    return null;
  }
};
function show() {
  const top = stack.at(-1)?.el || tabs[tab];
  for (const el of main.children) el.hidden = el !== top;
  document.body.classList.toggle('deep', stack.length > 0);
  for (const b of nav.children) {
    const active = b.dataset.tab === tab;
    b.classList.toggle('on', active);
    active ? b.setAttribute('aria-current', 'page') : b.removeAttribute('aria-current');
    b.querySelector('.nav-ic').replaceChildren(icon(`${active ? 'Filled' : 'Outlined'}.${TABS.find(([id]) => id === b.dataset.tab)[2]}`, 24));
  }
}
function openTab(id, params) {
  if (!tabs[id]) {
    tabs[id] = TABS.find(([x]) => x === id)[3](params || {});
    tabs[id].dataset.keep = '1';
    main.append(tabs[id]);
  } else if (id === tab && !stack.length) tabs[id].scrollTo({ top: 0, behavior: 'smooth' });
  tab = id;
  show();
}
function push(route, record = true) {
  const el = ROUTES[route.name](structuredCloneSafe(route));
  el.classList.add('enter');
  stack.push({ route, el });
  main.append(el);
  if (record) history.pushState({ depth: stack.length }, '', encode(route));
  show();
}
function structuredCloneSafe(route) {
  const { data, ...rest } = route;
  return { ...structuredClone(rest), data };
}
function popTo(depth) {
  while (stack.length > depth) stack.pop().el.remove();
  show();
}
on('go', (route) => {
  ui.closeAll();
  closePlayer();
  push(route);
});
addEventListener('popstate', (e) => {
  const depth = e.state?.depth || 0;
  // Back closes a dialog or the player first; the page underneath stays.
  if (depth < stack.length && (ui.overlayOpen() || playerOpen())) {
    ui.overlayOpen() ? ui.closeTop() : closePlayer();
    return history.pushState({ depth: stack.length }, '', stack.length ? encode(stack.at(-1).route) : './');
  }
  if (depth > stack.length) {
    const route = decode(location.hash);
    return route && push(route, false);
  }
  popTo(depth);
});

nav.append(...TABS.map(([id, key]) => h('button', { type: 'button', 'data-tab': id, onclick() {
  if (stack.length) {
    const n = stack.length;
    popTo(0);
    history.go(-n);
  }
  openTab(id);
} }, h('span.nav-ic'), h('span.label-m', {}, t(key)))));

function layout() {
  document.body.classList.toggle('slim-nav', settings.slimNavBar);
  document.body.classList.toggle('float-nav', settings.floatingNavBar);
  document.documentElement.style.zoom = settings.densityScaleFactor;
}
on('setting', (k) => {
  if (/^(themeMode|materialYou|dynamicTheme|selectedTheme|themePalette)/.test(k)) applyTheme();
  if (/NavBar$|^density/.test(k)) layout();
  if (k === 'appLanguage') setTimeout(() => location.reload(), 250);
});
applyTheme();
layout();
mountPlayer();
restore();
emit('player');
emit('track');

const start = decode(location.hash);
const params = new URLSearchParams(location.search);
const shared = params.get('url') || params.get('text')?.match(/https?:\/\/\S+/)?.[0];
if (params.get('tab')) tab = TABS.some(([id]) => id === params.get('tab')) ? params.get('tab') : tab;
history.replaceState({ depth: 0 }, '', './');
if (shared) openTab('search', { q: shared });
else openTab(tab);
if (start) push(start);
document.documentElement.classList.add('ready');

addEventListener('offline', () => ui.toast(t('x_offline_shell')));
if ('serviceWorker' in navigator) navigator.serviceWorker.register('sw.js').catch(() => {});
mountDesktop({ openTab: (id) => (stack.length && (history.go(-stack.length), popTo(0)), openTab(id)) });
if (!settings.onboardingDone) {
  let step = 0;
  const body = h('div.onboard');
  const paint = () => {
    if (step === 0) {
      body.replaceChildren(h('img', { src: 'icons/icon-192.png', alt: '', width: 72, height: 72 }), h('h1.headline-s', {}, t('onboarding_welcome')), h('p.body-m.dim', {}, t('onboarding_welcome_desc')),
        h('div.btn-row', {}, button(t('onboarding_next'), () => ((step = 1), paint()), 'filled'), button(t('onboarding_skip'), finish, 'text')));
    } else {
      const row = (id, name, note, connected) => h('button.set-row', { type: 'button', onclick: () => signIn(id) }, h('span.set-text', {}, h('span.body-l', {}, name), h('span.body-s.dim', {}, connected ? t('x_signed_in') : note)));
      body.replaceChildren(h('h1.headline-s', {}, t('onboarding_accounts_title')), h('p.body-m.dim', {}, t('onboarding_accounts_description')),
        h('div.group', {}, row('soundcloud', 'SoundCloud', t('onboarding_accounts_soundcloud'), !!settings.soundCloudProfile), row('youtube', t('import_source_youtube_music'), t('onboarding_accounts_youtube_music'), ytAccount.connected), row('spotify', t('import_provider_spotify'), t('onboarding_accounts_spotify'), spAccount.connected)),
        h('div.btn-row', {}, button(t('onboarding_done'), finish, 'filled')));
    }
  };
  const finish = () => ((settings.onboardingDone = true), o.close());
  const o = overlay('dialog', [body], { label: t('onboarding_welcome'), onclose: () => (settings.onboardingDone = true) });
  paint();
}
