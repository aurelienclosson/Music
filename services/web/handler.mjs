// Seaow Showcase Sites Worker (`seaow.com` & `music.seaow.com`).
// Strictly isolated from `music.seaow.com/updates/*` and `music.seaow.com/install.sh` (handled by `seaow-music-updates`).

const SECURITY_HEADERS = {
  'content-security-policy':
    "default-src 'none'; style-src 'unsafe-inline'; img-src 'self' data:; font-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'",
  'strict-transport-security': 'max-age=63072000; includeSubDomains; preload',
  'x-content-type-options': 'nosniff',
  'x-frame-options': 'DENY',
  'referrer-policy': 'strict-origin-when-cross-origin',
  'permissions-policy': 'camera=(), microphone=(), geolocation=(), payment=()',
  'cache-control': 'public, max-age=300, stale-while-revalidate=86400',
  vary: 'Accept-Language',
};

const SHARED_STYLES = `
:root {
  color-scheme: dark light;
  --bg: #f5f6fa;
  --surface: #ffffff;
  --surface-2: #edeff5;
  --fg: #0b0b0f;
  --muted: #52576b;
  --line: rgba(11, 11, 15, 0.08);
  --accent: #0b0b0f;
  --accent-fg: #ffffff;
  --success: #16a34a;
}
@media (prefers-color-scheme: dark) {
  :root {
    --bg: #07070b;
    --surface: #121218;
    --surface-2: #1c1c26;
    --fg: #f4f4f6;
    --muted: #9898a6;
    --line: rgba(255, 255, 255, 0.08);
    --accent: #f4f4f6;
    --accent-fg: #07070b;
    --success: #22c55e;
  }
}
* { box-sizing: border-box; }
html, body {
  margin: 0;
  padding: 0;
  background: var(--bg);
  color: var(--fg);
  font-family: Inter, -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, system-ui, sans-serif;
  -webkit-font-smoothing: antialiased;
  line-height: 1.55;
}
a { color: inherit; text-decoration: none; }
.wrap { max-width: 1040px; margin: 0 auto; padding: 0 24px; }
header {
  position: sticky; top: 0; z-index: 10;
  backdrop-filter: blur(20px); -webkit-backdrop-filter: blur(20px);
  background: color-mix(in srgb, var(--bg) 82%, transparent);
  border-bottom: 1px solid var(--line);
}
.nav { display: flex; align-items: center; justify-content: space-between; height: 64px; gap: 16px; }
.brand { display: flex; align-items: center; gap: 10px; font-weight: 700; letter-spacing: -0.02em; font-size: 16px; }
.brand-mark { width: 26px; height: 26px; display: inline-flex; flex-shrink: 0; }
.channel-dot { width: 14px; height: 14px; border-radius: 999px; display: inline-block; flex-shrink: 0; }
.nav-links { display: flex; align-items: center; gap: 18px; font-size: 14px; color: var(--muted); }
.nav-links a:hover { color: var(--fg); }
.hero { padding: 76px 0 52px; }
.badge {
  display: inline-flex; align-items: center; gap: 8px;
  padding: 6px 12px; border-radius: 999px; font-size: 12px; font-weight: 600;
  background: var(--surface); border: 1px solid var(--line); color: var(--muted);
}
.badge-dot { width: 7px; height: 7px; border-radius: 999px; background: var(--success); }
h1 {
  margin: 18px 0 16px;
  font-size: clamp(34px, 5.2vw, 56px);
  line-height: 1.06;
  letter-spacing: -0.035em;
  font-weight: 750;
  max-width: 18ch;
}
.lead { margin: 0 0 28px; font-size: 17px; color: var(--muted); max-width: 58ch; }
.cta-row { display: flex; flex-wrap: wrap; gap: 12px; }
.btn {
  display: inline-flex; align-items: center; justify-content: center; gap: 8px;
  min-height: 44px; padding: 0 20px; border-radius: 999px; font-size: 14px; font-weight: 600;
  border: 1px solid var(--line); background: var(--surface); color: var(--fg);
  transition: transform .15s ease, opacity .15s ease;
}
.btn:hover { opacity: 0.88; transform: translateY(-1px); }
.btn.primary { background: var(--accent); color: var(--accent-fg); border-color: transparent; }
.grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(240px, 1fr)); gap: 16px; margin: 28px 0 48px; }
.card {
  background: var(--surface); border: 1px solid var(--line); border-radius: 20px;
  padding: 22px; display: flex; flex-direction: column; gap: 8px;
}
.card h3 { margin: 0; font-size: 16px; letter-spacing: -0.015em; }
.card p { margin: 0; font-size: 14px; color: var(--muted); }
.codebox {
  margin: 12px 0 0; padding: 14px 16px; border-radius: 14px;
  background: var(--surface-2); border: 1px solid var(--line);
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 13px; overflow-x: auto; color: var(--fg);
}
footer {
  border-top: 1px solid var(--line); padding: 28px 0 44px; margin-top: 32px;
  font-size: 13px; color: var(--muted);
}
.foot-row { display: flex; flex-wrap: wrap; justify-content: space-between; gap: 12px; }
`;

