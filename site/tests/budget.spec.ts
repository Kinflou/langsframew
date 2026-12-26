import { expect, test, type Page } from '@playwright/test';
import { readFileSync } from 'node:fs';
import { gzipSync } from 'node:zlib';

const DATA = new URL('../build/data/', import.meta.url);
const manifest = JSON.parse(readFileSync(new URL('manifest.json', DATA), 'utf8')) as {
	sources: { id: string; kind: string; matrix: string | null; status: string; index?: string }[];
	comparisons: { id: string; kind: string }[];
};
const ok = manifest.sources.filter((s) => s.status === 'ok');
const comparison = manifest.comparisons.find((c) => c.kind === 'bench');
const bench = ok.find((s) => s.kind === 'bench');
const fuzz = ok.find((s) => s.kind === 'fuzz');
// One page per newer kind: the first source of each (skipped when absent).
const NEW_KINDS = ['size', 'compile', 'coverage', 'ci'];
const firstOf = Object.fromEntries(NEW_KINDS.map((k) => [k, ok.find((s) => s.kind === k)]));
const matrices = [...new Set(ok.filter((s) => s.kind === 'conformance').map((s) => s.matrix!))];

const FCP_MS = 1000;
const SWITCH_MS = 50;
const DATA_BYTES = 500 * 1024;
// The overview, the ratio index and the kind indexes read one summary file, whatever the history length.
const CARDS_BYTES = 50 * 1024;

const gz = new Map<string, number>();
function gzipSize(path: string) {
	let n = gz.get(path);
	if (n === undefined) gz.set(path, (n = gzipSync(readFileSync(new URL(path, DATA)), { level: 6 }).length));
	return n;
}

const dataPath = (url: string) => new URL(url).pathname.match(/\/data\/(.+)$/)?.[1];

/** Open a page; return FCP and the compressed size of data fetched before it rendered. */
async function open(page: Page, path: string, chart: boolean) {
	let fetched: string[] = [];
	let rendered = false;
	page.on('request', (r) => {
		const p = dataPath(r.url());
		if (p && !rendered) fetched.push(p);
	});
	await page.goto(path);
	if (chart) {
		await page.waitForFunction(
			() => (window as unknown as { __chartRendered?: number }).__chartRendered !== undefined
		);
		// What the page started fetching before the chart was drawn, by its own clock: what it fetches
		// after (a bench source's steps) can't delay the chart, however soon after it starts.
		const urls = await page.evaluate(() => {
			const drawn = (window as unknown as { __chartRendered: number }).__chartRendered;
			return performance.getEntriesByType('resource').flatMap((e) => (e.startTime <= drawn ? [e.name] : []));
		});
		fetched = urls.flatMap((u) => dataPath(u) ?? []);
	} else await page.waitForLoadState('networkidle');
	rendered = true;
	const fcp = await page.evaluate(
		() => performance.getEntriesByName('first-contentful-paint')[0]?.startTime ?? Infinity
	);
	const bytes = [...new Set(fetched)].reduce((n, p) => n + gzipSize(p), 0);
	return { fcp, bytes, files: fetched.length };
}

const kinds = [...new Set(ok.map((s) => s.kind))];
const cardPages = (n: string) => n === 'overview' || n === 'ratio index' || n.startsWith('kind index');

const pages: [string, string, boolean][] = [
	['overview', '', false],
	...(bench ? [['bench', `bench/${bench.id}/`, true] as [string, string, boolean]] : []),
	...(comparison
		? ([
				['ratio index', 'ratio/', false],
				['ratio', `ratio/bench/${comparison.id}/`, false]
			] as [string, string, boolean][])
		: []),
	...(fuzz ? [['fuzz', `fuzz/${fuzz.id}/`, true] as [string, string, boolean]] : []),
	...matrices.map((m) => [`conformance ${m}`, `conformance/${m}/`, false] as [string, string, boolean]),
	...NEW_KINDS.flatMap((k) => (firstOf[k] ? [[k, `${k}/${firstOf[k].id}/`, true] as [string, string, boolean]] : [])),
	...kinds.map((k) => [`kind index ${k}`, `${k}/`, false] as [string, string, boolean])
];

for (const [name, path, chart] of pages) {
	test(`${name}: first paint and initial data`, async ({ page }) => {
		const r = await open(page, path, chart);
		console.log(
			`${name}: FCP ${r.fcp.toFixed(0)} ms, initial data ${(r.bytes / 1024).toFixed(1)} KB gzip in ${r.files} files`
		);
		expect(r.fcp).toBeLessThan(FCP_MS);
		expect(r.bytes).toBeLessThan(cardPages(name) ? CARDS_BYTES : DATA_BYTES);
	});
}

// Compare A / B exists on bench, size, compile and coverage pages.
const compares: [string, (typeof ok)[number] | undefined][] = [
	['bench', bench],
	['size', firstOf.size],
	['compile', firstOf.compile],
	['coverage', firstOf.coverage]
];
for (const [kind, src] of compares) {
	test(`${kind}: switching compare A or B`, async ({ page }) => {
		test.skip(!src, `no ${kind} source`);
		const index = JSON.parse(readFileSync(new URL(src!.index!, DATA), 'utf8')) as {
			versions: { label: string; release: string | null }[];
		};
		const vs = index.versions;
		const releases = vs.filter((v) => v.release).map((v) => v.label);
		const latest = vs.at(-1)!.label;
		const prev = vs.at(-2)!.label;
		await page.goto(`${kind}/${src!.id}/?a=${prev}&b=${latest}`);
		await expect(page.getByTestId('delta-table')).toBeVisible();
		await page.waitForLoadState('networkidle');

		// Picks that stay inside the loaded data (releases chunk + newest cycle), alternating A and B.
		const picks: ['a' | 'b', string][] = [];
		for (const r of releases.slice(-3)) picks.push(['a', r]);
		picks.push(['b', prev], ['b', latest], ['a', prev]);
		const times: number[] = [];
		for (const [side, label] of picks) {
			await page.locator(`[data-picker="${side}"]`).click();
			const opt = page
				.locator('[role="listbox"] [role="option"]', {
					hasText: new RegExp(`^${label.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}\\b`)
				})
				.first();
			if (!(await opt.count())) {
				await page.locator('[role="listbox"] input[type="checkbox"]').check();
			}
			await page.evaluate(() => performance.clearMeasures('compare-switch'));
			await opt.click();
			const d = await page.waitForFunction(
				() => performance.getEntriesByName('compare-switch')[0]?.duration,
				undefined,
				{ timeout: 5000 }
			);
			times.push(await d.jsonValue());
		}
		console.log(`${kind} compare switch: ${times.map((t) => t.toFixed(1)).join(', ')} ms`);
		expect(Math.max(...times)).toBeLessThan(SWITCH_MS);
	});
}
