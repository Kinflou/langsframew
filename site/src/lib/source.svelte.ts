// A source as the pages read it: its index, and its values as their chunks load.
import { SvelteMap } from 'svelte/reactivity';
import type { Chunk, Indexes, Kind, Metric, Shards, Value } from './dataset.ts';
import { inGroup } from './pick.ts';
import { errText, fetchData, loadManifest } from './load.ts';

/**
 * One source: its index plus every chunk loaded so far, merged into one
 * full-length column per metric. `undefined` = not loaded yet, `null` = the
 * version has no value.
 */
export class Source<K extends Kind = Kind> {
	index: Indexes[K];
	columns: (Value | undefined)[][];
	/** Per metric, the loaded spreads (relative width), or null for a metric without any so far. */
	spreads: ((number | null | undefined)[] | null)[];
	/** Bumped whenever a chunk lands, so derived views recompute. */
	rev = $state(0);
	/** The files that didn't load, and why. One is tried again when a view next needs it. */
	readonly errors = new SvelteMap<string, string>();
	private loaded = new Set<string>();
	private pending = new Map<string, Promise<void>>();
	byLabel = new Map<string, number>();
	cycleOf: number[];
	releaseIdx: number[];

	constructor(index: Indexes[K]) {
		this.index = index;
		this.multiMetric =
			index.kind !== 'fuzz' && index.kind !== 'ci' && new Set(index.metrics.map((m) => m.metric)).size > 1;
		const n = index.versions.length;
		this.columns = index.metrics.map(() => new Array<Value | undefined>(n));
		this.spreads = index.metrics.map(() => null);
		index.versions.forEach((v, i) => this.byLabel.set(v.label, i));
		const cyc = new Map(index.cycles.map((c, i) => [c.id, i]));
		this.cycleOf = index.versions.map((v) => cyc.get(v.cycle) ?? -1);
		this.releaseIdx = index.versions.flatMap((v, i) => (v.release ? [i] : []));
	}

	/** Metric `i`'s name in a chart's `?s=`. */
	seriesKey(i: number) {
		const m = this.index.metrics[i];
		return this.multiMetric ? `${m.key}~${m.metric}` : m.key;
	}

	private loadChunk(path: string): Promise<void> {
		if (this.loaded.has(path)) return Promise.resolve();
		let p = this.pending.get(path);
		if (!p) {
			p = fetchData<Chunk>(path).then((c) => {
				const cols = this.columns;
				for (let i = 0; i < c.values.length && i < cols.length; i++) {
					const row = c.values[i];
					const col = cols[i];
					for (let j = 0; j < c.versions.length; j++) col[c.versions[j]] = row[j];
				}
				const sp = c.spread ?? [];
				for (let i = 0; i < sp.length && i < cols.length; i++) {
					const row = sp[i];
					if (!row) continue;
					const col = (this.spreads[i] ??= new Array(this.index.versions.length));
					for (let j = 0; j < c.versions.length; j++) col[c.versions[j]] = row[j];
				}
				this.loaded.add(path);
				this.errors.delete(path);
				this.rev++;
			});
			p.catch((e) => this.errors.set(path, errText(e))).finally(() => this.pending.delete(path));
			this.pending.set(path, p);
		}
		return p;
	}

