/* MetroWave Desktop - volume, keyboard, window title and mouse helpers. GPL-3.0 */
import { h, icon, t, on, settings, artistLine } from './core.js';
import { P, current, toggle, next, previous, seek, clock, setVolume } from './player.js';
import { scAccount, spAccount, ytAccount } from './api.js';
import { toast, overlayOpen, closeAll } from './ui.js';
import { mountTitlebar } from './titlebar.js';
import { mountDiscord } from './discord.js';
import { closePlayer, playerOpen } from './nowplaying.js';

/* ---------- Volume ---------- */
let audible = settings.volume || 1;
const sliders = [];
function volume(value) {
  const v = Math.round(Math.max(0, Math.min(1, value)) * 100) / 100;
  if (v) audible = v;
  setVolume(v);
  for (const s of sliders) paintVolume(s);
}
const mute = () => volume(settings.volume ? 0 : audible);
function paintVolume({ input, button }) {
  const v = settings.volume;
  input.value = Math.round(v * 100);
  button.replaceChildren(icon(v === 0 ? 'Desktop.VolumeOff' : v < 0.5 ? 'Desktop.VolumeDown' : 'Desktop.VolumeUp', 22));
  button.setAttribute('aria-pressed', String(v === 0));
}
function volumeControl() {
  const input = h('input', { type: 'range', min: '0', max: '100', step: '1', 'aria-label': t('x_volume') });
  const button = h('button.icon-btn', { type: 'button', 'aria-label': t('x_key_mute'), title: t('x_key_mute'), onclick: mute });
  input.addEventListener('input', () => volume(input.value / 100));
  const el = h('div.volume.no-drag', {}, button, input);
  el.addEventListener('click', (e) => e.stopPropagation());
  el.addEventListener('wheel', (e) => (e.preventDefault(), volume(settings.volume - Math.sign(e.deltaY) * 0.05)), { passive: false });
  const s = { input, button };
  sliders.push(s);
  paintVolume(s);
  return el;
}

/* ---------- Keyboard ---------- */
function keys(openTab) {
  addEventListener('keydown', (e) => {
    const mod = e.ctrlKey || e.metaKey;
    if (mod && !e.altKey && e.key.toLowerCase() === 'f') {
      e.preventDefault();
      closeAll();
      while (playerOpen()) closePlayer();
      openTab('search');
      return document.querySelector('.screen:not([hidden]) .search-bar input')?.focus();
    }
    if (mod || e.shiftKey || overlayOpen() || e.defaultPrevented) return;
    if (e.altKey) {
      const step = { ArrowRight: next, ArrowLeft: previous }[e.key];
      return step && (e.preventDefault(), current() && step());
    }
    // Space presses a focused button. The other keys always belong to the player.
    if (e.target.closest(e.key === ' ' ? 'input, textarea, button, a, [role=button]' : 'input, textarea') || !current()) return;
    const run = {
      ' ': toggle,
      ArrowLeft: () => seek(clock() - settings.seekDurationSeconds),
      ArrowRight: () => seek(clock() + settings.seekDurationSeconds),
      ArrowUp: () => volume(settings.volume + 0.05),
      ArrowDown: () => volume(settings.volume - 0.05),
      m: mute,
    }[e.key.length === 1 ? e.key.toLowerCase() : e.key];
    if (run) (e.preventDefault(), run());
  });
}

/* ---------- Sideways scrolling with a mouse ---------- */
function scrollButtons() {
  const ROWS = '.carousel, .song-grid, .dial-pager';
  let row = null;
  const move = (side) => () => row?.scrollBy({ left: side * row.clientWidth * 0.85, behavior: 'smooth' });
  const make = (side, cls) => h('button.scroll-btn', { type: 'button', tabindex: '-1', 'aria-hidden': 'true', class: cls, onclick: move(side) }, icon('Filled.KeyboardArrowRight', 28));
  const back = make(-1, 'back'), forward = make(1, 'forward');
  document.body.append(back, forward);
  const place = () => {
    const r = row?.isConnected && row.getBoundingClientRect(), z = parseFloat(document.documentElement.style.zoom) || 1;
    const at = r ? Math.abs(row.scrollLeft) : 0, room = r ? row.scrollWidth - row.clientWidth : 0;
    back.classList.toggle('show', !!r && at > 4);
    forward.classList.toggle('show', !!r && at < room - 4);
    if (!r) return;
    for (const b of [back, forward]) b.style.top = `${(r.top + r.height / 2) / z - 22}px`;
    back.style.left = `${r.left / z + 8}px`;
    forward.style.left = `${r.right / z - 52}px`;
  };
  addEventListener('pointerover', (e) => {
    if (e.pointerType !== 'mouse' || e.target.closest('.scroll-btn')) return;
    row = e.target.closest(ROWS);
    place();
  });
  document.documentElement.addEventListener('pointerleave', () => ((row = null), place()));
  addEventListener('scroll', place, { capture: true, passive: true });
}

/* ---------- Window ---------- */
function title() {
  const song = current();
  document.title = song && P.playing ? `${song.title} - ${artistLine(song)}` : 'MetroWave';
}
/** Called by the tray menu and after a file was saved. */
const COMMANDS = {
  toggle, next, previous,
  'spotify-connected': () => spAccount.refresh().then(() => toast(t('x_connected', 'Spotify'))),
  'spotify-failed': () => toast(t('x_login_failed', 'Spotify')),
  'soundcloud-connected': () => scAccount.finish().then(() => toast(t('x_connected', 'SoundCloud')), () => toast(t('x_login_failed', 'SoundCloud'))),
  'soundcloud-failed': () => toast(t('x_login_failed', 'SoundCloud')),
  'youtube-connected': () => ytAccount.refresh().then(() => toast(t('x_connected', 'YouTube Music'))),
  'youtube-failed': () => toast(t('x_login_failed', 'YouTube Music')),
  'youtube-rejected': () => toast(t('x_yt_rejected')),
  'login-dead-end': () => toast(t('x_dead_end')),
  saved: () => toast(t('x_saved')),
  'save-failed': () => toast(t('error_occurred')),
};

export function mountDesktop({ openTab }) {
  window.metrowaveCommand = (name) => COMMANDS[name]?.();
  document.querySelector('.mini').insertBefore(volumeControl(), document.querySelector('.mini-progress'));
  document.querySelector('.player-controls').append(volumeControl());
  keys(openTab);
  scrollButtons();
  mountTitlebar();
  spAccount.refresh();
  ytAccount.refresh();
  on('tab', openTab);
  mountDiscord();
  // Only happens on Linux, where the codecs are separate packages.
  if (!document.createElement('audio').canPlayType('audio/mp4; codecs="mp4a.40.2"')) toast(t('x_codecs'));
  on('player', title);
  title();
  addEventListener('contextmenu', (e) => e.target.closest('input, textarea') || e.preventDefault());
}
