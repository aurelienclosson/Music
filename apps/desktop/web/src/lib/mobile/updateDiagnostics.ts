/** Keep the useful Android error without copying private paths or request tokens. */
export function sanitizeUpdateMessage(value: unknown): string {
	if (typeof value !== 'string') return '';
	return value.slice(0, 4096)
		.replace(/\b(authorization|cookie)\s*[:=][^\r\n]*/gi, '$1=[redacted]')
		.replace(/\bBearer\s+[A-Za-z0-9._~+\/-]+=*/gi, 'Bearer [redacted]')
		.replace(/\b(token|password|secret|api[-_]?key)\s*[:=]\s*(?:"[^"]*"|'[^']*'|[^\s,;]+)/gi, '$1=[redacted]')
		.replace(/[\u0000-\u001f\u007f]/g, ' ')
		.replace(/https?:\/\/[^\s<>"']+/gi, '[url]')
		.replace(/(?:\/data\/|\/storage\/|\/sdcard\/)[^\s<>"']+/g, '[path]')
		.replace(/\b[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}\b/gi, '[id]')
		.replace(/\s+/g, ' ').trim().slice(0, 600);
}
