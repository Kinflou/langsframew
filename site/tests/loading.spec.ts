import { expect, test } from '@playwright/test';
import { readFileSync } from 'node:fs';

interface Index {
	steps: string | null;
	versions: { label: string; shard: string }[];
}
const read = <T>(path: string) =>
	JSON.parse(readFileSync(new URL(`../build/data/${path}`, import.meta.url), 'utf8')) as T;
const sources = read<{ sources: { id: string; kind: string; title: string; status: string; index: string }[] }>(
	'manifest.json'
)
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