export function resolveLang(request) {
  const url = new URL(request.url);
  const q = (url.searchParams.get('lang') || '').toLowerCase();
  if (q === 'en' || q === 'fr') return q;
  const accept = (request.headers.get('accept-language') || '').toLowerCase();
  if (accept.startsWith('en')) return 'en';
  return 'fr';
}

const ESPRESSO_FAVICON_SVG =
  "data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 64 64'%3E%3Ccircle cx='32' cy='32' r='30' fill='%23161210' stroke='%23372F2A' stroke-width='2'/%3E%3Cg fill='%23F2B880'%3E%3Crect x='11' y='29' width='4' height='6' rx='2'/%3E%3Crect x='17' y='23' width='4' height='18' rx='2'/%3E%3Crect x='23' y='17' width='4' height='30' rx='2'/%3E%3Crect x='30' y='11' width='4' height='42' rx='2'/%3E%3Crect x='37' y='17' width='4' height='30' rx='2'/%3E%3Crect x='43' y='23' width='4' height='18' rx='2'/%3E%3Crect x='49' y='29' width='4' height='6' rx='2'/%3E%3C/g%3E%3C/svg%3E";

function renderBrandMarkSvg(bg = '#161210', rim = '#372F2A', bar = '#F2B880', size = 26) {
  return `<svg class="brand-mark" width="${size}" height="${size}" viewBox="0 0 64 64" aria-hidden="true"><circle cx="32" cy="32" r="30" fill="${bg}" stroke="${rim}" stroke-width="2"/><g fill="${bar}"><rect x="11" y="29" width="4" height="6" rx="2"/><rect x="17" y="23" width="4" height="18" rx="2"/><rect x="23" y="17" width="4" height="30" rx="2"/><rect x="30" y="11" width="4" height="42" rx="2"/><rect x="37" y="17" width="4" height="30" rx="2"/><rect x="43" y="23" width="4" height="18" rx="2"/><rect x="49" y="29" width="4" height="6" rx="2"/></g></svg>`;
}

function pageShell({ lang, title, description, brand, navHtml, bodyHtml, footerNote }) {
  return `<!doctype html>
<html lang="${lang}">
<head>
  <meta charset="utf-8" />
  <meta name="viewport" content="width=device-width, initial-scale=1" />
  <meta name="description" content="${description}" />
  <link rel="icon" type="image/svg+xml" href="${ESPRESSO_FAVICON_SVG}" />
  <title>${title}</title>
  <style>${SHARED_STYLES}</style>
</head>
<body>
  <header>
    <div class="wrap nav">
      <a class="brand" href="/">${renderBrandMarkSvg()}${brand}</a>
      <nav class="nav-links">${navHtml}</nav>
    </div>
  </header>
  <main class="wrap">${bodyHtml}</main>
  <footer>
    <div class="wrap foot-row">
      <span>© ${new Date().getUTCFullYear()} Seaow</span>
      <span>${footerNote}</span>
    </div>
  </footer>
</body>
</html>`;
}

