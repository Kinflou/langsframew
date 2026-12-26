import type { PickItem } from './components/shared/VersionPicker.svelte';
import type { Metric } from './dataset.ts';
import type { Source } from './source.svelte.ts';

export function pickItems(s: Source, prefix = '', note?: string): PickItem[] {
	return s.index.versions.map((v) => ({
		key: prefix + v.label,
		label: v.label,
		date: v.date,
		commit: v.commit,
		release: !!v.release,
		cycle: v.cycle,
		repoUrl: s.index.repo_url,
		note
	}));
}

export const SERIES = [
	'--series-1',
	'--series-2',
	'--series-3',
	'--series-4',
	'--series-5',
	'--series-6',
	'--series-7',
	'--series-8'
];
export const MAX_SERIES = SERIES.length;

/** The first colour slot not in `used`, or -1. */
export function freeSlot(used: Iterable<number>) {
	const taken = new Set(used);
	return SERIES.findIndex((_, k) => !taken.has(k));
}

/** Whether a metric or family of `group` is in `filter`: that group or one under it; '' is every group. */
export const inGroup = (group: string | null, filter: string) =>
	!filter || group === filter || !!group?.startsWith(filter + '/');

/** 1 when an increase of the metric is a regression, -1 when a decrease is, 0 when neither. */
export const directionOf = (m: Metric) => (m.better === 'lower' ? 1 : m.better === 'higher' ? -1 : 0);
