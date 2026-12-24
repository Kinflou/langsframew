// Reads the dataset described in DATA.md (format 9) and nothing else.
// Every file is fetched at most once and kept in memory.
import { resolve } from '$app/paths';

export type Kind = 'bench' | 'fuzz' | 'conformance' | 'size' | 'coverage' | 'compile' | 'ci';

/** Navigation order and the name of each kind's section. */
export const KINDS: { kind: Kind; label: string }[] = [
	{ kind: 'bench', label: 'Benchmarks' },
	{ kind: 'fuzz', label: 'Fuzzing' },
	{ kind: 'conformance', label: 'Conformance' },
	{ kind: 'size', label: 'Size' },
	{ kind: 'coverage', label: 'Coverage' },
	{ kind: 'compile', label: 'Compile' },
	{ kind: 'ci', label: 'CI' }
];
export const kindLabel = (k: string) => KINDS.find((x) => x.kind === k)?.label ?? k;
export type Value = number | string | boolean | null;

export interface ManifestSource {
	id: string;
	kind: Kind;
	title: string;
	repo: string;
	matrix: string | null;
	status: 'ok' | 'unpublished';
	index?: string;
	reason?: string;
}
/** `site` in the sources file (DATA.md). */
export interface Site {
	title: string;
}
/** A declared `project`: what owns a catalog, and what components are part of (DATA.md "Projects"). */
export interface ProjectInfo {
	id: string;
	title: string;
	description: string | null;
	repo: string;
}
/** A declared `matrix`. */
export interface MatrixInfo {
	id: string;
	description: string | null;
	/** The project whose features are its rows. */
	project: string;
}
/** A declared `component`: a binary or library (DATA.md "Components"). */
export interface ComponentInfo {
	id: string;
	title: string;
	type: 'binary' | 'library';
	description: string | null;
	/** The project it is part of. */
	project: string | null;
	/** The sources with any row of it, in the sources file's order. */
	sources: string[];
	/** Its members file: per source, its keys. */
	members: string;
}
/** The declared components by type, libraries first; `id` is the group's anchor on /component/. */
export const byType = (components: ComponentInfo[]) =>
	([
		{ id: 'libraries', label: 'Libraries', type: 'library' },
		{ id: 'binaries', label: 'Binaries', type: 'binary' }
	] as const)
		.map((g) => ({ ...g, list: components.filter((c) => c.type === g.type) }))
		.filter((g) => g.list.length);
export const RATIOS = 'Benchmark ratios';
export interface Manifest {
	format: number;
	generated: string;
	site: Site;
	/** The declared comparisons, a pair each. */
	comparisons: Comparison[];
	projects: ProjectInfo[];
	matrices: MatrixInfo[];
	sources: ManifestSource[];
	components: ComponentInfo[];
	/** The overview cards' data: one small file (DATA.md "Summary"). */
	summary: string;
}
/** One side of a comparison: a bench source, what it's called there, and the metric read. */
export interface Side {
	source: string;
	name: string;
	metric: string;
	/** Which of its keys, a pattern with one `*` or `**`; null for all of them. */
	keys: string | null;
}
/** A declared `comparison`'s pair: `source` measured against `against` (DATA.md "Comparisons"). */
export interface Comparison {
	id: string;
	title: string;
	source: Side;
	against: Side;
	note: string | null;
}
/** What a side's `keys` leaves of a key, which the two sides are matched by: the text its `*` (within a
 * `/` segment) or `**` stands for; null when the key isn't the side's (DATA.md "Comparisons"). */
