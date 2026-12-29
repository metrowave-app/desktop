/* MetroWave Desktop - state, storage, translations, theme. GPL-3.0 */
import { ICONS } from './icons.js';
import { API } from './config.js';
import { makeScheme, scoreSeed } from '../vendor/color.js';

/* ---------- DOM ---------- */
const SVG = 'http://www.w3.org/2000/svg';
export function h(tag, props, ...children) {
  const [name, ...classes] = tag.split('.');
  const el = document.createElement(name || 'div');
  if (classes.length) el.className = classes.join(' ');
  for (const [k, v] of Object.entries(props || {})) {
    if (v == null || v === false) continue;
    if (k.startsWith('on')) el.addEventListener(k.slice(2), v);
    else if (k === 'class') el.className += ' ' + v;
    else if (k === 'style' && typeof v === 'object') for (const [p, x] of Object.entries(v)) el.style.setProperty(p, x);
    else if (k in el && k !== 'list' && typeof v !== 'string') el[k] = v;
    else el.setAttribute(k, v === true ? '' : v);
  }
  el.append(...children.flat(9).filter((c) => c != null && c !== false));
  return el;
}
export function icon(name, size = 24) {
  const [box, path, rule] = ICONS[name] || ICONS['Outlined.MusicNote'];
  const svg = document.createElementNS(SVG, 'svg');
  svg.setAttribute('viewBox', box);
  svg.setAttribute('width', size);
  svg.setAttribute('height', size);
  svg.setAttribute('aria-hidden', 'true');
  const p = document.createElementNS(SVG, 'path');
  p.setAttribute('d', path);
  if (rule) p.setAttribute('fill-rule', rule);
  svg.append(p);
  svg.classList.add('ic');
  return svg;
}

/* ---------- Events ---------- */
const listeners = {};
export const on = (name, fn) => {
  (listeners[name] ||= new Set()).add(fn);
  return () => listeners[name].delete(fn);
};
export const emit = (name, data) => listeners[name]?.forEach((fn) => fn(data));
/** Listener that drops itself once its element left the page for good. */
export function bind(el, name, fn) {
  let seen = false;
  const off = on(name, (data) => {
    if (el.isConnected) seen = true;
    else if (seen && !el.dataset.keep) return off();
    fn(data);
  });
  return el;
}

