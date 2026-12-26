import { resolve } from '$app/paths';
import type { Manifest } from '#lib/dataset.ts';
import type { LayoutLoadEvent } from './$types';

export const prerender = true;
export const trailingSlash = 'always';

// The site's title, projects and matrices, read from the dataset at build time so
// every page's title is in its HTML; the defaults when there is none.
export async function load({ fetch }: LayoutLoadEvent) {
	try {
		const m = (await (await fetch(`${resolve('/')}data/manifest.json`)).json()) as Manifest;
		return { site: m.site, projects: m.projects, matrices: m.matrices };
	} catch {
		return { site: { title: 'Observatory' }, projects: [], matrices: [] };
	}
}
