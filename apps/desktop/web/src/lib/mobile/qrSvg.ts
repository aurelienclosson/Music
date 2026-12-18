// Minimal zero-dependency QR Code encoder (ISO/IEC 18004, Byte mode, ECC level L, versions 1-4).
// Generates real, scannable QR SVG paths completely offline with zero external CDN requests.

const EXP = new Uint8Array(512);
const LOG = new Uint8Array(256);
{
	let x = 1;
	for (let i = 0; i < 255; i++) {
		EXP[i] = x;
		LOG[x] = i;
		x <<= 1;
		if (x & 0x100) x ^= 0x11d;
	}
	for (let i = 255; i < 512; i++) EXP[i] = EXP[i - 255];
}

function gfMul(a: number, b: number): number {
	return a === 0 || b === 0 ? 0 : EXP[LOG[a] + LOG[b]];
}

function rsGeneratorPoly(degree: number): Uint8Array {
	let poly: Uint8Array = new Uint8Array([1]);
	for (let i = 0; i < degree; i++) {
		const next = new Uint8Array(poly.length + 1);
		for (let j = 0; j < poly.length; j++) {
			next[j] ^= poly[j];
			next[j + 1] ^= gfMul(poly[j], EXP[i]);
		}
		poly = next;
	}
	return poly;
}

function rsRemainder(data: Uint8Array, ecCount: number): Uint8Array {
	const gen = rsGeneratorPoly(ecCount);
	const rem = new Uint8Array(ecCount);
	for (const byte of data) {
		const factor = byte ^ rem[0];
		rem.copyWithin(0, 1);
		rem[ecCount - 1] = 0;
		for (let i = 0; i < ecCount; i++) {
			rem[i] ^= gfMul(gen[i + 1], factor);
		}
	}
	return rem;
}

interface VersionSpec {
	version: number;
	size: number;
	dataCodewords: number;
	ecCodewords: number;
	align: number[];
}

const VERSIONS: VersionSpec[] = [
	{ version: 1, size: 21, dataCodewords: 19, ecCodewords: 7, align: [] },
	{ version: 2, size: 25, dataCodewords: 34, ecCodewords: 10, align: [6, 18] },
	{ version: 3, size: 29, dataCodewords: 55, ecCodewords: 15, align: [6, 22] },
	{ version: 4, size: 33, dataCodewords: 80, ecCodewords: 20, align: [6, 26] }
];

// Precomputed 15-bit format info for ECC level L (01) and mask 0 (000) -> 0x77C4
const FORMAT_BITS_L_MASK0 = 0x77c4;

