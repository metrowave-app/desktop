/* MetroWave Desktop - accounts of Spotify, SoundCloud and YouTube Music. GPL-3.0 */
import { h, icon, t, on, settings } from './core.js';
import { API } from './config.js';
import { scAccount, spAccount, ytAccount } from './api.js';
import { artwork, button, dialog, go, overlay, spinner, toast } from './ui.js';

export const ACCOUNTS = [
  { id: 'spotify', name: 'Spotify', icon: 'Brand.Spotify', why: 'x_sp_why', profile: () => spAccount.profile, refresh: () => spAccount.refresh(), logout: () => spAccount.logout(), liked: () => go({ name: 'collection', item: spAccount.liked() }) },
  { id: 'soundcloud', name: 'SoundCloud', icon: 'Brand.SoundCloud', why: 'x_sc_why', profile: () => settings.soundCloudProfile, refresh: () => scAccount.finish(), logout: () => scAccount.disconnect(), liked: () => go({ name: 'auto', id: 'sclikes' }) },
  { id: 'youtube', name: 'YouTube Music', icon: 'Brand.YouTubeMusic', why: 'x_ytm_why', profile: () => ytAccount.profile, refresh: () => ytAccount.refresh(), logout: () => ytAccount.logout(), liked: () => go({ name: 'collection', item: ytAccount.liked() }) },
];
export const connectedNames = () => ACCOUNTS.filter((a) => a.profile()).map((a) => a.name).join(', ');

/* ---------- Signing in ---------- */
const COLORS = ['surface', 'surface-container', 'surface-container-highest', 'on-surface', 'on-surface-variant', 'outline', 'primary', 'on-primary', 'secondary-container', 'on-secondary-container'];
function theme() {
  const css = getComputedStyle(document.documentElement);
  return { dark: document.documentElement.classList.contains('dark'), colors: Object.fromEntries(COLORS.map((c) => [c, css.getPropertyValue('--' + c).trim().toLowerCase()])) };
}

let waiting = null;
const done = () => (waiting?.close(), (waiting = null));
/** Opens the service's login page in its own window, in the app's current colours. */
export async function signIn(id) {
  const account = ACCOUNTS.find((a) => a.id === id);
  done();
  const o = (waiting = overlay('dialog', [
    h('div.login-wait', {}, h('div.login-shape', { class: id }, spinner(112), icon(account.icon, 40)), h('h2.headline-s', {}, account.name), h('p.body-m.dim', {}, t('x_login_wait'))),
    h('div.dialog-actions', {}, button(t('x_login_show'), () => open(id), 'text')),
  ], { label: account.name, onclose: () => waiting === o && (waiting = null) }));
  open(id);
}
const open = (id) => fetch(`${API}/api/login/${id}`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(theme()) }).catch(() => (done(), toast(t('error_occurred'))));

/** Messages from the login windows, see main.rs. */
export const loginCommands = {
  'login-closed': done,
  'login-dead-end': () => toast(t('x_dead_end')),
  'youtube-rejected': () => toast(t('x_yt_rejected')),
  ...Object.fromEntries(ACCOUNTS.flatMap(({ id, name, refresh }) => {
    const failed = () => (done(), toast(t('x_login_failed', name)));
    return [[`${id}-failed`, failed], [`${id}-connected`, () => refresh().then(() => (done(), toast(t('x_connected', name))), failed)]];
  })),
};

/* ---------- Page ---------- */
function card(account) {
  const { id, name, why, liked, logout } = account, profile = account.profile();
  const mark = h('div.account-mark', {}, icon(account.icon, profile ? 18 : 36));
  if (!profile) return h('article.account', { class: id }, mark, h('h2.headline-s', {}, name), h('p.body-m', {}, t(why)), button(t('x_sign_in'), () => signIn(id), 'filled big'));
  return h('article.account.on', { class: id },
    h('div.account-face', {}, artwork({ thumb: profile.avatar, type: 'artist', id }, '', 200), mark), h('h2.headline-s.ell', { title: profile.name }, profile.name), h('p.body-m', {}, `${name} • ${t('x_signed_in')}`),
    h('div.btn-group', {}, button(t('liked_songs'), liked, 'filled big', 'Filled.Favorite'), h('button.btn.big.out', { type: 'button', title: t('action_logout'), 'aria-label': t('action_logout'), onclick: () => dialog({ title: name, body: t('x_logout_q'), ok: t('action_logout'), danger: true, onok: () => void logout() }) }, icon('Desktop.Logout', 22))));
}
export const accountsPage = () => [
  h('div.accounts', {}, ACCOUNTS.map(card)),
  h('div.note', {}, icon('Outlined.Security', 24), h('p.body-m', {}, t('x_accounts_dead'))),
];
