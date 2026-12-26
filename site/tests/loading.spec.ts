import { expect, test, type Page } from '@playwright/test';
import { readFileSync } from 'node:fs';

interface Index {
	steps: string | null;
	versions: { label: string; shard: string }[];
	cycles: { id: string; chunk: string }[];
	features: Record<string, unknown> | null;
}
const read = <T>(path: string) =>
	JSON.parse(readFileSync(new URL(`../build/data/${path}`, import.meta.url), 'utf8')) as T;
const sources = read<{
	sources: { id: string; kind: string; title: string; status: string; index: string; matrix: string | null }[];
}>('manifest.json')
	.sources.filter((s) => s.status === 'ok')
	.map((s) => ({ ...s, ...read<Index>(s.index) }));
const conformance = sources.find((s) => s.kind === 'conformance' && s.versions.length > 1);

test("a benchmark page loads its steps when another page's chart was drawn before", async ({ page }) => {
	const [first, bench] = [sources.find((s) => s.kind === 'size'), sources.find((s) => s.kind === 'bench' && s.steps)];
	test.skip(!first || !bench, 'no size source, or no steps');
	await page.goto(`size/${first!.id}/`);
	await expect(page.locator('.u-over').first()).toBeVisible();
	const steps = page.waitForRequest((r) => r.url().endsWith(bench!.steps!));
	await page.getByRole('button', { name: 'Performance' }).click();
	await page.locator('.menu').getByRole('link', { name: bench!.title, exact: true }).click();
	await expect(page).toHaveURL(new RegExp(`/bench/${bench!.id}/$`));
	await steps;
});

test('an opened claim stays when an older version of it loads last', async ({ page }) => {
	test.skip(!conformance, 'no conformance source with two versions');
	const { id, versions } = conformance!;
	const older = versions.at(-2)!;
	let land = () => {};
	const held = new Promise<void>((resolve) => (land = resolve));
	await page.route(`**/${older.shard}`, async (route) => {
		await held;
		await route.continue();
	});
	await page.goto(`implementation/${id}/?at=${id}:${older.label}`);
	await page.locator('.cellbtn').first().click();
	await page.getByLabel('version', { exact: true }).press('ArrowRight');
	const claim = page.getByTestId('cell-detail').locator('dl');
	await expect(claim).toBeVisible();
	const landed = page.waitForResponse((r) => r.url().endsWith(older.shard));
	land();
	await (await landed).finished();
	await page.evaluate(() => new Promise((resolve) => setTimeout(resolve, 100)));
	expect(await claim.isVisible()).toBe(true);
});

test("an opened claim that doesn't load says why", async ({ page }) => {
	test.skip(!conformance, 'no conformance source with two versions');
	const { id, versions } = conformance!;
	await page.route(`**/${versions.at(-1)!.shard}`, (route) => route.fulfill({ status: 500 }));
	await page.goto(`implementation/${id}/`);
	await page.locator('.cellbtn').first().click();
	await expect(page.getByTestId('cell-detail').locator('.error')).toContainText('HTTP 500');
});

/** Answers requests for `path` with an error, until the returned function is called. */
async function fail(page: Page, path: string) {
	await page.route(`**/${path}`, (route) => route.fulfill({ status: 500 }));
	return () => page.unroute(`**/${path}`);
}
const failure = (page: Page, path: string) => page.locator('.error', { hasText: `${path}: HTTP 500` }).first();

test("a cycle that doesn't load is named, and tried again when it's next needed", async ({ page }) => {
	const src = sources.find((s) => s.kind === 'size' && s.cycles.length > 2);
	test.skip(!src, 'no size source with three cycles');
	const { chunk } = src!.cycles[0];
	const heal = await fail(page, chunk);
	await page.goto(`size/${src!.id}/`);
	const range = page.getByLabel('range');
	await range.selectOption('0');
	await expect(failure(page, chunk)).toBeVisible();
	await heal();
	await range.selectOption('1');
	await range.selectOption('0');
	await expect(failure(page, chunk)).toHaveCount(0);
});

test("a source that doesn't load leaves the matrix's others", async ({ page }) => {
	const src = sources.find(
		(s) => s.kind === 'conformance' && sources.some((x) => x.id !== s.id && x.matrix === s.matrix)
	);
	test.skip(!src, 'no matrix with two sources');
	await fail(page, src!.index);
	await page.goto(`conformance/${src!.matrix}/`);
	await expect(failure(page, src!.index)).toBeVisible();
	await expect(page.locator('.cellbtn').first()).toBeVisible();
});

test("a comparison says which version's shard didn't load, and claims no change from it", async ({ page }) => {
	test.skip(!conformance, 'no conformance source with two versions');
	const { id, versions } = conformance!;
	const { label, shard } = versions.at(-1)!;
	await fail(page, shard);
	await page.goto(`implementation/${id}/?a=${id}:${label}&b=${id}:${label}`);
	await expect(failure(page, shard)).toBeVisible();
	await expect(page.getByTestId('delta-table')).toContainText('No cell changed in what loaded.');
});

test("a feature's page says what didn't load", async ({ page }) => {
	test.skip(!conformance, 'no conformance source with two versions');
	const { matrix, versions, cycles, features } = conformance!;
	const feature = Object.keys(features!).find((f) => f.includes('/'));
	test.skip(!feature, 'no feature in a group');
	const [{ shard }, { chunk }] = [versions.at(-1)!, cycles[0]];
	await fail(page, shard);
	await fail(page, chunk);
	await page.goto(`conformance/${matrix}/${feature}/`);
	await expect(failure(page, shard)).toBeVisible();
	await expect(failure(page, chunk)).toBeVisible();
	await page.goto(`conformance/${matrix}/${feature!.split('/')[0]}/`);
	await expect(failure(page, chunk)).toBeVisible();
	await expect(page.getByText('loading…')).toHaveCount(0);
});

test("steps that don't load say why", async ({ page }) => {
	const src = sources.find((s) => s.kind === 'bench' && s.steps);
	test.skip(!src, 'no steps');
	await fail(page, src!.steps!);
	await page.goto(`bench/${src!.id}/`);
	await expect(failure(page, src!.steps!)).toBeVisible();
});