export function encodeQrMatrix(text: string): boolean[][] {
	const payload = new TextEncoder().encode(text);
	const spec = VERSIONS.find((v) => payload.length <= v.dataCodewords - 2) ?? VERSIONS[VERSIONS.length - 1];
	const capped = payload.slice(0, spec.dataCodewords - 2);

	const bits: number[] = [];
	const pushBits = (val: number, len: number) => {
		for (let i = len - 1; i >= 0; i--) bits.push((val >>> i) & 1);
	};
	pushBits(0b0100, 4); // Byte mode
	pushBits(capped.length, 8);
	for (const b of capped) pushBits(b, 8);
	const capacityBits = spec.dataCodewords * 8;
	pushBits(0, Math.min(4, capacityBits - bits.length));
	while (bits.length % 8 !== 0) bits.push(0);

	const data = new Uint8Array(spec.dataCodewords);
	for (let i = 0; i < bits.length; i += 8) {
		let byte = 0;
		for (let j = 0; j < 8; j++) byte = (byte << 1) | (bits[i + j] ?? 0);
		data[i >>> 3] = byte;
	}
	let padToggle = 0;
	for (let i = bits.length >>> 3; i < spec.dataCodewords; i++) {
		data[i] = padToggle++ % 2 === 0 ? 0xec : 0x11;
	}

	const ec = rsRemainder(data, spec.ecCodewords);
	const allBytes = new Uint8Array(data.length + ec.length);
	allBytes.set(data, 0);
	allBytes.set(ec, data.length);

	const n = spec.size;
	const grid: boolean[][] = Array.from({ length: n }, () => Array<boolean>(n).fill(false));
	const reserved: boolean[][] = Array.from({ length: n }, () => Array<boolean>(n).fill(false));

	const setFunc = (r: number, c: number, dark: boolean) => {
		if (r < 0 || c < 0 || r >= n || c >= n) return;
		grid[r][c] = dark;
		reserved[r][c] = true;
	};

	// Finder patterns + separators
	for (const [fr, fc] of [
		[0, 0],
		[0, n - 7],
		[n - 7, 0]
	]) {
		for (let dr = -1; dr <= 7; dr++) {
			for (let dc = -1; dc <= 7; dc++) {
				const r = fr + dr;
				const c = fc + dc;
				if (r < 0 || c < 0 || r >= n || c >= n) continue;
				const inOuter = dr >= 0 && dr <= 6 && dc >= 0 && dc <= 6;
				const dark =
					inOuter &&
					(dr === 0 || dr === 6 || dc === 0 || dc === 6 || (dr >= 2 && dr <= 4 && dc >= 2 && dc <= 4));
				setFunc(r, c, dark);
			}
		}
	}

	// Timing patterns
	for (let i = 8; i < n - 8; i++) {
		setFunc(6, i, i % 2 === 0);
		setFunc(i, 6, i % 2 === 0);
	}

	// Alignment patterns (versions >= 2)
	if (spec.align.length > 0) {
		const center = spec.align[spec.align.length - 1];
		for (let dr = -2; dr <= 2; dr++) {
			for (let dc = -2; dc <= 2; dc++) {
				const dark = Math.max(Math.abs(dr), Math.abs(dc)) !== 1;
				setFunc(center + dr, center + dc, dark);
			}
		}
	}

	// Dark module
	setFunc(n - 8, 8, true);

	// Reserve & write format info (ECC L, Mask 0)
	for (let i = 0; i < 15; i++) {
		const dark = ((FORMAT_BITS_L_MASK0 >>> i) & 1) === 1;
		if (i < 6) setFunc(i, 8, dark);
		else if (i < 8) setFunc(i + 1, 8, dark);
		else setFunc(n - 15 + i, 8, dark);

		if (i < 8) setFunc(8, n - 1 - i, dark);
		else if (i < 9) setFunc(8, 15 - i, dark);
		else setFunc(8, 14 - i, dark);
	}

	// Place codewords in zigzag order with mask 0 ((r + c) % 2 === 0)
	let bitIdx = 0;
	let upward = true;
	for (let col = n - 1; col >= 1; col -= 2) {
		if (col === 6) col = 5;
		for (let step = 0; step < n; step++) {
			const r = upward ? n - 1 - step : step;
			for (const dc of [0, -1]) {
				const c = col + dc;
				if (reserved[r][c]) continue;
				const byteIdx = bitIdx >>> 3;
				const bitOffset = 7 - (bitIdx & 7);
				const bit = byteIdx < allBytes.length ? ((allBytes[byteIdx] >>> bitOffset) & 1) === 1 : false;
				bitIdx++;
				const mask = (r + c) % 2 === 0;
				grid[r][c] = bit !== mask;
			}
		}
		upward = !upward;
	}

	return grid;
}

export function qrSvgPath(text: string): { size: number; path: string } {
	const matrix = encodeQrMatrix(text);
	const size = matrix.length;
	let d = '';
	for (let r = 0; r < size; r++) {
		for (let c = 0; c < size; c++) {
			if (matrix[r][c]) {
				d += `M${c} ${r}h1v1h-1z`;
			}
		}
	}
	return { size, path: d };
}
