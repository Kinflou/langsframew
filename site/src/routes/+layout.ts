import { resolve } from '$app/paths';
import type { Manifest, Site } from '#lib/data.svelte.ts';
import type { LayoutLoadEvent } from './$types';

export const prerender = true;
export const trailingSlash = 'always';

const DEFAULT: Site = { title: 'Observatory' };

// The site's title, projects and matrices, read from the dataset at build time so
// every page's title is in its HTML. A dataset older than them gets the defaults.
export async function load({ fetch }: LayoutLoadEvent) {
	try {
		const m = (await (await fetch(`${resolve('/')}data/manifest.json`)).json()) as Partial<Manifest>;
		return { site: m.site ?? DEFAULT, projects: m.projects ?? [], matrices: m.matrices ?? [] };
	} catch {
		return { site: DEFAULT, projects: [], matrices: [] };
	}
}
