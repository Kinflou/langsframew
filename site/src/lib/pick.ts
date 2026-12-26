import type { Metric } from './dataset.ts';
import type { Source } from './source.svelte.ts';

/** A version as a `VersionPicker` lists it. */
export interface PickItem {
	/** The value written to the URL. */
	key: string;
	label: string;
	date: string;
	commit: string;
	release: boolean;
	cycle: string;
	repoUrl: string;
	/** Extra text, e.g. the source on a combined matrix. */
	note?: string;
}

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

export const itemLabel = (i: PickItem) => i.label + (i.note ? ` (${i.note})` : '');

export function labelOf(items: PickItem[], key: string | null) {
	const i = items.find((x) => x.key === key);
	return i ? itemLabel(i) : '';
}

/** The versions a comparison starts with: the newest, and the release before it, or the version before when there is none. */
export function firstPair(items: PickItem[]) {
	const b = items.at(-1)?.key ?? null;
	const release = items.findLast((i) => i.release && i.key !== b);
	return { a: release?.key ?? items.at(-2)?.key ?? b, b };
}

/** The versions an N-versions view starts with: the releases and the newest, or two of the newest five when there are none. */
export function firstList(items: PickItem[]) {
	const releases = items.filter((i) => i.release);
	const list = new Set([...(releases.length ? releases : items.slice(-5).slice(0, 1)), ...items.slice(-1)]);
	return [...list].map((i) => i.key).join(',') || null;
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
