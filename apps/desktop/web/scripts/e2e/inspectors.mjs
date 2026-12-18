/**
 * Live DOM layout, chrome-collision, Daylight WCAG contrast, and shadow inspectors
 * executed inside headless Chrome via CDP during E2E verification.
 */

export async function inspectViewportLayout(cdp, { viewport, route, contextLabel }) {
	const result = await cdp.eval(`(() => {
		const vw = window.innerWidth;
		const vh = window.innerHeight;
		const docOverflow = document.documentElement.scrollWidth > vw;
		const bodyOverflow = document.body.scrollWidth > vw;

		const isVisible = (el) => {
			if (!el) return false;
			const cs = getComputedStyle(el);
			if (cs.display === 'none' || cs.visibility === 'hidden' || Number(cs.opacity) === 0) return false;
			const r = el.getBoundingClientRect();
			return r.width > 0 && r.height > 0;
		};

		const expanded = document.querySelector('#expanded-player');
		const expandedVisible = isVisible(expanded);

		const openDialogs = [...document.querySelectorAll('[role="dialog"]')].filter((d) => d.id !== 'expanded-player' && isVisible(d));
		const dialogIssues = [];
		for (const d of openDialogs) {
			const r = d.getBoundingClientRect();
			if (r.left < -1 || r.top < -1 || r.right > vw + 1 || r.bottom > vh + 1) {
				dialogIssues.push({ issue: 'dialog-outside-viewport', rect: { left: r.left, top: r.top, right: r.right, bottom: r.bottom }, vw, vh });
			}
			if (d.scrollWidth > d.clientWidth + 1) {
				dialogIssues.push({ issue: 'dialog-horizontal-overflow', scrollWidth: d.scrollWidth, clientWidth: d.clientWidth });
			}
		}

		const chromeBoxes = [];
		const addChrome = (name, el) => {
			if (!isVisible(el)) return;
			const r = el.getBoundingClientRect();
			chromeBoxes.push({ name, left: r.left, top: r.top, right: r.right, bottom: r.bottom, width: r.width, height: r.height });
		};

		if (!expandedVisible) {
			addChrome('TopBar', [...document.querySelectorAll('[data-topbar]')].find(isVisible));
			const footers = [...document.querySelectorAll('footer[aria-label]')].filter(isVisible);
			for (const f of footers) {
				addChrome(f.classList.contains('mini-player') ? 'MobilePlayerBar' : 'PlayerBar', f);
			}
			const mobileNav = document.querySelector('nav.mobile-nav') || document.querySelector('nav[aria-label]')?.closest('div.md\\\\:hidden');
			if (mobileNav && isVisible(mobileNav)) addChrome('MobileNav', mobileNav);
			const rightCol = document.querySelector('.seaow-desktop-block');
			if (rightCol && isVisible(rightCol)) addChrome('RightColumn', rightCol);
		} else {
			const r = expanded.getBoundingClientRect();
			if (r.left < -1 || r.top < -1 || r.right > vw + 1 || r.bottom > vh + 1) {
				dialogIssues.push({ issue: 'expanded-player-outside-viewport', rect: { left: r.left, top: r.top, right: r.right, bottom: r.bottom }, vw, vh });
			}
		}

		const chromeCollisions = [];
		for (const c of chromeBoxes) {
			if (c.left < -1 || c.top < -1 || c.right > vw + 1 || c.bottom > vh + 1) {
				chromeCollisions.push({ issue: 'chrome-clipped-outside-viewport', ...c, vw, vh });
			}
		}
		for (let i = 0; i < chromeBoxes.length; i++) {
			for (let j = i + 1; j < chromeBoxes.length; j++) {
				const a = chromeBoxes[i], b = chromeBoxes[j];
				const ix = Math.max(0, Math.min(a.right, b.right) - Math.max(a.left, b.left));
				const iy = Math.max(0, Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top));
				if (ix > 2 && iy > 2) {
					chromeCollisions.push({ issue: 'chrome-overlap', a: a.name, b: b.name, overlapX: ix, overlapY: iy });
				}
			}
		}

		let navPodcastActive = null;
		const mobileNavEl = document.querySelector('nav.mobile-nav');
		const topNavEl = document.querySelector('[data-topbar] nav');
		const expectMobileShell = vw < 768 || vh < 500;
		if (expectMobileShell) {
			const tabs = mobileNavEl ? [...mobileNavEl.querySelectorAll('a')] : [];
			navPodcastActive = Boolean(
				mobileNavEl &&
				isVisible(mobileNavEl) &&
				tabs.length === 3 &&
				mobileNavEl.querySelector('a[href="/library"]')?.getAttribute('aria-current') === 'page'
			);
		} else if (topNavEl && isVisible(topNavEl)) {
			navPodcastActive = topNavEl.querySelector('a[href="/browse/podcasts"]')?.getAttribute('aria-current') === 'page';
		}

		let scrollHeightPx = null;
		if (!expandedVisible && openDialogs.length === 0) {
			const scroller = document.querySelector('.gpu-scroll') || document.querySelector('main');
			if (scroller) scrollHeightPx = scroller.getBoundingClientRect().height;
		}

		return {
			vw,
			vh,
			scrollWidth: document.documentElement.scrollWidth,
			docOverflow,
			bodyOverflow,
			dialogIssues,
			chromeCollisions,
			navPodcastActive,
			scrollHeightPx
		};
	})()`);

	if (result.docOverflow || result.bodyOverflow) {
		throw new Error(`[${contextLabel} ${viewport.name} ${route}] Horizontal overflow: scrollWidth=${result.scrollWidth} > innerWidth=${result.vw}`);
	}
	if (result.dialogIssues.length > 0) {
		throw new Error(`[${contextLabel} ${viewport.name} ${route}] Dialog issues: ${JSON.stringify(result.dialogIssues)}`);
	}
	if (result.chromeCollisions.length > 0) {
		throw new Error(`[${contextLabel} ${viewport.name} ${route}] Chrome collisions: ${JSON.stringify(result.chromeCollisions)}`);
	}
	if (route === '/playlist/MPSPdemo' && result.navPodcastActive !== true) {
		throw new Error(`[${contextLabel} ${viewport.name} ${route}] Podcasts nav tab is NOT visible & marked aria-current="page" on /playlist/MPSPdemo`);
	}
	if (result.scrollHeightPx !== null && result.scrollHeightPx < 120) {
		throw new Error(`[${contextLabel} ${viewport.name} ${route}] Main scroll container collapsed: height=${result.scrollHeightPx.toFixed(1)}px < 120px`);
	}
}