export function workOf(side: Side, key: string): string | null {
	if (side.keys === null) return key;
	const [before, after] = side.keys.split(/\*{1,2}/);
	if (key.length <= before.length + after.length || !key.startsWith(before) || !key.endsWith(after)) return null;
	const work = key.slice(before.length, key.length - after.length);
	return side.keys.includes('**') || !work.includes('/') ? work : null;
}
export const pairLabel = (c: Comparison) => `${c.title}: ${c.source.name} vs ${c.against.name}`;
export const pairHref = (c: Comparison) => `/ratio/?pair=${c.id}`;
/** What a ratio is a multiple of: the reference's metric, without its runner. */
export const unitOf = (metric: string) => metric.split('@')[0];
/** Which side a ratio favours, in words. */
export function ratioText(c: Comparison, ratio: number, better: 'higher' | 'lower' | null): string {
	if (ratio.toFixed(2) === '1.00') return `${c.source.name} and ${c.against.name} use about the same.`;
	const uses = `${c.source.name} uses ${ratio > 1 ? 'more' : 'fewer'}`;
	return better ? `${uses}; ${better === 'lower' ? 'fewer' : 'more'} is better.` : `${uses}.`;
}
export interface CardSummary {
	label: string;
	date: string;
	release: string | null;
	spark: (number | null)[];
	sparkLabel: string;
	badge: { text: string; cls: string } | null;
}
export interface Version {
	id: string;
	commit: string;
	date: string;
	cycle: string;
	label: string;
	release: string | null;
	run: string | null;
	toolchain: string | null;
	/** Conformance: the columns measured at another commit than `commit`, and which (DATA.md "conformance"). */
	measured?: Record<string, string>;
	shard: string;
}
export interface Cycle {
	id: string;
	tag: string | null;
	date: string | null;
	chunk: string;
}
export interface Metric {
	key: string;
	metric: string;
	unit: string | null;
	type: 'number' | 'verdict' | 'state';
	group: string | null;
	param: number | null;
	/** Which way is better (DATA.md); derived from the kind when absent. */
	better?: 'higher' | 'lower' | null;
}
export interface Index {
	id: string;
	kind: Kind;
	title: string;
	repo: string;
	repo_url: string;
	branch: string;
	path: string;
	matrix: string | null;
	versions: Version[];
	cycles: Cycle[];
	releases: string;
	metrics: Metric[];
	/** Conformance: the catalog's features; `levels` is the feature's ladder, weakest first. */
	features: Record<string, Feature> | null;
	/** Conformance: the catalog's roles, their features expanded (DATA.md "Roles"). */
	roles: Record<string, Role> | null;
	/** Bench: the accepted-regressions ledger; conformance: acknowledged regressions (DATA.md "Ledgers"). */
	ledger?: (LedgerEntry | AckEntry)[] | null;
	/** Bench: the steps file, when its ledger names limits (DATA.md "Steps"). */
	steps: string | null;
	/** Conformance: the sources its claims' `fuzzed_by` and `benched_by` keys are in (DATA.md "Evidence"). */
	evidence: { fuzz: string | null; bench: string | null } | null;
}
/** A kind of implementation, and the features it answers for. */
export interface Role {
	title: string;
	description: string | null;
	features: string[];
	/** The ids it had before. */
	replaces: string[] | null;
}
export interface Feature {
	title: string;
	description: string | null;
	requires: string | null;
	levels: string[] | null;
	/** Its levels checked against evidence: by what, and the evidence's greatest age in days. */
	checks: Record<string, { by: string; within: number | null }> | null;
	/** The tests that prove it, ids or globs as the catalog wrote them (DATA.md "Catalogs"). */
	tests: string[] | null;
	/** The project's release that added it, or `unreleased` (DATA.md "Catalogs"). */
	since: string | null;
	/** The ids it had before. */
	replaces: string[] | null;
	/** No longer in the catalog, but claimed at some version (DATA.md "Renames"). */
	retired: boolean;
	/** The feature it is a part of (DATA.md "Composition"). */
	parent: string | null;
	/** A part an implementation may leave out: it doesn't decide its parent's verdict. */
	optional: boolean;
}
/** Why a claim's level is below the one it reported (DATA.md "Evidence"). */
export interface Lowered {
	from: string;
	level: string;
	why: { key: string | null; reason: string }[];
}
/** One claim in a conformance shard. */
export interface Claim {
	state: string | null;
	/** The checked level; `reported_level` is what the implementation said. */
	level: string | null;
	reported_level: string | null;
	lowered: Lowered | null;
	proven_by: string[] | null;
	failing: string[] | null;
	fuzzed_by: string[] | null;
	benched_by: string[] | null;
	note: string | null;
	tracking: string | null;
	/** Each flag the claim carries, with its ids (DATA.md "Verdicts"). */
	flags: Partial<Record<Flag, string[]>> | null;
	/** The catalog's tests for the feature that the claim didn't run; null when it names none. */
	absent: string[] | null;
}
export interface ConfShard {
	subjects: Record<string, Record<string, Claim>>;
	/** The version of the project each subject was checked against, when it says (DATA.md "Catalog versions"). */
	against: Record<string, string>;
	/** The role each subject fills, when it names one (DATA.md "Roles"). */
	roles: Record<string, string>;
	/** The evidence source's version the checks read. */
	evidence: { fuzz: string | null };
	/** Per subject and parent, its counted parts: those `proven` and those not (DATA.md "Composition"). */
	parts?: Record<string, Record<string, Parts>>;
	locations: Record<string, Location>;
}
/** A parent's counted parts in a column: the required ones that apply to the version. */
export interface Parts {
	proven: string[];
	missing: string[];
}
/** Where a key's or a test's file is, at a commit (DATA.md "Locations"); every shard but ci's has them. */
export interface Location {
	path: string;
	/** `[first, last]` lines, 1-based. */
	span: [number, number] | null;
	commit: string;
	/** False when it's the default branch's tip, not the commit that ran. */
	pinned: boolean;
	url: string;
}
/** A location as a line: `benches/rpc.rs:80–112 at 4be1c0de`, and when it's unpinned, why it may not be what ran. */
export function locTitle(loc: Location): string {
	const span = loc.span ? (loc.span[0] === loc.span[1] ? `:${loc.span[0]}` : `:${loc.span[0]}–${loc.span[1]}`) : '';
	return `${loc.path}${span} at ${loc.commit.slice(0, 8)}${loc.pinned ? '' : ', the default branch: not necessarily what ran'}`;
}
/** `why` as a line: `t2: missing, proptest/p: failing`. */
export const whyText = (l: Lowered) => l.why.map((w) => (w.key ? `${w.key}: ${w.reason}` : w.reason)).join(', ');
/** A claim's flags (DATA.md "Verdicts"), in legend order: the mark beside its verdict, and what it says. */
export const FLAGS = {
	contradicted: { glyph: '!', text: 'the claim and its evidence disagree: claimed supported with failing tests, or against its parts' },
	weakened: { glyph: '−', text: 'still proven, by fewer tests than the version before' },
	premature: { glyph: '»', text: 'claimed for a feature newer than the version it was checked against' },
	'out-of-role': { glyph: '/', text: "claimed for a feature outside the column's role" }
} as const;
export type Flag = keyof typeof FLAGS;
export const FLAG_NAMES = Object.keys(FLAGS) as Flag[];
export const isFlag = (f: string): f is Flag => f in FLAGS;
/** Whether test `id` is one a catalog's `tests` entry names (DATA.md "Catalogs"): an exact id, or a
 * glob whose `*`, `?` and `[…]` stay within a `/` segment and whose `**` crosses them. */
