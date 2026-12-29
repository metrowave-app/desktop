/* MetroWave Desktop - first-run setup. GPL-3.0 */
import { h, icon, t, on, settings, LOCALES, importLibrary } from './core.js';
import { signIn } from './accounts.js';
import { spAccount, ytAccount } from './api.js';
import { button, choose, iconBtn, toast } from './ui.js';

const STEP = 'metrowave.onboardingStep';
const PAGES = ['welcome', 'language', 'playback', 'accounts', 'finish'];

const textBlock = (title, note) => h('span.set-text', {}, h('span.body-l', {}, title), note && h('span.body-s.dim', {}, note));
function toggle(key, title, note) {
  const el = h('button.set-row', { type: 'button', role: 'switch', onclick: () => {
    settings[key] = !settings[key];
    el.setAttribute('aria-checked', String(!!settings[key]));
  } }, textBlock(title, note), h('span.switch', {}, h('i', {}, icon('Filled.Check', 14))));
  el.setAttribute('aria-checked', String(!!settings[key]));
  return el;
}
function choice(key, title, options) {
  const value = h('span.body-m.value');
  const sync = () => (value.textContent = options.find(([id]) => id === settings[key])?.[1] || '');
  const el = h('button.set-row', { type: 'button', onclick: () => choose(title, options, settings[key], (v) => ((settings[key] = v), sync())) }, textBlock(title), value);
  sync();
  return el;
}
const group = (...rows) => h('div.group', {}, rows);