function renderSeaowHub(lang) {
  const fr = lang === 'fr';
  return pageShell({
    lang,
    title: fr ? 'Seaow — Logiciels minimalistes et souverains' : 'Seaow — Minimalist, fast native software',
    description: fr
      ? 'Seaow conçoit des applications natives épurées, rapides et respectueuses de la vie privée, dont Seaow Music.'
      : 'Seaow builds fast, privacy-first native apps, starting with Seaow Music.',
    brand: 'Seaow',
    navHtml: `<a href="https://music.seaow.com">Seaow Music</a><a href="?lang=${fr ? 'en' : 'fr'}">${fr ? 'EN' : 'FR'}</a>`,
    footerNote: fr ? 'Conçu avec sobriété · Zéro pistage publicitaire' : 'Crafted with restraint · Zero ad tracking',
    bodyHtml: `
      <section class="hero">
        <span class="badge"><span class="badge-dot"></span>${fr ? 'Écosystème Seaow' : 'Seaow Ecosystem'}</span>
        <h1>${fr ? 'Des outils natifs pensés pour durer.' : 'Native software built with restraint.'}</h1>
        <p class="lead">${
          fr
            ? 'Seaow développe des applications audio et multimédias rapides, élégantes et respectueuses de vos données, sur Windows, Linux et Android.'
            : 'Seaow creates fast, minimalist native media apps designed for daily listening across Windows, Linux, and Android.'
        }</p>
        <div class="cta-row">
          <a class="btn primary" href="https://music.seaow.com">${fr ? 'Découvrir Seaow Music' : 'Explore Seaow Music'}</a>
          <a class="btn" href="https://music.seaow.com/download">${fr ? 'Téléchargements' : 'Downloads'}</a>
        </div>
      </section>
      <section class="grid">
        <article class="card">
          <h3>Seaow Music</h3>
          <p>${
            fr
              ? 'Lecteur musical natif (Windows, Linux, Android) avec égaliseur 10 bandes, paroles synchronisées, mode hors-ligne et Seaow Connect.'
              : 'Native music player for Windows, Linux, and Android with 10-band EQ, synced lyrics, offline library, and Seaow Connect.'
          }</p>
        </article>
        <article class="card">
          <h3>Seaow Connect</h3>
          <p>${
            fr
              ? 'Liez vos appareils par QR code ou code à 6 caractères pour contrôler la lecture en temps réel via api.seaow.com.'
              : 'Pair your devices via QR code or 6-character code for real-time remote playback control over api.seaow.com.'
          }</p>
        </article>
        <article class="card">
          <h3>${fr ? 'Vie privée par défaut' : 'Privacy by default'}</h3>
          <p>${
            fr
              ? 'Aucune télémétrie publicitaire, aucun compte Seaow imposé, chiffrement de bout en bout pour Écouter ensemble.'
              : 'Zero ad telemetry, no mandatory Seaow account, and end-to-end encrypted Listen Together sessions.'
          }</p>
        </article>
      </section>
    `,
  });
}