export async function inspectDaylightContrast(cdp, label) {
	const issues = await cdp.eval(`(() => {
		const canvas = document.createElement('canvas');
		canvas.width = 1;
		canvas.height = 1;
		const ctx = canvas.getContext('2d', { willReadFrequently: true });

		function resolveOver(layers, baseHex = '#f5f5f8') {
			ctx.clearRect(0, 0, 1, 1);
			ctx.fillStyle = baseHex;
			ctx.fillRect(0, 0, 1, 1);
			for (const color of layers) {
				if (!color || color === 'transparent' || color === 'rgba(0, 0, 0, 0)') continue;
				ctx.fillStyle = color;
				ctx.fillRect(0, 0, 1, 1);
			}
			const d = ctx.getImageData(0, 0, 1, 1).data;
			return [d[0], d[1], d[2]];
		}

		function relLum([r, g, b]) {
			const c = [r, g, b].map((v) => {
				const s = v / 255;
				return s <= 0.03928 ? s / 12.92 : Math.pow((s + 0.055) / 1.055, 2.4);
			});
			return 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
		}

		function contrastRatio(c1, c2) {
			const l1 = relLum(c1), l2 = relLum(c2);
			return (Math.max(l1, l2) + 0.05) / (Math.min(l1, l2) + 0.05);
		}

		function bgLayers(el) {
			const layers = [];
			let cur = el;
			while (cur && cur.nodeType === 1) {
				const bg = getComputedStyle(cur).backgroundColor;
				if (bg && bg !== 'transparent' && bg !== 'rgba(0, 0, 0, 0)') layers.push(bg);
				cur = cur.parentElement;
			}
			return layers.reverse();
		}

		function isVisible(el) {
			const cs = getComputedStyle(el);
			if (cs.display === 'none' || cs.visibility === 'hidden' || Number(cs.opacity) === 0) return false;
			const r = el.getBoundingClientRect();
			return r.width > 0 && r.height > 0;
		}

		function extractShadowColors(shadow) {
			if (!shadow || shadow === 'none') return [];
			const out = [];
			const re = /(?:rgba?|oklab|oklch|color|hsla?)\\([^)]*(?:\\([^)]*\\)[^)]*)*\\)/gi;
			let m;
			while ((m = re.exec(shadow)) !== null) out.push(m[0]);
			return out;
		}

		const problems = [];
		const checkText = (scopeName, selector, minTextRatio = 4.5) => {
			for (const el of document.querySelectorAll(selector)) {
				if (!isVisible(el)) continue;
				const text = (el.textContent || '').trim();
				const hasSvg = Boolean(el.querySelector('svg'));
				if (!text && !hasSvg) continue;
				const cs = getComputedStyle(el);
				const layers = bgLayers(el);
				const bg = resolveOver(layers);
				const fg = resolveOver([...layers, cs.color]);
				const ratio = contrastRatio(fg, bg);
				const fontSize = parseFloat(cs.fontSize) || 14;
				const fontWeight = parseInt(cs.fontWeight, 10) || 400;
				const isLarge = fontSize >= 18 || (fontSize >= 14 && fontWeight >= 700);
				const required = !text && hasSvg ? 3.0 : isLarge ? 3.0 : minTextRatio;
				if (ratio < required) {
					problems.push({
						scope: scopeName,
						tag: el.tagName.toLowerCase(),
						text: text.slice(0, 40) || '[icon]',
						color: cs.color,
						effectiveBg: 'rgb(' + bg.join(',') + ')',
						ratio: Number(ratio.toFixed(2)),
						required
					});
				}
			}
		};

		const checkSliders = (scopeName, rootEl) => {
			for (const slider of rootEl.querySelectorAll('[role="slider"]')) {
				const thumbs = [...slider.querySelectorAll('div.rounded-full.absolute, span.rounded-full.absolute')];
				const thumb = thumbs.at(-1);
				if (!thumb) continue;
				const cs = getComputedStyle(thumb);
				if (cs.display === 'none' || cs.visibility === 'hidden') continue;
				const layers = bgLayers(slider.parentElement || slider);
				const containerBg = resolveOver(layers);
				const candidates = [
					cs.backgroundColor,
					cs.borderTopWidth !== '0px' ? cs.borderTopColor : null,
					...extractShadowColors(cs.boxShadow)
				].filter(Boolean);
				const bestRatio = Math.max(...candidates.map((c) => contrastRatio(resolveOver([...layers, c]), containerBg)));
				if (bestRatio < 3.0) {
					problems.push({
						scope: scopeName,
						ratio: Number(bestRatio.toFixed(2)),
						required: 3.0,
						bg: cs.backgroundColor,
						border: cs.borderTopColor,
						shadow: cs.boxShadow
					});
				}
			}
		};

		const np = document.querySelector('#expanded-player');
		if (np && isVisible(np)) {
			checkText('NowPlaying-text', '#expanded-player h1, #expanded-player h2, #expanded-player p, #expanded-player [role="tab"], #expanded-player button');
			checkSliders('NowPlaying-Slider-thumb', np);
		}

		checkText('TrackList', '[role="table"] [role="row"][data-track-index] p, [role="table"] [role="row"][data-track-index] a, [role="table"] [role="row"][data-track-index] button');
		checkText('MobileTrackRow', '[data-track-index] span, [data-track-index] p, [data-track-index] button');

		const settingsDialog = [...document.querySelectorAll('[role="dialog"]')].find((d) => d.id !== 'expanded-player' && isVisible(d));
		if (settingsDialog) {
			if (settingsDialog.hasAttribute('data-mobile-settings')) {
				checkText('MobileSettingsView', '[data-mobile-settings] h1, [data-mobile-settings] h2, [data-mobile-settings] p, [data-mobile-settings] button', 4.5);
			} else {
				checkText('SettingsDialog', '[role="dialog"] main p, [role="dialog"] main button, [role="dialog"] main h2, [role="dialog"] main h3', 4.5);
				checkSliders('Settings-Slider-thumb', settingsDialog);
			}
		}

		return problems.slice(0, 10);
	})()`);

	if (issues.length > 0) {
		throw new Error(`[${label}] Daylight contrast failures: ${JSON.stringify(issues)}`);
	}
}

