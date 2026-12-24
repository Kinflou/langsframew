import { expect, test } from '@playwright/test';
import { readFileSync } from 'node:fs';

const manifest = JSON.parse(readFileSync(new URL('../build/data/manifest.json', import.meta.url), 'utf8')) as {
	comparisons: { title: string; source: { source: string; name: string }; against: { source: string; name: string } }[];
};
const pairs = manifest.comparisons;
const label = (c: (typeof pairs)[number]) => `${c.title}: ${c.source.name} vs ${c.against.name}`;

test('the overview and the menu list the declared comparisons, and only those', async ({ page }) => {
	await page.goto('');
	await expect(page.locator('[data-comparison] .title')).toHaveText(pairs.map(label));
	await page.getByRole('button', { name: 'Performance' }).click();
	await expect(page.locator('header a[href*="/ratio/?"]')).toHaveText(pairs.map(label));
});

test('the ratio page lists the comparisons, even a single one, and a card opens its own', async ({ page }) => {
	test.skip(!pairs.length, 'no comparison');
	await page.goto('ratio/');
	await expect(page.locator('[data-comparison] .title')).toHaveText(pairs.map(label));
	await expect(page.getByTestId('ratio-table')).toHaveCount(0);
	await page.locator('[data-comparison]').first().click();
	await expect(page.getByTestId('ratio-table')).toBeVisible();
	// The heading leads back to the list.
	await page.getByRole('heading', { level: 1 }).getByRole('link').click();
	await expect(page.locator('[data-comparison] .title')).toHaveText(pairs.map(label));
	await expect(page.getByTestId('ratio-table')).toHaveCount(0);
});

test('a card and its page say the same ratio, and which way is better', async ({ page }) => {
	test.skip(!pairs.length, 'no comparison');
	await page.goto('');
	const card = page.locator('[data-comparison]').first();
	const ratio = await card.locator('.ratio').innerText();
	await expect(card).toContainText(`${pairs[0].source.name} uses more; fewer is better.`);
	await card.click();
	await expect(page.getByTestId('ratio-geomean')).toHaveText(ratio);
	await expect(page.getByTestId('ratio-text')).toContainText(`${ratio} the instructions: ${pairs[0].source.name} uses more; fewer is better.`);
});

test('a pair nobody declared is not compared', async ({ page }) => {
	test.skip(!pairs.length, 'no comparison');
	// The declared pair, the other way round.
	await page.goto(`ratio/?other=${pairs[0].against.source}&ref=${pairs[0].source.source}`);
	await expect(page.getByTestId('ratio-undeclared')).toBeVisible();
	await expect(page.getByTestId('ratio-table')).toHaveCount(0);
	await page.getByLabel('comparison').selectOption({ label: label(pairs[0]) });
	await expect(page.getByTestId('ratio-table')).toBeVisible();
});
