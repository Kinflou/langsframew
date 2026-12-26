// What the conformance pages share: a matrix's sources, their columns, and the verdicts in them.
import {
	errText, FLAG_NAMES, loadManifest, loadSource, parseSubject, under, type Feature, type Manifest,
	type ManifestSource, type Source, type Value
} from './data.svelte';

/** One subject of one source on a matrix. */
export interface Column {
	s: Source;
	/** Its source's index among the matrix's. */
	k: number;
	subject: string;
	/** The subject's name (with its source's title when another source has the same subject), its axes, and both as one line */
	name: string;
	axes: [string, string][];
	title: string;
	/** feature → the metric index of each of its rows (`state`, `verdict`, `level`, flags) */
	rows: Map<string, Record<string, number>>;
}

/** The sources on `matrix`, or `only` one of them, each after `init`; one that isn't published or didn't load is in `unpublished`, with why. */
export async function loadMatrix(matrix: string, init: (s: Source) => unknown, only?: string) {
	const manifest: Manifest = await loadManifest();
	const mine = manifest.sources.filter(
		(s) => s.kind === 'conformance' && s.matrix === matrix && (only === undefined || s.id === only)
	);
	const unpublished: ManifestSource[] = mine.filter((s) => s.status !== 'ok');
	const loaded = await Promise.all(
		mine
			.filter((s) => s.status === 'ok')
			.map((s) =>
				loadSource(s.id).then(
					async (x) => (await init(x), x),
					(e) => (unpublished.push({ ...s, reason: errText(e) }), null)
				)
			)
	);
	return { manifest, unpublished, srcs: loaded.filter((x): x is Source => !!x) };
}

/** Every subject of every source, in order; `keep` picks the keys (`<subject>/<feature>`) that count. */
export function columnsOf(srcs: Source[], keep?: (s: Source, key: string) => boolean): Column[] {
	const out: Column[] = [];

	srcs.forEach((s, k) => {
		const by = new Map<string, Column>();
		s.index.metrics.forEach((m, i) => {
			if (keep && !keep(s, m.key)) return;
			const cut = m.key.indexOf('/');
			const subject = m.key.slice(0, cut);
			const feat = m.key.slice(cut + 1);
			let c = by.get(subject);
			if (!c) by.set(subject, (c = { s, k, subject, ...parseSubject(subject), title: '', rows: new Map() }));
			const rows = c.rows.get(feat);
			if (rows) rows[m.metric] = i;
			else c.rows.set(feat, { [m.metric]: i });
		});
		out.push(...by.values());
	});

	for (const c of out) {
		if (out.some((d) => d.s !== c.s && d.subject === c.subject)) c.name = `${c.name} (${c.s.index.title})`;
		c.title = [c.name, ...c.axes.map(([, v]) => v)].join(' · ');
	}

	return out;
}

/** A column's id: its key in a list, and the start of the matrix's `?cell=`. */
export const columnId = (c: Column) => `${c.s.index.id}.${c.subject}`;

/** A claim's verdict at version `vi` (its state in a dataset without verdicts), or its `metric` row's value:
 * null when there is none, undefined while the version isn't loaded. */
export function valueAt(c: Column, feat: string, vi: number | null, metric?: string): Value | undefined {
	if (vi === null) return null;
	const r = c.rows.get(feat);
	const i = metric ? r?.[metric] : (r?.verdict ?? r?.state);
	if (i === undefined) return null;
	void c.s.rev;
	return c.s.columns[i][vi];
}

/** Whether column `c` has any claim at version `vi`, or may have (it isn't loaded yet). A subject that was renamed,
 * or that gained an axis, leaves its old column behind with none. */
export const listedAt = (c: Column, vi: number) => [...c.rows.keys()].some((f) => valueAt(c, f, vi) !== null);