/* ---------- Settings (names and defaults follow Settings.kt) ---------- */
export const isIos = /iP(hone|ad|od)/.test(navigator.userAgent) || (navigator.platform === 'MacIntel' && navigator.maxTouchPoints > 1);
export const DEFAULTS = {
  appLanguage: 'SYSTEM', contentLanguage: 'SYSTEM', contentCountry: 'SYSTEM', hideExplicit: false, explicitOnly: false,
  hideVideoSongs: false, hidePodcasts: false, hideShortSongs: false, minimumSongDurationSeconds: 30,
  materialYouEnabled: true, dynamicTheme: true, uiEnhancements: true, themeMode: 'AUTO', selectedThemeColor: '#6750a4',
  themePaletteStyle: 'TONAL_SPOT', libraryGridColumns: 2, densityScaleFactor: 1,
  miniPlayerType: 'EXPRESSIVE', showExpressiveMiniPlayerPreviousButton: true, showExpressiveMiniPlayerPlayPauseButton: true,
  showExpressiveMiniPlayerNextButton: true, showExpressiveMiniPlayerPlaylistButton: false, showExpressiveMiniPlayerLikeButton: false,
  showExpressiveMiniPlayerProgress: false, expressiveMiniPlayerCookieArtwork: true, expressiveMiniPlayerShapeMotion: true,
  playerBackgroundStyle: 'SOLID', sliderStyle: 'WAVY', sliderTrackThicknessDp: 8, useRoundedRectPlayButton: false,
  swipeThumbnail: false, swipeSensitivity: 73, showLyricsOnPlayer: false, showPlayerVideoButton: true,
  audioQuality: 'AUTO', playbackSpeed: 1, varispeed: false, resumeLongTracks: true, persistentQueue: true,
  rememberShuffleAndRepeat: true, shuffleEnabled: false, repeatMode: 0, keepPausedOnSongChange: false, autoSkipNextOnError: false,
  seekDurationSeconds: 10, autoLoadMore: true, preventDuplicateTracksInQueue: false, volume: 1,
  lyricsTextSize: 36, lyricsLineSpacing: 1.3, lyricsClickToSeek: true, lyricsTextPosition: 'CENTER', lyricsAutoScroll: true,
  preferWordSyncedLyrics: false, lyricsProvider: 'AUTO',
  pauseListenHistory: false, pauseSearchHistory: false, hideRecentSearches: false, historyDuration: 30,
  mobileMusicSearchSource: 'AUTO', slimNavBar: false, floatingNavBar: false, defaultOpenTab: 'HOME',
  showLikedPlaylist: true, showDownloadedPlaylist: true, showTopPlaylist: true, libraryFilter: 'ALL', librarySort: 'RECENTLY_ADDED',
  libraryGrid: true, bitChordAddons: [], soundCloudSession: '', soundCloudProfile: null, listenBrainzToken: '', listenBrainzEnabled: false,
  spotifySearchEnabled: false, onboardingDone: false, onboardingVersion: 0, homeSectionVisibility: {}, homeSectionTitles: [],
  listenBrainzUsername: '', listenBrainzUseNowPlaying: true, matchYouTubeOnSoundCloud: isIos, searchHistory: [], lyricsOffsets: {},
  discordEnabled: false, discordPreset: 'METROWAVE', discordDetails: '', discordState: '', discordListening: false, discordCover: false, discordTime: true,
};
const KEY = 'metrowave.settings';
let stored = {};
try {
  stored = JSON.parse(localStorage.getItem(KEY)) || {};
} catch {}
export const settings = new Proxy(
  {},
  {
    get: (_, k) => (k in stored ? stored[k] : DEFAULTS[k]),
    set(_, k, v) {
      stored[k] = v;
      try {
        localStorage.setItem(KEY, JSON.stringify(stored));
      } catch {}
      emit('setting', k);
      emit('setting:' + String(k), v);
      return true;
    },
  },
);
export const exportSettings = () => {
  // Account tokens never leave the device in a backup file.
  const { soundCloudSession, soundCloudProfile, listenBrainzToken, listenBrainzUsername, ...rest } = stored;
  return rest;
};
export function importSettings(data) {
  for (const [k, v] of Object.entries(data || {})) {
    if (k in DEFAULTS && (DEFAULTS[k] === null || typeof v === typeof DEFAULTS[k]) && !/Session|Token|Profile/.test(k)) stored[k] = v;
  }
  localStorage.setItem(KEY, JSON.stringify(stored));
}

/* ---------- Library database ---------- */
let dbPromise;
const openDb = () =>
  (dbPromise ||= new Promise((resolve, reject) => {
    const request = indexedDB.open('metrowave', 1);
    request.onupgradeneeded = () => ['kv', 'audio'].forEach((s) => request.result.createObjectStore(s));
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(request.error);
  }));
async function tx(store, mode, run) {
  const db = await openDb();
  return new Promise((resolve, reject) => {
    const t = db.transaction(store, mode);
    const request = run(t.objectStore(store));
    t.oncomplete = () => resolve(request?.result);
    t.onerror = t.onabort = () => reject(t.error);
  });
}
export const audioStore = {
  get: (id) => tx('audio', 'readonly', (s) => s.get(id)),
  put: (id, blob) => tx('audio', 'readwrite', (s) => s.put(blob, id)),
  del: (id) => tx('audio', 'readwrite', (s) => s.delete(id)),
  clear: () => tx('audio', 'readwrite', (s) => s.clear()),
};
const COLLECTIONS = { liked: [], playlists: [], saved: [], songs: [], history: [], plays: [], downloads: [], pinned: [], hidden: [], hiddenLibrary: [], blocked: [], blockedSongs: [], queue: null };
export const lastProblem = { text: null };
export const lib = structuredClone(COLLECTIONS);
export async function loadLibrary() {
  for (const key of Object.keys(COLLECTIONS)) {
    try {
      lib[key] = (await tx('kv', 'readonly', (s) => s.get(key))) ?? lib[key];
    } catch {}
  }
}
const pending = new Map();
export function save(key, quiet) {
  clearTimeout(pending.get(key));
  pending.set(key, setTimeout(() => flush(key), 150));
  if (!quiet) emit('library', key);
}
function flush(key) {
  clearTimeout(pending.get(key));
  pending.delete(key);
  return tx('kv', 'readwrite', (s) => s.put(lib[key], key)).catch(() => {});
}
addEventListener('pagehide', () => [...pending.keys()].forEach(flush));
export const exportLibrary = () => ({ app: 'MetroWave PWA', version: 1, settings: exportSettings(), library: { ...lib, downloads: [], queue: null } });
export async function importLibrary(data) {
  if (!data || data.app !== 'MetroWave PWA' || typeof data.library !== 'object') throw new Error('backup');
  for (const key of Object.keys(COLLECTIONS)) {
    if (key === 'downloads' || key === 'queue' || !Array.isArray(data.library[key])) continue;
    lib[key] = data.library[key];
    await flush(key);
  }
  importSettings(data.settings);
}