	/** Whether every version is loaded, but for those in `errors`. */
	allSettled() {
		return this.index.cycles.every((c, i) => this.cycleLoaded(i) || this.errors.has(c.chunk));
	}
	cycleLoaded(ci: number): boolean {
		return this.loaded.has(this.index.cycles[ci]?.chunk);
	}
	/** The initial set: releases plus the newest cycle. A source without them has nothing to show, so this one rejects. */
	loadInitial() {
		return Promise.all(
			[this.index.releases, ...this.index.cycles.slice(-1).map((c) => c.chunk)].map((p) => this.loadChunk(p))
		);
	}
	/** Load a cycle's versions; when that fails it is in `errors`. */
	loadCycle(ci: number): Promise<void> {
		const c = this.index.cycles[ci];
		return c ? this.loadChunk(c.chunk).catch(() => {}) : Promise.resolve();
	}
	loadAll() {
		return Promise.all(this.index.cycles.map((_, i) => this.loadCycle(i)));
	}
	/** Load the cycles touching versions [lo, hi]. */
	loadRange(lo: number, hi: number) {
		const a = this.cycleOf[Math.max(0, lo)] ?? 0;
		const b = this.cycleOf[Math.min(this.cycleOf.length - 1, hi)] ?? 0;
		const ps = [];
		for (let c = a; c <= b; c++) ps.push(this.loadCycle(c));
		return Promise.all(ps);
	}
	loadVersion(vi: number) {
		const v = this.index.versions[vi];
		if (!v) return Promise.resolve();
		if (v.release && this.loaded.has(this.index.releases)) return Promise.resolve();
		return this.loadCycle(this.cycleOf[vi]);
	}
	hasVersion(vi: number) {
		const v = this.index.versions[vi];
		return !!v && (this.cycleLoaded(this.cycleOf[vi]) || (!!v.release && this.loaded.has(this.index.releases)));
	}
	/** One version's whole report. */
	shard(vi: number): Promise<Shards[K]> {
		return fetchData<Shards[K]>(this.index.versions[vi].shard);
	}
	/** The same, or null when it doesn't load; why is in `errors`. */
	async tryShard(vi: number): Promise<Shards[K] | null> {
		const path = this.index.versions[vi].shard;
		try {
			const shard = await this.shard(vi);
			this.errors.delete(path);
			return shard;
		} catch (e) {
			this.errors.set(path, errText(e));
			return null;
		}
	}
	/** Index range [lo, hi] of a cycle's versions. */
	cycleRange(ci: number): [number, number] {
		let lo = -1,
			hi = -1;
		for (let i = 0; i < this.cycleOf.length; i++)
			if (this.cycleOf[i] === ci) {
				if (lo < 0) lo = i;
				hi = i;
			}
		return [lo, hi];
	}
	/** A cycle's range as a chart shows it: never a single version, which has no line. */
	chartRange(ci: number): [number, number] {
		const [lo, hi] = this.cycleRange(ci);
		return hi > lo ? [lo, hi] : [Math.max(0, lo - 1), Math.max(hi, 1)];
	}
	/** More than one metric name (a bench with e.g. `instructions` and `instructions-opt`). */
	multiMetric: boolean;
	/** A row's name: the key, with the metric when it isn't the plain instruction count or the source has several. */
	nameOf(m: Metric): string {
		return this.multiMetric || m.metric !== 'instructions' ? `${m.key} · ${m.metric}` : m.key;
	}
	private places: Map<string, number> | null = null;
	/** Where `key`'s metric of that name is in the index. */
	find(key: string, metric: string): number | undefined {
		this.places ??= new Map(this.index.metrics.map((m, i) => [`${m.key}\u0000${m.metric}`, i]));
		return this.places.get(`${key}\u0000${metric}`);
	}
	/** Where the metrics are that are in `group` and have `text` in their name. */
	matching(group: string, text: string, name = (m: Metric) => this.nameOf(m)): number[] {
		const t = text.toLowerCase();
		return this.index.metrics.flatMap((m, i) =>
			inGroup(m.group, group) && (!t || name(m).toLowerCase().includes(t)) ? [i] : []
		);
	}
	/** Metric `i`'s newest loaded value, and its version. */
	newest(i: number): { v: Value; vi: number } | null {
		void this.rev;
		const vi = this.columns[i].findLastIndex((v) => v !== undefined && v !== null);
		return vi < 0 ? null : { v: this.columns[i][vi]!, vi };
	}
	latest() {
		return this.index.versions.length - 1;
	}
}

export const isKind = <K extends Kind>(s: Source, kind: K): s is Source<K> => s.index.kind === kind;

const sources = new Map<string, Promise<Source>>();

/** A source's index, with none of its values yet; one of `kind`, when that is given. */
export async function loadSource<K extends Kind = Kind>(id: string, kind?: K): Promise<Source<K>> {
	let p = sources.get(id);
	if (!p) {
		p = loadManifest().then(async (m) => {
			const s = m.sources.find((x) => x.id === id);
			if (!s) throw new Error(`no source "${id}" in the manifest`);
			if (s.status !== 'ok') throw new Error(`"${s.title}" isn't published yet: ${s.reason}`);
			return new Source(await fetchData<Indexes[Kind]>(s.index));
		});
		p.catch(() => sources.delete(id));
		sources.set(id, p);
	}
	const s = await p;
	if (kind && s.index.kind !== kind) throw new Error(`"${s.index.title}" is a ${s.index.kind} source, not ${kind}`);
	return s as Source<K>;
}

/** The same, with its releases and newest cycle loaded. */
export async function openSource<K extends Kind = Kind>(id: string, kind?: K): Promise<Source<K>> {
	const s = await loadSource(id, kind);
	await s.loadInitial();
	return s;
}