/** The commit column `c` was measured at, when it isn't version `vi`'s: it was kept from an earlier one. */
export const measuredAt = (c: Column, vi: number | null) =>
	vi === null ? null : (c.s.index.versions[vi].measured?.[c.subject] ?? null);

/** The flags a claim carries at version `vi`, from its flag rows. */
export const flagsAt = (c: Column, feat: string, vi: number | null) =>
	FLAG_NAMES.filter((f) => valueAt(c, feat, vi, f) === true);

/** The matrix page with one claim open, at version `vi` or the newest. */
export function matrixHref(matrix: string, c: Column, feat: string, vi?: number) {
	const q = new URLSearchParams();
	if (vi !== undefined) q.set('at', `${c.s.index.id}:${c.s.index.versions[vi].label}`);
	q.set('cell', `${columnId(c)}/${feat}`);
	return `${under(`/conformance/${matrix}/`)}?${q}`;
}

export interface Change {
	vi: number;
	/** Undefined for the first listing. */
	from: Value | undefined;
	to: Value;
}

/** A claim's verdict changes over the loaded versions, oldest first, from when it was first listed. */
export function changesOf(c: Column, feat: string): Change[] {
	const out: Change[] = [];
	let prev: Value | undefined;
	c.s.index.versions.forEach((_, vi) => {
		const v = valueAt(c, feat, vi);
		if (v === undefined || v === prev || (prev === undefined && v === null)) return;
		out.push({ vi, from: prev, to: v });
		prev = v;
	});
	return out;
}

/** The features a count takes in: not the retired, nor parents, whose parts are. */
export const countable = (feats: { id: string; retired: boolean; parts: boolean }[]) =>
	feats.filter((f) => !f.retired && !f.parts).map((f) => f.id);

/** How many of the features `ids` column `c` has at each verdict at version `vi`, `none` for the unlisted; `n/a` doesn't count. */
export function tally(c: Column, ids: string[], vi: number | null) {
	const n = new Map<string, number>();
	for (const id of ids) {
		const v = String(valueAt(c, id, vi) ?? 'none');
		if (v !== 'n/a') n.set(v, (n.get(v) ?? 0) + 1);
	}
	return n;
}

export const totalOf = (t: Map<string, number>) => [...t.values()].reduce((a, b) => a + b, 0);

/** Proven claims (supported ones, without verdicts) in a tally. */
export const provenOf = (t: Map<string, number>) => (t.get('proven') ?? 0) + (t.get('supported') ?? 0);

export type Catalog = Record<string, Feature>;

/** Every feature of the sources' catalogs, by id. */
export function catalogOf(srcs: Source[]): Catalog {
	const out: Catalog = {};
	for (const s of srcs) for (const [id, f] of Object.entries(s.index.features ?? {})) out[id] ??= f;
	return out;
}

/** A feature's title as plain text: a catalog's may have Markdown code spans. */
export const titleIn = (catalog: Catalog, id: string) => (catalog[id]?.title ?? id).replaceAll('`', '');

/** The features that have parts (DATA.md "Composition"). */
export const parentsIn = (catalog: Catalog) => new Set(Object.values(catalog).flatMap((f) => f.parent ?? []));

function rootOf(catalog: Catalog, id: string) {
	let root = id;
	for (let p = catalog[id]?.parent; p && catalog[p]; p = catalog[p].parent) root = p;
	return root;
}

/** The group a feature is shown in: its id's first segment (`closures/upvalue-capture` → `closures`), a part by
 * its outermost parent's. '' for a feature without one. */
export function groupOf(catalog: Catalog, parents: Set<string>, id: string) {
	const root = rootOf(catalog, id);
	const cut = root.indexOf('/');
	return cut >= 0 ? root.slice(0, cut) : parents.has(root) ? root : '';
}

/** The ids of the features in `group`, when no feature has that id itself. */
export const membersOf = (catalog: Catalog, group: string) =>
	Object.keys(catalog).filter((id) => rootOf(catalog, id).startsWith(`${group}/`));
