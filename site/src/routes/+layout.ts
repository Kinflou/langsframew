import { resolve } from '$app/paths';
import type { Manifest, Project } from '#lib/data.svelte.ts';

export const prerender = true;
export const trailingSlash = 'always';

const DEFAULT: Project = { title: 'Observatory', baseline: null };

// The project's title and matrices, read from the dataset at build time so
// every page's title is in its HTML. A dataset older than them gets the defaults.
export async function load({ fetch }) {
	try {
		const m: Partial<Manifest> = await (await fetch(`${resolve('/')}data/manifest.json`)).json();
		return { project: m.project ?? DEFAULT, matrices: m.matrices ?? [] };
	} catch {
		return { project: DEFAULT, matrices: [] };
	}
}
