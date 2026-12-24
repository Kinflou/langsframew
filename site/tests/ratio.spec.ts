import { expect, test, type Page } from '@playwright/test';
import { readFileSync } from 'node:fs';

interface Side {
	source: string;
	name: string;
}
const manifest = JSON.parse(readFileSync(new URL('../build/data/manifest.json', import.meta.url), 'utf8')) as {
	comparisons: { id: string; title: string; against: Side; sources: Side[] }[];
};
const comparisons = manifest.comparisons;
const titles = comparisons.map((c) => `${c.title} vs ${c.against.name}`);
const sourcesOf = (c: (typeof comparisons)[number]) => [...new Set([c.against, ...c.sources].map((s) => s.source))];

const sides = (page: Page) => page.getByTestId('ratio-sides');
const table = (page: Page) => page.getByTestId('ratio-table');
/** The names in the benchmarks' table, sorted. */
const listed = async (page: Page) => (await table(page).locator('tbody th').allInnerTexts()).sort();
/** `35.3×` → 35.3 */
const number = (ratio: string) => Number(ratio.replace(/[×,]/g, ''));

test('the overview, the ratio page and the menu list the declared comparisons', async ({ page }) => {
	for (const path of ['', 'ratio/']) {
		await page.goto(path);
		await expect(page.locator('[data-comparison] .title')).toHaveText(titles);
	}
	await page.getByRole('button', { name: 'Performance' }).click();
	await expect(page.locator('header a[href*="/ratio/"]:not(.heading)')).toHaveText(comparisons.map((c) => c.title));
});

test('a card opens its comparison, whose crumbs lead back to the list', async ({ page }) => {
	test.skip(!comparisons.length, 'no comparison');
	await page.goto('ratio/');
	await page.locator('[data-comparison]').first().click();
	await expect(page.getByRole('heading', { level: 1 })).toHaveText(comparisons[0].title);
	await expect(table(page)).toBeVisible();
	await page.locator('.crumbs a').click();
	await expect(page.locator('[data-comparison] .title')).toHaveText(titles);
});

// The card's ratios are the collector's, the page's its own: they must agree.
for (const c of comparisons) {
	test(`${c.id}: its page has each side's ratio as its card does, the lowest first`, async ({ page }) => {
		await page.goto('ratio/');
		const card = page.locator(`[data-comparison="${c.id}"] [data-side]`);
		await expect(card).toHaveCount(c.sources.length);
		await expect(card.first().locator('.ratio')).toHaveText(/\d×$/);
		const said = await card.evaluateAll((xs) => xs.map((x) => [x.getAttribute('data-side'), x.querySelector('.ratio')?.textContent?.trim()]));
		expect(said.map(([, r]) => number(r!))).toEqual(said.map(([, r]) => number(r!)).sort((a, b) => a - b));

		await page.goto(`ratio/${c.id}/`);
		const rows = sides(page).locator('tbody tr:not(.ref)');
		await expect(rows).toHaveCount(c.sources.length);
		expect(await rows.evaluateAll((xs) => xs.map((x) => [x.getAttribute('data-side'), x.querySelector('td.num')?.textContent?.trim()]))).toEqual(said);
		await expect(sides(page).locator('tr.ref')).toContainText(`${c.against.name} compared with`);
		// A column per side after the benchmark's name, and a version per source.
		await expect(table(page).locator('thead th')).toHaveCount(c.sources.length + 2);
		await expect(page.locator('[data-picker]')).toHaveCount(sourcesOf(c).length);
	});
}

test('a part of the benchmarks, and another side as the reference', async ({ page }) => {
	// The synthetic dataset's: suites 0 to 5 of two sources, each a side; the parts are their benches.
	const c = comparisons.find((c) => c.id === 'suites');
	test.skip(!c, 'not the synthetic dataset');
	await page.goto('ratio/suites/');
	await expect(table(page).locator('tbody th')).toHaveCount(18);

	await sides(page).getByRole('button', { name: '3 3', exact: true }).click();
	await expect(page).toHaveURL(/[?&]part=3(&|$)/);
	await expect(table(page).locator('tbody th')).toHaveCount(3);
	expect(await listed(page)).toEqual(['3/16', '3/256', '3/4096']);

	await sides(page).getByRole('button', { name: 'all 18', exact: true }).click();
	await expect(table(page).locator('tbody th')).toHaveCount(18);

	// The other way round, a ratio is its inverse.
	const other = c!.sources[c!.sources.length - 1].name;
	const ratio = async (side: string) => number(await sides(page).locator(`[data-side="${side}"] td.num`).first().innerText());
	const before = await ratio(other);
	await page.getByLabel('compared with').selectOption(other);
	await expect(sides(page).locator('tr.ref')).toContainText(other);
	expect(before * (await ratio(c!.against.name))).toBeCloseTo(1, 1);
});

test('with many parts, a menu picks one instead of a column each', async ({ page }) => {
	test.skip(!comparisons.some((c) => c.id === 'runtime'), 'not the synthetic dataset');
	await page.goto('ratio/runtime/');
	await page.locator('label', { hasText: /^part/ }).locator('select').selectOption('suite3');
	await expect(page).toHaveURL(/[?&]part=suite3(&|$)/);
	await expect(sides(page).locator('thead th').last()).toHaveText(/^suite3 \d+$/);
	expect((await listed(page)).filter((b) => !b.startsWith('suite3/'))).toEqual([]);
});

test("a comparison within one source matches what its patterns' wildcards stand for, at one version", async ({ page }) => {
	const within = comparisons.find((c) => c.id === 'route');
	test.skip(!within, 'not the synthetic dataset');
	await page.goto('ratio/route/');
	// `suite0/bench0/**` against `suite0/bench1/**`, at three payload sizes.
	await expect(table(page).locator('tbody th')).toHaveCount(3);
	expect(await listed(page)).toEqual(['16', '256', '4096']);
	await expect(page.getByText('version', { exact: true })).toBeVisible();

	const newest = await page.locator('[data-picker]').innerText();
	await page.locator('[data-picker]').click();
	await page.locator('[role="listbox"] [role="option"]').last().click();
	await expect(page).toHaveURL(/[?&]v=syn-bench:/);
	await expect(page.locator('[data-picker]')).not.toHaveText(newest);
	await expect(page.locator('[data-picker]')).toHaveCount(1);
});

test('pointing at a ratio, or focusing it, says what it is of', async ({ page }) => {
	test.skip(!comparisons.length, 'no comparison');
	await page.setViewportSize({ width: 1280, height: 1600 }); // nothing to scroll: that hides it
	await page.goto(`ratio/${comparisons[0].id}/`);
	const cell = table(page).locator('td[data-tip]').first();
	const [ratio, name] = (await cell.getAttribute('data-tip'))!.split('\n');
	await cell.hover();
	await expect(page.getByRole('tooltip')).toContainText(ratio);
	await expect(page.getByRole('tooltip')).toContainText(name);
	await page.mouse.move(0, 0);
	await expect(page.getByRole('tooltip')).toHaveCount(0);
	await cell.getByRole('link').focus();
	await expect(page.getByRole('tooltip')).toContainText(name);
});