function renderMusicLanding(lang, section = 'home') {
  const fr = lang === 'fr';
  const navHtml = [
    `<a href="/download">${fr ? 'Télécharger' : 'Download'}</a>`,
    `<a href="/privacy">${fr ? 'Confidentialité' : 'Privacy'}</a>`,
    `<a href="https://seaow.com">Seaow</a>`,
    `<a href="?lang=${fr ? 'en' : 'fr'}">${fr ? 'EN' : 'FR'}</a>`,
  ].join('');
  const footerNote = fr
    ? 'Seaow Music est un client indépendant et n’est pas affilié à Google ni à YouTube.'
    : 'Seaow Music is an independent client and is not affiliated with Google or YouTube.';

  if (section === 'privacy') {
    return pageShell({
      lang,
      title: fr ? 'Confidentialité — Seaow Music' : 'Privacy — Seaow Music',
      description: fr ? 'Politique de confidentialité de Seaow Music.' : 'Seaow Music privacy policy.',
      brand: 'Seaow Music',
      navHtml,
      footerNote,
      bodyHtml: `
        <section class="hero">
          <span class="badge"><span class="badge-dot"></span>${fr ? 'Transparence' : 'Transparency'}</span>
          <h1>${fr ? 'Vos écoutes restent les vôtres.' : 'Your listening stays yours.'}</h1>
          <p class="lead">${
            fr
              ? 'Seaow Music ne vend aucune donnée, n’intègre aucun SDK publicitaire et stocke vos préférences et vos téléchargements localement sur votre appareil.'
              : 'Seaow Music never sells data, includes zero ad SDKs, and keeps your preferences and offline library stored locally on your device.'
          }</p>
        </section>
        <section class="grid">
          <article class="card">
            <h3>${fr ? 'Écouter ensemble (E2E)' : 'Listen Together (E2E)'}</h3>
            <p>${
              fr
                ? 'Les salons Écouter ensemble chiffrent les messages de bout en bout avant qu’ils ne transitent par le relais Écouter ensemble.'
                : 'Listen Together rooms encrypt room messages end-to-end before relaying them through the Listen Together relay.'
            }</p>
          </article>
          <article class="card">
            <h3>${fr ? 'Seaow Connect (api.seaow.com)' : 'Seaow Connect (api.seaow.com)'}</h3>
            <p>${
              fr
                ? 'Seul l’état de lecture en cours et les jetons hachés des appareils liés transitent pour la télécommande en direct.'
                : 'Only active playback state and hashed device tokens are processed for live remote control.'
            }</p>
          </article>
          <article class="card">
            <h3>${fr ? 'Mises à jour vérifiées' : 'Verified updates'}</h3>
            <p>${
              fr
                ? 'Les binaires et mises à jour OTA sont distribués de manière isolée sur music.seaow.com/updates/ avec signatures cryptographiques.'
                : 'Binaries and OTA UI updates are served from isolated music.seaow.com/updates/ endpoints with cryptographic signatures.'
            }</p>
          </article>
        </section>
      `,
    });
  }

  if (section === 'download') {
    return pageShell({
      lang,
      title: fr ? 'Télécharger — Seaow Music' : 'Download — Seaow Music',
      description: fr
        ? 'Téléchargez Seaow Music pour Windows, Linux et Android (APK direct signé & mises à jour OTA).'
        : 'Download Seaow Music for Windows, Linux, and Android (signed direct APK & OTA updates).',
      brand: 'Seaow Music',
      navHtml,
      footerNote,
      bodyHtml: `
        <section class="hero">
          <span class="badge"><span class="badge-dot"></span>${fr ? 'Versions officielles signées' : 'Signed official releases'}</span>
          <h1>${fr ? 'Télécharger Seaow Music.' : 'Download Seaow Music.'}</h1>
          <p class="lead">${
            fr
              ? 'Installeurs vérifiés et manifestes cryptographiquement signés servis depuis music.seaow.com/updates/.'
              : 'Verified installers and cryptographically signed manifests served from music.seaow.com/updates/.'
          }</p>
        </section>
        <section class="grid">
          <article class="card">
            <h3>Windows</h3>
            <p>${fr ? 'Installeur NSIS signé avec mises à jour automatiques silencieuses.' : 'Signed NSIS installer with verified automatic updates.'}</p>
            <div class="cta-row" style="margin-top:12px">
              <a class="btn primary" href="/updates/release/latest.json">${fr ? 'Manifeste Windows' : 'Windows manifest'}</a>
            </div>
          </article>
          <article class="card">
            <h3>Android</h3>
            <p>${fr ? 'APK arm64 direct signé (v2+v3) + mises à jour d’interface OTA signées Minisign.' : 'Signed direct arm64 APK (v2+v3) + Minisign-verified OTA UI updates.'}</p>
            <div class="cta-row" style="margin-top:12px">
              <a class="btn primary" href="/updates/android/SeaowMusic_latest_arm64.apk">${fr ? 'Télécharger l’APK' : 'Download APK'}</a>
              <a class="btn" href="/updates/android/latest.json">${fr ? 'Manifeste' : 'Manifest'}</a>
            </div>
          </article>
          <article class="card">
            <h3>Linux</h3>
            <p>${fr ? 'Packages .deb, .rpm, AppImage et Arch via le script officiel :' : '.deb, .rpm, AppImage, and Arch packages via the official installer:'}</p>
            <pre class="codebox">curl -fsSL https://music.seaow.com/install.sh | sh</pre>
          </article>
        </section>
        <section class="grid">
          <article class="card">
            <h3>${renderBrandMarkSvg('#FFF8F4', '#D7C3B7', '#784922', 20)} Seaow Music Beta</h3>
            <p>${fr ? 'Pré-versions stabilisées (logo Crema Light), installables à côté de la version Production.' : 'Pre-release builds (Crema Light emblem), installable alongside Production.'}</p>
            <div class="cta-row" style="margin-top:12px">
              <a class="btn" href="/updates/beta/latest.json">${fr ? 'Desktop Beta' : 'Desktop Beta'}</a>
              <a class="btn" href="/updates/android/beta/latest.json">${fr ? 'Android Beta' : 'Android Beta'}</a>
            </div>
          </article>
          <article class="card">
            <h3>${renderBrandMarkSvg('#12141E', '#2A314A', '#9DB4FF', 20)} Seaow Music Nightly</h3>
            <p>${fr ? 'Builds expérimentaux (logo Cold Brew Midnight), isolés de Production et Beta.' : 'Experimental builds (Cold Brew Midnight emblem), isolated from Production and Beta.'}</p>
            <div class="cta-row" style="margin-top:12px">
              <a class="btn" href="/updates/nightly/latest.json">${fr ? 'Desktop Nightly' : 'Desktop Nightly'}</a>
              <a class="btn" href="/updates/android/nightly/latest.json">${fr ? 'Android Nightly' : 'Android Nightly'}</a>
            </div>
          </article>
        </section>
      `,
    });
  }

  return pageShell({
    lang,
    title: fr ? 'Seaow Music — Votre musique, pure et fluide' : 'Seaow Music — Pure, fast native music',
    description: fr
      ? 'Lecteur musical natif pour Windows, Linux et Android : Nocturne & Daylight, EQ 10 bandes, hors-ligne, Android Auto et Seaow Connect.'
      : 'Native music player for Windows, Linux, and Android: Nocturne & Daylight themes, 10-band EQ, offline mode, Android Auto, and Seaow Connect.',
    brand: 'Seaow Music',
    navHtml,
    footerNote,
    bodyHtml: `
      <section class="hero">
        <span class="badge"><span class="badge-dot"></span>${fr ? 'Windows · Linux · Android' : 'Windows · Linux · Android'}</span>
        <h1>${fr ? 'La musique, sans bruit inutile.' : 'Music, without the noise.'}</h1>
        <p class="lead">${
          fr
            ? 'Une interface native minimaliste en modes Daylight et Nocturne, pensée pour l’écoute quotidienne : audio haute qualité, égaliseur 10 bandes, mode hors-ligne, Android Auto et contrôle multi-appareils Seaow Connect.'
            : 'A refined native player in Daylight & Nocturne themes built for everyday listening: high-quality audio, 10-band EQ, offline library, Android Auto, and Seaow Connect multi-device control.'
        }</p>
        <div class="cta-row">
          <a class="btn primary" href="/download">${fr ? 'Télécharger Seaow Music' : 'Download Seaow Music'}</a>
          <a class="btn" href="/updates/android/SeaowMusic_latest_arm64.apk">${fr ? 'Android (APK direct)' : 'Android (direct APK)'}</a>
          <a class="btn" href="/install.sh">${fr ? 'Script Linux' : 'Linux script'}</a>
        </div>
      </section>
      <section class="grid">
        <article class="card">
          <h3>${fr ? 'Installation Linux rapide' : 'Quick Linux install'}</h3>
          <p>${fr ? 'Installation vérifiée depuis music.seaow.com/install.sh :' : 'Verified install from music.seaow.com/install.sh:'}</p>
          <pre class="codebox">curl -fsSL https://music.seaow.com/install.sh | sh</pre>
        </article>
        <article class="card">
          <h3>${fr ? 'Audio & Hors-ligne' : 'Audio & Offline'}</h3>
          <p>${
            fr
              ? 'Égaliseur 10 bandes, normalisation du volume, fondu enchaîné, paroles synchronisées et cache hors-ligne chiffré.'
              : '10-band equalizer, loudness normalization, crossfade, synced karaoke lyrics, and offline downloads.'
          }</p>
        </article>
        <article class="card">
          <h3>${fr ? 'Android Auto & Connect' : 'Android Auto & Connect'}</h3>
          <p>${
            fr
              ? 'Compatible Android Auto (MediaBrowserService), commandes vocales, autoradios Bluetooth et télécommande Seaow Connect.'
              : 'Android Auto MediaBrowserService support, voice media commands, Bluetooth car stereos, and Seaow Connect.'
          }</p>
        </article>
      </section>
    `,
  });
}