export function testMatches(pattern: string, id: string): boolean {
	if (!/[*?[]/.test(pattern)) return pattern === id;
	let re = '';
	for (let i = 0; i < pattern.length; i++) {
		const ch = pattern[i];
		if (pattern.startsWith('**/', i)) ((re += '(?:.*/)?'), (i += 2));
		else if (pattern.startsWith('**', i)) ((re += '.*'), i++);
		else if (ch === '*') re += '[^/]*';
		else if (ch === '?') re += '[^/]';
		else if (ch === '[') {
			const end = pattern.indexOf(']', i + 2);
			if (end < 0) return false;
			const body = pattern.slice(i + 1, end).replaceAll('\\', '\\\\');
			re += body.startsWith('!') ? `[^/${body.slice(1)}]` : `(?!/)[${body}]`;
			i = end;
		} else re += ch.replace(/[.+^${}()|\\\]]/g, '\\$&');
	}
	return new RegExp(`^${re}$`).test(id);
}
/** A claim's verdict (DATA.md "Verdicts"), in legend order. */
export const VERDICTS = ['proven', 'unproven', 'regressed', 'partial', 'ignored', 'unsupported', 'n/a'] as const;
export interface AckEntry {
	kind: 'acknowledged';
	subject: string;
	feature: string;
	pr: number | null;
	commit: string | null;
	reason: string | null;
	version: number | null;
}
export interface LedgerEntry {
	kind: 'accepted' | 'removed';
	pr: number;
	bench: string;
	metric: string | null;
	max_percent: number | null;
	renamed_to: string | null;
	reason: string | null;
	version: number | null;
}
/** A bench metric's move beyond its limit (DATA.md "Steps"); `entry` indexes the index's `ledger`. */
export interface Step {
	version: number;
	bench: string;
	metric: string;
	from: number;
	to: number;
	percent: number;
	limit: number;
	status: 'accepted' | 'unexplained' | 'improvement';
	entry: number | null;
}
interface Chunk {
	versions: number[];
	values: Value[][];
	/** Bench only, when any metric reports one: each value's relative spread (DATA.md). */
	spread?: ((number | null)[] | null)[];
}

