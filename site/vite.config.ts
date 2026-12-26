import adapter from '@sveltejs/adapter-static';
import { sveltekit } from '@sveltejs/kit/vite';
import { vitePreprocess } from '@sveltejs/vite-plugin-svelte';
import { existsSync, readFileSync } from 'node:fs';
import { defineConfig } from 'vite';
import type { ConformanceIndex, Manifest } from './src/lib/dataset.ts';
import { featurePath, KINDS, RATIOS } from './src/lib/kinds.ts';

// Prerender a shell for every source, matrix, feature, component and comparison the dataset has
// (DATA.md: manifest.json). Sources added later still open through the 404.html fallback.
function entries() {
	const out: ('*' | `/${string}`)[] = ['*', '/component/'];
	for (const { kind } of KINDS) out.push(`/${kind}/`);
	for (const { path } of Object.values(RATIOS)) out.push(path);
	const read = <T>(path: string) =>
		JSON.parse(readFileSync(new URL(`./static/data/${path}`, import.meta.url), 'utf8')) as T;
	if (!existsSync(new URL('./static/data/manifest.json', import.meta.url))) return out;
	const manifest = read<Manifest>('manifest.json');
	for (const m of manifest.matrices) out.push(`/conformance/${m.id}/`);
	for (const c of manifest.components) out.push(`/component/${c.id}/`);
	for (const c of manifest.comparisons) out.push(`${RATIOS[c.kind].path}${c.id}/`);
	for (const s of manifest.sources) {
		if (s.kind !== 'conformance') {
			out.push(`/${s.kind}/${s.id}/`);
			continue;
		}
		out.push(`/conformance/${s.matrix}/`, `/implementation/${s.id}/`);
		if (s.status !== 'ok') continue;
		// One page per feature of its catalog, and per group of them.
		const { matrix, features } = read<ConformanceIndex>(s.index);
		for (const f of Object.keys(features)) out.push(featurePath(matrix, f), featurePath(matrix, f.split('/')[0]));
	}
	return [...new Set(out)];
}

export default defineConfig(({ command, isPreview }) => ({
	plugins: [
		sveltekit({
			preprocess: vitePreprocess(),
			adapter: adapter({
				pages: 'build',
				assets: 'build',
				// GitHub Pages serves this for unknown paths, so a source added after
				// the build still opens (the shell renders client-side).
				fallback: '404.html',
				precompress: false,
				strict: true
			}),
			paths: {
				// No base under `vite dev`; the build and `vite preview` use BASE_PATH.
				base: command === 'serve' && !isPreview ? '' : ((process.env.BASE_PATH ?? '') as '' | `/${string}`)
			},
			prerender: {
				handleMissingId: 'ignore',
				// A kind with no source yet has no page to prerender; the 404.html shell serves it.
				handleUnseenRoutes: 'ignore',
				entries: entries()
			}
		})
	],
	preview: { port: 4173, strictPort: true }
}));