export function createWebHandler() {
  return {
    async fetch(request) {
      if (request.method !== 'GET' && request.method !== 'HEAD') {
        return new Response('Method Not Allowed', {
          status: 405,
          headers: { ...SECURITY_HEADERS, allow: 'GET, HEAD', 'content-type': 'text/plain; charset=utf-8' },
        });
      }

      const url = new URL(request.url);
      const host = url.hostname.toLowerCase();
      const pathname = url.pathname;

      // Never intercept R2 update distribution endpoints: they belong strictly to `seaow-music-updates`.
      if (pathname.startsWith('/updates/') || pathname === '/install.sh') {
        return new Response('Not Found', {
          status: 404,
          headers: { ...SECURITY_HEADERS, 'content-type': 'text/plain; charset=utf-8' },
        });
      }

      if (host === 'www.seaow.com') {
        return new Response(null, {
          status: 301,
          headers: {
            ...SECURITY_HEADERS,
            location: `https://seaow.com${pathname}${url.search}`,
          },
        });
      }

      const lang = resolveLang(request);

      if (host === 'seaow.com') {
        if (pathname === '/' || pathname === '') {
          const html = renderSeaowHub(lang);
          return new Response(request.method === 'HEAD' ? null : html, {
            status: 200,
            headers: { ...SECURITY_HEADERS, 'content-type': 'text/html; charset=utf-8' },
          });
        }
        return new Response('Not Found', {
          status: 404,
          headers: { ...SECURITY_HEADERS, 'content-type': 'text/plain; charset=utf-8' },
        });
      }

      if (host === 'music.seaow.com') {
        if (pathname === '/' || pathname === '' || pathname === '/download') {
          const html = renderMusicLanding(lang, pathname === '/download' ? 'download' : 'home');
          return new Response(request.method === 'HEAD' ? null : html, {
            status: 200,
            headers: { ...SECURITY_HEADERS, 'content-type': 'text/html; charset=utf-8' },
          });
        }
        if (pathname === '/privacy') {
          const html = renderMusicLanding(lang, 'privacy');
          return new Response(request.method === 'HEAD' ? null : html, {
            status: 200,
            headers: { ...SECURITY_HEADERS, 'content-type': 'text/html; charset=utf-8' },
          });
        }
      }

      return new Response('Not Found', {
        status: 404,
        headers: { ...SECURITY_HEADERS, 'content-type': 'text/plain; charset=utf-8' },
      });
    },
  };
}
