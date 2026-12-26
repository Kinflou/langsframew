// The kinds of source and of comparison, and the pages they have. `vite.config.ts` reads it too, outside of SvelteKit.
import type { ComponentInfo, Kind, RatioKind } from './dataset.ts';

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

export const isSourceKind = (k: string): k is Kind => KINDS.some((x) => x.kind === k);

/** The kinds of comparison, each an area of its own under `/ratio/`: a list at `path`, and a page per comparison below it. */
export const RATIOS: Record<RatioKind, { label: string; path: `/${string}` }> = {
	bench: { label: 'Benchmark ratios', path: '/ratio/bench/' },
	size: { label: 'Size ratios', path: '/ratio/size/' },
	compile: { label: 'Compile ratios', path: '/ratio/compile/' }
};

export const isRatioKind = (k: string): k is RatioKind => Object.hasOwn(RATIOS, k);
export const RATIO_KINDS = Object.keys(RATIOS) as RatioKind[];

/** The declared components by type, libraries first; `id` is the group's anchor on /component/. */
export const byType = (components: ComponentInfo[]) =>
	(
		[
			{ id: 'libraries', label: 'Libraries', type: 'library' },
			{ id: 'binaries', label: 'Binaries', type: 'binary' }
		] as const
	)
		.map((g) => ({ ...g, list: components.filter((c) => c.type === g.type) }))
		.filter((g) => g.list.length);

/** The kinds whose page has a choice of metrics on its chart, `?s=`. */
export const CHARTED: ReadonlySet<Kind> = new Set(['bench', 'size', 'compile', 'coverage']);

/** A source's own page; a conformance source's is one implementation, a column per target. */
export const sourcePath = (s: { kind: Kind; id: string }) =>
	`/${s.kind === 'conformance' ? 'implementation' : s.kind}/${s.id}/` as const;

/** A feature's page, or its group's: an id's segments are path segments (`/conformance/wire/closures/upvalue-capture/`). */
export const featurePath = (matrix: string, feature: string) =>
	`/conformance/${matrix}/${feature.split('/').map(encodeURIComponent).join('/')}/` as const;
