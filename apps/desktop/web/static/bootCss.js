// Pre-paint custom stylesheet bootstrap (externalized for strict CSP & sanitized before injection).
(function () {
	function sanitizeCss(input) {
		if (typeof input !== 'string') return '';
		var out = input.slice(0, 100000);
		// Strip external loaders, legacy script expressions, and stylesheet escapes.
		out = out.replace(/@import\b[^;{}]*(?:;|$)/gi, '');
		out = out.replace(/url\s*\([^)]*\)/gi, 'none');
		out = out.replace(/expression\s*\([^)]*\)/gi, 'none');
		out = out.replace(/behavior\s*:[^;{}]*(?:;|$)/gi, '');
		out = out.replace(/-moz-binding\s*:[^;{}]*(?:;|$)/gi, '');
		out = out.replace(/<\/style/gi, '');
		return out;
	}
	try {
		var css = localStorage.getItem('seaow:css');
		if (css) {
			var safe = sanitizeCss(css);
			if (safe.trim()) {
				var el = document.createElement('style');
				el.id = 'seaow-custom-css';
				el.textContent = safe;
				document.head.appendChild(el);
			}
		}
	} catch (_e) {}
})();
