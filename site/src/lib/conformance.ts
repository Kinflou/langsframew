// What the conformance pages share: a matrix's sources, their columns, the claims in them and their verdicts.
import type { Claim, Feature, Flag, Lowered, Value } from './dataset.ts';
import { under } from './links.ts';
import { errText, loadManifest } from './load.ts';
import { pickItems } from './pick.ts';
import { loadSource, type Source } from './source.svelte.ts';

/** A claim's verdict (DATA.md "Verdicts"), in legend order. */
export const VERDICTS = ['proven', 'unproven', 'regressed', 'partial', 'ignored', 'unsupported', 'n/a'] as const;

/** A claim's flags (DATA.md "Verdicts"), in legend order: the mark beside its verdict, and what it says. */
export const FLAGS = {
	contradicted: {
		glyph: '!',
		text: 'the claim and its evidence disagree: claimed supported with failing tests, or against its parts'
	},
	weakened: { glyph: '−', text: 'still proven, by fewer tests than the version before' },
	premature: { glyph: '»', text: 'claimed for a feature newer than the version it was checked against' },
	'out-of-role': { glyph: '/', text: "claimed for a feature outside the column's role" }
} satisfies Record<Flag, { glyph: string; text: string }>;
export const FLAG_NAMES = Object.keys(FLAGS) as Flag[];
export const isFlag = (f: string): f is Flag => f in FLAGS;

/** `why` as a line: `t2: missing, proptest/p: failing`. */
export const whyText = (l: Lowered) => l.why.map((w) => (w.key ? `${w.key}: ${w.reason}` : w.reason)).join(', ');

/** What says which tests a claim has; nothing, when its report doesn't. */
export type Tested = Partial<Pick<Claim, 'proven_by' | 'failing' | 'absent'>> | null | undefined;

/** A claim's tests, each once, as they're shown: those that passed, ✕ those that failed (`proven_by` may have them
 * too), and ∅ the catalog's it didn't run (DATA.md "Verdicts"). */
export function testsOf(claim: Tested) {
	const failing = claim?.failing ?? [];
	const passed = (claim?.proven_by ?? []).filter((t) => !failing.includes(t));
	return [
		...passed.map((t) => ({ t, text: t, cls: '' })),
		...failing.map((t) => ({ t, text: `✕ ${t}`, cls: 'failing' })),
		...(claim?.absent ?? []).map((t) => ({ t, text: `∅ ${t}`, cls: 'absent' }))
	];
}

/** Whether test `id` is one a catalog's `tests` entry names (DATA.md "Catalogs"): an exact id, or a
 * glob whose `*`, `?` and `[…]` stay within a `/` segment and whose `**` crosses them. */
