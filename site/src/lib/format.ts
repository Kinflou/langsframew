// Values, versions and places as text.
import type { Location, Value } from './dataset.ts';

export function shortCommit(c: string) {
	return c.slice(0, 8);
}

export function shortDate(d: string | null) {
	return d ? d.slice(0, 10) : '';
}

/** `2026-11-08 12:00 UTC`, of an ISO time in UTC. */
export function utcTime(d: string) {
	return `${d.slice(0, 10)} ${d.slice(11, 16)} UTC`;
}

/** How long before `now` (in milliseconds) a time was, in its largest whole unit: `4 h ago`. */
export function ago(d: string, now: number): string {
	const minutes = Math.floor((now - Date.parse(d)) / 60_000);
	if (minutes < 1) return 'just now';
	if (minutes < 60) return `${minutes} min ago`;
	if (minutes < 48 * 60) return `${Math.floor(minutes / 60)} h ago`;
	return `${Math.floor(minutes / (24 * 60))} days ago`;
}

export function fmtNum(v: Value | undefined): string {
	if (v === null || v === undefined) return '–';
	if (typeof v === 'string') return v;
	return v.toLocaleString('en-US');
}

/** A value in its metric's unit: bytes as KB/MB, seconds, percentages. */
export function fmtUnit(v: Value | undefined, unit: string | null, signed = false): string {
	if (v === null || v === undefined) return '–';
	if (typeof v === 'string') return v;
	if (typeof v === 'boolean') return v ? 'yes' : '–';
	const sign = signed && v > 0 ? '+' : '';
	if (unit === 'bytes') {
		const a = Math.abs(v);
		const [d, u] = a >= 1e9 ? [1e9, 'GB'] : a >= 1e6 ? [1e6, 'MB'] : a >= 1e3 ? [1e3, 'KB'] : [1, 'B'];
		return `${sign}${(v / d).toLocaleString('en-US', { maximumFractionDigits: d === 1 ? 0 : 2 })} ${u}`;
	}
	if (unit === 's') return `${sign}${v.toLocaleString('en-US', { maximumFractionDigits: 2 })} s`;
	if (unit === 'pp') return `${sign}${v.toLocaleString('en-US', { maximumFractionDigits: 2 })} pp`;
	if (unit === '%') return `${sign}${v.toLocaleString('en-US', { maximumFractionDigits: 2 })}%`;
	return sign + v.toLocaleString('en-US');
}

/** Axis tick: compact, in the unit. */
const compact = new Intl.NumberFormat('en-US', { notation: 'compact', maximumFractionDigits: 2 });

export function fmtAxis(v: number, unit: string | null): string {
	if (unit === 'bytes' || unit === 's' || unit === '%') return fmtUnit(v, unit);
	return compact.format(v);
}

export function unitLabel(unit: string | null): string {
	return unit === 's' ? 'seconds' : unit === '%' ? 'percent' : (unit ?? '');
}

/** A relative spread (the band's whole width over the value) as `±x%`, or ''. */
export function fmtSpread(s: number | null | undefined): string {
	if (s === null || s === undefined) return '';
	return `±${(s * 50).toLocaleString('en-US', { maximumFractionDigits: s * 50 < 0.01 ? 5 : 2 })}%`;
}

export function fmtPct(p: number | null): string {
	if (p === null || !isFinite(p)) return '–';
	return `${p > 0 ? '+' : ''}${p.toFixed(2)}%`;
}

/** A location as a line: `benches/rpc.rs:80–112 at 4be1c0de`, and when it's unpinned, why it may not be what ran. */
export function locTitle(loc: Location): string {
	const span = loc.span ? (loc.span[0] === loc.span[1] ? `:${loc.span[0]}` : `:${loc.span[0]}–${loc.span[1]}`) : '';
	return `${loc.path}${span} at ${loc.commit.slice(0, 8)}${loc.pinned ? '' : ', the default branch: not necessarily what ran'}`;
}
