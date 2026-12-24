import adapter from '@sveltejs/adapter-static';
import { sveltekit } from '@sveltejs/kit/vite';
import { vitePreprocess } from '@sveltejs/vite-plugin-svelte';
import { existsSync, readFileSync } from 'node:fs';
import { defineConfig } from 'vite';

// Prerender a shell for every source, matrix, feature, component and comparison the dataset has
// (DATA.md: manifest.json). Sources added later still open through the 404.html fallback.
function entries() {
	const out: ('*' | `/${string}`)[] = ['*'];
	for (const k of ['component', 'bench', 'fuzz', 'conformance', 'size', 'coverage', 'compile', 'ci']) out.push(`/${k}/`);
	for (const k of ['bench', 'size', 'compile']) out.push(`/ratio/${k}/`);
	const file = new URL('./static/data/manifest.json', import.meta.url);
	if (!existsSync(file)) return out;
	const manifest = JSON.parse(readFileSync(file, 'utf8'));
	for (const m of manifest.matrices ?? []) out.push(`/conformance/${m.id}/`);
	for (const c of manifest.components ?? []) out.push(`/component/${c.id}/`);
	// `/ratio/<id>/` is a comparison's old address, which leads to its page.
	for (const c of manifest.comparisons ?? []) out.push(`/ratio/${c.kind}/${c.id}/`, `/ratio/${c.id}/`);
	for (const s of manifest.sources ?? []) {
		if (s.kind !== 'conformance') out.push(`/${s.kind}/${s.id}/`);
		if (s.kind === 'conformance' && s.matrix) out.push(`/conformance/${s.matrix}/`, `/implementation/${s.id}/`);
		// One page per feature of its catalog, and per group of them.
		const index = s.index && new URL(`./static/data/${s.index}`, import.meta.url);
		if (s.kind === 'conformance' && s.matrix && index && existsSync(index))
			for (const f of Object.keys(JSON.parse(readFileSync(index, 'utf8')).features ?? {})) {
				const path = f.split('/').map(encodeURIComponent);
				out.push(`/conformance/${s.matrix}/${path.join('/')}/`, `/conformance/${s.matrix}/${path[0]}/`);
			}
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
