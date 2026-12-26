/* MetroWave Desktop - ready-made playlist covers, drawn by tools/make-covers.mjs. GPL-3.0 */
import { h, t } from './core.js';

export const COVER_IDS = ['note', 'headphones', 'party', 'night', 'energy', 'workout', 'drive', 'chill', 'summer', 'rain', 'focus', 'fire'];
export const coverUrl = (id) => (COVER_IDS.includes(id) ? `covers/playlists/${id}.svg` : null);
export const randomCover = () => COVER_IDS[Math.floor(Math.random() * COVER_IDS.length)];

/** `auto` is the picture made from the songs, chosen with an empty id. */
export function coverPicker(selected, auto) {
  let value = selected || '';
  const tile = (id, label, picture) => h('button.cover', { type: 'button', role: 'radio', 'aria-label': label, title: label, 'aria-checked': String(value === id), onclick(e) {
    value = id;
    for (const b of el.children) b.setAttribute('aria-checked', String(b === e.currentTarget));
  } }, picture);
  const el = h('div.covers', { role: 'radiogroup', 'aria-label': t('x_cover') }, tile('', t('x_cover_auto'), auto),
    COVER_IDS.map((id) => tile(id, t('x_cover_' + id), h('img', { src: coverUrl(id), alt: '', draggable: 'false' }))));
  return { el, get value() { return value; } };
}