export const FORMAT = 10;

const files = new Map<string, Promise<unknown>>();

/** `path` under the site's root, for links and data: `/bench/x/` → `<base>/bench/x/`. */
export const under = (path: string) => `${resolve('/')}${path.replace(/^\//, '')}`;

/** A conformance source's own page: one implementation, a column per target. */
export const implementationHref = (source: string) => under(`/implementation/${source}/`);
/** A feature's page: its id's segments are path segments (`/conformance/wire/closures/upvalue-capture/`). */
export const featureHref = (matrix: string, feature: string) => under(`/conformance/${matrix}/${feature.split('/').map(encodeURIComponent).join('/')}/`);

/** A ratio as the ratio page and its cards write it. */
export const fmtRatio = (x: number | null) => (x === null ? '–' : `${x.toFixed(2)}×`);

/** Fetch a path relative to the dataset root, once. */
export function fetchData<T>(path: string): Promise<T> {
	let p = files.get(path);
	if (!p) {
		p = fetch(under(`/data/${path}`)).then((r) => {
			if (!r.ok) throw new Error(`${path}: HTTP ${r.status}`);
			return r.json();
		});
		p.catch(() => files.delete(path));
		files.set(path, p);
	}
	return p as Promise<T>;
}

export function loadManifest(): Promise<Manifest> {
	return fetchData<Manifest>('manifest.json').then((m) => {
		if (m.format !== FORMAT) throw new Error(`dataset format ${m.format}, this site reads ${FORMAT}`);
		return m;
	});
}

/** Every ok source's card, keyed by source id, and the comparisons' ratios, by their ids. */
export interface Summary {
	sources: Record<string, CardSummary>;
	ratios: Record<string, { ratio: number; keys: number; better: 'higher' | 'lower' | null }>;
}
export function loadSummary(): Promise<Summary> {
	return loadManifest().then((m) => fetchData<Summary>(m.summary));
}

/** A component's keys, per source id. */
export function loadMembers(c: ComponentInfo): Promise<Record<string, string[]>> {
	return fetchData<{ sources: Record<string, string[]> }>(c.members).then((x) => x.sources);
}

/** `clox[target=x86_64-unknown-linux-gnu]` → its name and axes (DATA.md "conformance"). */
export function parseSubject(subject: string) {
	const m = /^(.*)\[(.*)\]$/.exec(subject);
	if (!m) return { name: subject, axes: [] as [string, string][] };
	return { name: m[1], axes: m[2].split(',').map((kv) => [kv.slice(0, kv.indexOf('=')), kv.slice(kv.indexOf('=') + 1)] as [string, string]) };
}

/**
 * One source: its index plus every chunk loaded so far, merged into one
 * full-length column per metric. `undefined` = not loaded yet, `null` = the
 * version has no value.
 */
export class Source {
	index: Index;
	columns: (Value | undefined)[][];
	/** Per metric, the loaded spreads (relative width), or null for a metric without any so far. */
	spreads: ((number | null | undefined)[] | null)[];
	/** Bumped whenever a chunk lands, so derived views recompute. */
	rev = $state(0);
	private loaded = new Set<string>();
	private pending = new Map<string, Promise<void>>();
	byLabel = new Map<string, number>();
	cycleOf: number[];
	releaseIdx: number[];

