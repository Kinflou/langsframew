import { expect, test } from '@playwright/test';
import { readFileSync } from 'node:fs';

interface Index {
	versions: { label: string; date: string }[];
	metrics: { key: string }[];
}
const read = <T>(path: string) =>
	JSON.parse(readFileSync(new URL(`../build/data/${path}`, import.meta.url), 'utf8')) as T;
const sources = read<{
	sources: { id: string; kind: string; status: string; index: string; matrix: string | null }[];
}>('manifest.json')
	.sources.filter((s) => s.kind === 'conformance' && s.status === 'ok')
	.map((s) => ({ ...s, ...read<Index>(s.index) }));

test("a claim opened at a version older than its source's first says there is nothing yet", async ({ page }) => {
	const pair = sources
		.flatMap((late) => sources.map((early) => ({ early, late })))
		.find(({ early, late }) => early.matrix === late.matrix && early.versions[0].date < late.versions[0].date);
	test.skip(!pair, 'no matrix whose sources began at different times');
	const { early, late } = pair!;
	const cell = encodeURIComponent(`${late.id}.${late.metrics[0].key}`);
	await page.goto(`conformance/${early.matrix}/?at=${early.id}:${early.versions[0].label}&cell=${cell}`);
	const panel = page.getByTestId('cell-detail');
	await expect(panel).toContainText('Nothing published yet at this version.');
	await expect(panel).not.toContainText('loading…');
});

test('what is folded stays so in another tab, and an opened claim closes', async ({ page }) => {
	test.skip(!sources.length, 'no conformance source');
	await page.goto(`conformance/${sources[0].matrix}/`);
	const fold = page.locator('.fold').first();
	await fold.click();
	await expect(fold).toHaveAttribute('aria-expanded', 'false');
	await page.getByRole('tab', { name: 'Compare A / B' }).click();
	await expect(page.getByTestId('delta-table')).toBeVisible();
	await page.getByRole('tab', { name: 'Matrix', exact: true }).click();
	await expect(fold).toHaveAttribute('aria-expanded', 'false');

	await page.locator('.cellbtn').first().click();
	const panel = page.getByTestId('cell-detail');
	await expect(panel).toBeVisible();
	await panel.getByRole('button', { name: 'close' }).click();
	await expect(panel).toHaveCount(0);
});