export async function inspectDaylightShadows(cdp, label, selectors) {
	const issues = await cdp.eval(`(() => {
		const isVisible = (el) => {
			const cs = getComputedStyle(el);
			if (cs.display === 'none' || cs.visibility === 'hidden' || Number(cs.opacity) === 0) return false;
			const r = el.getBoundingClientRect();
			return r.width > 0 && r.height > 0;
		};
		function parseShadowColors(shadow) {
			if (!shadow || shadow === 'none') return [];
			const matches = shadow.match(/rgba?\\([^)]+\\)/gi) || [];
			return matches.map((s) => {
				const parts = s.replace(/rgba?\\(|\\)/gi, '').split(/[\\s,/]+/).filter(Boolean).map(Number);
				return { r: parts[0] || 0, g: parts[1] || 0, b: parts[2] || 0, a: parts.length > 3 ? parts[3] : 1, raw: s };
			});
		}
		const bad = [];
		for (const sel of ${JSON.stringify(selectors)}) {
			for (const el of document.querySelectorAll(sel)) {
				if (!isVisible(el)) continue;
				const boxShadow = getComputedStyle(el).boxShadow;
				for (const c of parseShadowColors(boxShadow)) {
					if (c.r <= 10 && c.g <= 10 && c.b <= 10 && c.a >= 0.45) {
						bad.push({ selector: sel, color: c.raw, boxShadow: boxShadow.slice(0, 140) });
					}
				}
			}
		}
		return bad.slice(0, 10);
	})()`);
	if (issues.length > 0) {
		throw new Error(`[${label}] Heavy black shadow(s) in Daylight mode: ${JSON.stringify(issues)}`);
	}
}