export const isLiked = (song) => lib.liked.some((s) => s.id === song?.id);
export const isDownloaded = (song) => lib.downloads.some((s) => s.id === song?.id);
export const isSaved = (item) => lib.saved.some((s) => s.id === item?.id);
export const without = (list, id) => list.filter((s) => s.id !== id);
export function toggleSaved(item) {
  lib.saved = isSaved(item) ? without(lib.saved, item.id) : [{ ...slim(item), addedAt: Date.now() }, ...lib.saved];
  save('saved');
}
export const slim = (i) => {
  const { sections, raw, ...rest } = i;
  return rest;
};

/* ---------- Translations ---------- */
let strings = {};
let english = {};
export let locale = 'en';
const EXTRA = {
  en: {
    x_token_help: 'If the sign-in window does not work: sign in at soundcloud.com in your browser, open the developer tools (F12), Application, Cookies, and copy the value of oauth_token.',
    x_token_label: 'SoundCloud token', x_token_bad: 'SoundCloud did not accept this token.',
    x_match_title: 'Play YouTube tracks from SoundCloud', x_match_desc: 'Looks for the same recording on SoundCloud first, so music keeps playing with the screen locked. YouTube’s own player stops in the background.',
    x_spotify_links: 'Paste a Spotify track, album or playlist link. No account needed.',
    x_install: 'Install MetroWave', x_install_ios: 'In Safari tap Share, then “Add to Home Screen”.', x_install_other: 'Open the browser menu and choose “Install app”.',
    x_offline_shell: 'You are offline. Downloaded songs still play.', x_import_link: 'Import from a link', x_import_hint: 'SoundCloud, Spotify or YouTube Music playlist link',
    x_backup: 'Save backup', x_restore: 'Restore backup', x_restore_done: 'Backup restored', x_restore_bad: 'This is not a MetroWave backup file.',
    x_privacy: 'Privacy policy', x_terms: 'Terms of use', x_original: 'Original MetroWave source', x_dc_note: 'Shows what you are listening to on your profile', x_dc_details: '🎤 Listening to: {title} - {artist}', x_dc_state: '🔑 On: {source}', x_dc_preset: 'Preset', x_dc_simple: 'Simple', x_dc_custom: 'Custom',
    x_dc_line1: 'First line', x_dc_line2: 'Second line', x_dc_vars: 'Updated live: {title}, {artist}, {album}, {source}',
    x_dc_listening: '"Listening to" instead of "Playing"', x_dc_cover: 'Song artwork instead of the logo', x_dc_time: 'Song time', x_dc_status: 'Connection', x_dc_off: 'Nothing is shown', x_dc_waiting: 'Discord is not running', x_dc_connected: 'Connected', x_dc_rejected: 'Discord rejected the data',
    x_accounts: 'Accounts', x_accounts_none: 'Sign in to your services', x_accounts_dead: 'You enter the password on the service\'s real page, and only the session is kept. Google and Facebook block signing in inside other programs, so they are not shown there. Signed up that way? Set a password with "Forgot password" and use your e-mail address.', x_login_wait: 'Finish signing in in the window that has opened.', x_login_show: 'Show window', x_other_ways: 'Other ways', x_sign_in: 'Sign in', x_logout_q: 'Playlists and liked songs from this account will disappear from the app. Imported ones stay.',
    x_sc_why: 'Your liked songs and playlists. Likes and follows are saved to the account too.', x_ytm_why: 'A Home made for you, your playlists and liked songs. Searches do not reach the account\'s history.', x_connected: 'Connected: %1$s', x_login_failed: 'Signing in failed: %1$s', x_dead_end: 'This way of signing in does not work inside other programs. Use your e-mail address and password.', x_yt_rejected: 'Google refused to sign in from this window. Try again later or use the app without an account.', x_yt_expired: 'The YouTube Music session has expired. Sign in again.', x_sp_why: 'Your playlists, liked songs, top tracks and search in the Spotify catalogue.', x_sp_top: 'Your top tracks on Spotify', x_sp_expired: 'The Spotify session has expired. Sign in again.',
    x_yt_blocked: 'The owner does not allow this video outside YouTube, and no other recording was found.',
    x_cover: 'Cover', x_cover_change: 'Change cover', x_cover_auto: 'From the songs', x_cover_note: 'Music', x_cover_headphones: 'Headphones', x_cover_party: 'Party', x_cover_night: 'Night', x_cover_energy: 'Energy', x_cover_workout: 'Workout', x_cover_drive: 'On the road', x_cover_chill: 'Chill', x_cover_summer: 'Summer', x_cover_rain: 'Rain', x_cover_focus: 'Focus', x_cover_fire: 'Fire',
    x_up_title: 'Updates', x_up_auto: 'Update automatically', x_up_auto_note: 'A new version downloads in the background and is installed when the app closes', x_up_idle: 'Checked a few times a day', x_up_checking: 'Checking…', x_up_current: 'You have the latest version', x_up_downloading: 'Downloading version %1$s', x_up_ready: 'Version %1$s is ready', x_up_available: 'Version %1$s is available', x_up_failed: 'Checking for updates failed', x_up_check: 'Check', x_up_restart: 'Restart', x_up_get: 'Download',
    x_win_minimize: 'Minimize', x_win_maximize: 'Maximize', x_win_restore: 'Restore', x_win_close: 'Close', x_web_version: 'Desktop version', x_codecs: 'Audio codecs are missing. Install the GStreamer packages plugins-good, plugins-bad and libav.', x_shortcuts: 'Keyboard shortcuts', x_key_play: 'Play / pause', x_key_seek: 'Seek', x_key_mute: 'Mute', x_key_back: 'Close the player or a dialog', x_volume: 'Volume', x_saved: 'Saved to Downloads',
    x_update: 'A new version is ready', x_reload: 'Reload', x_tap_video: 'Tap the video to start playback', x_storage: 'Storage', x_used: 'Used space', x_no_match: 'No matching recording was found',
    x_download_no: 'This source does not allow saving for offline use', x_signed_in: 'Signed in', x_delete_all: 'Delete all data', x_delete_all_q: 'Delete the library, history, downloads and settings from this device?',
    x_lb_help: 'Paste the user token from listenbrainz.org/settings.', x_untrusted: 'Only add addons you trust. Their server sees what you search for.', x_from: 'Source', x_lyrics_plain: 'These lyrics are not synced',
    podcasts: 'Podcasts', episodes: 'Episodes', profiles: 'Profiles', filter_podcasts: 'Podcasts', filter_episodes: 'Episodes', filter_profiles: 'Profiles',
    filter_featured_playlists: 'Featured playlists', filter_community_playlists: 'Community playlists', top_results: 'Top results',
    search_more_from_youtube_music: 'More from YouTube Music', dislike_song: 'Dislike song', remove_dislike: 'Remove dislike',
    blocked_songs: 'Blocked songs', blocked_songs_desc: 'Restore songs you disliked or blocked', blocked_songs_empty: 'No blocked songs',
    hidden_library_items: 'Hidden library items', hidden_library_items_desc: 'Show and unhide items hidden from Library.', hidden_library_items_empty: 'No hidden library items',
    hide_from_library: 'Hide from Library', hide_podcasts: 'Hide podcasts', hide_podcasts_desc: 'Hide podcasts and episodes from browsing, search, and playback',
    settings_home_sections: 'Home sections', settings_home_sections_description: 'Choose which sections appear on the home page',
    spotify_search: 'Search Spotify', spotify_search_desc: 'Include Spotify in automatic search when a Spotify account is connected',
    onboarding_welcome: 'Welcome to MetroWave', side_menu_welcome: 'Welcome to MetroWave', onboarding_welcome_desc: 'SoundCloud, YouTube Music and Spotify in one player.',
    onboarding_welcome_privacy_description: 'Set up your language, playback and accounts before your first listen.',
    onboarding_begin_setup: 'Begin setup', onboarding_step_of: 'Step %1$d of %2$d', onboarding_privacy_policy: 'Read our privacy policy',
    onboarding_language_lyrics_description: 'Choose the app language and how lyrics appear.',
    onboarding_playback_desktop: 'Choose the catalogue, audio quality and how playback starts.',
    onboarding_finish_title: "You're all set", onboarding_finish_description: 'Setup is complete. Start listening, or bring your account and data with you first.',
    onboarding_finish: 'Finish', continue_action: 'Continue', skip: 'Skip', finish: 'Finish', onboarding_restore_backup: 'Restore from backup',
    onboarding_settings_hint: 'Open Settings from the menu in the top right to customize MetroWave.',
    onboarding_accounts_title: 'Bring your music', onboarding_accounts_description: 'Connect an account so Home and speed dial start with music you already love. You can also do this later in Settings.',
    onboarding_accounts_youtube_music: 'Your playlists, likes and recommendations', onboarding_accounts_spotify: 'Your top tracks, likes and playlists',
    onboarding_accounts_soundcloud: 'Your liked songs, playlists and follows', onboarding_next: 'Continue', onboarding_skip: 'Skip', onboarding_done: 'Start listening',
  },
  pl: {
    x_token_help: 'Gdy okno logowania nie działa: zaloguj się na soundcloud.com w przeglądarce, otwórz narzędzia deweloperskie (F12), Application, Cookies i skopiuj wartość oauth_token.',
    x_token_label: 'Token SoundCloud', x_token_bad: 'SoundCloud nie przyjął tego tokenu.',
    x_match_title: 'Odtwarzaj utwory z YouTube przez SoundCloud', x_match_desc: 'Najpierw szuka tego samego nagrania na SoundCloud, dzięki czemu muzyka gra przy zablokowanym ekranie. Odtwarzacz YouTube zatrzymuje się w tle.',
    x_spotify_links: 'Wklej link do utworu, albumu lub playlisty Spotify. Nie wymaga konta.',
    x_install: 'Zainstaluj MetroWave', x_install_ios: 'W Safari dotknij Udostępnij, a potem „Do ekranu początkowego”.', x_install_other: 'Otwórz menu przeglądarki i wybierz „Zainstaluj aplikację”.',
    x_offline_shell: 'Brak internetu. Pobrane utwory nadal działają.', x_import_link: 'Importuj z linku', x_import_hint: 'Link do playlisty SoundCloud, Spotify lub YouTube Music',
    x_backup: 'Zapisz kopię', x_restore: 'Przywróć kopię', x_restore_done: 'Kopia przywrócona', x_restore_bad: 'To nie jest kopia MetroWave.',
    x_privacy: 'Polityka prywatności', x_terms: 'Regulamin', x_original: 'Kod źródłowy oryginału', x_dc_note: 'Pokazuje na profilu, czego teraz słuchasz', x_dc_details: '🎤 Słucha: {title} - {artist}', x_dc_state: '🔑 Na: {source}', x_dc_preset: 'Preset', x_dc_simple: 'Prosty', x_dc_custom: 'Własny',
    x_dc_line1: 'Pierwszy wiersz', x_dc_line2: 'Drugi wiersz', x_dc_vars: 'Zmieniane na żywo: {title}, {artist}, {album}, {source}',
    x_dc_listening: 'Status „Słucha” zamiast „Gra w”', x_dc_cover: 'Okładka utworu zamiast logo', x_dc_time: 'Czas utworu', x_dc_status: 'Stan połączenia', x_dc_off: 'Nic nie jest pokazywane', x_dc_waiting: 'Discord nie jest uruchomiony', x_dc_connected: 'Połączono', x_dc_rejected: 'Discord odrzucił dane',
    x_accounts: 'Konta', x_accounts_none: 'Zaloguj się do serwisów', x_accounts_dead: 'Hasło wpisujesz na prawdziwej stronie serwisu, a aplikacja zapisuje tylko sesję. Google i Facebook blokują logowanie w innych programach, dlatego ich tam nie ma. Konto założone w ten sposób? Ustaw hasło przez „Nie pamiętasz hasła?” i użyj adresu e-mail.', x_login_wait: 'Dokończ logowanie w oknie, które się otworzyło.', x_login_show: 'Pokaż okno', x_other_ways: 'Inne sposoby', x_sign_in: 'Zaloguj się', x_logout_q: 'Playlisty i polubione z tego konta znikną z aplikacji. Zaimportowane zostaną.',
    x_sc_why: 'Twoje polubione i playlisty. Polubienia i obserwowanie zapisują się też na koncie.', x_ytm_why: 'Strona główna dopasowana do Ciebie, Twoje playlisty i polubione. Wyszukiwania nie trafiają do historii konta.', x_connected: 'Połączono: %1$s', x_login_failed: 'Logowanie nie powiodło się: %1$s', x_dead_end: 'Ta metoda logowania nie działa w innych programach. Zaloguj się adresem e-mail i hasłem.', x_yt_rejected: 'Google odrzuciło logowanie w tym oknie. Spróbuj ponownie później albo korzystaj bez konta.', x_yt_expired: 'Sesja YouTube Music wygasła. Zaloguj się ponownie.', x_sp_why: 'Twoje playlisty, polubione i najczęściej słuchane utwory oraz wyszukiwanie w katalogu Spotify.', x_sp_top: 'Najczęściej słuchane na Spotify', x_sp_expired: 'Sesja Spotify wygasła. Zaloguj się ponownie.',
    x_yt_blocked: 'Właściciel nie pozwala odtwarzać tego filmu poza YouTube, a innego nagrania nie znaleziono.',
    x_cover: 'Okładka', x_cover_change: 'Zmień okładkę', x_cover_auto: 'Z utworów', x_cover_note: 'Muzyka', x_cover_headphones: 'Słuchawki', x_cover_party: 'Impreza', x_cover_night: 'Noc', x_cover_energy: 'Energia', x_cover_workout: 'Trening', x_cover_drive: 'W drodze', x_cover_chill: 'Relaks', x_cover_summer: 'Lato', x_cover_rain: 'Deszcz', x_cover_focus: 'Skupienie', x_cover_fire: 'Ogień',
    x_up_title: 'Aktualizacje', x_up_auto: 'Aktualizuj automatycznie', x_up_auto_note: 'Nowa wersja pobiera się w tle i instaluje po zamknięciu aplikacji', x_up_idle: 'Sprawdzane kilka razy dziennie', x_up_checking: 'Sprawdzanie…', x_up_current: 'Masz najnowszą wersję', x_up_downloading: 'Pobieranie wersji %1$s', x_up_ready: 'Wersja %1$s jest gotowa', x_up_available: 'Dostępna jest wersja %1$s', x_up_failed: 'Nie udało się sprawdzić aktualizacji', x_up_check: 'Sprawdź', x_up_restart: 'Uruchom ponownie', x_up_get: 'Pobierz',
    x_win_minimize: 'Minimalizuj', x_win_maximize: 'Maksymalizuj', x_win_restore: 'Przywróć', x_win_close: 'Zamknij', x_web_version: 'Wersja na komputer', x_codecs: 'Brakuje kodeków audio. Zainstaluj pakiety GStreamer: plugins-good, plugins-bad i libav.', x_shortcuts: 'Skróty klawiszowe', x_key_play: 'Odtwórz / wstrzymaj', x_key_seek: 'Przewiń', x_key_mute: 'Wycisz', x_key_back: 'Zamknij odtwarzacz lub okno', x_volume: 'Głośność', x_saved: 'Zapisano w folderze Pobrane',
    x_update: 'Nowa wersja jest gotowa', x_reload: 'Odśwież', x_tap_video: 'Dotknij wideo, aby rozpocząć odtwarzanie', x_storage: 'Pamięć', x_used: 'Zajęte miejsce', x_no_match: 'Nie znaleziono pasującego nagrania',
    x_download_no: 'To źródło nie pozwala na zapis offline', x_signed_in: 'Zalogowano', x_delete_all: 'Usuń wszystkie dane', x_delete_all_q: 'Usunąć bibliotekę, historię, pobrane utwory i ustawienia z tego urządzenia?',
    x_lb_help: 'Wklej token użytkownika z listenbrainz.org/settings.', x_untrusted: 'Dodawaj tylko dodatki, którym ufasz. Ich serwer widzi, czego szukasz.', x_from: 'Źródło', x_lyrics_plain: 'Ten tekst nie jest zsynchronizowany',
    podcasts: 'Podcasty', episodes: 'Odcinki', profiles: 'Profile', filter_podcasts: 'Podcasty', filter_episodes: 'Odcinki', filter_profiles: 'Profile',
    filter_featured_playlists: 'Polecane playlisty', filter_community_playlists: 'Playlisty społeczności', top_results: 'Najlepsze wyniki',
    search_more_from_youtube_music: 'Więcej z YouTube Music', dislike_song: 'Nie lubię', remove_dislike: 'Usuń z nielubianych',
    blocked_songs: 'Zablokowane utwory', blocked_songs_desc: 'Przywróć utwory, których nie lubisz lub które zablokowałeś', blocked_songs_empty: 'Brak zablokowanych utworów',
    hidden_library_items: 'Ukryte elementy biblioteki', hidden_library_items_desc: 'Przywróć elementy ukryte w bibliotece.', hidden_library_items_empty: 'Brak ukrytych elementów biblioteki',
    hide_from_library: 'Ukryj w bibliotece', hide_podcasts: 'Ukryj podcasty', hide_podcasts_desc: 'Ukryj podcasty i odcinki w przeglądaniu, wyszukiwaniu i odtwarzaniu',
    settings_home_sections: 'Sekcje strony głównej', settings_home_sections_description: 'Wybierz, które sekcje pojawiają się na stronie głównej',
    spotify_search: 'Szukaj na Spotify', spotify_search_desc: 'Dołącz Spotify do automatycznego wyszukiwania, gdy konto Spotify jest połączone',
    onboarding_welcome: 'Witaj w MetroWave', side_menu_welcome: 'Witaj w MetroWave', onboarding_welcome_desc: 'SoundCloud, YouTube Music i Spotify w jednym odtwarzaczu.',
    onboarding_welcome_privacy_description: 'Ustaw język, odtwarzanie i konta przed pierwszym słuchaniem.',
    onboarding_begin_setup: 'Rozpocznij konfigurację', onboarding_step_of: 'Krok %1$d z %2$d', onboarding_privacy_policy: 'Zapoznaj się z naszą polityką prywatności',
    onboarding_language_lyrics_description: 'Wybierz język aplikacji i sposób wyświetlania tekstów.',
    onboarding_playback_desktop: 'Wybierz katalog, jakość dźwięku i sposób startu odtwarzania.',
    onboarding_finish_title: 'Wszystko gotowe!', onboarding_finish_description: 'Konfiguracja zakończona. Zacznij słuchać lub najpierw przenieś swoje konto i dane.',
    onboarding_finish: 'Zakończ', continue_action: 'Dalej', skip: 'Pomiń', finish: 'Zakończ', onboarding_restore_backup: 'Przywróć z kopii zapasowej',
    onboarding_settings_hint: 'Otwórz Ustawienia z poziomu menu w prawym górnym rogu, aby dostosować MetroWave.',
    onboarding_accounts_title: 'Przynieś swoją muzykę', onboarding_accounts_description: 'Połącz konto, aby strona główna i szybki wybór zaczynały od muzyki, którą już lubisz. Możesz to zrobić później w Ustawieniach.',
    onboarding_accounts_youtube_music: 'Twoje playlisty, polubienia i rekomendacje', onboarding_accounts_spotify: 'Najczęściej słuchane, polubienia i playlisty',
    onboarding_accounts_soundcloud: 'Twoje polubione, playlisty i obserwowani', onboarding_next: 'Dalej', onboarding_skip: 'Pomiń', onboarding_done: 'Zacznij słuchać',
    sc_comments: 'Komentarze', add_to_library: 'Dodaj do biblioteki', hide_from_home: 'Ukryj na stronie głównej', hidden_home_items: 'Ukryte na stronie głównej', hidden_home_items_desc: 'Przywróć elementy ukryte na stronie głównej.', hidden_home_items_empty: 'Nic nie jest ukryte', show_again: 'Pokaż ponownie', theme_palette_content: 'Zawartość', soundcloud_recently_played: 'Ostatnio odtwarzane', prefer_word_synced_lyrics: 'Preferuj teksty słowo po słowie', settings_library_grid_columns: 'Kolumny w bibliotece', bitchord_addon_lossless_route: 'Wymaga potwierdzonego wyjścia bezstratnego, niedostępnego w tej wersji.', bitchord_addon_add: 'Dodaj dodatek', bitchord_addon_url: 'Adres dodatku lub manifestu', bitchord_addon_priority: 'Włączone dodatki są sprawdzane od góry do dołu, przed SoundCloud.', bitchord_addon_invalid_url: 'Wpisz adres HTTPS dodatku lub manifestu.', bitchord_addon_invalid_manifest: 'Pod tym adresem nie ma dodatku z wyszukiwarką muzyki.', bitchord_addon_auth: 'Ten dodatek wymaga autoryzacji, której nie obsługujemy.', bitchord_addon_duplicate: 'Ten dodatek jest już zainstalowany.', bitchord_addon_network: 'Nie udało się połączyć z dodatkiem.', bitchord_addon_enable: 'Włącz %1$s', bitchord_addon_remove: 'Usunąć %1$s?',
    bitchord_addons: 'Dodatki', bitchord_addons_summary: 'Dodatkowe źródła muzyki', soundcloud_account: 'Konto SoundCloud', soundcloud_token_login: 'Zaloguj się tokenem SoundCloud', soundcloud_sign_in: 'Zaloguj się do SoundCloud',
  },
};
export let LOCALES = {};
export async function loadStrings() {
  const get = (code) => fetch(`i18n/${code}.json`).then((r) => (r.ok ? r.json() : {})).catch(() => ({}));
  LOCALES = await get('index');
  const wanted = settings.appLanguage === 'SYSTEM' ? navigator.languages || [navigator.language] : [settings.appLanguage];
  locale = wanted.flatMap((l) => [l, l.split('-')[0]]).find((l) => LOCALES[l]) || 'en';
  [english, strings] = await Promise.all([get('en'), locale === 'en' ? {} : get(locale)]);
  document.documentElement.lang = locale;
  document.documentElement.dir = /^(ar|fa|iw|he|ur)/.test(locale) ? 'rtl' : 'ltr';
}
export function t(key, ...args) {
  const lang = locale.split('-')[0];
  let text = strings[key] ?? EXTRA[lang]?.[key] ?? english[key] ?? EXTRA.en[key] ?? key;
  if (typeof text === 'object') text = text[new Intl.PluralRules(locale).select(Number(args[0]) || 0)] ?? text.other;
  let i = 0;
  return text.replace(/%(?:(\d+)\$)?[sd]/g, (_, n) => args[n ? n - 1 : i++] ?? '').replaceAll('%%', '%');
}

