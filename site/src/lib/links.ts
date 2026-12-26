// Addresses on this site.
import { resolve } from '$app/paths';
import type { Kind } from './dataset.ts';
import { CHARTED, featurePath, sourcePath } from './kinds.ts';
import type { Source } from './source.svelte.ts';

/** `path` under the site's root, for links and data: `/bench/x/` → `<base>/bench/x/`. */
export const under = (path: string) => `${resolve('/')}${path.replace(/^\//, '')}`;

/** A commit on GitHub. */
export const commitHref = (repo: string, commit: string) => `${repo}/commit/${commit}`;

export const sourceHref = (s: { kind: Kind; id: string }) => under(sourcePath(s));
/** A source's page, with the metrics `at` those places on its chart when it has a choice of them. */
export const seriesHref = (s: Source, at: number[]) =>
	sourceHref(s.index) +
	(CHARTED.has(s.index.kind) ? `?s=${at.map((i) => encodeURIComponent(s.seriesKey(i))).join(',')}` : '');
export const featureHref = (matrix: string, feature: string) => under(featurePath(matrix, feature));
