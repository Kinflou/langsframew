import type { Kind, Locations as Files, Shards } from '#lib/dataset.ts';
import type { Source } from '#lib/source.svelte.ts';

/** The kinds whose shards have locations. */
export type LocatedKind = { [K in Kind]: Shards[K] extends { locations: Files } ? K : never }[Kind];

/** Each key's file at a version (DATA.md "Locations"); none when its shard doesn't load. */
export const locationsAt = async (s: Source<LocatedKind>, vi: number): Promise<Files> =>
	(await s.tryShard(vi))?.locations ?? {};

/** The same, following `at` as it changes. */
export class Locations {
	of = $state.raw<Files>({});

	constructor(src: () => Source<LocatedKind>, at: () => number | null) {
		$effect(() => {
			const vi = at();
			if (vi === null) return;
			let current = true;
			void locationsAt(src(), vi).then((x) => current && (this.of = x));
			return () => (current = false);
		});
	}
}
