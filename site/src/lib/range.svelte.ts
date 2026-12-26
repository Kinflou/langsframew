import type { Source } from './source.svelte.ts';
import { UrlState } from './url.svelte.ts';

/** The versions a source's chart shows, `?x=<from label>..<to label>`, loaded as they come into view. At first the newest
 * cycle's, and any `marked` beside it. */
export class ChartRange {
	private src: Source;
	private marked: () => number[];
	private url = new UrlState(['x']);

	constructor(src: Source, marked: () => number[]) {
		this.src = src;
		this.marked = marked;
		$effect(() => {
			void src.loadRange(...this.shown);
		});
	}

	/** The first and the last version shown. */
	shown = $derived.by<[number, number]>(() => {
		const m = this.url.get('x')?.match(/^(.+)\.\.(.+)$/);
		const lo = m ? this.src.byLabel.get(m[1]) : undefined;
		const hi = m ? this.src.byLabel.get(m[2]) : undefined;
		return lo !== undefined && hi !== undefined && hi > lo ? this.clamp(lo, hi) : this.initial();
	});
	/** What a `RangeSelect` says of it. */
	selected = $derived.by(() => {
		const [lo, hi] = this.shown;
		if (lo === 0 && hi === Math.max(1, this.src.latest()) && this.url.get('x') !== null) return 'all';
		const ci = this.src.index.cycles.findIndex((_, i) => {
			const [a, b] = this.src.chartRange(i);
			return a === lo && b === hi;
		});
		return ci < 0 ? 'zoom' : String(ci);
	});

	private clamp(lo: number, hi: number): [number, number] {
		return [Math.max(0, lo), Math.min(this.src.latest(), Math.max(hi, lo + 1))];
	}
	private initial(): [number, number] {
		const [lo, hi] = this.src.chartRange(this.src.index.cycles.length - 1);
		const m = this.marked();
		return m.length ? this.clamp(Math.min(lo, ...m), Math.max(hi, ...m)) : [lo, hi];
	}
	private set(lo: number, hi: number) {
		const [a, b] = this.initial();
		const label = (vi: number) => this.src.index.versions[vi].label;
		this.url.set({ x: lo === a && hi === b ? null : `${label(lo)}..${label(hi)}` });
	}
	/** A choice of `RangeSelect`'s. */
	pick = (v: string) => {
		if (v === 'all') this.set(0, Math.max(1, this.src.latest()));
		else if (v !== 'zoom') this.set(...this.src.chartRange(Number(v)));
	};
	/** The range the chart was dragged to. */
	zoom = (lo: number, hi: number) => {
		const [a, b] = this.clamp(lo, hi);
		if (a !== this.shown[0] || b !== this.shown[1]) this.set(a, b);
	};
}
