// Addresses on this site.
import { resolve } from '$app/paths';
import { featurePath } from './kinds.ts';

/** `path` under the site's root, for links and data: `/bench/x/` → `<base>/bench/x/`. */
export const under = (path: string) => `${resolve('/')}${path.replace(/^\//, '')}`;

/** A conformance source's own page: one implementation, a column per target. */
export const implementationHref = (source: string) => under(`/implementation/${source}/`);
export const featureHref = (matrix: string, feature: string) => under(featurePath(matrix, feature));