export function testMatches(pattern: string, id: string): boolean {
	if (!/[*?[]/.test(pattern)) return pattern === id;
	let re = '';
	for (let i = 0; i < pattern.length; i++) {
		const ch = pattern[i];
		if (pattern.startsWith('**/', i)) {
			re += '(?:.*/)?';
			i += 2;
		} else if (pattern.startsWith('**', i)) {
			re += '.*';
			i++;
		} else if (ch === '*') re += '[^/]*';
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

/** `clox[target=x86_64-unknown-linux-gnu]` → its name and axes (DATA.md "conformance"). */
export function parseSubject(subject: string) {
	const m = /^(.*)\[(.*)\]$/.exec(subject);
	if (!m) return { name: subject, axes: [] as [string, string][] };
	return {
		name: m[1],
		axes: m[2]
			.split(',')
			.map((kv) => [kv.slice(0, kv.indexOf('=')), kv.slice(kv.indexOf('=') + 1)] as [string, string])
	};
}

/** One subject of one source on a matrix. */
export interface Column {
	s: Source<'conformance'>;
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

/** The sources on `matrix`, or `only` one of them, each after `init`; those not published yet; and why each of the
 * others didn't load. `published` is every published source's id, on the matrix or not. */
export async function loadMatrix(matrix: string, init: (s: Source<'conformance'>) => unknown, only?: string) {
	const manifest = await loadManifest();
	const mine = manifest.sources.filter(
		(s) => s.kind === 'conformance' && s.matrix === matrix && (only === undefined || s.id === only)
	);
	const srcs: Source<'conformance'>[] = [];
	const failed: string[] = [];
	const loads = await Promise.allSettled(
		mine
			.filter((s) => s.status === 'ok')
			.map(async (s) => {
				const src = await loadSource(s.id, 'conformance');
				await init(src);
				return src;
			})
	);
	for (const l of loads) {
		if (l.status === 'fulfilled') srcs.push(l.value);
		else failed.push(errText(l.reason));
	}
	return {
		manifest,
		srcs,
		failed,
		unpublished: mine.filter((s) => s.status === 'unpublished'),
		published: new Set(manifest.sources.filter((s) => s.status === 'ok').map((s) => s.id))
	};
}

/** What a matrix's page shows, its releases and newest cycle loaded; of one source when `only` is given. */
export async function openMatrix(matrix: string, only?: string) {
	const { srcs, unpublished, failed, published } = await loadMatrix(matrix, (s) => s.loadInitial(), only);
	const catalog = catalogOf(srcs);
	return {
		srcs,
		unpublished,
		failed,
		published,
		columns: columnsOf(srcs),
		catalog,
		rows: rowsOf(catalog),
		/** Every source's versions, by date. */
		items: srcs
			.flatMap((s) => pickItems(s, `${s.index.id}:`, srcs.length > 1 ? s.index.title : undefined))
			.sort((a, b) => (a.date < b.date ? -1 : a.date > b.date ? 1 : 0))
	};
}
export type MatrixData = Awaited<ReturnType<typeof openMatrix>>;

/** Each source's version when the one of `key` was published: its newest by then, or null without any. Its newest
 * of all when no version has that key. */
export function versionsAt({ srcs, items }: MatrixData, key: string | null) {
	const date = items.find((i) => i.key === key)?.date;
	return srcs.map((s) => {
		const vi = date === undefined ? s.latest() : s.index.versions.findLastIndex((v) => v.date <= date);
		return vi < 0 ? null : vi;
	});
}

/** Loads the versions `vs` of `versionsAt`. */
export function loadVersions({ srcs }: MatrixData, vs: (number | null)[]) {
	srcs.forEach((s, k) => {
		const vi = vs[k];
		if (vi !== null) void s.loadVersion(vi);
	});
}

/** Every subject of every source, in order; `keep` picks the keys (`<subject>/<feature>`) that count. */
export function columnsOf(
	srcs: Source<'conformance'>[],
	keep?: (s: Source<'conformance'>, key: string) => boolean
): Column[] {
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

/** A claim in the matrix's `?cell=`. */
export const cellKey = (c: Column, feat: string) => `${columnId(c)}/${feat}`;

/** A source's version in the matrix's `?at=`. */
export const versionKey = (s: Source, vi: number) => `${s.index.id}:${s.index.versions[vi].label}`;

/** A claim's verdict at version `vi`, or its `metric` row's value:
 * null when there is none, undefined while the version isn't loaded. */
export function valueAt(c: Column, feat: string, vi: number | null, metric = 'verdict'): Value | undefined {
	if (vi === null) return null;
	const i = c.rows.get(feat)?.[metric];
	if (i === undefined) return null;
	void c.s.rev;
	return c.s.columns[i][vi];
}

/** Whether column `c` has any claim at version `vi`, or may have (it isn't loaded yet). A subject that was renamed,
 * or that gained an axis, leaves its old column behind with none. */
export const listedAt = (c: Column, vi: number) => [...c.rows.keys()].some((f) => valueAt(c, f, vi) !== null);

/** The commit column `c` was measured at, when it isn't version `vi`'s: it was kept from an earlier one. */
export const measuredAt = (c: Column, vi: number | null) =>
	vi === null ? null : (c.s.index.versions[vi].measured[c.subject] ?? null);

/** The flags a claim carries at version `vi`, from its flag rows. */
export const flagsAt = (c: Column, feat: string, vi: number | null) =>
	FLAG_NAMES.filter((f) => valueAt(c, feat, vi, f) === true);

/** The matrix page with one claim open, at version `vi` or the newest. */
export function matrixHref(matrix: string, c: Column, feat: string, vi?: number) {
	const q = new URLSearchParams();
	if (vi !== undefined) q.set('at', versionKey(c.s, vi));
	q.set('cell', cellKey(c, feat));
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

/** The verdict changes of the `feats` in `columns`, newest first. */
export function changesIn(columns: Column[], feats: string[]) {
	const out = columns.flatMap((c) =>
		feats.flatMap((feat) => changesOf(c, feat).map((x) => ({ ...x, c, feat, date: c.s.index.versions[x.vi].date })))
	);
	return out.sort((a, b) => (a.date < b.date ? 1 : a.date > b.date ? -1 : 0));
}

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

/** Proven claims in a tally. */
export const provenOf = (t: Map<string, number>) => t.get('proven') ?? 0;

export type Catalog = Record<string, Feature>;

/** Every feature of the sources' catalogs, by id; retired only when it is in all of them. */
export function catalogOf(srcs: Source<'conformance'>[]): Catalog {
	const out: Catalog = {};
	for (const s of srcs)
		for (const [id, f] of Object.entries(s.index.features)) if (!out[id] || out[id].retired) out[id] = f;
	return out;
}

/** A feature's title as plain text: a catalog's may have Markdown code spans. */
export const titleIn = (catalog: Catalog, id: string) => (catalog[id]?.title ?? id).replaceAll('`', '');

/** A feature as a matrix's row. */
export interface Row {
	id: string;
	title: string;
	description: string;
	retired: boolean;
	optional: boolean;
	parent: string | null;
	/** How many features it is a part of, one within the other. */
	depth: number;
	/** Whether it has parts, which its verdict comes from. */
	parts: boolean;
}

/** The catalog's features, the retired last, with their parts below them (DATA.md "Composition"). */
export function rowsOf(catalog: Catalog): Row[] {
	const all = Object.entries(catalog).sort(([, a], [, b]) => Number(a.retired) - Number(b.retired));
	const within = Map.groupBy(all, ([, f]) => (f.parent && catalog[f.parent] ? f.parent : null));
	const below = (parent: string | null, depth: number): Row[] =>
		(within.get(parent) ?? []).flatMap(([id, f]) => [
			{
				id,
				title: titleIn(catalog, id),
				description: [
					f.description,
					f.requires && `proven at "${f.requires}" or above (${f.levels!.join(' < ')})`,
					f.optional && "optional: an implementation may leave it out, so it doesn't decide its parent",
					f.retired && 'retired: no longer in the catalog'
				]
					.filter(Boolean)
					.join('\n'),
				retired: f.retired,
				optional: f.optional,
				parent: f.parent,
				depth,
				parts: within.has(id)
			},
			...below(id, depth + 1)
		]);
	return below(null, 0);
}

/** The features that have parts (DATA.md "Composition"). */
export const parentsIn = (catalog: Catalog) => new Set(Object.values(catalog).flatMap((f) => f.parent ?? []));

function rootOf(catalog: Catalog, id: string) {
	let root = id;
	for (let p = catalog[id]?.parent; p && catalog[p]; p = catalog[p].parent) root = p;
	return root;
}

/** The group a feature is shown in: its id's first segment (`closures/upvalue-capture` → `closures`), a part by
 * its outermost parent's. '' for a feature without one. */
function groupOf(catalog: Catalog, parents: Set<string>, id: string) {
	const root = rootOf(catalog, id);
	const cut = root.indexOf('/');
	return cut >= 0 ? root.slice(0, cut) : parents.has(root) ? root : '';
}

/** `feats` by the group each is shown in, both in the order they come. */
export function groupsOf<F extends { id: string }>(catalog: Catalog, feats: F[]): { name: string; feats: F[] }[] {
	const parents = parentsIn(catalog);
	const by = new Map<string, F[]>();
	for (const f of feats) {
		const name = groupOf(catalog, parents, f.id);
		if (!by.has(name)) by.set(name, []);
		by.get(name)!.push(f);
	}
	return [...by].map(([name, feats]) => ({ name, feats }));
}

/** The ids of the features in `group`, when no feature has that id itself. */
export const membersOf = (catalog: Catalog, group: string) =>
	Object.keys(catalog).filter((id) => rootOf(catalog, id).startsWith(`${group}/`));
