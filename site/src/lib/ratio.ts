// What the ratio pages compute (DATA.md "Comparisons"): each side's numbers by the work they measure, its ratios to
// the reference, and how those are written and drawn.
import type { Better, Comparison, Manifest, Side } from './dataset.ts';
import { fmtNum } from './format.ts';
import type { Source } from './source.svelte.ts';

/** A comparison's sides, the reference it is declared with first. */
export const sidesOf = (c: Comparison): Side[] => [c.against, ...c.sources];

/** The comparisons of a matrix's implementations with each other: of two sources or more, each of them a source of a
 * component that is on the matrix. */
export function comparisonsOn(m: Manifest, matrix: string): Comparison[] {
	const on = new Set(m.sources.filter((s) => s.matrix === matrix).map((s) => s.id));
	const theirs = new Set(m.components.filter((c) => c.sources.some((id) => on.has(id))).flatMap((c) => c.sources));
	return m.comparisons.filter((c) => {
		const sources = new Set(sidesOf(c).map((s) => s.source));
		return sources.size > 1 && [...sources].every((id) => theirs.has(id));
	});
}

/** What a side's `keys` leaves of a key, which the sides are matched by: what its wildcards stand for, joined by
 * `/`; null when the key isn't the side's. The same as the collector's `config::work`. */
function work(keys: string | null): (key: string) => string | null {
	if (keys === null) return (key) => key;
	const groups = keys
		.replace(/[\\^$.|?+()[\]{}]/g, '\\$&')
		.replace(/\*\*?/g, (w) => (w === '**' ? '(.*)' : '([^/]+)'));
	const re = new RegExp(`^${groups}$`);
	return (key) => re.exec(key)?.slice(1).join('/') ?? null;
}

/** A side's numbers at one version, by the work they measure; `i` is the metric's index in its source. */
export type Numbers = Map<string, { value: number; i: number }>;

export function numbersOf(s: Source, side: Side, version: number): Numbers {
	void s.rev; // again when a chunk lands
	const of = work(side.keys);
	const out: Numbers = new Map();
	s.index.metrics.forEach((m, i) => {
		const value = s.columns[i][version];
		if (m.metric !== side.metric || typeof value !== 'number' || value <= 0) return;
		const name = of(m.key);
		if (name !== null) out.set(name, { value, i });
	});
	return out;
}

/** A side's ratio to the reference, on each benchmark both have. */
export function ratiosTo(reference: Numbers, side: Numbers): Map<string, number> {
	const out = new Map<string, number>();
	for (const [name, { value }] of side) {
		const over = reference.get(name);
		if (over) out.set(name, value / over.value);
	}
	return out;
}

/** The key of a compile source's whole build, beside its crates. */
export const WHOLE = 'total';

/** Some of a side's ratios together: their geometric mean, and the lowest and the highest, with their benchmarks.
 * With `whole`, that key's ratio stands in for the mean when it is there, and isn't among the lowest and highest. */
export interface Overall {
	mean: number;
	low: [string, number];
	high: [string, number];
}

export function overall(ratios: [string, number][], whole?: string): Overall | null {
	const all = ratios.find(([name]) => name === whole);
	if (all) {
		const parts = overall(ratios.filter((x) => x !== all));
		return { mean: all[1], low: parts?.low ?? all, high: parts?.high ?? all };
	}
	if (!ratios.length) return null;
	let sum = 0;
	let [low, high] = [ratios[0], ratios[0]];
	for (const x of ratios) {
		sum += Math.log(x[1]);
		if (x[1] < low[1]) low = x;
		if (x[1] > high[1]) high = x;
	}
	return { mean: Math.exp(sum / ratios.length), low, high };
}

/** The first part of a benchmark's name, which groups them. */
export const partOf = (name: string) => name.split('/')[0];

const digits = new Intl.NumberFormat('en-US', { minimumSignificantDigits: 3, maximumSignificantDigits: 3 });

/** A ratio to three digits, or whole when it has more: `0.944×`, `1.41×`, `35.3×`, `22,113×`. */
export const fmtRatio = (r: number) => `${r < 1000 ? digits.format(r) : fmtNum(Math.round(r))}×`;

/** A ratio's colour: one for the better side of 1×, one for the worse, grey for what reads as 1.00×. */
export function hue(r: number, better: Better): string {
	if (fmtRatio(r) === fmtRatio(1)) return 'var(--text-muted)';
	return r < 1 === (better !== 'higher') ? 'var(--series-1)' : 'var(--series-8)';
}

const short = new Intl.NumberFormat('en-US', { maximumSignificantDigits: 4 });
export const fmtTick = (t: number) => `${short.format(t)}×`;

/** Round ratios to label from `lo` to `hi` on a logarithmic scale: decades, 1-2-5 or even steps, by how far it reaches. */
export function ticks(lo: number, hi: number): number[] {
	const out: number[] = [];
	if (hi / lo > 3) {
		const steps = hi / lo > 400 ? [1] : [1, 2, 5];
		for (let e = Math.floor(Math.log10(lo)); e <= Math.ceil(Math.log10(hi)); e++)
			out.push(...steps.map((s) => s * 10 ** e));
	} else {
		const raw = (hi - lo) / 4;
		const ten = 10 ** Math.floor(Math.log10(raw));
		const step = ten * ([1, 2, 5].find((s) => s * ten >= raw) ?? 10);
		for (let n = Math.ceil(lo / step); n * step <= hi; n++) out.push(n * step);
	}
	return out.filter((t) => t >= lo && t <= hi);
}
