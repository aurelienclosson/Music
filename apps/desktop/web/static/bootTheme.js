// Pre-paint theme & auxiliary window bootstrap (externalized for strict CSP: script-src 'self').
(function () {
	if (window.__SEAOW_MINI__ === true) {
		document.documentElement.classList.add('mini-window');
	}
	try {
		var m = localStorage.getItem('seaow:mode') || 'dark';
		var dark = m === 'dark' || (m === 'system' && matchMedia('(prefers-color-scheme: dark)').matches);
		document.documentElement.classList.toggle('dark', dark);
	} catch (_e) {}
})();