/* ---------- Formatting ---------- */
export function time(seconds) {
  const s = Math.max(0, Math.floor(seconds || 0));
  const m = Math.floor(s / 60) % 60;
  const hours = Math.floor(s / 3600);
  return (hours ? `${hours}:${String(m).padStart(2, '0')}` : m) + ':' + String(s % 60).padStart(2, '0');
}
export const compact = (n) => new Intl.NumberFormat(locale, { notation: 'compact' }).format(n);
export const artistLine = (item) => (item.artists || []).map((a) => a.name).join(', ');
export function thumb(url, size = 226) {
  if (!url) return null;
  if (url.includes('sndcdn.com')) return url.replace(/-(large|t\d+x\d+|crop|original)(?=\.\w+$)/, size > 300 ? '-t500x500' : '-t300x300');
  if (/googleusercontent|ggpht/.test(url)) return url.replace(/=(w|s)\d+.*$/, `=w${size}-h${size}-l90-rj`);
  return url;
}

/* ---------- Theme (same colour engine as the app) ---------- */
let artworkSeed = null;
const seedCache = new Map();
const mediaDark = matchMedia('(prefers-color-scheme: dark)');
export const isDark = () => (settings.themeMode === 'AUTO' ? mediaDark.matches : settings.themeMode !== 'LIGHT');
export function applyTheme() {
  const seed = !settings.materialYouEnabled ? settings.selectedThemeColor : (settings.dynamicTheme && artworkSeed) || DEFAULTS.selectedThemeColor;
  const dark = isDark();
  const scheme = makeScheme(seed, dark, settings.themePaletteStyle);
  const black = settings.themeMode === 'PURE_BLACK';
  for (const [name, value] of Object.entries(scheme)) {
    document.documentElement.style.setProperty(`--${name}`, black && /^(background|surface(?!-tint))/.test(name) ? '#000000' : value);
  }
  document.documentElement.style.colorScheme = dark ? 'dark' : 'light';
  document.documentElement.classList.toggle('dark', dark);
  document.querySelector('meta[name=theme-color]').content = black ? '#000000' : scheme['surface-container'];
  emit('theme');
}
mediaDark.addEventListener('change', applyTheme);
export async function seedFrom(url) {
  if (!url) return null;
  if (seedCache.has(url)) return seedCache.get(url);
  const image = new Image();
  image.crossOrigin = 'anonymous';
  image.src = `${API}/api/img?u=${encodeURIComponent(thumb(url, 120))}`;
  try {
    await image.decode();
    const canvas = h('canvas', { width: 96, height: 96 });
    const ctx = canvas.getContext('2d', { willReadFrequently: true });
    ctx.drawImage(image, 0, 0, 96, 96);
    const seed = scoreSeed(ctx.getImageData(0, 0, 96, 96).data);
    seedCache.set(url, seed);
    return seed;
  } catch {
    return null;
  }
}
let seedTicket = 0;
export async function themeFromArtwork(url) {
  const ticket = ++seedTicket;
  const seed = settings.materialYouEnabled && settings.dynamicTheme ? await seedFrom(url) : null;
  if (ticket !== seedTicket) return;
  artworkSeed = seed;
  applyTheme();
}
