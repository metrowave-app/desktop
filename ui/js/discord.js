/* MetroWave Desktop - Discord Rich Presence: presets and the song that is playing now. GPL-3.0 */
import { t, on, settings, artistLine, thumb } from './core.js';
import { P, current, clock } from './player.js';
import { API } from './config.js';

/** {title}, {artist}, {album} and {source} are replaced while music plays. */
export const PRESETS = {
  METROWAVE: () => ({ details: t('x_dc_details'), state: t('x_dc_state') }),
  SIMPLE: () => ({ details: '{title}', state: '{artist}' }),
  CUSTOM: () => ({ details: settings.discordDetails || t('x_dc_details'), state: settings.discordState || t('x_dc_state') }),
};
const SOURCES = { sc: 'SoundCloud', yt: 'YouTube Music', sp: 'Spotify' };

function source(song) {
  const playing = P.source?.label;
  return playing && playing !== t('filter_downloaded') ? playing : SOURCES[song.src] || 'MetroWave';
}
export function fill(template, song) {
  const values = { title: song.title, artist: artistLine(song), album: song.album?.name || '', source: source(song) };
  // Separators next to an empty value are dropped with it.
  return template.replace(/\{(title|artist|album|source)\}/g, (_, k) => values[k]).replace(/(^|\s)[-•|](?=\s*$)/, '').trim();
}
function presence() {
  const song = current();
  if (!settings.discordEnabled || !song || !P.playing || P.loading) return null;
  const { details, state } = (PRESETS[settings.discordPreset] || PRESETS.METROWAVE)();
  const start = Math.round(Date.now() / 1000 - clock() / settings.playbackSpeed);
  const length = P.duration / settings.playbackSpeed;
  return {
    details: fill(details, song), state: fill(state, song), polish: document.documentElement.lang === 'pl',
    listening: settings.discordListening, cover: settings.discordCover && song.thumb ? thumb(song.thumb, 544) : null,
    ...(settings.discordTime ? { start, end: length > 0 ? Math.round(start + length) : null } : {}),
  };
}

let shown = null;
const same = (a, b) => {
  if (!a || !b) return a === b;
  const { start: s1 = 0, end: e1 = 0, ...x } = a, { start: s2 = 0, end: e2 = 0, ...y } = b;
  // The clock is never exact. Only a jump inside the song counts as a change.
  return Math.abs(s1 - s2) < 3 && Math.abs((e1 || 0) - (e2 || 0)) < 3 && JSON.stringify(x) === JSON.stringify(y);
};
let quiet = 0;
function update() {
  const next = presence();
  // Between two songs nothing plays for a moment. The old text stays until the new one is known.
  if (!next && shown && settings.discordEnabled && P.loading && quiet++ < 5) return;
  quiet = 0;
  if (same(next, shown)) return;
  shown = next;
  fetch(API + '/api/discord', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify(next) }).catch(() => {});
}
export const discordStatus = () => fetch(API + '/api/discord').then((r) => r.json()).catch(() => ({ status: 'waiting' }));

export function mountDiscord() {
  let timer = null;
  const soon = () => (clearTimeout(timer), (timer = setTimeout(update, 300)));
  on('player', soon);
  on('track', soon);
  on('setting', (k) => k.startsWith('discord') && soon());
  setInterval(update, 2000);
}