	constructor(index: Index) {
		this.index = index;
		this.multiMetric = index.kind !== 'fuzz' && index.kind !== 'ci' && new Set(index.metrics.map((m) => m.metric)).size > 1;
		const n = index.versions.length;
		this.columns = index.metrics.map(() => new Array(n));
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
				this.pending.delete(path);
				this.rev++;
			});
			this.pending.set(path, p);
		}
		return p;
	}

	cycleLoaded(ci: number): boolean {
		return this.loaded.has(this.index.cycles[ci]?.chunk);
	}
	loadReleases() {
		return this.loadChunk(this.index.releases);
	}
	loadCycle(ci: number) {
		const c = this.index.cycles[ci];
		return c ? this.loadChunk(c.chunk) : Promise.resolve();
	}
	/** The initial set: releases plus the newest cycle. */
	loadInitial() {
		return Promise.all([this.loadReleases(), this.loadCycle(this.index.cycles.length - 1)]);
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
	shard<T>(vi: number): Promise<T> {
		return fetchData<T>(this.index.versions[vi].shard);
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
		return this.multiMetric ? `${m.key} · ${m.metric}` : metricName(m);
	}
	latest() {
		return this.index.versions.length - 1;
	}
}

const sources = new Map<string, Promise<Source>>();
/** A source with its releases and newest cycle loaded. */
export async function openSource(id: string): Promise<Source> {
	const s = await loadSource(id);
	await s.loadInitial();
	return s;
}
export async function loadSource(id: string): Promise<Source> {
	let p = sources.get(id);
	if (!p) {
		p = loadManifest().then(async (m) => {
			const s = m.sources.find((x) => x.id === id);
			if (!s) throw new Error(`no source "${id}" in the manifest`);
			if (s.status !== 'ok' || !s.index) throw new Error(`"${s.title}" isn't published yet: ${s.reason ?? 'no reason given'}`);
			return new Source(await fetchData<Index>(s.index));
		});
		p.catch(() => sources.delete(id));
		sources.set(id, p);
	}
	return p;
}

/** An error as a page shows it. */
export const errText = (e: unknown) => (e instanceof Error ? e.message : String(e));
/** Whether a metric or family of `group` is in `filter`: that group or one under it; '' is every group. */
export const inGroup = (group: string | null, filter: string) => !filter || group === filter || !!group?.startsWith(filter + '/');

export function shortCommit(c: string) {
	return c.slice(0, 8);
}
export function shortDate(d: string | null) {
	return d ? d.slice(0, 10) : '';
}
export function metricName(m: Metric) {
	return m.metric === 'instructions' ? m.key : `${m.key} · ${m.metric}`;
}
export function fmtNum(v: Value | undefined): string {
	if (v === null || v === undefined) return '–';
	if (typeof v === 'string') return v;
	return v.toLocaleString('en-US');
}
/** DATA.md "Which way is better": `better` when the collector wrote it, else derived from the kind. */
export function betterOf(m: Metric, kind: Kind): 'higher' | 'lower' | null {
	if (m.better !== undefined) return m.better;
	if (m.type !== 'number') return null;
	if (kind === 'coverage' || (kind === 'fuzz' && (m.metric === 'executions' || m.metric === 'corpus'))) return 'higher';
	if (kind === 'fuzz' && (m.metric === 'seconds' || m.metric === 'cases')) return null;
	return 'lower';
}
/** 1 when an increase is a regression, -1 when a decrease is, 0 when neither. */
export function directionOf(m: Metric, kind: Kind): number {
	const b = betterOf(m, kind);
	return b === 'lower' ? 1 : b === 'higher' ? -1 : 0;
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

/** Marks for the budget test. */
export function mark(name: string) {
	if (typeof performance !== 'undefined') performance.mark(name);
}
/** The time from the last version pick to its comparison being shown. */
export function markCompared() {
	if (!performance.getEntriesByName('pick-input').length) return;
	mark('compare-done');
	performance.measure('compare-switch', 'pick-input', 'compare-done');
	performance.clearMarks('pick-input');
}
