// Runs on the login pages of Spotify, SoundCloud and Google, before the page itself.
// Adds a Material top bar that names the real site, gives Spotify's and SoundCloud's forms the
// app's colours, and hides sign-in methods that cannot work in this window. It reads nothing.
((o) => {
  const host = location.hostname, top = window === window.top;
  const at = (...names) => names.some((n) => host === n || host.endsWith('.' + n));
  const provider = at('spotify.com') ? 'spotify' : at('soundcloud.com') ? 'soundcloud' : null;
  if (!provider && !top) return;

  // Constructed sheets also work on pages whose security policy forbids inline styles.
  const sheet = (css) => {
    const s = new CSSStyleSheet();
    s.replaceSync(css);
    return s;
  };
  const vars = Object.entries(o.colors).map(([k, v]) => `--mw-${k}:${v};`).join('');
  const sheets = [];
  const wear = () => sheets.forEach((s) => document.adoptedStyleSheets.includes(s) || (document.adoptedStyleSheets = [...document.adoptedStyleSheets, s]));

  /* ---------- Colours and shapes ---------- */
  const FORM = `
    :root { ${vars} color-scheme: ${o.dark ? 'dark' : 'light'}; }
    html, body { background: var(--mw-surface) !important; color: var(--mw-on-surface) !important; min-width: 0 !important; scrollbar-width: thin; }
    main, main > div { background: transparent !important; border: 0 !important; box-shadow: none !important; }
    h1, h2 { font-size: 32px !important; line-height: 40px !important; font-weight: 700 !important; letter-spacing: -.3px !important; color: var(--mw-on-surface) !important; }
    p, label, label span { color: var(--mw-on-surface-variant) !important; }
    a { color: var(--mw-primary) !important; }
    input:not([type=checkbox], [type=radio], [type=hidden]) { background: var(--mw-surface-container-highest) !important; color: var(--mw-on-surface) !important; border: 0 !important; border-radius: 16px !important; box-shadow: inset 0 0 0 1px var(--mw-outline) !important; caret-color: var(--mw-primary); transition: box-shadow .15s; }
    input:not([type=checkbox], [type=radio]):focus { box-shadow: inset 0 0 0 2px var(--mw-primary) !important; outline: none !important; }
    input:-webkit-autofill { -webkit-text-fill-color: var(--mw-on-surface) !important; box-shadow: inset 0 0 0 1px var(--mw-outline), inset 0 0 0 80px var(--mw-surface-container-highest) !important; }
    [data-mw-hidden] { display: none !important; }`;
  const SPOTIFY = `
    svg[aria-label=Spotify], svg[aria-label=Spotify] * { fill: var(--mw-primary) !important; }
    input:not([type=checkbox], [type=radio], [type=hidden]) { min-height: 56px !important; padding-inline: 16px !important; font-size: 16px !important; }
    [data-encore-id=buttonPrimary] { width: 100%; }
    [data-encore-id=buttonPrimary] > span:first-child { min-height: 56px !important; background: var(--mw-primary) !important; color: var(--mw-on-primary) !important; border-radius: 28px !important; transition: border-radius .2s; }
    [data-encore-id=buttonPrimary]:active > span:first-child { border-radius: 16px !important; }
    [data-encore-id=buttonSecondary], a[href*="/login/apple"] { min-height: 56px !important; color: var(--mw-on-secondary-container) !important; background: var(--mw-secondary-container) !important; border: 0 !important; box-shadow: none !important; border-radius: 28px !important; }
    a[href*="/login/apple"] :is(span, svg, path) { color: inherit !important; fill: currentColor; }`;
  // SoundCloud shows its form in a frame inside the whole website. Only the form is left here.
  const SOUNDCLOUD_SITE = `
    body:has(iframe[src*="secure.soundcloud.com"]) #app { visibility: hidden !important; }
    iframe[src*="secure.soundcloud.com"] { position: fixed !important; inset: 64px 0 0 !important; width: 100% !important; height: calc(100% - 64px) !important; max-width: none !important; margin: 0 !important; border: 0 !important; z-index: 1; }
    html:has(iframe[src*="secure.soundcloud.com"]) { overflow: hidden !important; }`;
  const SOUNDCLOUD_FORM = `
    main, main > div { width: 100% !important; max-width: 440px !important; min-width: 0 !important; margin-inline: auto !important; box-sizing: border-box !important; }
    button:not([role=switch], [aria-label]) { min-height: 56px; border: 0 !important; border-radius: 28px !important; background: var(--mw-primary) !important; color: var(--mw-on-primary) !important; transition: border-radius .2s; }
    button:not([role=switch], [aria-label]):active { border-radius: 16px !important; }
    button:not([role=switch], [aria-label]):disabled { background: color-mix(in srgb, var(--mw-on-surface) 12%, transparent) !important; color: color-mix(in srgb, var(--mw-on-surface) 38%, transparent) !important; }`;
  if (provider === 'spotify') sheets.push(sheet(FORM + SPOTIFY));
  if (provider === 'soundcloud') sheets.push(sheet(host === 'secure.soundcloud.com' ? FORM + SOUNDCLOUD_FORM : `:root { ${vars} } html, body { background: var(--mw-surface) !important; }` + SOUNDCLOUD_SITE));
  if (top) sheets.push(sheet('html { padding-top: 64px !important; box-sizing: border-box !important; }'));
  wear();

  /* ---------- Methods that cannot finish here ---------- */
  const DEAD = provider === 'soundcloud' ? /google|facebook|apple/i : /google|facebook/i;
  function sweep() {
    wear();
    if (!provider) return;
    let left = 0, gone = 0;
    for (const el of document.querySelectorAll('button, a, [role=button]')) {
      const text = el.textContent.trim();
      const about = [el.dataset.testid, el.getAttribute('aria-label'), text.length < 60 ? text : '', /\/login\/(google|facebook)/.exec(el.getAttribute('href') || '')?.[1]].join(' ');
      if (el.dataset.mwHidden || DEAD.test(about)) (el.dataset.mwHidden = '1'), gone++;
      else if (/\bapple\b/i.test(about)) left++;
    }
    // "or" is only needed while there is something to choose from.
    if (!gone || left) return;
    const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    while (walker.nextNode()) {
      const node = walker.currentNode, box = node.parentElement;
      if (!/^\s*(or|lub|albo)\s*$/i.test(node.data) || !box || /^(SCRIPT|STYLE)$/.test(box.tagName)) continue;
      if (box.childElementCount) node.data = '';
      else box.dataset.mwHidden = '1';
    }
  }

  /* ---------- Top bar ---------- */
  const call = (name) => window.__TAURI_INTERNALS__?.invoke(`plugin:window|${name}`, { label: o.id }).catch(() => {});
  function bar() {
    if (document.getElementById('metrowave-bar')) return;
    const make = (tag, cls, text) => Object.assign(document.createElement(tag), { className: cls, textContent: text || '' });
    const glyph = (d) => {
      const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg'), path = document.createElementNS('http://www.w3.org/2000/svg', 'path');
      svg.setAttribute('viewBox', '0 0 24 24');
      path.setAttribute('d', d);
      svg.append(path);
      return svg;
    };
    const root = document.createElement('div');
    root.id = 'metrowave-bar';
    const shadow = root.attachShadow({ mode: 'closed' });
    shadow.adoptedStyleSheets = [sheet(`
      :host { ${vars} all: initial; position: fixed; inset: 0 0 auto; z-index: 2147483647; height: 64px; }
      .bar { ${vars} display: flex; align-items: center; gap: 12px; height: 64px; box-sizing: border-box; padding: 0 8px 0 20px; background: var(--mw-surface-container); color: var(--mw-on-surface); font: 14px/20px "Segoe UI", system-ui, Roboto, sans-serif; user-select: none; -webkit-user-select: none; cursor: default; }
      .text { flex: 1; min-width: 0; display: grid; }
      .title { font-size: 18px; line-height: 24px; font-weight: 600; }
      .site { display: flex; align-items: center; gap: 4px; font-size: 12px; line-height: 16px; color: var(--mw-on-surface-variant); }
      svg { width: 22px; height: 22px; fill: currentColor; } .site svg { width: 13px; height: 13px; color: var(--mw-primary); }
      button { all: unset; width: 48px; height: 48px; display: grid; place-items: center; border-radius: 24px; color: var(--mw-on-surface-variant); transition: background .15s, border-radius .2s; }
      button:hover, button:focus-visible { background: color-mix(in srgb, var(--mw-on-surface) 10%, transparent); } button:active { border-radius: 14px; }`)];
    const box = make('div', 'bar'), text = make('div', 'text'), site = make('div', 'site'), close = make('button', '');
    site.append(glyph('M18 8h-1V6c0-2.76-2.24-5-5-5S7 3.24 7 6v2H6c-1.1 0-2 .9-2 2v10c0 1.1.9 2 2 2h12c1.1 0 2-.9 2-2V10c0-1.1-.9-2-2-2zM9 6c0-1.66 1.34-3 3-3s3 1.34 3 3v2H9V6z'), make('span', '', host));
    text.append(make('div', 'title', o.title), site);
    close.type = 'button';
    close.setAttribute('aria-label', o.close);
    close.append(glyph('M19 6.41 17.59 5 12 10.59 6.41 5 5 6.41 10.59 12 5 17.59 6.41 19 12 13.41 17.59 19 19 17.59 13.41 12z'));
    close.addEventListener('click', () => call('close'));
    box.addEventListener('mousedown', (e) => e.button === 0 && !e.target.closest('button') && (e.preventDefault(), call('start_dragging')));
    box.append(text, close);
    shadow.append(box);
    document.documentElement.append(root);
  }

  let due = 0;
  const soon = () => (due ||= requestAnimationFrame(() => ((due = 0), document.body && (sweep(), top && bar()))));
  new MutationObserver(soon).observe(document, { childList: true, subtree: true });
  addEventListener('DOMContentLoaded', soon);
})(__OPTIONS__);