export function showOnboarding() {
  if ((settings.onboardingVersion || 0) >= 2) return;
  let step = Math.max(0, Math.min(PAGES.length - 1, +sessionStorage.getItem(STEP) || 0));
  const saveStep = () => sessionStorage.setItem(STEP, String(step));
  const screen = h('section.setup', { role: 'dialog', 'aria-modal': 'true', tabindex: '-1' });
  const body = h('div.setup-body');
  const actions = h('div.setup-actions');
  screen.append(body, actions);
  document.body.append(screen);
  document.body.classList.add('setup-open');

  const languages = () => [['SYSTEM', t('device_language')], ...Object.entries(LOCALES).sort((a, b) => a[1].localeCompare(b[1]))];
  const connected = () => !!(settings.soundCloudProfile || ytAccount.connected || spAccount.connected);
  const finish = () => {
    settings.onboardingDone = true;
    settings.onboardingVersion = 2;
    sessionStorage.removeItem(STEP);
    screen.remove();
    document.body.classList.remove('setup-open');
  };
  const go = (n) => ((step = n), saveStep(), paint());

  function accountRow(id, name, note, ic, on) {
    return h('button.set-row', { type: 'button', onclick: () => signIn(id) }, h('span.set-ic', {}, icon(ic, 24)), textBlock(name, on ? t('x_signed_in') : note), h('span.body-m.value', {}, on ? t('x_connected', name) : t('x_sign_in')));
  }

  function page() {
    const name = PAGES[step];
    if (name === 'welcome') {
      return [
        h('div.setup-brand', {}, h('img', { src: 'icons/icon-192.png', alt: '', width: 40, height: 40 }), h('span.title-m', {}, 'MetroWave')),
        h('p.label-l.dim', {}, t('onboarding_step_of', step + 1, PAGES.length)),
        h('h1.setup-title', {}, t('side_menu_welcome')),
        h('p.body-l.dim', {}, t('onboarding_welcome_privacy_description')),
        h('a.setup-link', { href: 'privacy.html', target: '_blank', rel: 'noopener' }, t('onboarding_privacy_policy')),
      ];
    }
    if (name === 'language') {
      return [
        icon('Outlined.Language', 32),
        h('p.label-l.dim', {}, t('onboarding_step_of', step + 1, PAGES.length)),
        h('h1.setup-title', {}, t('settings_localization')),
        h('p.body-l.dim', {}, t('onboarding_language_lyrics_description')),
        group(choice('appLanguage', t('app_language'), languages()), choice('contentLanguage', t('settings_content_language'), languages()), choice('lyricsTextPosition', t('lyrics_alignment'), [['LEFT', t('lyrics_text_position_left')], ['CENTER', t('lyrics_text_position_center')], ['RIGHT', t('lyrics_text_position_right')]]), toggle('preferWordSyncedLyrics', t('prefer_word_synced_lyrics')), toggle('showLyricsOnPlayer', t('lyrics_show_on_player'))),
      ];
    }
    if (name === 'playback') {
      return [
        icon('Outlined.PlayArrow', 32),
        h('p.label-l.dim', {}, t('onboarding_step_of', step + 1, PAGES.length)),
        h('h1.setup-title', {}, t('player_settings_title')),
        h('p.body-l.dim', {}, t('onboarding_playback_desktop')),
        group(choice('mobileMusicSearchSource', t('source'), [['AUTO', t('automatic')], ['SOUNDCLOUD', t('music_search_source_soundcloud')], ['YOUTUBE_MUSIC', t('import_source_youtube_music')], ['SPOTIFY', t('import_provider_spotify')]]), choice('audioQuality', t('audio_quality'), [['AUTO', t('audio_quality_auto')], ['HIGH', t('audio_quality_high')], ['LOW', t('audio_quality_low')]]), toggle('showPlayerVideoButton', t('show_player_video_button')), toggle('persistentQueue', t('persistent_queue'), t('persistent_queue_desc')), toggle('matchYouTubeOnSoundCloud', t('x_match_title'), t('x_match_desc'))),
      ];
    }
    if (name === 'accounts') {
      return [
        icon('Outlined.AccountCircle', 32),
        h('p.label-l.dim', {}, t('onboarding_step_of', step + 1, PAGES.length)),
        h('h1.setup-title', {}, t('onboarding_accounts_title')),
        h('p.body-l.dim', {}, t('onboarding_accounts_description')),
        group(accountRow('soundcloud', 'SoundCloud', t('onboarding_accounts_soundcloud'), 'Brand.SoundCloud', !!settings.soundCloudProfile), accountRow('youtube', t('import_source_youtube_music'), t('onboarding_accounts_youtube_music'), 'Brand.YouTubeMusic', ytAccount.connected), accountRow('spotify', t('import_provider_spotify'), t('onboarding_accounts_spotify'), 'Brand.Spotify', spAccount.connected)),
      ];
    }
    const file = h('input', { type: 'file', accept: 'application/json,.json', hidden: true });
    file.addEventListener('change', async () => {
      try {
        await importLibrary(JSON.parse(await file.files[0].text()));
        settings.onboardingDone = true;
        settings.onboardingVersion = 2;
        sessionStorage.removeItem(STEP);
        toast(t('x_restore_done'));
        setTimeout(() => location.reload(), 700);
      } catch {
        toast(t('x_restore_bad'));
      }
    });
    return [
      icon('Filled.Check', 32),
      h('p.label-l.dim', {}, t('onboarding_step_of', step + 1, PAGES.length)),
      h('h1.setup-title', {}, t('onboarding_finish_title')),
      h('p.body-l.dim', {}, t('onboarding_finish_description')),
      group(h('button.set-row', { type: 'button', onclick: () => file.click() }, textBlock(t('onboarding_restore_backup'), t('x_restore'))), file),
      h('p.body-m.dim', {}, t('onboarding_settings_hint')),
    ];
  }

  function paint() {
    const name = PAGES[step];
    body.replaceChildren(...page());
    const primary = name === 'welcome' ? t('onboarding_begin_setup') : name === 'accounts' ? t(connected() ? 'continue_action' : 'skip') : name === 'finish' ? t('finish') : t('continue_action');
    actions.replaceChildren(
      step ? iconBtn('Default.ArrowBack', t('back'), () => go(step - 1)) : h('span'),
      button(primary, () => (step === PAGES.length - 1 ? finish() : go(step + 1)), 'filled'),
    );
    screen.setAttribute('aria-label', body.querySelector('h1')?.textContent || t('onboarding_welcome'));
    screen.focus({ preventScroll: true });
  }

  on('accounts', () => PAGES[step] === 'accounts' && paint());
  on('setting:appLanguage', saveStep);
  paint();
}
