import type { Location, Source } from './data.svelte';

/** Each key's file at a version (DATA.md "Locations"); none when its shard doesn't load. */
export const locationsAt = (s: Source, vi: number): Promise<Record<string, Location>> =>
	s.shard<{ locations?: Record<string, Location> }>(vi).then(
		(sh) => sh.locations ?? {},
		() => ({})
	);

/** The same, following `at` as it changes. */
export class Locations {
	of = $state.raw<Record<string, Location>>({});

	constructor(src: () => Source, at: () => number | null) {
		$effect(() => {
			const vi = at();
			if (vi === null) return;
			let current = true;
			void locationsAt(src(), vi).then((x) => current && (this.of = x));
			return () => (current = false);
		});
	}
}
